//! Content of the tray popover. Each row has at most one action, even
//! when both a label and a switch or button describe it.
use super::{DIALECTS, PAUSES, Status, menu::Command, theme};
use crate::update::tray::Status as Update;
use squiggle_core::{router::Blocked, update::follows_releases};

pub const NOTES: &str = "https://github.com/Genoux/squiggle/releases/latest";
pub const LOGO: &[u8] = include_bytes!("../../assets/brand/generated/png/app-icon-128.png");

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Home,
    Settings,
    Pause,
    Spelling,
    Excluded(usize),
    Diagnostics,
    LoginFailed,
    Dictionary,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Header,
    Back,
    Status(bool),
    Toggle(bool),
    Link,
    Choice(bool),
    Action,
    Warning,
    Rule,
    Footer,
    Primary,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Ai,
    Spell,
    Book,
    Exclude,
    Settings,
    Back,
    Next,
    Check,
    Pause,
    Refresh,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Row {
    pub label: String,
    pub hint: String,
    pub icon: Option<Icon>,
    pub style: Style,
    pub command: Option<Command>,
}

impl Row {
    fn new(label: impl Into<String>, style: Style) -> Self {
        Self {
            label: label.into(),
            hint: String::new(),
            style,
            icon: None,
            command: None,
        }
    }
    fn action(mut self, c: Command) -> Self {
        self.command = Some(c);
        self
    }
    fn hint(mut self, t: impl Into<String>) -> Self {
        self.hint = t.into();
        self
    }
    fn icon(mut self, i: Icon) -> Self {
        self.icon = Some(i);
        self
    }
    fn link(label: &str, c: Command) -> Self {
        Self::new(label, Style::Link).action(c)
    }
    fn rule() -> Self {
        Self::new("", Style::Rule)
    }
    pub fn height(&self) -> f64 {
        match self.style {
            Style::Header | Style::Back => 52.,
            Style::Status(_) => 44.,
            Style::Footer | Style::Primary => 46.,
            Style::Rule => 13.,
            _ => theme::DICTIONARY_ROW,
        }
    }
    pub fn accessible_name(&self) -> String {
        match self.style {
            Style::Header => "Settings".into(),
            Style::Back => format!("Back from {}", self.label),
            Style::Footer if self.hint == "Up to date" => {
                format!("{}, up to date. Check again", self.label)
            }
            Style::Toggle(on) => format!("{}, {}", self.label, if on { "on" } else { "off" }),
            _ if self.hint.is_empty() => self.label.clone(),
            _ => format!("{}, {}", self.label, self.hint),
        }
    }
    pub fn leading(&self) -> Option<Icon> {
        match self.style {
            Style::Back => Some(Icon::Back),
            _ => self.icon,
        }
    }
    pub fn trailing(&self) -> Option<Icon> {
        match self.style {
            Style::Header => Some(Icon::Settings),
            Style::Status(_) if self.command == Some(Command::Show(Page::Pause)) => {
                Some(Icon::Pause)
            }
            Style::Link => Some(Icon::Next),
            Style::Choice(true) => Some(Icon::Check),
            Style::Footer if self.command == Some(Command::CheckForUpdates) => Some(Icon::Refresh),
            _ => None,
        }
    }
}

impl Command {
    pub fn next_page(
        self,
        current: Page,
        set_login: impl FnOnce(bool) -> std::io::Result<()>,
    ) -> Option<Page> {
        use Command::*;
        match self {
            ToggleWidget => Some(Page::Home),
            Show(page) => Some(page),
            StartAtLogin(on) => Some(match set_login(on) {
                Ok(()) => Page::Settings,
                Err(error) => {
                    note!("changing start at login: {error}");
                    Page::LoginFailed
                }
            }),
            PauseFor(_) | Resume | Spelling(_) | TurnAllOn => Some(Page::Home),
            TurnOn(_) | ToggleAi | CheckForUpdates | Update => Some(current),
            AddCredits | SetKey | SetupAi | GrantAccess | ReleaseNotes | CopyLog | Quit => None,
        }
    }
}

fn updates(rows: &mut Vec<Row>, version: &str, state: &Update) {
    rows.push(Row::rule());
    let footer = Row::new(format!("v{version}"), Style::Footer);
    if !follows_releases(version) {
        rows.push(footer.hint("Pre-release · Updates off"));
        return;
    }
    let check = |text: &str| {
        Row::new(format!("v{version}"), Style::Footer)
            .hint(text)
            .action(Command::CheckForUpdates)
    };
    match state {
        Update::Idle => rows.push(check("Check for updates")),
        Update::Current => rows.push(check("Up to date")),
        Update::Checking => rows.push(footer.hint("Checking for updates…")),
        Update::CheckFailed => rows.push(check("Check failed · Retry")),
        Update::Available(release) | Update::InstallFailed(release) => {
            let failed = matches!(state, Update::InstallFailed(_));
            let text = if failed {
                format!("Couldn’t install {}", release.version)
            } else {
                format!("{} is available", release.version)
            };
            rows.push(
                Row::new(text, Style::Footer)
                    .hint("What’s new")
                    .action(Command::ReleaseNotes),
            );
            rows.push(
                Row::new(
                    if failed {
                        "Retry update and restart"
                    } else {
                        "Update and restart"
                    },
                    Style::Primary,
                )
                .action(Command::Update),
            );
            rows.push(check("Check again"));
        }
        Update::Installing => rows.push(footer.hint("Installing update…")),
        Update::Installed => rows.push(footer.hint("Update installed")),
    }
}

