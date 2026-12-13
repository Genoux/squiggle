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
        let rows = widget::rows(self.page, status, super::login::enabled);
        let mut remaining = theme::DICTIONARY_HEIGHT - 2. * widget::PAD_Y;
        for item in rows {
            remaining -= item.height();
            self.card
                .append(&row(item, theme::palette_for(dark), &self.sender));
        }
        if self.page == Page::Dictionary {
            let changed = self.changed.clone();
            let view = dictionary::View::new(Box::new(move || changed()));
            view.body.set_height_request(
                remaining as i32 - view.body.margin_top() - view.body.margin_bottom(),
            );
            self.card.append(&view.body);
            view.entry.grab_focus();
            self.dictionary = Some(view);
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
    let limit = (area.h - widget::MAX_HEIGHT - 16.).max(0.);
    let gap = inset + (offset.max(0.) + 10.).min(limit);
    ((left - frame.x).round() as i32, top, gap.round() as i32)
}

fn button(
    child: &impl IsA<gtk::Widget>,
    class: &str,
    item: &Row,
    sender: &Sender<Command>,
) -> gtk::Button {
    let button = gtk::Button::builder().child(child).build();
    button.add_css_class("sq-control");
    button.add_css_class(class);
    button.set_valign(gtk::Align::Center);
    button.set_cursor_from_name(Some("pointer"));
    if item.style == Style::Back {
        button.set_tooltip_text(Some(&item.accessible_name()));
    }
    if let Some(command) = item.command {
        let sender = sender.clone();
        button.connect_clicked(move |_| {
            let _ = sender.send(command);
        });
    }
    button
}

fn text(value: &str, class: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(value));
    label.set_hexpand(true);
    label.set_xalign(0.);
    label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    label.add_css_class(class);
    label
}

fn row(item: Row, p: &Palette, sender: &Sender<Command>) -> gtk::Widget {
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let style = item.style;
    line.set_height_request(item.height() as i32);
    line.add_css_class("sq-line");
    if style == Style::Rule {
        let rule = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        rule.add_css_class("squiggle-rule");
        rule.set_height_request(1);
        rule.set_valign(gtk::Align::Center);
        rule.set_hexpand(true);
        line.append(&rule);
        return line.upcast();
    }
    if matches!(style, Style::Status(_)) {
        let loader = gtk::gdk_pixbuf::PixbufLoader::new();
        if loader.write(widget::LOGO).is_ok() && loader.close().is_ok() {
            let image = gtk::Image::from_pixbuf(loader.pixbuf().as_ref());
            image.set_pixel_size(widget::LOGO_SIZE as i32);
            line.append(&image);
        }
    }
    if let Some(icon) = item.leading() {
        let image = card::draw_icon(icon.shapes(), 16., p.text);
        if style == Style::Back {
            line.add_css_class("sq-back");
            line.set_spacing(8);
            line.append(&button(&image, "sq-icon", &item, sender));
        } else {
            line.append(&image);
        }
    }

    let (title, detail) = item.lines();
    let label = text(
        title,
        match style {
            Style::Status(_) | Style::Back => "sq-title",
            Style::Footer => "sq-secondary",
            Style::Warning => "sq-warning",
            _ => "sq-text",
        },
    );
    if style == Style::Primary {
        label.set_xalign(0.5);
        let primary = button(&label, "sq-primary", &item, sender);
        primary.set_hexpand(true);
        line.append(&primary);
        return line.upcast();
    }
    if let Some(detail) = detail {
        let stack = gtk::Box::new(gtk::Orientation::Vertical, 2);
        stack.set_valign(gtk::Align::Center);
        stack.append(&label);
        let subtitle = text(detail, "sq-secondary");
        if let Style::Status(active) = style {
            let status = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            dot.set_size_request(theme::DOT as i32, theme::DOT as i32);
            dot.set_valign(gtk::Align::Center);
            dot.add_css_class(if active { "sq-active" } else { "sq-idle" });
            status.append(&dot);
            status.append(&subtitle);
            stack.append(&status);
        } else {
            stack.append(&subtitle);
        }
        line.append(&stack);
    } else {
        line.append(&label);
    }
    if style == Style::Back {
        return line.upcast();
    }
    let tail = trailing(&item, p);
    if item.full_row_button() {
        // A real margin keeps the pointer out of both buttons between rows.
        let gap = widget::ROW_GAP as i32;
        line.set_height_request(item.height() as i32 - gap);
        line.append(&tail);
        let control = button(&line, "sq-row", &item, sender);
        control.set_margin_top(gap / 2);
        control.set_margin_bottom(gap / 2);
        return control.upcast();
    }
    if item.trailing_button() {
        let class = if style == Style::Footer {
            line.add_css_class("sq-footer");
            "sq-update"
        } else {
            "sq-inline"
        };
        line.append(&button(&tail, class, &item, sender));
    } else {
        line.append(&tail);
    }
    line.upcast()
}

fn trailing(item: &Row, p: &Palette) -> gtk::Box {
    let style = item.style;
    let tail = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    tail.set_valign(gtk::Align::Center);
    tail.set_halign(gtk::Align::Center);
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
        tail.append(&card::draw_icon(
            widget::Icon::Next.shapes(),
            14.,
            p.panel_hint,
        ))
    }
    if let Style::Toggle(on) = style {
        let switch = gtk::Switch::builder()
            .active(on)
            .can_target(false)
            .focusable(false)
            .build();
        tail.append(&switch);
    }
    tail
}

