use super::{card, dictionary, hypr, overlay};
use crate::surface::{
    Point, Status,
    menu::Command,
    theme::{self, Palette},
    widget::{self, Page, Row, Style},
};
use gtk::{gdk, glib, prelude::*};
use gtk4 as gtk;
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::{rc::Rc, sync::mpsc::Sender};

pub struct Popup {
    window: gtk::Window,
    card: gtk::Box,
    sender: Sender<Command>,
    page: Page,
    dictionary: Option<Rc<dictionary::View>>,
    changed: Rc<dyn Fn()>,
    dirty: bool,
}

impl Popup {
    pub fn new(sender: Sender<Command>, changed: impl Fn() + 'static) -> Self {
        let window = gtk::Window::builder()
            .decorated(false)
            .hide_on_close(true)
            .title("Squiggle")
            .build();
        window.add_css_class("squiggle");
        window.init_layer_shell();
        window.set_namespace(Some("squiggle-widget"));
        window.set_layer(Layer::Overlay);
        window.set_keyboard_mode(KeyboardMode::Exclusive);
        window.set_exclusive_zone(-1);
        for edge in [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom] {
            window.set_anchor(edge, true);
        }
        let layer = gtk::Overlay::new();
        let outside = gtk::DrawingArea::new();
        let click = gtk::GestureClick::new();
        click.set_button(0);
        click.connect_pressed(glib::clone!(
            #[weak]
            window,
            move |_, _, _, _| window.set_visible(false)
        ));
        outside.add_controller(click);
        layer.set_child(Some(&outside));
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(glib::clone!(
            #[weak]
            window,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, _| {
                if key == gdk::Key::Escape {
                    window.set_visible(false);
                    return glib::Propagation::Stop;
                }
                glib::Propagation::Proceed
            }
        ));
        window.add_controller(keys);
        let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
        card.add_css_class("squiggle-card");
        card.add_css_class("sq-widget");
        card.set_halign(gtk::Align::Start);
        card.set_width_request(theme::CARD_WIDTH as i32);
        layer.add_overlay(&card);
        window.set_child(Some(&layer));
        Self {
            window,
            card,
            sender,
            page: Page::Home,
            dictionary: None,
            changed: Rc::new(changed),
            dirty: false,
        }
    }

    fn place(&self) {
        let monitors = hypr::monitors();
        // StatusNotifierItem hosts on Wayland can report (0,0) even for a
        // click on a second output. Hyprland gives us the actual pointer.
        let pointer = hypr::pointer().unwrap_or(Point { x: 0., y: 0. });
        let screen = monitors
            .iter()
            .find(|m| m.frame.contains(pointer))
            .or_else(|| monitors.first());
        let monitor = screen.and_then(|screen| overlay::gdk_monitor(&screen.name));
        self.window.set_monitor(monitor.as_ref());
        let (left, top, gap) = screen.map_or((8, true, 40), |m| placement(m, pointer));
        self.card.set_margin_start(left);
        self.card.set_valign(if top {
            gtk::Align::Start
        } else {
            gtk::Align::End
        });
        self.card.set_margin_top(if top { gap } else { 0 });
        self.card.set_margin_bottom(if top { 0 } else { gap });
    }

    pub fn navigate(&mut self, command: Command) {
        let visible = self.window.is_visible();
        if visible && command == Command::ToggleWidget {
            self.window.set_visible(false);
            return;
        }
        let Some(page) = command.next_page(self.page, super::login::set) else {
            self.window.set_visible(false);
            return;
        };
        if !visible {
            if !matches!(command, Command::Show(_) | Command::ToggleWidget) {
                return;
            }
            self.place();
            self.window.present();
        }
        self.dirty |= !visible || page != self.page || matches!(command, Command::StartAtLogin(_));
        self.page = page;
    }

