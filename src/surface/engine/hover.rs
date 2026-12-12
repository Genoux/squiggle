//! The open card: which fix it shows, where the pointer is, and when it
//! closes.

use super::{Engine, HOVER, LEAVE, ORPHAN, trace};
use crate::surface::card::card;
use crate::surface::{Host, Overlay, Point, Rect, in_corridor};
use squiggle_core::{Fix, Kind, sentence};
use std::time::Instant;

impl<H: Host, O: Overlay> Engine<H, O> {
    /// Nothing left to underline - but a card still under the pointer stays
    /// until the pointer leaves it.
    pub(super) fn hold_orphan(&mut self) {
        if self.card_for != Some(ORPHAN) {
            self.hide_card();
            return;
        }
        let pointer = self.host.pointer();
        self.overlay.hover(pointer);
        self.linger(pointer);
    }

    pub(super) fn follow_pointer(&mut self) {
        if let (Some(word), Some(index)) = (self.card_stale.take(), self.card_for)
            && index != ORPHAN
        {
            self.hide_card();
            self.open_card(index, word);
        }
        let pointer = self.host.pointer();
        self.overlay.hover(pointer);
        if self.card_for.is_none() {
            self.set_card_fix(None);
            self.card_word = None;
        }
        if self.in_card_corridor(pointer) {
            // On the card, its word, or the way between: nothing closes and
            // nothing under the card can steal the hover.
            self.left_at = None;
            self.hovering = None;
        } else {
            self.hover_word(pointer);
        }
    }

    fn hover_word(&mut self, pointer: Point) {
        let over_word = self
            .words
            .iter()
            .find(|(_, rect)| rect.grow(2.0).contains(pointer))
            .copied();
        let Some((index, word)) = over_word else {
            return self.linger(pointer);
        };
        self.left_at = None;
        let since = match self.hovering {
            Some((current, since)) if current == index => since,
            _ => {
                let now = Instant::now();
                self.hovering = Some((index, now));
                now
            }
        };
        if since.elapsed() >= HOVER {
            self.open_card(index, word);
        }
    }

    /// Every fix in the same sentence as `index`, in order. One means the word
    /// card; more means the sentence card. An improvement is always alone: it
    /// is never part of "Correct the sentence".
    pub(super) fn group(&self, index: usize) -> Vec<(usize, Fix)> {
        let Some(fix) = self.fixes.get(index) else {
            return Vec::new();
        };
        if fix.kind == Kind::Clarity {
            return vec![(index, fix.clone())];
        }
        let (start, end) = sentence(&self.text, fix.start);
        let mut start = start;
        let mut end = end;
        for (at, c) in self.text.chars().enumerate().take(end).skip(start) {
            if c == '\u{fffc}' {
                if at < fix.start {
                    start = at + 1;
                } else {
                    end = at;
                    break;
                }
            }
        }
        self.fixes
            .iter()
            .enumerate()
            .filter(|(_, f)| f.kind != Kind::Clarity)
            // The hovered fix is always in its own group. One ending past its
            // sentence (a fix over "?" and what follows it) was left out, and
            // its card, given a group without it, opened nothing.
            .filter(|(i, f)| *i == index || f.start >= start && f.end <= end.max(start))
            .map(|(i, f)| (i, f.clone()))
            .collect()
    }

    /// The open card follows its fix through the rebuild: same words and same
    /// replacement, it stays exactly as it is; same words with a better
    /// replacement (the model's, after Harper's), it changes in place; gone,
    /// it closes. Closing it unconditionally is what made a card shown for
    /// "ok" vanish a second later when the model's answer arrived.
    pub(super) fn follow_fix(&mut self) {
        let (Some(shown), Some(word)) = (self.card_fix.clone(), self.card_word) else {
            self.hide_card();
            return;
        };
        match self
            .fixes
            .iter()
            .position(|f| f.start == shown.start && f.end == shown.end)
        {
            Some(index) => {
                self.card_for = Some(index);
                let members = self.group(index);
                let changed = self.fixes[index] != shown
                    || !members.iter().map(|(_, fix)| fix).eq(&self.preview);
                self.card_stale = changed.then_some(word);
            }
            None if self.preview.len() == 1 && self.overlay.card_frame().is_some() => {
                self.card_stale = None;
                note!("card's fix withdrawn; card kept until the pointer leaves");
                self.card_for = Some(ORPHAN);
            }
            None => self.hide_card(),
        }
    }

    fn set_card_fix(&mut self, fix: Option<Fix>) {
        self.card_words = fix.as_ref().map(|fix| fix.original(&self.text));
        self.card_fix = fix;
    }

    pub(super) fn hide_card(&mut self) {
        self.overlay.hide_card();
        self.card_for = None;
        self.preview.clear();
        self.set_card_fix(None);
        self.card_stale = None;
        self.card_word = None;
    }

    fn open_card(&mut self, index: usize, word: Rect) {
        let members = self.group(index);
        self.set_card_fix(self.fixes.get(index).cloned());
        self.card_word = Some(word);
        if self.card_for == Some(index) && self.overlay.card_frame().is_some() {
            return;
        }
        let Some(content) = card(index, &members, &self.text) else {
            return;
        };
        self.preview = members.into_iter().map(|(_, fix)| fix).collect();
        self.card_tag = self.card_tag.wrapping_add(1);
        self.overlay.show_card(self.card_tag, &content, word);
        self.card_for = Some(index);
    }

    fn in_card_corridor(&self, pointer: Point) -> bool {
        let (Some(card), Some(word)) = (self.overlay.card_frame(), self.card_word) else {
            return false;
        };
        in_corridor(card, word, pointer)
            || self
                .overlay
                .menu_frame()
                .is_some_and(|menu| menu.contains(pointer))
    }

    /// The pointer is off every word: the card closes once it has been out of the
    /// corridor for `LEAVE`.
    fn linger(&mut self, pointer: Point) {
        self.hovering = None;
        if self.card_for.is_none() {
            return;
        }
        if self.in_card_corridor(pointer) {
            self.left_at = None;
            return;
        }
        let left = *self.left_at.get_or_insert_with(Instant::now);
        if left.elapsed() >= LEAVE {
            trace("pointer left the card; card closed");
            self.hide_card();
            self.left_at = None;
        }
    }
}
