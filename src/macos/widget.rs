use super::{
    dictionary::Dictionary,
    overlay::{label, layer_view, still},
    theme::{self, Rgba},
};
use crate::surface::{
    Point, Rect, Status,
    menu::Command,
    widget::{self, Page, Row, Style},
};
use objc2::{AnyThread, MainThreadMarker, rc::Retained, runtime::AnyObject, sel};
use objc2_app_kit::{
    NSAccessibility, NSApplication, NSButton, NSImage, NSImageView, NSPopover, NSPopoverBehavior,
    NSView, NSViewController, NSWorkspace,
};
use objc2_core_foundation::{CFType, CGPoint, CGRect, CGSize};
use objc2_foundation::{NSArray, NSData, NSRectEdge, NSString};
use objc2_quartz_core::{
    CABasicAnimation, CAMediaTiming, CAMediaTimingFunction, kCAMediaTimingFunctionEaseOut,
};

pub(super) struct Control {
    command: Command,
    background: Retained<NSView>,
    face: ButtonFace,
    palette: &'static theme::Palette,
}

pub(super) enum ButtonFace {
    Plain,
    Primary,
}

impl ButtonFace {
    pub(super) fn paint(&self, view: &NSView, p: &theme::Palette, active: bool) {
        let Some(layer) = view.layer() else { return };
        let (rest, hover) = match self {
            Self::Plain => (theme::CLEAR, p.panel_hover),
            Self::Primary => (p.ink, p.ink_hover),
        };
        layer.setCornerRadius(theme::CORNER_CONTROL);
        layer.setBackgroundColor(Some(&theme::cg(if active { hover } else { rest })));
        let key = NSString::from_str("backgroundColor");
        if !active || NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion() {
            layer.removeAnimationForKey(&key);
            return;
        }
        let animation = CABasicAnimation::animationWithKeyPath(Some(&key));
        let color = theme::cg(rest);
        let from: &CFType = (*color).as_ref();
        // Core Animation expects a CGColor for the backgroundColor key path.
        unsafe { animation.setFromValue(Some(from.as_ref())) };
        animation.setDuration(theme::HOVER_FADE.as_secs_f64());
        animation.setTimingFunction(Some(&CAMediaTimingFunction::functionWithName(unsafe {
            kCAMediaTimingFunctionEaseOut
        })));
        layer.addAnimation_forKey(&animation, Some(&key));
    }
}

impl Control {
    fn light(&self, active: bool) {
        self.face.paint(&self.background, self.palette, active);
    }
}

pub struct Popup {
    popover: Retained<NSPopover>,
    content: Retained<NSView>,
    page: Page,
    controls: Vec<Control>,
    lit: Option<usize>,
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
            controls: vec![],
            lit: None,
            dictionary: None,
            dark: false,
        }
    }

    pub fn command(&self, index: usize) -> Option<Command> {
        self.controls.get(index).map(|control| control.command)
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
        self.hover();
    }

    fn hover(&mut self) {
        let Some(window) = self.content.window() else {
            return;
        };
        let pt = self
            .content
            .convertPoint_fromView(window.mouseLocationOutsideOfEventStream(), None);
        let pointer = Point { x: pt.x, y: pt.y };
        if let Some(dict) = &mut self.dictionary {
            dict.hover(pointer);
        }
        let next = self
            .controls
            .iter()
            .position(|c| Rect::from(c.background.frame()).contains(pointer));
        if self.lit != next {
            still(|| {
                if let Some(i) = self.lit {
                    self.controls[i].light(false);
                }
                if let Some(i) = next {
                    self.controls[i].light(true);
                }
            });
            self.lit = next;
        }
    }

    fn render(&mut self, status: &Status, target: &AnyObject, mtm: MainThreadMarker) {
        self.dark = theme::dark(mtm);
        let rows = widget::rows(self.page, status, super::login::enabled);
        self.dictionary = None;
        let view = if self.page == Page::Dictionary {
            let mut dict = Dictionary::new(target, mtm);
            dict.reload(target, mtm);
            let view = dict.content.clone();
            self.dictionary = Some(dict);
            view
        } else {
            let height = rows.iter().map(Row::height).sum::<f64>() + 2. * widget::PAD_Y;
            let view = layer_view(rect(0., 0., theme::CARD_WIDTH, height), mtm);
            let p = theme::palette_for(self.dark);
            if let Some(layer) = view.layer() {
                layer.setBackgroundColor(Some(&theme::cg(p.panel)))
            }
            view
        };
        self.lit = None;
        self.controls = draw_rows(&view, rows, target, mtm);
        self.popover.setContentSize(view.frame().size);
        self.content.setSubviews(&NSArray::from_slice(&[&*view]));
    }
}