    pub fn sync(&mut self, status: &Status, dark: bool, changed: bool) {
        if !self.window.is_visible() {
            self.dictionary = None;
            return;
        }
        if !self.dirty && (!changed || self.page == Page::Dictionary) {
            return;
        }
        self.dirty = false;
        while let Some(child) = self.card.first_child() {
            self.card.remove(&child)
        }
        self.dictionary = None;
        if self.page == Page::Dictionary {
            let changed = self.changed.clone();
            let view = dictionary::View::new(self.sender.clone(), Box::new(move || changed()));
            self.card.append(&view.body);
            view.entry.grab_focus();
            self.dictionary = Some(view);
            return;
        }
        for item in widget::rows(self.page, status, super::login::enabled) {
            self.card
                .append(&row(item, theme::palette_for(dark), &self.sender));
        }
    }
}

fn placement(screen: &hypr::Monitor, pointer: Point) -> (i32, bool, i32) {
    let area = screen.usable;
    let frame = screen.frame;
    let left = (pointer.x - theme::CARD_WIDTH / 2.)
        .min(area.x + area.w - theme::CARD_WIDTH - 8.)
        .max(area.x + 8.);
    let top = pointer.y < area.y + area.h / 2.;
    let (offset, inset) = if top {
        (pointer.y - area.y, area.y - frame.y)
    } else {
        (
            area.y + area.h - pointer.y,
            frame.y + frame.h - area.y - area.h,
        )
    };
    // A context menu can leave the pointer near the middle of the screen.
    // Reserve room to open the dictionary without moving the popover.
    let limit = (area.h - theme::DICTIONARY_HEIGHT - 16.).max(0.);
    let gap = inset + (offset.max(0.) + 10.).min(limit);
    ((left - frame.x).round() as i32, top, gap.round() as i32)
}

fn row(item: Row, p: &Palette, sender: &Sender<Command>) -> gtk::Widget {
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 9);
    let style = item.style;
    line.set_height_request(item.height() as i32);
    if style == Style::Rule {
        let rule = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        rule.add_css_class("squiggle-rule");
        rule.set_height_request(1);
        rule.set_valign(gtk::Align::Center);
        rule.set_hexpand(true);
        line.append(&rule);
        return line.upcast();
    }
    if style == Style::Header {
        let loader = gtk::gdk_pixbuf::PixbufLoader::new();
        if loader.write(widget::LOGO).is_ok() && loader.close().is_ok() {
            let image = gtk::Image::from_pixbuf(loader.pixbuf().as_ref());
            image.set_pixel_size(35);
            line.append(&image);
        }
    }
    if let Style::Status(active) = style {
        let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        dot.set_size_request(theme::DOT as i32, theme::DOT as i32);
        dot.set_valign(gtk::Align::Center);
        dot.add_css_class(if active { "sq-active" } else { "sq-idle" });
        line.append(&dot);
    }
    if let Some(icon) = item.leading() {
        line.append(&card::draw_icon(icon.shapes(), 16., p.text))
    }
    let label = gtk::Label::new(Some(&item.label));
    label.set_hexpand(true);
    label.set_xalign(if style == Style::Primary { 0.5 } else { 0. });
    label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    label.add_css_class(match style {
        Style::Header | Style::Back => "sq-title",
        Style::Footer => "sq-secondary",
        Style::Warning => "sq-warning",
        _ => "sq-text",
    });
    line.append(&label);
    let tail = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    tail.set_valign(gtk::Align::Center);
    if matches!(style, Style::Status(_)) {
        tail.add_css_class("sq-pause")
    }
    if let Some(icon) = item.trailing().filter(|_| style != Style::Link) {
        tail.append(&card::draw_icon(icon.shapes(), 15., p.text));
    }
    if !item.hint.is_empty() {
        let hint = gtk::Label::new(Some(&item.hint));
        hint.add_css_class(if matches!(style, Style::Action | Style::Link) {
            "sq-secondary"
        } else {
            "sq-caption"
        });
        tail.append(&hint)
    }
    if style == Style::Link {
        tail.append(&card::draw_icon(widget::Icon::Next.shapes(), 14., p.text2))
    }
    if let Style::Toggle(on) = style {
        let switch = gtk::Switch::builder()
            .active(on)
            .can_target(false)
            .focusable(false)
            .build();
        tail.append(&switch);
    }
    line.append(&tail);
    let button = gtk::Button::builder().child(&line).build();
    button.add_css_class("sq-row");
    button.set_tooltip_text(Some(&item.accessible_name()));
    if style == Style::Primary {
        button.add_css_class("sq-primary")
    }
    if let Some(command) = item.command {
        let sender = sender.clone();
        button.connect_clicked(move |_| {
            let _ = sender.send(command);
        });
    } else {
        button.set_sensitive(false)
    }
    button.upcast()
}

