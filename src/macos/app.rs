//! The menu bar app: the controller AppKit calls into, the status menu, and
//! the dialogs. The run loop itself is `surface::Engine`.

use super::widget::Popup;
use crate::macos::ax;
use crate::macos::host::MacHost;
use crate::macos::overlay::Overlay;
use crate::surface::menu::{Command, Item, menu};
use crate::surface::widget::Page;
use crate::surface::{ADD_CREDITS, Action, Engine, Status, TICK, recent_log, save_key};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol};
use objc2::{
    AllocAnyThread, ClassType, DefinedClass, MainThreadMarker, MainThreadOnly, Message,
    define_class, msg_send, sel,
};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSApplication, NSApplicationActivationPolicy, NSEventMask,
    NSEventModifierFlags, NSEventType, NSImage, NSMenu, NSMenuItem, NSSecureTextField, NSStatusBar,
    NSStatusItem, NSVariableStatusItemLength, NSWorkspace,
    NSWorkspaceDidActivateApplicationNotification,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSData, NSString, NSTimer, NSURL};
use squiggle_core::Config;
use std::cell::RefCell;

/// Rendered from `assets/brand/menubar.svg` by `assets/brand/build`.
const MENU_BAR_ICON: &[u8] = include_bytes!("../../assets/brand/generated/menubar@2x.png");

const VERSION: &str = env!("CARGO_PKG_VERSION");

struct State {
    engine: Engine<MacHost, Overlay>,
    /// What the menu was last drawn from.
    drawn: Option<Status>,
    status: Option<Retained<NSStatusItem>>,
    menu: Option<Retained<NSMenu>>,
    /// What each drawn item's tag indexes, so one selector serves them all.
    commands: Vec<Command>,
    popup: Popup,
}

pub struct Ivars {
    state: RefCell<Option<State>>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "SquiggleController"]
    #[ivars = Ivars]
    pub struct Controller;

    unsafe impl NSObjectProtocol for Controller {}

    impl Controller {
        #[unsafe(method(tick:))]
        fn tick(&self, _timer: &AnyObject) {
            self.with_state(|state, me| {
                state.engine.tick();
                sync_menu(state, me);
            });
        }

        #[unsafe(method(accept:))]
        fn accept(&self, sender: &AnyObject) {
            self.act(Action::Accept, sender);
        }

        #[unsafe(method(dismiss:))]
        fn dismiss(&self, sender: &AnyObject) {
            self.act(Action::Dismiss, sender);
        }

        #[unsafe(method(learn:))]
        fn learn(&self, sender: &AnyObject) {
            let tagged = tag(sender);
            self.with_state(|state, me| {
                state.engine.act(Action::Learn, tagged);
                if let Some(dictionary) = state.popup.dictionary.as_mut() {
                    dictionary.reload(me.target(), me.mtm());
                }
            });
        }

        #[unsafe(method(acceptSentence:))]
        fn accept_sentence(&self, sender: &AnyObject) {
            self.act(Action::AcceptSentence, sender);
        }

        #[unsafe(method(dismissSentence:))]
        fn dismiss_sentence(&self, sender: &AnyObject) {
            self.act(Action::DismissSentence, sender);
        }

        #[unsafe(method(more:))]
        fn more(&self, sender: &AnyObject) {
            self.act(Action::More, sender);
        }

        #[unsafe(method(offHere:))]
        fn off_here(&self, sender: &AnyObject) {
            self.act(Action::OffHere, sender);
        }

        #[unsafe(method(pauseHour:))]
        fn pause_hour(&self, sender: &AnyObject) {
            self.act(Action::PauseHour, sender);
        }

        #[unsafe(method(trayClick:))]
        fn tray_click(&self, _sender: &AnyObject) {
            let right = NSApplication::sharedApplication(self.mtm())
                .currentEvent()
                .is_some_and(|event| {
                    event.r#type() == NSEventType::RightMouseUp
                        || event.modifierFlags().contains(NSEventModifierFlags::Control)
                });
            if !right {
                self.run(Command::ToggleWidget);
                return;
            }
            let mut menu = None;
            self.with_state(|state, me| {
                state.popup.close();
                let button = state.status.as_ref().and_then(|item| item.button(me.mtm()));
                menu = state.menu.clone().zip(button);
            });
            // Tracking the menu can call choose: synchronously. Release the
            // RefCell borrow first or those clicks are dropped.
            if let Some((menu, button)) = menu {
                menu.popUpMenuPositioningItem_atLocation_inView(
                    None,
                    CGPoint::new(0., button.bounds().size.height),
                    Some(&button),
                );
            }
        }

        #[unsafe(method(widgetHome:))]
        fn widget_home(&self, _sender: &AnyObject) {
            self.run(Command::Show(Page::Home));
        }

        #[unsafe(method(widgetAction:))]
        fn widget_action(&self, sender: &AnyObject) {
            let mut command = None;
            self.with_state(|state, _| command = state.popup.commands.get(tag(sender)).copied());
            if let Some(command) = command {
                self.run(command);
            }
        }

        #[unsafe(method(choose:))]
        fn choose(&self, sender: &AnyObject) {
            let index = tag(sender);
            let mut command = None;
            self.with_state(|state, _| command = state.commands.get(index).copied());
            if let Some(command) = command {
                self.run(command);
            }
        }

        #[unsafe(method(addWord:))]
        fn add_word(&self, _sender: &AnyObject) {
            self.with_state(|state, me| {
                let changed = state.popup
                    .dictionary
                    .as_mut()
                    .is_some_and(|d| d.add(me.target(), me.mtm()));
                if changed {
                    state.engine.recheck();
                }
            });
        }

        #[unsafe(method(removeWord:))]
        fn remove_word(&self, sender: &AnyObject) {
            let index = tag(sender);
            self.with_state(|state, me| {
                let changed = state.popup
                    .dictionary
                    .as_mut()
                    .is_some_and(|d| d.remove(index, me.target(), me.mtm()));
                if changed {
                    state.engine.recheck();
                }
            });
        }

    }
);

