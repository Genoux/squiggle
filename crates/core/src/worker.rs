//! Checking off the UI thread, in two speeds.
//!
//! The local pass answers in milliseconds and the model in about a second, so
//! they are two threads: underlines from Harper never wait behind a network
//! call, and the model's answer arrives as a second, merged outcome for the
//! same generation. Both threads coalesce to the newest request - text that
//! was typed over while it waited is not worth an answer.
//!
//! The model is asked per paragraph and answers are cached by the paragraph's
//! exact text. Typing in one paragraph of a long email then costs one request
//! for that paragraph, and moving focus away and back costs nothing.
//!
//! Improvements (`improve`) are a third thread on the same pattern, so a
//! slower or failing improvement never holds up a correction.

use crate::config::{self, Config};
use crate::fix::Fix;
use crate::{Local, ai, improve, protect};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[derive(Clone)]
struct Request {
    cancelled: Arc<AtomicBool>,
    config: Config,
    /// Bumped by the caller for every new text; outcomes carry it back so a
    /// late answer for old text is recognisable and dropped.
    pub generation: u64,
    pub text: String,
}

#[derive(Debug)]
pub enum Outcome {
    Local {
        generation: u64,
        fixes: Vec<Fix>,
    },
    Ai {
        generation: u64,
        fixes: Vec<Fix>,
    },
    /// The model pass failed; the local fixes stand. Carries the reason for
    /// the menu, never the key.
    AiFailed {
        generation: u64,
        reason: String,
    },
    /// Clearer wording, `Kind::Clarity` fixes, for the same generation.
    Improve {
        generation: u64,
        fixes: Vec<Fix>,
    },
    /// The improvement pass failed; nothing else is affected.
    ImproveFailed {
        generation: u64,
        reason: String,
    },
}

/// Which model pass a loop runs.
#[derive(Clone, Copy)]
enum Pass {
    Correct,
    Improve,
}

pub struct Worker {
    requests: Sender<Request>,
    outcomes: Receiver<Outcome>,
    cancelled: Arc<AtomicBool>,
}

/// Paragraph caches are cleared past this many entries rather than evicted
/// one by one: it is a cost cap, not a hit-rate optimisation.
const CACHE_LIMIT: usize = 512;
/// Uncached paragraphs asked at once on a first look at a long document.
const PARALLEL: usize = 4;

impl Worker {
    pub fn spawn() -> Self {
        let (requests, local_in) = channel::<Request>();
        let (ai_out, ai_in) = channel::<Request>();
        let (improve_out, improve_in) = channel::<Request>();
        let (outcome_tx, outcomes) = channel::<Outcome>();

        let local_tx = outcome_tx.clone();
        let improve_tx = outcome_tx.clone();
        std::thread::Builder::new()
            .name("squiggle-local".into())
            .spawn(move || local_loop(local_in, [ai_out, improve_out], local_tx))
            .expect("spawning the local checker");
        std::thread::Builder::new()
            .name("squiggle-ai".into())
            .spawn(move || model_loop(Pass::Correct, ai_in, outcome_tx))
            .expect("spawning the model checker");
        std::thread::Builder::new()
            .name("squiggle-improve".into())
            .spawn(move || model_loop(Pass::Improve, improve_in, improve_tx))
            .expect("spawning the improvement checker");

        Self {
            requests,
            outcomes,
            cancelled: Arc::default(),
        }
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }

    pub fn submit(&mut self, generation: u64, text: String, config: Config) {
        self.cancel();
        self.cancelled = Arc::default();
        let _ = self.requests.send(Request {
            generation,
            text,
            config,
            cancelled: self.cancelled.clone(),
        });
    }

    pub fn try_recv(&self) -> Option<Outcome> {
        self.outcomes.try_recv().ok()
    }
}

fn newest(first: Request, rx: &Receiver<Request>) -> Request {
    let mut latest = first;
    while let Ok(next) = rx.try_recv() {
        latest = next;
    }
    latest
}