pub fn css(p: &Palette) -> String {
    format!(
        r#"
    .sq-widget {{ padding: 3px 0; }}
    .sq-widget button.sq-row {{ all:unset; padding:0 8px; margin:0 8px; border-radius:{corner}px; }}
    .sq-widget button.sq-row:hover, .sq-pause {{ background:{fill}; }}
    .sq-widget button.sq-row:focus-visible {{ outline:1px solid {text2}; }}
    .sq-pause {{ padding:6px 10px; border-radius:{corner}px; }}
    .sq-active, .sq-idle {{ background:{good}; border-radius:10px; }}
    .sq-idle {{ background:{text2}; }}
    .sq-widget label.sq-title {{ color:{text}; {title} }}
    .sq-widget label.sq-text {{ color:{text}; {body} }}
    .sq-widget label.sq-warning {{ color:{error}; {hint} }}
    .sq-widget label.sq-secondary {{ color:{text2}; {hint} }}
    .sq-widget label.sq-caption {{ color:{text}; {caption} }}
    .sq-widget button.sq-primary {{ background:{ink}; margin:3px 16px; }}
    .sq-widget button.sq-primary:hover {{ background:{hover}; }}
    .sq-widget button.sq-primary label {{ color:{on}; {caption} }}
    .sq-widget switch {{ all:unset; min-width:28px; min-height:14px; padding:2px; background:{text2}; border-radius:20px; }}
    .sq-widget switch:checked {{ background:{ink}; }}
    .sq-widget switch slider {{ all:unset; min-width:14px; min-height:14px; background:{surface}; border-radius:20px; }}
    .sq-widget switch image {{ opacity:0; min-width:0; min-height:0; -gtk-icon-size:1px; }}
    "#,
        corner = theme::CORNER_CONTROL,
        fill = p.fill.css(),
        text = p.text.css(),
        text2 = p.text2.css(),
        error = p.gone.css(),
        good = p.new.css(),
        ink = p.ink.css(),
        on = p.on_ink.css(),
        hover = p.ink_hover.css(),
        surface = p.surface.css(),
        title = card::font(theme::DICTIONARY_TITLE),
        body = card::font(theme::DICTIONARY_WORD),
        caption = card::font(theme::BUTTON),
        hint = card::font(theme::DICTIONARY_HINT)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surface::Rect;

    #[test]
    fn placement_respects_bars_and_the_output_origin() {
        let screen = hypr::Monitor {
            name: "left".into(),
            frame: Rect {
                x: -1280.,
                y: 100.,
                w: 1280.,
                h: 800.,
            },
            usable: Rect {
                x: -1280.,
                y: 130.,
                w: 1280.,
                h: 750.,
            },
        };
        assert_eq!(
            placement(&screen, Point { x: -1., y: 895. }),
            (932, false, 30)
        );
        assert_eq!(
            placement(&screen, Point { x: -1279., y: 110. }),
            (8, true, 40)
        );
        let (left, top, gap) = placement(&screen, Point { x: -640., y: 500. });
        assert_eq!((left, top), (470, true));
        assert!(gap as f64 + theme::DICTIONARY_HEIGHT + 16. <= 780.);
    }
}