fn tag(sender: &AnyObject) -> usize {
    let tag: isize = unsafe { msg_send![sender, tag] };
    tag.max(0) as usize
}

impl Controller {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Ivars {
            state: RefCell::new(None),
        });
        unsafe { msg_send![super(this), init] }
    }

    fn with_state(&self, f: impl FnOnce(&mut State, &Self)) {
        // A re-entrant call (AppKit calling back into an action while another
        // holds the state) is dropped rather than panicking the app; the next
        // tick sees the same world again.
        let Ok(mut guard) = self.ivars().state.try_borrow_mut() else {
            return;
        };
        if let Some(state) = guard.as_mut() {
            f(state, self);
        }
    }

    fn act(&self, action: Action, sender: &AnyObject) {
        let tagged = tag(sender);
        self.with_state(|state, _| state.engine.act(action, tagged));
    }

    fn run(&self, command: Command) {
        self.with_state(|state, me| {
            if let Some(anchor) = state.status.as_ref().and_then(|item| item.button(me.mtm())) {
                state.popup.navigate(
                    command,
                    &anchor,
                    &state.engine.status(),
                    me.target(),
                    me.mtm(),
                );
            }
        });
        match command {
            Command::StartAtLogin(_) | Command::Show(_) | Command::ToggleWidget => {}
            Command::PauseFor(index) => self.update(|engine| engine.pause_for(index)),
            Command::Resume => self.update(Engine::resume),
            Command::TurnOn(index) => self.update(|engine| engine.turn_on(index)),
            Command::TurnAllOn => self.update(Engine::turn_all_on),
            Command::AddCredits | Command::ReleaseNotes => {
                let address = if command == Command::AddCredits {
                    ADD_CREDITS
                } else {
                    crate::surface::widget::NOTES
                };
                if let Some(url) = NSURL::URLWithString(&NSString::from_str(address)) {
                    NSWorkspace::sharedWorkspace().openURL(&url);
                }
            }
            Command::ToggleAi => self.update(Engine::toggle_ai),
            Command::SetKey | Command::SetupAi => {
                if !ask_for_key(self.mtm(), command == Command::SetupAi) {
                    return;
                }
                self.update(|engine| {
                    engine.clear_ai_error();
                    engine.reset();
                });
            }
            Command::Spelling(index) => self.update(|engine| engine.set_dialect(index)),
            Command::CopyLog => copy_recent_log(self.mtm()),
            Command::CheckForUpdates => self.update(Engine::check_for_updates),
            Command::Update => self.update(Engine::install_update),
            Command::GrantAccess => grant_access(),
            Command::Quit => NSApplication::sharedApplication(self.mtm()).terminate(None),
        }
    }

    fn update(&self, change: impl FnOnce(&mut Engine<MacHost, Overlay>)) {
        self.with_state(|state, me| {
            change(&mut state.engine);
            sync_menu(state, me);
        });
    }

    fn target(&self) -> &AnyObject {
        let object: &NSObject = self.as_super();
        object
    }

    fn handle(&self) -> Retained<AnyObject> {
        let object: Retained<NSObject> = self.as_super().retain();
        Retained::into_super(object)
    }
}