fn home(s: &Status) -> Vec<Row> {
    let live = if !s.trusted {
        "Accessibility required"
    } else if s.blocked.is_some() {
        "Local checking only"
    } else {
        "Checking as you type"
    };
    let pause = if s.paused.is_some() {
        Command::Resume
    } else {
        Command::Show(Page::Pause)
    };
    let mut rows = vec![
        Row::new("Squiggle", Style::Header).action(Command::Show(Page::Settings)),
        Row::new(
            s.paused.as_deref().unwrap_or(live),
            Style::Status(s.trusted && s.paused.is_none() && s.blocked.is_none()),
        )
        .hint(if s.paused.is_some() {
            "Resume"
        } else {
            "Pause"
        })
        .action(pause),
    ];
    if !s.trusted {
        rows.push(
            Row::new("Grant Accessibility access…", Style::Warning).action(Command::GrantAccess),
        )
    }
    match s.blocked {
        Some(Blocked::Credits) => rows.push(
            Row::new("AI paused · Add OpenRouter credits…", Style::Warning)
                .action(Command::AddCredits),
        ),
        Some(Blocked::Key) => rows.push(
            Row::new("AI paused · Check your OpenRouter key…", Style::Warning)
                .action(Command::SetKey),
        ),
        None => {}
    }
    let dialect = DIALECTS
        .iter()
        .find(|(id, _)| *id == s.dialect)
        .map_or("American", |(_, name)| *name);
    rows.extend([
        Row::rule(),
        Row::new("AI suggestions", Style::Toggle(s.ai))
            .icon(Icon::Ai)
            .action(if s.has_key {
                Command::ToggleAi
            } else {
                Command::SetupAi
            }),
        Row::link("Spelling", Command::Show(Page::Spelling))
            .icon(Icon::Spell)
            .hint(dialect),
        Row::link("Personal dictionary", Command::Show(Page::Dictionary)).icon(Icon::Book),
        Row::link("Excluded fields", Command::Show(Page::Excluded(0)))
            .icon(Icon::Exclude)
            .hint(s.off.len().to_string()),
    ]);
    updates(&mut rows, env!("CARGO_PKG_VERSION"), &s.update);
    rows
}

pub fn rows(page: Page, s: &Status, login_enabled: impl FnOnce() -> Option<bool>) -> Vec<Row> {
    let title = match page {
        Page::Home => return home(s),
        Page::Dictionary => return Vec::new(),
        Page::Settings => "Settings",
        Page::LoginFailed => "Start at login",
        Page::Pause => "Pause checking",
        Page::Spelling => "Spelling",
        Page::Excluded(_) => "Excluded fields",
        Page::Diagnostics => "Diagnostics",
    };
    let parent = if matches!(page, Page::Diagnostics | Page::LoginFailed) {
        Page::Settings
    } else {
        Page::Home
    };
    let mut rows = vec![Row::new(title, Style::Back).action(Command::Show(parent))];
    match page {
        Page::Home | Page::Dictionary => unreachable!(),
        Page::Pause => {
            rows.extend(PAUSES.iter().enumerate().map(|(i, (_, label))| {
                Row::new(*label, Style::Action).action(Command::PauseFor(i))
            }))
        }
        Page::Spelling => rows.extend(DIALECTS.iter().enumerate().map(|(i, (key, label))| {
            Row::new(*label, Style::Choice(*key == s.dialect)).action(Command::Spelling(i))
        })),
        Page::LoginFailed => rows.push(Row::new("Couldn’t change login settings.", Style::Warning)),
        Page::Settings => {
            if let Some(on) = login_enabled() {
                rows.push(
                    Row::new("Start at login", Style::Toggle(on))
                        .action(Command::StartAtLogin(!on)),
                );
            }
            rows.extend([
                Row::link("OpenRouter key", Command::SetKey).hint(if s.has_key {
                    "Configured"
                } else {
                    "Add key"
                }),
                Row::link("Diagnostics", Command::Show(Page::Diagnostics)),
                Row::link("Release notes", Command::ReleaseNotes),
            ]);
            updates(&mut rows, env!("CARGO_PKG_VERSION"), &s.update);
        }
        Page::Diagnostics => {
            rows.extend([
                Row::new("Accessibility", Style::Action).hint(if s.trusted {
                    "Connected"
                } else {
                    "Access needed"
                }),
                Row::new("AI suggestions", Style::Action).hint(if !s.ai {
                    "Off"
                } else if s.blocked.is_some() {
                    "Blocked"
                } else {
                    "On"
                }),
                Row::new("Copy recent log", Style::Primary).action(Command::CopyLog),
            ]);
        }
        Page::Excluded(page) => {
            const COUNT: usize = 6;
            let page = page.min(s.off.len().saturating_sub(1) / COUNT);
            if s.off.is_empty() {
                rows.push(Row::new("No fields are excluded.", Style::Action));
            }
            if page > 0 {
                rows.push(
                    Row::new("Previous fields", Style::Action)
                        .action(Command::Show(Page::Excluded(page - 1))),
                )
            }
            rows.extend(s.off.iter().enumerate().skip(page * COUNT).take(COUNT).map(
                |(index, name)| {
                    Row::new(name, Style::Action)
                        .hint("Turn on")
                        .action(Command::TurnOn(index))
                },
            ));
            if s.off.len() > (page + 1) * COUNT {
                rows.push(Row::link(
                    "More fields",
                    Command::Show(Page::Excluded(page + 1)),
                ))
            }
            if !s.off.is_empty() {
                rows.push(Row::new("Turn all back on", Style::Primary).action(Command::TurnAllOn))
            }
        }
    }
    rows
}

