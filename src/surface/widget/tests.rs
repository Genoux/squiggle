use super::*;
use crate::surface::menu::{Item, menu};
use squiggle_core::update::Release;

fn status() -> Status {
    Status {
        trusted: true,
        has_key: true,
        ai: true,
        paused: None,
        blocked: None,
        off: Vec::new(),
        dialect: "british".into(),
        update: Update::Idle,
    }
}

fn actions(page: Page, s: &Status) -> Vec<Command> {
    rows(page, s, || None)
        .into_iter()
        .filter_map(|r| r.command)
        .collect()
}

#[test]
fn quick_menu_keeps_every_pause_length_and_a_path_to_the_widget() {
    let s = status();
    let mut quick = menu(&s);
    assert_eq!(quick.len(), 4);
    let Item::Pause(options) = quick.remove(0) else {
        panic!()
    };
    for (i, (_, name)) in PAUSES.iter().enumerate() {
        assert_eq!(options[i], Item::Action(name, Command::PauseFor(i)));
        assert!(actions(Page::Pause, &s).contains(&Command::PauseFor(i)));
    }
    assert_eq!(
        quick,
        [
            Item::Action("Settings…", Command::Show(Page::Settings)),
            Item::Separator,
            Item::Action("Quit Squiggle", Command::Quit)
        ]
    );
}

#[test]
fn pause_and_resume_agree_on_both_surfaces() {
    let mut s = status();
    s.paused = Some("Paused until 14:00".into());
    assert_eq!(menu(&s)[0], Item::Action("Resume", Command::Resume));
    let panel = home(&s);
    assert_eq!(panel[0].label, "Paused until 14:00");
    assert_eq!(panel[0].command, Some(Command::Resume));
    assert!(!actions(Page::Home, &s).contains(&Command::Show(Page::Pause)));
}

#[test]
fn home_shows_live_preferences_in_order() {
    let items = home(&status());
    let labels = items
        .iter()
        .take(5)
        .map(|r| r.label.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        labels,
        [
            "Checking as you type",
            "",
            "AI suggestions",
            "Excluded fields",
            "Settings"
        ]
    );
    assert_eq!(items[2].style, Style::Toggle(true));
    assert!(items[3].hint.is_empty());
    assert_eq!(items[4].command, Some(Command::Show(Page::Settings)));
    assert_eq!(items[0].lines(), ("Squiggle", Some("Checking as you type")));
}

#[test]
fn spelling_has_one_choice_for_each_engine_dialect() {
    let mut s = status();
    for (index, (code, label)) in DIALECTS.iter().enumerate() {
        s.dialect = code.to_string();
        let list = rows(Page::Spelling, &s, || None);
        let checked = list
            .iter()
            .filter(|r| r.style == Style::Choice(true))
            .collect::<Vec<_>>();
        assert_eq!(checked.len(), 1);
        assert_eq!(checked[0].command, Some(Command::Spelling(index)));
        assert_eq!(rows(Page::Settings, &s, || None)[2].hint, *label);
    }
}

#[test]
fn without_a_key_the_ai_row_offers_setup_instead_of_a_switch() {
    let mut s = status();
    s.ai = false;
    assert!(actions(Page::Home, &s).contains(&Command::ToggleAi));
    s.has_key = false;
    assert!(actions(Page::Home, &s).contains(&Command::SetupAi));
    assert_eq!(home(&s)[2].style, Style::Link);
    assert_eq!(home(&s)[2].hint, "Set up");
    assert!(!actions(Page::Home, &s).contains(&Command::ToggleAi));
}

#[test]
fn blocking_problems_stay_actionable_without_visiting_settings() {
    let mut s = status();
    s.trusted = false;
    assert!(actions(Page::Home, &s).contains(&Command::GrantAccess));
    for (reason, action) in [
        (Blocked::Credits, Command::AddCredits),
        (Blocked::Key, Command::SetKey),
    ] {
        s.blocked = Some(reason);
        assert!(actions(Page::Home, &s).contains(&action));
    }
}

#[test]
fn exclusions_keep_their_engine_indices_across_pages_and_removals() {
    let mut s = status();
    assert!(!actions(Page::Excluded(0), &s).contains(&Command::TurnAllOn));
    s.off = (0..=FIELDS_PER_PAGE)
        .map(|n| format!("Field {n}"))
        .collect();
    assert!(actions(Page::Excluded(0), &s).contains(&Command::Show(Page::Excluded(1))));
    assert!(actions(Page::Excluded(1), &s).contains(&Command::TurnOn(FIELDS_PER_PAGE)));
    s.off.pop();
    let last = actions(Page::Excluded(1), &s);
    assert!(last.contains(&Command::TurnOn(0)));
    assert!(!last.contains(&Command::TurnOn(FIELDS_PER_PAGE)));
    assert!(last.contains(&Command::TurnAllOn));
}

fn update_rows(state: Update) -> Vec<Row> {
    let mut items = Vec::new();
    updates(&mut items, "0.9.2", &state);
    items
}

#[test]
fn idle_current_and_offline_can_all_check_again_without_installing() {
    for state in [Update::Idle, Update::Current, Update::CheckFailed] {
        let list = update_rows(state);
        assert_eq!(list.len(), 2);
        assert_eq!(list[1].label, "v0.9.2");
        assert_eq!(list[1].command, Some(Command::CheckForUpdates));
    }
    assert_eq!(update_rows(Update::Current)[1].hint, "Up to date");
    assert!(update_rows(Update::CheckFailed)[1].hint.contains("Retry"));
}

