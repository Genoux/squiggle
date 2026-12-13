//! The tray icon, over StatusNotifierItem, drawing `surface::menu`. ksni
//! serves D-Bus on its own thread, so a click only sends a [`Command`]; the
//! GTK main loop applies it, and the engine is never touched from here.

use crate::surface::Status;
use crate::surface::menu::{Command, Item, menu};
use ksni::blocking::{Handle, TrayMethods};
use ksni::menu::{StandardItem, SubMenu};
use ksni::{Icon, MenuItem, Tray};
use std::sync::mpsc::Sender;

pub struct SquiggleTray {
    status: Status,
    /// Whether the desktop is dark, which picks the icon's colours.
    dark: bool,
    commands: Sender<Command>,
}

/// The mark in raw ARGB32, as StatusNotifierItem carries it, rendered from
/// `assets/brand/tray-{dark,light}.svg` by `assets/brand/build`: the binary
/// needs no image decoder, and a release stays one file.
const ICONS: [(bool, i32, &[u8]); 8] = [
    (
        true,
        16,
        include_bytes!("../../assets/brand/generated/tray-dark-16.argb"),
    ),
    (
        true,
        22,
        include_bytes!("../../assets/brand/generated/tray-dark-22.argb"),
    ),
    (
        true,
        32,
        include_bytes!("../../assets/brand/generated/tray-dark-32.argb"),
    ),
    (
        true,
        44,
        include_bytes!("../../assets/brand/generated/tray-dark-44.argb"),
    ),
    (
        false,
        16,
        include_bytes!("../../assets/brand/generated/tray-light-16.argb"),
    ),
    (
        false,
        22,
        include_bytes!("../../assets/brand/generated/tray-light-22.argb"),
    ),
    (
        false,
        32,
        include_bytes!("../../assets/brand/generated/tray-light-32.argb"),
    ),
    (
        false,
        44,
        include_bytes!("../../assets/brand/generated/tray-light-44.argb"),
    ),
];

type Action = Box<dyn Fn(&mut SquiggleTray) + Send>;

fn send(command: Command) -> Action {
    Box::new(move |tray| {
        // The receiver is gone only while the app is quitting.
        let _ = tray.commands.send(command);
    })
}

fn render(item: Item) -> MenuItem<SquiggleTray> {
    match item {
        Item::Separator => MenuItem::Separator,
        Item::Action(label, command) => StandardItem {
            label: label.into(),
            activate: send(command),
            ..Default::default()
        }
        .into(),
        Item::Pause(items) => SubMenu {
            label: "Pause".into(),
            submenu: items.into_iter().map(render).collect(),
            ..Default::default()
        }
        .into(),
    }
}

impl SquiggleTray {
    fn new(status: Status, dark: bool, commands: Sender<Command>) -> Self {
        Self {
            status,
            dark,
            commands,
        }
    }
}

impl Tray for SquiggleTray {
    fn activate(&mut self, _x: i32, _y: i32) {
        let _ = self.commands.send(Command::ToggleWidget);
    }

    fn id(&self) -> String {
        "squiggle".into()
    }

    fn title(&self) -> String {
        "Squiggle".into()
    }

    fn icon_pixmap(&self) -> Vec<Icon> {
        ICONS
            .iter()
            .filter(|(dark, ..)| *dark == self.dark)
            .map(|&(_, size, data)| Icon {
                width: size,
                height: size,
                data: data.to_vec(),
            })
            .collect()
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        menu(&self.status).into_iter().map(render).collect()
    }
}

pub struct TrayHandle(Handle<SquiggleTray>);

impl TrayHandle {
    pub fn show(&self, status: Status, dark: bool) {
        self.0.update(|tray| {
            tray.status = status;
            tray.dark = dark;
        });
    }
}

/// Spawned even when no tray host is up yet: at login Squiggle can start
/// before the shell, and the icon should appear when the host does rather
/// than never.
pub fn spawn(status: Status, dark: bool, commands: Sender<Command>) -> anyhow::Result<TrayHandle> {
    let handle = SquiggleTray::new(status, dark, commands)
        .assume_sni_available(true)
        .spawn()?;
    Ok(TrayHandle(handle))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    fn status() -> Status {
        Status {
            trusted: true,
            has_key: true,
            ai: false,
            paused: None,
            blocked: None,
            off: Vec::new(),
            dialect: "british".into(),
            update: Default::default(),
        }
    }

    fn tray() -> (SquiggleTray, mpsc::Receiver<Command>) {
        let (sender, commands) = mpsc::channel();
        (SquiggleTray::new(status(), true, sender), commands)
    }

    fn label(item: &MenuItem<SquiggleTray>) -> Option<&str> {
        match item {
            MenuItem::Standard(item) => Some(&item.label),
            MenuItem::Checkmark(item) => Some(&item.label),
            MenuItem::SubMenu(item) => Some(&item.label),
            _ => None,
        }
    }

    #[test]
    fn left_click_opens_the_widget_and_right_click_keeps_quick_actions() {
        let (mut tray, rx) = tray();
        tray.activate(0, 0);
        assert_eq!(rx.try_recv(), Ok(Command::ToggleWidget));
        let menu = tray.menu();
        assert_eq!(
            menu.iter().filter_map(label).collect::<Vec<_>>(),
            ["Pause", "Settings…", "Quit Squiggle"]
        );
        let MenuItem::Standard(settings) = &menu[1] else {
            panic!()
        };
        (settings.activate)(&mut tray);
        assert_eq!(
            rx.try_recv(),
            Ok(Command::Show(crate::surface::widget::Page::Settings))
        );
    }

    #[test]
    fn every_icon_is_its_size_in_argb() {
        for (_, size, data) in ICONS {
            assert_eq!(data.len(), (size * size * 4) as usize);
        }
        let (tray, _) = tray();
        assert_eq!(
            tray.icon_pixmap()
                .iter()
                .map(|i| i.width)
                .collect::<Vec<_>>(),
            [16, 22, 32, 44]
        );
    }
}