impl Icon {
    pub fn shapes(self) -> &'static [theme::Shape] {
        use super::Action;
        use theme::Shape::*;
        match self {
            Self::Ai => &[
                Line {
                    from: (6., 2.),
                    to: (8., 7.),
                },
                Line {
                    from: (8., 7.),
                    to: (12., 9.),
                },
                Line {
                    from: (12., 9.),
                    to: (8., 10.5),
                },
                Line {
                    from: (8., 10.5),
                    to: (6., 15.),
                },
                Line {
                    from: (6., 15.),
                    to: (4.5, 10.5),
                },
                Line {
                    from: (4.5, 10.5),
                    to: (1., 9.),
                },
                Line {
                    from: (1., 9.),
                    to: (4.5, 7.),
                },
                Line {
                    from: (4.5, 7.),
                    to: (6., 2.),
                },
                Line {
                    from: (11., 4.),
                    to: (15., 4.),
                },
                Line {
                    from: (13., 2.),
                    to: (13., 6.),
                },
            ],
            Self::Spell => &[
                Line {
                    from: (1., 12.),
                    to: (5.5, 2.),
                },
                Line {
                    from: (5.5, 2.),
                    to: (10., 12.),
                },
                Line {
                    from: (3., 9.),
                    to: (8., 9.),
                },
                Line {
                    from: (9., 13.),
                    to: (11., 15.),
                },
                Line {
                    from: (11., 15.),
                    to: (15., 10.),
                },
            ],
            Self::Book => &[
                Bar {
                    x: 3.,
                    y: 1.5,
                    w: 10.,
                    h: 13.,
                    r: 1.5,
                },
                Line {
                    from: (3., 11.),
                    to: (13., 11.),
                },
                Line {
                    from: (6., 5.),
                    to: (10., 5.),
                },
                Line {
                    from: (6., 7.5),
                    to: (8., 7.5),
                },
            ],
            Self::Settings => &[
                Ring {
                    x: 8.,
                    y: 8.,
                    r: 5.6,
                },
                Ring {
                    x: 8.,
                    y: 8.,
                    r: 2.2,
                },
                Line {
                    from: (8., 1.),
                    to: (8., 2.),
                },
                Line {
                    from: (8., 14.),
                    to: (8., 15.),
                },
                Line {
                    from: (1., 8.),
                    to: (2., 8.),
                },
                Line {
                    from: (14., 8.),
                    to: (15., 8.),
                },
                Line {
                    from: (3., 3.),
                    to: (4., 4.),
                },
                Line {
                    from: (12., 12.),
                    to: (13., 13.),
                },
                Line {
                    from: (3., 13.),
                    to: (4., 12.),
                },
                Line {
                    from: (12., 4.),
                    to: (13., 3.),
                },
            ],
            Self::Back => &[
                Line {
                    from: (10., 3.),
                    to: (5., 8.),
                },
                Line {
                    from: (5., 8.),
                    to: (10., 13.),
                },
            ],
            Self::Next => &[
                Line {
                    from: (6., 3.),
                    to: (11., 8.),
                },
                Line {
                    from: (11., 8.),
                    to: (6., 13.),
                },
            ],
            Self::Check => &[
                Line {
                    from: (2., 8.),
                    to: (6., 12.),
                },
                Line {
                    from: (6., 12.),
                    to: (14., 4.),
                },
            ],
            Self::Refresh => &[
                Ring {
                    x: 8.,
                    y: 8.,
                    r: 5.5,
                },
                Line {
                    from: (10., 6.),
                    to: (14., 6.),
                },
                Line {
                    from: (14., 6.),
                    to: (14., 2.),
                },
            ],
            Self::Pause => theme::icon(Action::PauseHour),
            Self::Exclude => theme::icon(Action::OffHere),
        }
    }
}

#[cfg(test)]
mod tests;
