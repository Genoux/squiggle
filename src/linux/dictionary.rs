use crate::surface::dictionary as text;
use crate::surface::menu::Command;
use crate::surface::theme::{self, Face, Palette};
use gtk::prelude::*;
use gtk4 as gtk;
use squiggle_core::config;
use std::rc::Rc;
use std::sync::mpsc::Sender;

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
    button.add_css_class("squiggle-cross");
    button.set_focusable(false);
    button.set_tooltip_text(Some(tooltip));
    button
}

impl View {
    pub fn new(sender: Sender<Command>, changed: Box<dyn Fn()>) -> Rc<Self> {
        let pad = theme::DICTIONARY_PAD as i32;
        let title = label(text::TITLE, "squiggle-dictionary-title");
        title.set_hexpand(true);
        let close = cross("Back to Squiggle");
        let header = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        header.append(&title);
        header.append(&close);

        let entry = gtk::Entry::builder()
            .placeholder_text(text::PLACEHOLDER)
            .hexpand(true)
            .height_request(theme::BUTTON_HEIGHT as i32)
            .build();
        entry.add_css_class("squiggle-field");
        let add = gtk::Button::with_label(text::ADD);
        add.add_css_class("squiggle-button");
        add.add_css_class("squiggle-plain");
        add.set_focusable(false);
        add.set_height_request(theme::BUTTON_HEIGHT as i32);
        let form = gtk::Box::new(gtk::Orientation::Horizontal, 8);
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
            .margin_top(pad)
            .margin_bottom(pad)
            .margin_start(pad)
            .margin_end(pad)
            .build();
        body.append(&header);
        body.append(&label(text::SUBTITLE, "squiggle-dictionary-hint"));
        body.append(&form);
        body.append(&scroll);
        body.append(&count);

        body.add_css_class("squiggle-dictionary");
        body.set_width_request((theme::DICTIONARY_WIDTH - 2.0 * theme::DICTIONARY_PAD) as i32);
        body.set_height_request((theme::DICTIONARY_HEIGHT - 2.0 * theme::DICTIONARY_PAD) as i32);
        let view = Rc::new(Self {
            body,
            entry,
            list,
            count,
            changed,
        });
        close.connect_clicked(move |_| {
            let _ = sender.send(Command::Show(crate::surface::widget::Page::Home));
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
          .squiggle-dictionary {{ background-color: {surface}; }}
         .squiggle-dictionary-title {{ color: {text}; {title} }}
         .squiggle-dictionary-hint {{ color: {text2}; {hint} }}
         .squiggle-dictionary-count {{ color: {text2}; {count} }}
         .squiggle-dictionary-word {{ color: {text}; {word} }}
         entry.squiggle-field {{ min-height: 0; padding: 0 10px; background: none; background-color: transparent; border: 1px solid {line}; border-radius: {control}px; box-shadow: none; outline: none; color: {text}; caret-color: {text}; {word} }}
         entry.squiggle-field text placeholder {{ color: {text2}; }}
         button.squiggle-cross {{ all: unset; padding: 0 8px; border-radius: {control}px; }}
         button.squiggle-cross label {{ color: {text2}; font-size: 18px; }}
         button.squiggle-cross:hover {{ background-color: {fill}; }}
         button.squiggle-cross:hover label {{ color: {text}; }}
         scrolledwindow undershoot, scrolledwindow overshoot {{ background: none; }}",
        family = theme::FONT_FAMILY,
        surface = p.surface.css(),
        control = theme::CORNER_CONTROL,
        text = p.text.css(),
        text2 = p.text2.css(),
        line = p.line.css(),
        fill = p.fill.css(),
        title = font(theme::DICTIONARY_TITLE),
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
            for color in [p.surface, p.text, p.text2, p.line, p.fill] {
                assert!(css.contains(&color.css()));
            }
            assert!(css.contains("font-size: 15px; font-weight: 600"));
            assert!(css.contains("font-size: 12.5px; font-weight: 400"));
        }
    }
}
