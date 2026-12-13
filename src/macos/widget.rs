use super::{
    dictionary::Dictionary,
    overlay::{label, layer_view},
    theme::{self, Rgba},
};
use crate::surface::{
    Status,
    menu::Command,
    widget::{self, Page, Row, Style},
};
use objc2::{AnyThread, MainThreadMarker, rc::Retained, runtime::AnyObject, sel};
use objc2_app_kit::{
    NSAccessibility, NSApplication, NSButton, NSImage, NSImageView, NSLineBreakMode, NSPopover,
    NSPopoverBehavior, NSView, NSViewController,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSArray, NSData, NSRectEdge, NSString};

pub struct Popup {
    popover: Retained<NSPopover>,
    content: Retained<NSView>,
    page: Page,
    pub commands: Vec<Command>,
    pub dictionary: Option<Dictionary>,
    dark: bool,
}

impl Popup {
    pub fn new(mtm: MainThreadMarker) -> Self {
        let popover = NSPopover::new(mtm);
        popover.setBehavior(NSPopoverBehavior::Transient);
        popover.setAnimates(false);
        let controller = NSViewController::new(mtm);
        let content = layer_view(rect(0., 0., theme::CARD_WIDTH, 1.), mtm);
        controller.setView(&content);
        popover.setContentViewController(Some(&controller));
        Self {
            popover,
            content,
            page: Page::Home,
            commands: vec![],
            dictionary: None,
            dark: false,
        }
    }

    pub fn close(&self) {
        self.popover.close();
    }

    pub fn navigate(
        &mut self,
        command: Command,
        anchor: &NSView,
        status: &Status,
        target: &AnyObject,
        mtm: MainThreadMarker,
    ) {
        let visible = self.popover.isShown();
        if visible && command == Command::ToggleWidget {
            self.close();
            return;
        }
        let Some(page) = command.next_page(self.page, super::login::set) else {
            self.close();
            return;
        };
        if !visible && !matches!(command, Command::ToggleWidget | Command::Show(_)) {
            return;
        }
        if visible && page == self.page && !matches!(command, Command::StartAtLogin(_)) {
            return;
        }
        self.page = page;
        self.render(status, target, mtm);
        if !visible {
            self.popover.showRelativeToRect_ofView_preferredEdge(
                anchor.bounds(),
                anchor,
                NSRectEdge::MinY,
            );
        }
        if let Some(dict) = &self.dictionary {
            #[allow(deprecated)]
            NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
            dict.focus()
        }
    }

    pub fn sync(
        &mut self,
        status: &Status,
        changed: bool,
        target: &AnyObject,
        mtm: MainThreadMarker,
    ) {
        if !self.popover.isShown() {
            self.dictionary = None;
            return;
        }
        if self.page != Page::Dictionary && (changed || self.dark != theme::dark(mtm)) {
            self.render(status, target, mtm)
        }
    }

