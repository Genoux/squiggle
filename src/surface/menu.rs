//! Quick actions shared by the two native context menus.
use super::{PAUSES, Status, widget::Page};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    ToggleWidget,
    StartAtLogin(bool),
    Show(Page),
    ReleaseNotes,
    /// One of [`PAUSES`], by its place in the list.
    PauseFor(usize),
    Resume,
    /// Opens OpenRouter's credits page.
    AddCredits,
    /// A field turned off from a card, back on, by its place in
    /// `Status::off`.
    TurnOn(usize),
    TurnAllOn,
    ToggleAi,
    SetupAi,
    SetKey,
    Spelling(usize),
    CopyLog,
    CheckForUpdates,
    Update,
    /// Only offered while untrusted, which only macOS can be.
    GrantAccess,
    Quit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    Action(&'static str, Command),
    Separator,
    Pause(Vec<Item>),
}

pub fn menu(status: &Status) -> Vec<Item> {
    let pause = if status.paused.is_some() {
        Item::Action("Resume", Command::Resume)
    } else {
        Item::Pause(
            PAUSES
                .iter()
                .enumerate()
                .map(|(i, (_, name))| Item::Action(name, Command::PauseFor(i)))
                .collect(),
        )
    };
    vec![
        pause,
        Item::Action("Settings…", Command::Show(Page::Settings)),
        Item::Separator,
        Item::Action("Quit Squiggle", Command::Quit),
    ]
}
