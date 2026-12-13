use crate::surface::dictionary as text;
use crate::surface::theme::{self, Face, Palette};
use gtk::prelude::*;
use gtk4 as gtk;
use squiggle_core::config;
use std::rc::Rc;

pub struct View {
    pub body: gtk::Box,
    pub entry: gtk::Entry,
    list: gtk::Box,
    count: gtk::Label,
    changed: Box<dyn Fn()>,
}

fn label(text: &str, class: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.add_css_class(class);
    label.set_xalign(0.0);
    label
}

fn cross(tooltip: &str) -> gtk::Button {
    let button = gtk::Button::with_label("×");
    button.add_css_class("sq-control");
    button.add_css_class("squiggle-cross");
    button.set_valign(gtk::Align::Center);
    button.set_size_request(28, 28);
    button.set_cursor_from_name(Some("pointer"));
    button.set_tooltip_text(Some(tooltip));
    button
}

impl View {
    pub fn new(changed: Box<dyn Fn()>) -> Rc<Self> {
        let pad = crate::surface::widget::INSET as i32 - super::card::edge_width();
        let entry = gtk::Entry::builder()
            .placeholder_text(text::PLACEHOLDER)
            .hexpand(true)
            .height_request(theme::BUTTON_HEIGHT as i32)
            .build();
        entry.add_css_class("squiggle-field");
        let add = gtk::Button::with_label(text::ADD);
        add.add_css_class("sq-control");
        add.add_css_class("sq-inline");
        add.set_cursor_from_name(Some("pointer"));
        add.set_height_request(theme::BUTTON_HEIGHT as i32);
        let form = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        form.append(&entry);
        form.append(&add);

        let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let scroll = gtk::ScrolledWindow::builder()
            .vexpand(true)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&list)
            .build();
        let count = label("", "squiggle-dictionary-count");

        let body = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(12)
            .margin_top(6)
            .margin_bottom(6)
            .margin_start(pad)
            .margin_end(pad)
            .build();
        body.append(&label(text::SUBTITLE, "squiggle-dictionary-hint"));
        body.append(&form);
        body.append(&scroll);
        body.append(&count);

        body.add_css_class("squiggle-dictionary");
        let view = Rc::new(Self {
            body,
            entry,
            list,
            count,
            changed,
        });
        view.reload();
        let weak = Rc::downgrade(&view);
        add.connect_clicked({
            let weak = weak.clone();
            move |_| weak.upgrade().iter().for_each(|view| view.add())
        });
        view.entry
            .connect_activate(move |_| weak.upgrade().iter().for_each(|view| view.add()));
        view
    }

    fn add(self: &Rc<Self>) {
        let input = self.entry.text();
        self.entry.set_text("");
        match config::learn_word(&input) {
            Ok(true) => (self.changed)(),
            Ok(false) => {}
            Err(why) => note!("adding {input:?} to the dictionary: {why:#}"),
        }
        self.reload();
        self.entry.grab_focus();
    }

    fn remove(self: &Rc<Self>, word: &str) {
        match config::forget_word(word) {
            Ok(true) => (self.changed)(),
            Ok(false) => {}
            Err(why) => note!("removing {word:?} from the dictionary: {why:#}"),
        }
        self.reload();
    }

    fn reload(self: &Rc<Self>) {
        while let Some(row) = self.list.first_child() {
            self.list.remove(&row);
        }
        let words = config::sorted_dictionary();
        if words.is_empty() {
            let empty = label(text::EMPTY, "squiggle-dictionary-hint");
            empty.set_wrap(true);
            empty.set_justify(gtk::Justification::Center);
            empty.set_margin_top(28);
            self.list.append(&empty);
        }
        for word in &words {
            let remove = cross(&format!("Remove {word}"));
            let weak = Rc::downgrade(self);
            let target = word.clone();
            remove.connect_clicked(move |_| weak.upgrade().iter().for_each(|v| v.remove(&target)));
            let name = label(word, "squiggle-dictionary-word");
            name.set_hexpand(true);
            name.set_ellipsize(gtk::pango::EllipsizeMode::End);
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            row.set_height_request(theme::DICTIONARY_ROW as i32);
            row.append(&name);
            row.append(&remove);
            self.list.append(&row);
        }
        self.count.set_text(&text::count(words.len()));
    }
}

fn font(face: Face) -> String {
    format!(
        "font-size: {}px; font-weight: {};",
        face.size,
        face.weight.css()
    )
}

/// Appended to the card's stylesheet, which is at the user level and so
/// beats a matugen theme here too.
pub fn css(p: &Palette) -> String {
    format!(
        ".squiggle-dictionary, .squiggle-dictionary * {{ font-family: \"{family}\", sans-serif; }}
          .squiggle-dictionary {{ background-color: transparent; }}
         .squiggle-dictionary-hint {{ color: {text2}; {hint} }}
         .squiggle-dictionary-count {{ color: {text2}; {count} }}
         .squiggle-dictionary-word {{ color: {text}; {word} }}
         entry.squiggle-field {{ min-height: 0; padding: 0 10px; background: none; background-color: transparent; border: 1px solid {line}; border-radius: {control}px; box-shadow: none; outline: none; color: {text}; caret-color: {text}; {word} }}
         entry.squiggle-field:focus-within {{ border-color: {text2}; }}
         entry.squiggle-field text placeholder {{ color: {text2}; }}
         button.squiggle-cross label {{ color: {text2}; font-size: 18px; }}
         button.squiggle-cross:hover label {{ color: {text}; }}
         scrolledwindow undershoot, scrolledwindow overshoot {{ background: none; }}",
        family = theme::FONT_FAMILY,
        control = theme::CORNER_CONTROL,
        text = p.text.css(),
        text2 = p.panel_hint.css(),
        line = p.line.css(),
        hint = font(theme::DICTIONARY_HINT),
        count = font(theme::DICTIONARY_COUNT),
        word = font(theme::DICTIONARY_WORD),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stylesheet_is_the_palette_and_the_measures() {
        for p in [&theme::LIGHT, &theme::DARK] {
            let css = css(p);
            for color in [p.text, p.panel_hint, p.line] {
                assert!(css.contains(&color.css()));
            }
            assert!(css.contains("font-size: 12.5px; font-weight: 400"));
        }
    }
}