fn local_loop(rx: Receiver<Request>, model: [Sender<Request>; 2], out: Sender<Outcome>) {
    let mut dialect = None;
    let mut local: Option<Local> = None;
    while let Ok(first) = rx.recv() {
        let request = newest(first, &rx);
        if request.cancelled.load(Ordering::Acquire) {
            continue;
        }
        let config = &request.config;
        let wanted = config.harper_dialect();
        if dialect != Some(wanted) {
            local = Some(Local::new(wanted));
            dialect = Some(wanted);
        }
        let checker = local.as_mut().expect("built above");
        checker.set_known_words(config::dictionary());
        let fixes = protect::keep(&request.text, checker.check(&request.text));
        let _ = out.send(Outcome::Local {
            generation: request.generation,
            fixes,
        });
        if config.ai
            && config.openrouter_key.is_some()
            && !request.cancelled.load(Ordering::Acquire)
        {
            for pass in &model {
                let _ = pass.send(request.clone());
            }
        }
    }
}

fn model_loop(pass: Pass, rx: Receiver<Request>, out: Sender<Outcome>) {
    let mut cache: HashMap<String, Vec<Fix>> = HashMap::new();
    let mut cached_dialect = String::new();
    while let Ok(first) = rx.recv() {
        let request = newest(first, &rx);
        let config = &request.config;
        let Some(key) = config.openrouter_key.as_deref().filter(|_| config.ai) else {
            continue;
        };
        if config.dialect != cached_dialect {
            cache.clear();
            cached_dialect.clone_from(&config.dialect);
        }
        let generation = request.generation;
        let result = resolve(
            &request.text,
            &mut cache,
            &request.cancelled,
            |paragraph| match pass {
                Pass::Correct => ai::check(key, paragraph, &config.dialect),
                Pass::Improve => improve::check(key, paragraph),
            },
        );
        let fixes = match result {
            None => continue,
            Some(Ok(fixes)) => fixes,
            Some(Err(err)) => {
                let reason = err.to_string();
                let _ = out.send(match pass {
                    Pass::Correct => Outcome::AiFailed { generation, reason },
                    Pass::Improve => Outcome::ImproveFailed { generation, reason },
                });
                continue;
            }
        };
        let fixes = protect::keep(&request.text, fixes);
        let fixes = protect::keep_known(&request.text, fixes, &config::dictionary());
        let _ = out.send(match pass {
            Pass::Correct => Outcome::Ai { generation, fixes },
            Pass::Improve => Outcome::Improve { generation, fixes },
        });
    }
}

fn resolve(
    text: &str,
    cache: &mut HashMap<String, Vec<Fix>>,
    cancelled: &AtomicBool,
    ask: impl Fn(&str) -> anyhow::Result<Vec<Fix>> + Sync,
) -> Option<anyhow::Result<Vec<Fix>>> {
    let active = || !cancelled.load(Ordering::Acquire);
    if !active() {
        return None;
    }
    let pieces = asked(text);
    let mut seen = HashSet::new();
    let missing: Vec<_> = pieces
        .iter()
        .map(|(_, p)| p.as_str())
        .filter(|p| !cache.contains_key(*p) && seen.insert(*p))
        .collect();
    // A cache eviction must never remove a result needed by this document.
    let mut fresh = HashMap::new();
    let mut failure = None;
    for batch in missing.chunks(PARALLEL) {
        if !active() {
            return None;
        }
        std::thread::scope(|scope| {
            let handles: Vec<_> = batch
                .iter()
                .map(|&p| {
                    let ask = &ask;
                    scope.spawn(move || active().then(|| (p, ask(p))))
                })
                .collect();
            for handle in handles {
                if let Some((paragraph, result)) = handle.join().expect("checker") {
                    match result {
                        Ok(fixes) => {
                            fresh.insert(paragraph, fixes);
                        }
                        Err(err) => failure = Some(err),
                    }
                }
            }
        });
        if failure.is_some() {
            break;
        }
    }
    if !active() {
        return None;
    }
    let mut fixes = Vec::new();
    if failure.is_none() {
        for (offset, paragraph) in &pieces {
            let found = fresh
                .get(paragraph.as_str())
                .or_else(|| cache.get(paragraph))
                .expect("each unique paragraph was checked");
            fixes.extend(found.iter().cloned().map(|mut fix| {
                fix.start += offset;
                fix.end += offset;
                fix
            }));
        }
    }
    if cache.len() + fresh.len() > CACHE_LIMIT {
        cache.clear();
    }
    cache.extend(
        fresh
            .into_iter()
            .take(CACHE_LIMIT)
            .map(|(p, f)| (p.to_owned(), f)),
    );
    Some(failure.map_or(Ok(fixes), Err))
}

