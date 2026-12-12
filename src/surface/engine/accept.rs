use super::{ACCEPTED_FOR, Accepted, Dismissal, Engine, dismissal};
use crate::surface::card::card;
use crate::surface::write::{self, Refusal};
use crate::surface::{Field, Focus, Host, Overlay};
use squiggle_core::Fix;
use std::time::{Duration, Instant};

const PENDING: Duration = Duration::from_secs(1);
const SETTLED: Duration = Duration::from_millis(250);
const LOST: usize = 10;

pub(super) struct Pending {
    before: String,
    pub(super) expected: String,
    pub(super) at: Instant,
    started: Instant,
    short: Option<String>,
    undo_sent: bool,
}

pub(super) fn accept_pending(accepted_at: Option<Instant>, now: Instant) -> bool {
    accepted_at.is_some_and(|at| now.saturating_duration_since(at) < PENDING)
}

pub(super) fn words_moved(text: &str, fix: &Fix, words: &str) -> bool {
    fix.original(text) != words
}

impl<H: Host, O: Overlay> Engine<H, O> {
    pub(super) fn accept_fix(&mut self, fix: &Fix) {
        if self
            .card_words
            .as_deref()
            .is_some_and(|words| words_moved(&self.text, fix, words))
        {
            self.hide_card();
            return;
        }
        self.accept_fixes(std::slice::from_ref(fix));
    }

    pub(super) fn accept_fixes(&mut self, fixes: &[Fix]) {
        if fixes.is_empty() || accept_pending(self.expecting.as_ref().map(|p| p.at), Instant::now())
        {
            return;
        }
        if fixes
            .iter()
            .any(|f| self.was_accepted(&dismissal(&self.text, f)))
        {
            self.hide_card();
            return;
        }
        let Some(field) = &self.field else { return };
        let started = Instant::now();
        let result = match fixes {
            [fix] => write::one(field, &self.text, fix, self.host.clipboard()),
            _ => write::many(field, &self.text, fixes, self.host.clipboard()),
        };
        let expected = match result {
            Ok(expected) => expected,
            Err(why) => return self.refused(why, started),
        };
        let at = Instant::now();
        let rects: Vec<_> = self
            .words
            .iter()
            .filter_map(|(index, rect)| {
                self.fixes
                    .get(*index)
                    .filter(|f| fixes.contains(f))
                    .map(|_| *rect)
            })
            .collect();
        for fix in fixes {
            self.accepted.push(Accepted {
                field: field.handle(),
                key: dismissal(&self.text, fix),
                at,
            });
        }
        self.flashing = (!rects.is_empty()).then_some((rects, at));
        self.hide_card();
        self.expecting = Some(Pending {
            before: self.text.clone(),
            expected,
            at,
            started,
            short: None,
            undo_sent: false,
        });
        self.refilter();
    }

    pub(super) fn audit(&mut self) {
        let Some(mut pending) = self.expecting.take() else {
            return;
        };
        let unchanged = self.text == pending.before;
        let elapsed = pending.started.elapsed().as_millis();
        if pending.undo_sent {
            if unchanged || pending.at.elapsed() >= PENDING {
                note!(
                    "undo in {}: verified={unchanged}, {elapsed}ms",
                    self.in_front()
                );
            } else {
                self.expecting = Some(pending);
            }
            return;
        }
        if self.text == pending.expected {
            note!("fix verified in {} after {elapsed}ms", self.in_front());
            return;
        }
        if pending.at.elapsed() >= PENDING {
            note!(
                "fix unconfirmed in {} after {elapsed}ms: unchanged={unchanged}, got {} chars, expected {}",
                self.in_front(),
                self.text.chars().count(),
                pending.expected.chars().count()
            );
            return;
        }
        // Sending a chat message clears the composer. Undo there can restore a sent message.
        let short = !unchanged
            && !squiggle_core::protect::blank(&self.text)
            && self.text.chars().count() + LOST
                <= pending
                    .before
                    .chars()
                    .count()
                    .min(pending.expected.chars().count());
        if short && pending.at.elapsed() >= SETTLED && pending.short.as_ref() == Some(&self.text) {
            let Some(field) = self.field.as_ref() else {
                return;
            };
            if field.value().as_ref() != Some(&self.text)
                || !matches!(self.host.focus(Some(field)), Focus::Same)
                || !field.focused()
                || pending.at.elapsed() >= PENDING
            {
                note!("undo skipped: field changed or deadline expired");
                return;
            }
            let sent = self.host.undo();
            note!(
                "undo attempted in {} after {elapsed}ms: sent={sent}",
                self.in_front()
            );
            if !sent {
                return;
            }
            pending.undo_sent = true;
            pending.at = Instant::now();
        }
        pending.short = short.then(|| self.text.clone());
        self.expecting = Some(pending);
    }

    pub(super) fn expire_accepts(&mut self) {
        self.accepted
            .retain(|entry| entry.at.elapsed() < ACCEPTED_FOR);
    }

    pub(super) fn was_accepted(&self, key: &Dismissal) -> bool {
        self.accepted.iter().any(|entry| {
            entry.key == *key
                && entry.at.elapsed() < ACCEPTED_FOR
                && self
                    .field
                    .as_ref()
                    .is_some_and(|field| field.handle() == entry.field)
        })
    }

    fn refused(&mut self, why: Refusal, started: Instant) {
        let unchanged = self.field.as_ref().and_then(Field::value).as_ref() == Some(&self.text);
        note!(
            "fix not applied in {}: {why} ({}ms, unchanged={unchanged})",
            self.in_front(),
            started.elapsed().as_millis()
        );
        let title = match why {
            "the clipboard could not be saved" => "Clipboard busy. Try again.",
            "a paste is already in flight"
            | "the clipboard did not take the text"
            | "the app did not confirm the selection"
            | "the selection moved before the paste" => "Couldn’t apply. Try again.",
            _ => return self.hide_card(),
        };
        let (Some(index), Some(word)) = (self.card_for, self.card_word) else {
            return;
        };
        if !unchanged || !matches!(self.host.focus(self.field.as_ref()), Focus::Same) {
            return self.hide_card();
        }
        let Some(mut content) = card(index, &self.group(index), &self.text) else {
            return self.hide_card();
        };
        content.title = title.into();
        self.card_tag = self.card_tag.wrapping_add(1);
        self.overlay.show_card(self.card_tag, &content, word);
    }

    fn in_front(&self) -> String {
        self.host.front().map_or_else(|| "?".into(), |(id, _)| id)
    }
}