/// Draws the menu again when what it shows has changed.
fn sync_menu(state: &mut State, controller: &Controller) {
    let status = state.engine.status();
    let changed = state.drawn.as_ref() != Some(&status);
    state
        .popup
        .sync(&status, changed, controller.target(), controller.mtm());
    if !changed {
        return;
    }
    let Some(bar_menu) = &state.menu else {
        return;
    };
    let (target, mtm) = (controller.target(), controller.mtm());
    bar_menu.removeAllItems();
    state.commands.clear();
    for item in menu(&status) {
        bar_menu.addItem(&draw(&item, &mut state.commands, target, mtm));
    }
    state.drawn = Some(status);
}

fn draw(
    item: &Item,
    commands: &mut Vec<Command>,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<NSMenuItem> {
    let mut clickable = |label: &str, command: Command| {
        let key = if command == Command::Quit { "q" } else { "" };
        let drawn = menu_item(label, Some(sel!(choose:)), key, target, mtm);
        drawn.setTag(commands.len() as isize);
        commands.push(command);
        drawn
    };
    match item {
        Item::Separator => NSMenuItem::separatorItem(mtm),
        Item::Action(label, command) => clickable(label, *command),
        Item::Pause(items) => {
            let drawn = menu_item("Pause", None, "", target, mtm);
            drawn.setEnabled(true);
            let submenu = NSMenu::new(mtm);
            submenu.setAutoenablesItems(false);
            for item in items {
                submenu.addItem(&draw(item, commands, target, mtm));
            }
            drawn.setSubmenu(Some(&submenu));
            drawn
        }
    }
}

fn grant_access() {
    ax::trusted(true);
    let link = "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility";
    if let Some(url) = NSURL::URLWithString(&NSString::from_str(link)) {
        NSWorkspace::sharedWorkspace().openURL(&url);
    }
}

fn copy_recent_log(mtm: MainThreadMarker) {
    let path = std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
        .join("Library/Logs/squiggle.log");
    let message = match std::fs::read_to_string(&path) {
        Ok(log) => {
            let recent = recent_log(&log);
            let board = objc2_app_kit::NSPasteboard::generalPasteboard();
            board.clearContents();
            board.setString_forType(&NSString::from_str(&recent), unsafe {
                objc2_app_kit::NSPasteboardTypeString
            });
            "Copied the end of Squiggle's log. Paste it into a message to report what went wrong."
                .to_string()
        }
        Err(err) => format!("Could not read {}: {err}", path.display()),
    };
    let app = NSApplication::sharedApplication(mtm);
    #[allow(deprecated)]
    app.activateIgnoringOtherApps(true);
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(&message));
    alert.runModal();
}

fn ask_for_key(mtm: MainThreadMarker, enable: bool) -> bool {
    let app = NSApplication::sharedApplication(mtm);
    #[allow(deprecated)]
    app.activateIgnoringOtherApps(true);
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str("OpenRouter key"));
    alert.setInformativeText(&NSString::from_str(
        "Paste a key from openrouter.ai/keys. It is stored in ~/.config/squiggle/config.toml, readable only by you. Leave it empty to check on this Mac only.",
    ));
    alert.addButtonWithTitle(&NSString::from_str("Save"));
    alert.addButtonWithTitle(&NSString::from_str("Cancel"));
    let input = NSSecureTextField::initWithFrame(
        NSSecureTextField::alloc(mtm),
        CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(300.0, 24.0)),
    );
    let current = Config::load().unwrap_or_default();
    if let Some(key) = &current.openrouter_key {
        input.setStringValue(&NSString::from_str(key));
    }
    alert.setAccessoryView(Some(&input));
    alert.window().setInitialFirstResponder(Some(&input));
    if alert.runModal() == NSAlertFirstButtonReturn {
        match save_key(&input.stringValue().to_string(), enable) {
            Ok(()) => return true,
            Err(refusal) => {
                let warning = NSAlert::new(mtm);
                warning.setMessageText(&NSString::from_str(refusal));
                warning.runModal();
            }
        }
    }
    false
}

