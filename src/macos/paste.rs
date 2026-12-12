//! The fallback write: select through Accessibility, paste with ⌘V.
//!
//! Chromium and Electron fields accept `AXSelectedTextRange` but ignore a
//! write to `AXSelectedText`, so for them a fix is a paste over a selection,
//! which every text field understands. The user's clipboard is put back
//! afterwards - Flow learned that a paste which eats the clipboard is a bug
//! report, not a detail. All of it, every item in every type: saving only
//! the text lost a copied screenshot to the first fix accepted.

use crate::surface::write::{Paste, Refusal};
use objc2::runtime::ProtocolObject;
use objc2_app_kit::{NSPasteboard, NSPasteboardItem, NSPasteboardTypeString};
use objc2_core_graphics::{CGEvent, CGEventFlags, CGEventTapLocation};
use objc2_foundation::{NSArray, NSData, NSString};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// `kVK_ANSI_V`.
const KEY_V: u16 = 9;
/// `kVK_ANSI_Z`.
const KEY_Z: u16 = 6;
/// `kVK_RightArrow`.
const KEY_RIGHT: u16 = 124;
/// `kVK_LeftArrow`.
const KEY_LEFT: u16 = 123;
/// `kVK_Delete`, the key labelled Delete that erases backwards.
const KEY_DELETE: u16 = 51;

/// How long the target app gets to read the pasteboard before it is
/// restored. Measured against Chrome and Slack, which read on the next
/// run-loop turn; restoring sooner pasted the user's old clipboard instead.
const RESTORE_AFTER: Duration = Duration::from_millis(250);

/// The pasteboard half of the paste fallback; see [`Paste`].
pub struct Pasteboard;

/// The user's pasteboard while Squiggle's text is on it. Held until it is put
/// back, so a second stage cannot save the first's text as the user's.
struct Staged {
    saved: Saved,
    change: isize,
}

static STAGED: Mutex<Option<Staged>> = Mutex::new(None);

fn staged() -> MutexGuard<'static, Option<Staged>> {
    STAGED.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Paste for Pasteboard {
    fn stage(&self, text: &str) -> Result<(), Refusal> {
        let mut held = staged();
        if held.is_some() {
            return Err("a paste is already in flight");
        }
        let board = NSPasteboard::generalPasteboard();
        let kind = unsafe { NSPasteboardTypeString };
        let prior = board.changeCount();
        let saved = save(&board).ok_or("the clipboard could not be saved")?;
        if board.changeCount() != prior {
            return Err("the clipboard changed before staging");
        }
        let offered = NSString::from_str(text);
        let change = board.clearContents();
        if !board.setString_forType(&offered, kind) {
            restore(&board, saved, change);
            return Err("the clipboard did not take the text");
        }
        let staged_change = board.changeCount();
        if board.stringForType(kind).as_ref() != Some(&offered)
            || board.changeCount() != staged_change
        {
            restore(&board, saved, change);
            return Err("the clipboard did not take the text");
        }
        *held = Some(Staged {
            saved,
            change: staged_change,
        });
        Ok(())
    }

    fn send(&self) -> Result<(), Refusal> {
        let change = NSPasteboard::generalPasteboard().changeCount();
        if !staged().as_ref().is_some_and(|s| s.change == change) || !command(KEY_V) {
            put_back();
            return Err("paste could not be sent");
        }
        std::thread::spawn(|| {
            std::thread::sleep(RESTORE_AFTER);
            put_back();
        });
        Ok(())
    }

    fn unstage(&self) {
        put_back();
    }

    fn delete_selection(&self) -> Result<(), Refusal> {
        press(KEY_DELETE, CGEventFlags::empty())
            .then_some(())
            .ok_or("delete could not be sent")
    }
}

fn put_back() {
    if let Some(held) = staged().take() {
        let board = NSPasteboard::generalPasteboard();
        restore(&board, held.saved, held.change);
    }
}

/// ⌘Z in the focused app: takes back a fix that went wrong.
pub fn undo() -> bool {
    command(KEY_Z)
}

/// Where keystrokes go instead of the app in front: `squiggle lab` points
/// them at its own test window, so an audit never types into the user's
/// apps. Zero, the default, is the app in front.
static TARGET: AtomicI32 = AtomicI32::new(0);

pub fn targets(pid: i32) -> bool {
    pid != 0 && TARGET.load(Ordering::Relaxed) == pid
}

pub fn target(pid: i32) {
    TARGET.store(pid, Ordering::Relaxed);
}

/// Shift-Right in the focused app: extends the selection by one character,
/// for a selection the app cannot be told to end at a line's end.
pub fn extend_right() {
    press(KEY_RIGHT, CGEventFlags::MaskShift);
}

/// Left in the focused app: the caret one character back.
pub fn left() {
    press(KEY_LEFT, CGEventFlags::empty());
}

fn command(key: u16) -> bool {
    press(key, CGEventFlags::MaskCommand)
}

fn press(key: u16, flags: CGEventFlags) -> bool {
    let pid = TARGET.load(Ordering::Relaxed);
    let Some(down) = CGEvent::new_keyboard_event(None, key, true) else {
        return false;
    };
    let Some(up) = CGEvent::new_keyboard_event(None, key, false) else {
        return false;
    };
    for event in [down, up] {
        CGEvent::set_flags(Some(&event), flags);
        if pid == 0 {
            CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&event));
        } else {
            CGEvent::post_to_pid(pid, Some(&event));
        }
    }
    true
}

/// Each pasteboard item as its (type, bytes) pairs, plain data so it can
/// cross to the restoring thread.
type Saved = Vec<Vec<(String, Vec<u8>)>>;

fn save(board: &NSPasteboard) -> Option<Saved> {
    let Some(items) = board.pasteboardItems() else {
        return board.types()?.is_empty().then(Vec::new);
    };
    items
        .iter()
        .map(|item| {
            item.types()
                .iter()
                .map(|kind| {
                    let data = item.dataForType(&kind)?;
                    Some((kind.to_string(), data.to_vec()))
                })
                .collect()
        })
        .collect()
}

fn restore(board: &NSPasteboard, saved: Saved, change: isize) {
    let items: Option<Vec<_>> = saved
        .into_iter()
        .map(|pairs| {
            let item = NSPasteboardItem::new();
            for (kind, bytes) in pairs {
                if !item.setData_forType(&NSData::with_bytes(&bytes), &NSString::from_str(&kind)) {
                    return None;
                }
            }
            Some(ProtocolObject::from_retained(item))
        })
        .collect();
    let Some(items) = items else {
        note!("clipboard format could not be restored");
        return;
    };
    if board.changeCount() != change {
        return;
    }
    board.clearContents();
    if !items.is_empty() && !board.writeObjects(&NSArray::from_retained_slice(&items)) {
        note!("clipboard could not be restored");
    }
}