    fn render(&mut self, status: &Status, target: &AnyObject, mtm: MainThreadMarker) {
        self.dark = theme::dark(mtm);
        self.commands.clear();
        self.dictionary = None;
        let view = if self.page == Page::Dictionary {
            let mut dict = Dictionary::new(target, mtm);
            dict.reload(target, mtm);
            let view = dict.content.clone();
            self.dictionary = Some(dict);
            view
        } else {
            let rows = widget::rows(self.page, status, super::login::enabled);
            let height = rows.iter().map(Row::height).sum::<f64>() + 8.;
            let view = layer_view(rect(0., 0., theme::CARD_WIDTH, height), mtm);
            let p = theme::palette_for(self.dark);
            if let Some(layer) = view.layer() {
                layer.setBackgroundColor(Some(&theme::cg(p.surface)))
            }
            let mut y = height - 4.;
            for item in rows {
                y -= item.height();
                draw(&view, &item, y, self.commands.len() as isize, target, mtm);
                if let Some(c) = item.command {
                    self.commands.push(c)
                }
            }
            view
        };
        self.popover.setContentSize(view.frame().size);
        self.content.setSubviews(&NSArray::from_slice(&[&*view]));
    }
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> CGRect {
    CGRect::new(CGPoint::new(x, y), CGSize::new(w, h))
}
fn fill(view: &NSView, frame: CGRect, c: Rgba, radius: f64, mtm: MainThreadMarker) {
    let shape = layer_view(frame, mtm);
    if let Some(l) = shape.layer() {
        l.setBackgroundColor(Some(&theme::cg(c)));
        l.setCornerRadius(radius)
    }
    view.addSubview(&shape);
}
fn draw(view: &NSView, row: &Row, y: f64, tag: isize, target: &AnyObject, mtm: MainThreadMarker) {
    let p = theme::palette(mtm);
    let width = theme::CARD_WIDTH;
    let height = row.height();
    let mid = (y + height / 2.).round();
    let mut left = theme::CARD_PAD;
    let mut right = width - left;
    let picture = |image: &NSImage, x: f64, size: f64| {
        let v = NSImageView::imageViewWithImage(image, mtm);
        v.setContentTintColor(Some(&theme::ns(p.text)));
        v.setFrame(rect(x, mid - size / 2., size, size));
        view.addSubview(&v);
    };
    match row.style {
        Style::Rule => {
            fill(view, rect(0., mid, width, 1.), p.line, 0., mtm);
            return;
        }
        Style::Header => {
            if let Some(image) =
                NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(widget::LOGO))
            {
                picture(&image, left - 3., 36.);
                left += 40.;
            }
        }
        Style::Status(active) => {
            fill(
                view,
                rect(left, mid - 3.5, 7., 7.),
                if active { p.new } else { p.text2 },
                3.5,
                mtm,
            );
            left += 16.;
            fill(
                view,
                rect(right - 85., mid - 16., 85., 32.),
                p.fill,
                theme::CORNER_CONTROL,
                mtm,
            );
            right -= 13.;
        }
        Style::Primary => fill(
            view,
            rect(left, mid - 16., right - left, 32.),
            p.ink,
            theme::CORNER_CONTROL,
            mtm,
        ),
        Style::Toggle(on) => {
            fill(
                view,
                rect(right - 32., mid - 9., 32., 18.),
                if on { p.ink } else { p.text2 },
                9.,
                mtm,
            );
            fill(
                view,
                rect(right - if on { 16. } else { 30. }, mid - 7., 14., 14.),
                p.surface,
                7.,
                mtm,
            );
            right -= 40.;
        }
        _ => {}
    }
    if let Some(icon) = row.leading() {
        picture(&theme::draw_icon(icon.shapes(), 16.), left, 16.);
        left += 25.;
    }
    let before = matches!(row.style, Style::Footer | Style::Status(_));
    let trailing = |end: f64| {
        if let Some(icon) = row.trailing() {
            picture(&theme::draw_icon(icon.shapes(), 15.), end - 15., 15.);
            end - 22.
        } else {
            end
        }
    };
    if !before {
        right = trailing(right)
    }
    if !row.hint.is_empty() {
        let hint = if matches!(row.style, Style::Link | Style::Action) {
            label(&row.hint, theme::DICTIONARY_HINT, p.text2, mtm)
        } else {
            label(&row.hint, theme::BUTTON, p.text, mtm)
        };
        let fit = hint.fittingSize();
        right -= fit.width.ceil();
        hint.setFrame(rect(
            right,
            mid - fit.height / 2.,
            fit.width.ceil(),
            fit.height,
        ));
        view.addSubview(&hint);
        right -= 8.;
    }
    if before {
        right = trailing(right)
    }
    let (face, color) = match row.style {
        Style::Header | Style::Back => (theme::DICTIONARY_TITLE, p.text),
        Style::Primary => (theme::BUTTON_MAIN, p.on_ink),
        Style::Footer => (theme::DICTIONARY_HINT, p.text2),
        Style::Warning => (theme::DICTIONARY_HINT, p.gone),
        _ => (theme::DICTIONARY_WORD, p.text),
    };
    let title = label(&row.label, face, color, mtm);
    let h = title.fittingSize().height;
    title.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    if row.style == Style::Primary {
        title.setAlignment(objc2_app_kit::NSTextAlignment::Center);
    }
    title.setFrame(rect(left, mid - h / 2., (right - left).max(0.), h));
    view.addSubview(&title);
    if row.command.is_some() {
        let button = unsafe {
            NSButton::buttonWithTitle_target_action(
                &NSString::from_str(""),
                Some(target),
                Some(sel!(widgetAction:)),
                mtm,
            )
        };
        button.setAccessibilityLabel(Some(&NSString::from_str(&row.accessible_name())));
        button.setBordered(false);
        button.setTransparent(true);
        button.setFrame(rect(8., y, width - 16., height));
        button.setTag(tag);
        view.addSubview(&button);
    }
}
