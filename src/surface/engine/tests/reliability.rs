use super::*;

#[test]
fn an_expired_accept_is_visible_without_another_accept() {
    let mut r = rig(local_only(), true);
    r.engine.local = r.engine.fixes.clone();
    let fix = r.engine.fixes[0].clone();
    r.engine.accept_fix(&fix);
    *r.text.borrow_mut() = TEXT.into();
    r.engine.accepted[0].at -= ACCEPTED_FOR;
    r.engine.tick();
    assert_eq!(r.engine.fixes, [fix]);
}

#[test]
fn a_delayed_read_cannot_undo_a_later_edit() {
    let mut r = rig(local_only(), true);
    let fix = r.engine.fixes[0].clone();
    r.engine.accept_fix(&fix);
    r.engine.expecting.as_mut().unwrap().at -= Duration::from_secs(5);
    *r.text.borrow_mut() = "ok".into();
    r.engine.tick();
    assert_eq!(r.undos.get(), 0);
}

#[test]
fn a_sentence_changes_only_after_a_fresh_preview() {
    let mut r = rig(local_only(), true);
    let first = Fix {
        start: 0,
        end: 1,
        replacement: "I".into(),
        ..r.engine.fixes[0].clone()
    };
    r.engine.fixes.insert(0, first);
    r.engine.local = r.engine.fixes.clone();
    open_card(&mut r);
    r.engine.local[0].replacement = "We".into();
    r.engine.refilter();
    r.engine.act(Action::AcceptSentence, r.engine.card_tag);
    assert_eq!(*r.text.borrow(), TEXT);
    r.engine.tick();
    assert_eq!(shown_on_card(&r), "We");
}

#[test]
fn an_inline_object_divides_sentence_groups() {
    let mut r = rig(local_only(), true);
    r.engine.text = "i went \u{fffc}o paris".into();
    let first = Fix {
        start: 0,
        end: 1,
        replacement: "I".into(),
        ..r.engine.fixes[0].clone()
    };
    r.engine.fixes.insert(0, first);
    assert_eq!(r.engine.group(0).len(), 1);
    assert_eq!(r.engine.group(1).len(), 1);
}

#[test]
fn a_successful_focus_query_does_not_mask_repeated_frame_failures() {
    let mut r = rig(local_only(), true);
    r.engine.tick();
    assert!(!r.drawn.borrow().marks.is_empty());
    r.engine.field.as_mut().unwrap().missing_frame = true;
    for _ in 1..GRACE {
        r.engine.tick();
        assert!(r.engine.field.is_some());
    }
    r.engine.tick();
    assert!(r.engine.field.is_none());
    assert!(r.drawn.borrow().hidden_marks > 0);
}

#[test]
fn a_refusal_offers_an_explicit_retry_and_ignores_the_old_button() {
    let mut r = rig(local_only(), true);
    open_card(&mut r);
    let old = r.engine.card_tag;
    r.engine.field.as_mut().unwrap().needs_paste = true;
    r.engine.act(Action::Accept, old);
    assert_eq!(*r.text.borrow(), TEXT);
    assert_eq!(
        r.drawn.borrow().card.as_ref().unwrap().1.title,
        "Clipboard busy. Try again."
    );
    assert!(r.engine.expecting.is_none());
    r.engine.field.as_mut().unwrap().needs_paste = false;
    r.engine.act(Action::Accept, old);
    assert_eq!(*r.text.borrow(), TEXT);
    r.engine.act(Action::Accept, r.engine.card_tag);
    assert_eq!(*r.text.borrow(), "i went to Paris");
}

#[test]
fn sentence_buttons_follow_added_and_removed_members_and_close_on_withdrawal() {
    let mut r = rig(local_only(), true);
    open_card(&mut r);
    let first = Fix {
        start: 0,
        end: 1,
        replacement: "I".into(),
        ..r.engine.fixes[0].clone()
    };
    let last = r.engine.fixes[0].clone();
    let both = vec![first, last.clone()];
    for members in [both.clone(), vec![last], both, vec![]] {
        let old = r.engine.card_tag;
        r.engine.local = members;
        r.engine.refilter();
        r.engine.tick();
        assert_eq!(r.engine.preview, r.engine.local);
        r.engine.act(Action::DismissSentence, old);
        assert!(r.engine.dismissed.is_empty());
    }
    assert!(r.drawn.borrow().card.is_none());
}

#[test]
fn clearing_a_composer_or_changing_focus_does_not_trigger_undo() {
    for (value, lost_focus) in [("", false), ("\u{fffc}\u{200b}", false), ("ok", true)] {
        let mut r = rig(local_only(), true);
        let fix = r.engine.fixes[0].clone();
        r.engine.accept_fix(&fix);
        r.engine.expecting.as_mut().unwrap().at -= Duration::from_millis(300);
        *r.text.borrow_mut() = value.into();
        r.engine.tick();
        r.engine.field.as_mut().unwrap().lost_focus = lost_focus;
        r.engine.tick();
        assert_eq!(r.undos.get(), 0);
        *r.text.borrow_mut() = "i went to Paris".into();
        r.engine.tick();
        assert!(r.engine.expecting.is_none());
    }
}

#[test]
fn the_duplicate_paste_guard_follows_only_the_original_field() {
    let mut r = rig(local_only(), true);
    let fix = r.engine.fixes[0].clone();
    r.engine.accept_fix(&fix);
    *r.text.borrow_mut() = TEXT.into();
    r.engine.host.field.text = Rc::new(RefCell::new(TEXT.into()));
    r.engine.tick();
    r.engine.local = vec![fix.clone()];
    r.engine.refilter();
    assert_eq!(r.engine.fixes, std::slice::from_ref(&fix));
    assert!(r.engine.expecting.is_none());
    r.engine.host.field.text = r.text.clone();
    r.engine.tick();
    r.engine.local = vec![fix];
    r.engine.refilter();
    assert!(r.engine.fixes.is_empty());
}