/// What the model is asked for `text`: each paragraph with the char offset
/// it starts at, and its line break when it has one, which is how the model
/// knows it is finished (see `ai::FINISHED`).
pub fn asked(text: &str) -> Vec<(usize, String)> {
    let mut offset = 0;
    text.split_inclusive('\n')
        .filter_map(|line| {
            let start = offset;
            offset += line.chars().count();
            (!protect::blank(line)).then(|| (start, line.to_owned()))
        })
        .collect()
}

/// Non-blank lines with the char offset each starts at.
pub fn paragraphs(text: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut offset = 0;
    for line in text.split('\n') {
        if !crate::protect::blank(line) {
            out.push((offset, line));
        }
        offset += line.chars().count() + 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paragraph_offsets_are_chars() {
        let text = "é one\n\ntwo";
        let parts = paragraphs(text);
        assert_eq!(parts, vec![(0, "é one"), (7, "two")]);
        let second: String = text.chars().skip(7).collect();
        assert_eq!(second, "two");
    }

    #[test]
    fn cache_rollover_preserves_every_offset_and_deduplicates_misses() {
        use std::sync::atomic::AtomicUsize;
        let calls = AtomicUsize::new(0);
        let mut cache = HashMap::new();
        let check = |_: &str| {
            calls.fetch_add(1, Ordering::Relaxed);
            Ok(vec![Fix {
                start: 0,
                end: 1,
                replacement: "I".into(),
                source: crate::Source::Ai,
                kind: crate::Kind::Correctness,
                message: String::new(),
            }])
        };
        let active = AtomicBool::new(false);
        let mut text = "i repeat\ni repeat\n".to_owned();
        for i in 0..CACHE_LIMIT {
            text.push_str(&format!("i {i}\n"));
        }
        let fixes = resolve(&text, &mut cache, &active, check).unwrap().unwrap();
        assert_eq!(fixes.len(), CACHE_LIMIT + 2);
        assert_eq!(calls.load(Ordering::Relaxed), CACHE_LIMIT + 1);
        assert!(fixes.iter().all(|f| f.original(&text) == "i"));
        let old = cache.keys().next().unwrap().clone();
        let fixes = resolve(&format!("{old}i new"), &mut cache, &active, check)
            .unwrap()
            .unwrap();
        assert_eq!(fixes.len(), 2);
        assert_eq!(calls.load(Ordering::Relaxed), CACHE_LIMIT + 2);
    }

    #[test]
    fn cancelled_requests_neither_dispatch_another_batch_nor_publish_results() {
        use std::sync::atomic::AtomicUsize;
        let calls = AtomicUsize::new(0);
        let stop = AtomicBool::new(false);
        let mut cache = HashMap::new();
        let run = |_: &str| {
            calls.fetch_add(1, Ordering::Relaxed);
            stop.store(true, Ordering::Release);
            Ok(Vec::new())
        };
        for _ in 0..2 {
            assert!(resolve("a\nb\nc\nd\ne\nf\n", &mut cache, &stop, run).is_none());
        }
        assert!((1..=PARALLEL).contains(&calls.load(Ordering::Relaxed)));
        assert!(cache.is_empty());
    }
}