#[test]
fn update_in_progress_does_not_offer_a_second_click() {
    for state in [Update::Checking, Update::Installing, Update::Installed] {
        assert!(update_rows(state).iter().all(|r| r.command.is_none()));
    }
}

#[test]
fn only_an_offer_or_a_failed_install_exposes_install() {
    let release = Release {
        version: "0.9.3".into(),
        url: String::new(),
        signature: String::new(),
    };
    for (state, label) in [
        (
            Update::Available(release.clone().into()),
            "Update and restart",
        ),
        (
            Update::InstallFailed(release.into()),
            "Retry update and restart",
        ),
    ] {
        let list = update_rows(state);
        assert!(list[1].label.contains("0.9.3"));
        assert_eq!(list[1].command, Some(Command::ReleaseNotes));
        assert_eq!(list[2].label, label);
        assert_eq!(list[2].command, Some(Command::Update));
        assert_eq!(list[3].command, Some(Command::CheckForUpdates));
    }
}

#[test]
fn pre_release_does_not_follow_the_stable_feed() {
    let mut list = vec![];
    updates(&mut list, "0.10.0-rc.1", &Update::Idle);
    assert!(list.iter().all(|r| r.command.is_none()));
}

#[test]
fn login_setting_only_appears_for_a_known_installation() {
    assert!(
        !actions(Page::Settings, &status())
            .iter()
            .any(|c| matches!(c, Command::StartAtLogin(_)))
    );
    let settings = rows(Page::Settings, &status(), || Some(true));
    assert!(
        settings
            .iter()
            .any(|r| r.command == Some(Command::StartAtLogin(false)))
    );
    let command = Command::StartAtLogin(false);
    assert_eq!(
        command.next_page(Page::Settings, |on| {
            assert!(!on);
            Ok(())
        }),
        Some(Page::Settings)
    );
    assert_eq!(
        command.next_page(Page::Settings, |_| Err(std::io::Error::other("read only"))),
        Some(Page::LoginFailed)
    );
}

#[test]
fn actions_keep_navigation_local_except_when_opening_a_dialog() {
    for (action, page) in [
        (Command::Spelling(2), Some(Page::Settings)),
        (Command::CheckForUpdates, Some(Page::Settings)),
        (Command::SetKey, None),
        (Command::Show(Page::Dictionary), Some(Page::Dictionary)),
    ] {
        assert_eq!(action.next_page(Page::Settings, |_| panic!()), page);
    }
}

#[test]
fn one_exclusion_has_a_single_action_and_shows_both_names() {
    let mut s = status();
    s.off.push("example.org · Search · Articles".into());
    let fields = rows(Page::Excluded(0), &s, || None);
    let field = fields.iter().find(|r| r.style == Style::Field).unwrap();
    assert_eq!(field.lines(), ("example.org", Some("Search · Articles")));
    assert_eq!(field.command, Some(Command::TurnOn(0)));
    assert!(!actions(Page::Excluded(0), &s).contains(&Command::TurnAllOn));
}

#[test]
fn paged_exclusions_fit_the_popover() {
    let mut s = status();
    s.off = vec!["example.org · Search".into(); FIELDS_PER_PAGE * 3];
    let middle = rows(Page::Excluded(1), &s, || None);
    let height = middle.iter().map(Row::height).sum::<f64>() + 2. * PAD_Y;
    assert!(height <= MAX_HEIGHT);
}

#[test]
fn dictionary_measures_match_the_tokens() {
    use theme::tokens::{load, num};
    let t = load();
    assert_eq!(num(&t, "dictionary.width"), theme::CARD_WIDTH);
    assert_eq!(num(&t, "dictionary.height"), theme::DICTIONARY_HEIGHT);
    assert_eq!(num(&t, "dictionary.padding"), INSET);
    assert_eq!(num(&t, "dictionary.row"), theme::DICTIONARY_ROW);
}

#[test]
fn status_version_and_exclusion_text_are_outside_the_button() {
    let mut s = status();
    s.off.push("example.org · Search".into());
    let panel = home(&s);
    let fields = rows(Page::Excluded(0), &s, || None);
    for row in [&panel[0], panel.last().unwrap(), &fields[2]] {
        assert!(row.trailing_button());
        assert!(!row.full_row_button());
    }
    for row in &panel[2..5] {
        assert!(row.full_row_button());
        assert!(!row.trailing_button());
        assert!(row.height() - ROW_GAP >= 38.);
    }
}

#[test]
fn room_for_dictionary_warnings_and_available_updates() {
    let mut s = status();
    let height = |s: &Status| home(s).iter().map(Row::height).sum::<f64>() + 2. * PAD_Y;
    assert!(height(&s) < theme::DICTIONARY_HEIGHT);
    s.blocked = Some(Blocked::Key);
    s.trusted = false;
    s.update = Update::Available(
        Release {
            version: "0.10.1".into(),
            url: String::new(),
            signature: String::new(),
        }
        .into(),
    );
    assert!(height(&s) <= MAX_HEIGHT);
    let settings = rows(Page::Settings, &s, || Some(true));
    assert_eq!(
        settings.iter().map(Row::height).sum::<f64>() + 2. * PAD_Y,
        MAX_HEIGHT
    );
}

#[test]
fn writing_preferences_open_from_settings_and_return_there() {
    let s = status();
    for page in [Page::Spelling, Page::Dictionary] {
        let open = Command::Show(page);
        assert!(!actions(Page::Home, &s).contains(&open));
        assert!(actions(Page::Settings, &s).contains(&open));
        assert_eq!(actions(page, &s)[0], Command::Show(Page::Settings));
    }
}