fn menu_item(
    title: &str,
    action: Option<objc2::runtime::Sel>,
    key: &str,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<NSMenuItem> {
    let item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str(title),
            action,
            &NSString::from_str(key),
        )
    };
    if action.is_some() {
        unsafe { item.setTarget(Some(target)) };
    } else {
        item.setEnabled(false);
    }
    item
}

fn build_menu(state: &mut State, controller: &Controller, mtm: MainThreadMarker) {
    let bar = NSStatusBar::systemStatusBar();
    let item = bar.statusItemWithLength(NSVariableStatusItemLength);
    if let Some(button) = item.button(mtm) {
        unsafe {
            button.setTarget(Some(controller.target()));
            button.setAction(Some(sel!(trayClick:)));
        }
        button.sendActionOn(NSEventMask::LeftMouseUp | NSEventMask::RightMouseUp);
        // The mark, as a template image: black on clear, drawn at 2x for 18 x
        // 16 points, so AppKit colours it for a light or dark menu bar.
        let data = NSData::with_bytes(MENU_BAR_ICON);
        match NSImage::initWithData(NSImage::alloc(), &data) {
            Some(image) => {
                image.setSize(CGSize::new(18.0, 16.0));
                image.setTemplate(true);
                image.setAccessibilityDescription(Some(&NSString::from_str("Squiggle")));
                button.setImage(Some(&image));
            }
            None => button.setTitle(&NSString::from_str("Squiggle")),
        }
    }

    let bar_menu = NSMenu::new(mtm);
    bar_menu.setAutoenablesItems(false);

    state.status = Some(item);
    state.menu = Some(bar_menu);
    sync_menu(state, controller);
}

/// ⌘V, ⌘C, ⌘X and ⌘A are menu key equivalents, not text-field behaviour: an
/// app with no Edit menu cannot paste into its own key dialog. Squiggle shows
/// no menu bar, but the menu still has to exist for the shortcuts to route.
pub(crate) fn edit_menu(mtm: MainThreadMarker) -> Retained<NSMenu> {
    let main = NSMenu::new(mtm);
    let edit = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str("Edit"));
    for (title, action, key) in [
        ("Cut", sel!(cut:), "x"),
        ("Copy", sel!(copy:), "c"),
        ("Paste", sel!(paste:), "v"),
        ("Select All", sel!(selectAll:), "a"),
        // Squiggle has no File or Window menu to carry this shortcut.
        ("Close Window", sel!(performClose:), "w"),
    ] {
        // No target: the action goes to whatever has focus, the key field.
        let item = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                &NSString::from_str(title),
                Some(action),
                &NSString::from_str(key),
            )
        };
        edit.addItem(&item);
    }
    let holder = NSMenuItem::new(mtm);
    holder.setSubmenu(Some(&edit));
    main.addItem(&holder);
    main
}

pub fn run() -> anyhow::Result<()> {
    let mtm = MainThreadMarker::new().ok_or_else(|| anyhow::anyhow!("not on the main thread"))?;
    let app = NSApplication::sharedApplication(mtm);
    // No Dock icon and no menu bar of its own: Squiggle lives in the status
    // item and on top of other apps' text.
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    app.setMainMenu(Some(&edit_menu(mtm)));

    // Asks once, the first time; macOS remembers the answer per signed binary.
    let trusted = ax::trusted(true);

    let controller = Controller::new(mtm);
    let mut state = State {
        engine: Engine::new(MacHost::new(mtm), Overlay::new(mtm, controller.handle())),
        drawn: None,
        status: None,
        menu: None,
        commands: Vec::new(),
        popup: Popup::new(mtm),
    };
    state.engine.watch_updates();
    build_menu(&mut state, &controller, mtm);
    *controller.ivars().state.borrow_mut() = Some(state);

    let _timer = unsafe {
        NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(
            TICK.as_secs_f64(),
            controller.target(),
            sel!(tick:),
            None,
            true,
        )
    };
    // A tick the moment another app comes forward, not up to a tick later:
    // the underlines leave with the window they were drawn for.
    unsafe {
        NSWorkspace::sharedWorkspace()
            .notificationCenter()
            .addObserver_selector_name_object(
                controller.target(),
                sel!(tick:),
                Some(NSWorkspaceDidActivateApplicationNotification),
                None,
            );
    }
    note!(
        "{VERSION} ready{}",
        if trusted {
            ""
        } else {
            " (waiting for Accessibility access)"
        }
    );
    app.run();
    Ok(())
}