pub fn css(p: &Palette) -> String {
    let inset = widget::INSET as i32 - card::edge_width();
    format!(
        r#"
    .sq-widget {{
        border-radius:16px; padding:{vertical}px 0;
        background:{panel}; backdrop-filter:blur(16px);
    }}
    .sq-widget .sq-line {{ padding:0 {inset}px; }}
    .sq-widget .sq-footer {{ padding-right:{outer}px; }}
    .sq-widget .sq-back {{ padding-left:{icon}px; }}
    .sq-widget button.sq-control {{
        all:unset; border-radius:{corner}px;
        transition:none;
    }}
    .sq-widget button.sq-row {{
        margin-left:{outer}px; margin-right:{outer}px;
    }}
    .sq-widget .sq-row .sq-line {{ padding:0 {inner}px; }}
    .sq-widget button.sq-icon {{ min-width:32px; min-height:32px; }}
    .sq-widget button.sq-update {{ padding:0 {inner}px; min-height:32px; }}
    .sq-widget button.sq-inline {{
        padding:0 12px; min-height:32px;
    }}
    .sq-widget button.sq-inline label {{ color:{text}; {caption} }}
    .sq-active, .sq-idle {{ background:{good}; border-radius:10px; }}
    .sq-idle {{ background:{text2}; }}
    .sq-widget label.sq-title {{ color:{text}; {title} }}
    .sq-widget label.sq-text {{ color:{text}; {body} }}
    .sq-widget label.sq-warning {{ color:{error}; {hint} }}
    .sq-widget label.sq-secondary {{ color:{text2}; {hint} }}
    .sq-widget label.sq-caption {{ color:{text}; {caption} }}
    .sq-widget button.sq-primary {{ background-color:{ink}; min-height:36px; }}
    .sq-widget button.sq-primary label.sq-text {{ color:{on}; {caption} }}
    .sq-widget button.sq-control:hover {{
        background-color:{hover}; transition:background-color {fade}ms ease-out;
    }}
    .sq-widget button.sq-primary:hover {{ background-color:{ink_hover}; }}
    .sq-widget button.sq-control:active {{ background-color:mix({hover}, {text}, 0.08); }}
    .sq-widget button.sq-control:focus-visible {{ outline:1px solid {text}; outline-offset:-2px; }}
    .sq-widget button.sq-primary:active {{ background-color:{ink}; }}
    .sq-widget switch {{ all:unset; min-width:28px; min-height:14px; padding:2px; background:{switch_off}; border-radius:20px; }}
    .sq-widget switch:checked {{ background:{ink}; }}
    .sq-widget switch slider {{ all:unset; min-width:14px; min-height:14px; background:white; border-radius:20px; }}
    .sq-widget switch:checked slider {{ background:{on}; }}
    .sq-widget switch image {{ opacity:0; min-width:0; min-height:0; -gtk-icon-size:1px; }}
    "#,
        vertical = widget::PAD_Y as i32 - card::edge_width(),
        outer = widget::ROW_INSET as i32 - card::edge_width(),
        inner = widget::INSET - widget::ROW_INSET,
        icon = inset - 8,
        corner = theme::CORNER_CONTROL,
        text = p.text.css(),
        text2 = p.panel_hint.css(),
        error = p.gone.css(),
        good = p.new.css(),
        ink = p.ink.css(),
        on = p.on_ink.css(),
        hover = p.panel_hover.css(),
        ink_hover = p.ink_hover.css(),
        fade = theme::HOVER_FADE.as_millis(),
        panel = p.panel.css(),
        switch_off = p.switch_off.css(),
        title = card::font(widget::TITLE),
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
    fn controls_highlight_with_fill_only_and_keep_keyboard_focus_visible() {
        for p in [&theme::LIGHT, &theme::DARK] {
            let sheet = css(p);
            let hover = sheet
                .split_once("button.sq-control:hover {")
                .unwrap()
                .1
                .split_once('}')
                .unwrap()
                .0;
            assert!(hover.contains(&p.panel_hover.css()));
            assert!(hover.contains(&format!(
                "transition:background-color {}ms ease-out;",
                theme::HOVER_FADE.as_millis()
            )));
            let idle = sheet
                .split_once("button.sq-control {")
                .unwrap()
                .1
                .split_once('}')
                .unwrap()
                .0;
            assert!(idle.contains("transition:none;"));
            assert!(!sheet.contains("box-shadow"));
            assert!(sheet.contains("button.sq-control:focus-visible { outline:"));
            assert!(!sheet.contains("button.sq-primary:hover label"));
        }
    }

    #[test]
    fn blur_is_scoped_to_the_panel_not_the_full_screen_layer() {
        for p in [&theme::LIGHT, &theme::DARK] {
            let sheet = card::css(p);
            let panel = sheet
                .split_once(".sq-widget {")
                .unwrap()
                .1
                .split_once('}')
                .unwrap()
                .0;
            assert!(panel.contains("backdrop-filter:blur("));
            assert!(panel.contains(&p.panel.css()));
            assert_eq!(sheet.matches("backdrop-filter:blur(").count(), 1);
        }
    }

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
        assert!(gap as f64 + widget::MAX_HEIGHT + 16. <= 780.);
    }
}