pub(super) fn draw_rows(
    view: &NSView,
    rows: Vec<Row>,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Vec<Control> {
    let mut controls = Vec::new();
    let mut y = view.frame().size.height - widget::PAD_Y;
    for item in rows {
        y -= item.height();
        if let Some(control) = draw(view, &item, y, controls.len() as isize, target, mtm) {
            controls.push(control);
        }
    }
    controls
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
fn draw(
    view: &NSView,
    row: &Row,
    y: f64,
    tag: isize,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Option<Control> {
    let p = theme::palette(mtm);
    let width = theme::CARD_WIDTH;
    let height = row.height();
    let mid = (y + height / 2.).round();
    let mut left = widget::INSET;
    let mut hit = if row.full_row_button() {
        rect(
            widget::ROW_INSET,
            y + widget::ROW_GAP / 2.,
            width - 2. * widget::ROW_INSET,
            height - widget::ROW_GAP,
        )
    } else {
        CGRect::default()
    };
    let background = row.command.map(|_| {
        let shape = layer_view(hit, mtm);
        view.addSubview(&shape);
        shape
    });
    let mut right = width - left;
    let picture = |image: &NSImage, x: f64, size: f64| {
        let v = NSImageView::imageViewWithImage(image, mtm);
        v.setContentTintColor(Some(&theme::ns(p.text)));
        v.setFrame(rect(x, mid - size / 2., size, size));
        view.addSubview(&v);
    };
    match row.style {
        Style::Rule => {
            fill(view, rect(left, mid, right - left, 1.), p.line, 0., mtm);
            return None;
        }
        Style::Back => hit = rect(left - 8., mid - 16., 32., 32.),
        Style::Status(_) => {
            if let Some(image) =
                NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(widget::LOGO))
            {
                picture(&image, left, widget::LOGO_SIZE);
                left += widget::LOGO_SIZE + 12.;
            }
        }
        Style::Primary => {
            hit = rect(left, mid - 18., right - left, 36.);
        }
        Style::Toggle(on) => {
            fill(
                view,
                rect(right - 32., mid - 9., 32., 18.),
                if on { p.ink } else { p.switch_off },
                9.,
                mtm,
            );
            fill(
                view,
                rect(right - if on { 16. } else { 30. }, mid - 7., 14., 14.),
                if on { p.on_ink } else { theme::LIGHT.surface },
                7.,
                mtm,
            );
            right -= 40.;
        }
        _ => {}
    }
    if let Some(icon) = row.leading() {
        picture(&theme::draw_icon(icon.shapes(), 16.), left, 16.);
        left += if row.style == Style::Back { 32. } else { 28. };
    }
    if row.trailing_button() {
        if row.style == Style::Footer {
            right = width - widget::ROW_INSET;
        }
        let hint = label(&row.hint, theme::BUTTON, p.text, mtm);
        let size = hint.fittingSize();
        let icon_space = if row.trailing().is_some() { 21. } else { 0. };
        let w = size.width.ceil() + 2. * theme::BUTTON_SIDE + icon_space;
        hit = rect(right - w, mid - 16., w, 32.);
        let x = hit.origin.x + theme::BUTTON_SIDE;
        if let Some(icon) = row.trailing() {
            picture(&theme::draw_icon(icon.shapes(), 15.), x, 15.);
        }
        hint.setFrame(rect(
            x + icon_space,
            mid - size.height / 2.,
            size.width.ceil(),
            size.height,
        ));
        view.addSubview(&hint);
        right = hit.origin.x - 10.;
    } else {
        if let Some(icon) = row.trailing() {
            picture(&theme::draw_icon(icon.shapes(), 16.), right - 16., 16.);
            right -= 22.;
        }
        if !row.hint.is_empty() {
            let hint = if matches!(row.style, Style::Link | Style::Action) {
                label(&row.hint, theme::DICTIONARY_HINT, p.panel_hint, mtm)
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
    }
    let (face, color) = match row.style {
        Style::Status(_) | Style::Back => (widget::TITLE, p.text),
        Style::Primary => (theme::BUTTON_MAIN, p.on_ink),
        Style::Footer => (theme::DICTIONARY_HINT, p.panel_hint),
        Style::Warning => (theme::DICTIONARY_HINT, p.gone),
        _ => (theme::DICTIONARY_WORD, p.text),
    };
    let (title, detail) = row.lines();
    let title = label(title, face, color, mtm);
    let h = title.fittingSize().height;
    let mut title_y = mid - h / 2.;
    if let Some(detail) = detail {
        let sub = label(detail, theme::DICTIONARY_HINT, p.panel_hint, mtm);
        let sub_h = sub.fittingSize().height;
        title_y = mid + 1.;
        let mut sub_left = left;
        if let Style::Status(active) = row.style {
            let dot = theme::DOT;
            fill(
                view,
                rect(left, mid - 1. - (sub_h + dot) / 2., dot, dot),
                if active { p.new } else { p.panel_hint },
                dot / 2.,
                mtm,
            );
            sub_left += dot + 6.;
        }
        sub.setFrame(rect(
            sub_left,
            mid - 1. - sub_h,
            (right - sub_left).max(0.),
            sub_h,
        ));
        view.addSubview(&sub);
    }
    if row.style == Style::Primary {
        title.setAlignment(objc2_app_kit::NSTextAlignment::Center);
    }
    title.setFrame(rect(left, title_y, (right - left).max(0.), h));
    view.addSubview(&title);
    let command = row.command?;
    let background = background?;
    background.setFrame(hit);
    let face = match row.style {
        Style::Primary => ButtonFace::Primary,
        _ => ButtonFace::Plain,
    };
    let control = Control {
        command,
        background,
        face,
        palette: p,
    };
    control.light(false);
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
    button.setFrame(hit);
    button.setTag(tag);
    view.addSubview(&button);
    Some(control)
}
