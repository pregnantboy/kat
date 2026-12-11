//! AppKit drawing for the popover: the ginger shell, the LCD panel, the kitten, the rows and the
//! force quit sheet. Every view draws from the latest `Snap` (see `mod.rs`) and nothing else.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{define_class, msg_send, AnyThread, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSAppearanceCustomization, NSBezierPath, NSColor, NSEvent, NSFont, NSFontAttributeName, NSFontWeightMedium, NSForegroundColorAttributeName,
    NSImage, NSResponder, NSStringDrawing, NSView,
};
use objc2_foundation::{NSDictionary, NSPoint, NSRect, NSSize, NSString};

use super::view::{Palette, Rgb, SEGMENTS};
use super::{with_snap, Snap};
use crate::kitten;
use crate::model::Tab;

pub const WIDTH: f64 = 400.0;
pub const HEADER_H: f64 = 92.0;
pub const SEARCH_H: f64 = 40.0;
/// Room under the last row, so it doesn't touch the LCD panel's rounded corner.
pub const BODY_PAD: f64 = 8.0;
pub const FOOTER_H: f64 = 52.0;
pub const ROW_H: f64 = 30.0;
/// The LCD panel sits inside the shell with this margin on each side.
pub const INSET: f64 = 6.0;
pub const CHECK_W: f64 = 34.0;

pub fn rgb(c: Rgb, alpha: f64) -> Retained<NSColor> {
    NSColor::colorWithSRGBRed_green_blue_alpha(c.0 as f64 / 255.0, c.1 as f64 / 255.0, c.2 as f64 / 255.0, alpha)
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}

fn fill(r: NSRect, c: &NSColor) {
    c.setFill();
    NSBezierPath::fillRect(r);
}

fn rounded(r: NSRect, radius: f64, c: &NSColor) {
    c.setFill();
    NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(r, radius, radius).fill();
}

fn stroke_rounded(r: NSRect, radius: f64, c: &NSColor, width: f64) {
    c.setStroke();
    let path = NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(r, radius, radius);
    path.setLineWidth(width);
    path.stroke();
}

pub fn is_dark(view: &NSView) -> bool {
    view.effectiveAppearance().name().to_string().contains("Dark")
}

pub fn palette(view: &NSView) -> Palette {
    Palette::for_dark(is_dark(view))
}

/// Numbers (memory, ports, pids, counts): the system font with fixed-width digits, so columns line up.
pub fn number_font(size: f64) -> Retained<NSFont> {
    NSFont::monospacedDigitSystemFontOfSize_weight(size, unsafe { NSFontWeightMedium })
}

pub fn system_font(size: f64, bold: bool) -> Retained<NSFont> {
    if bold { NSFont::boldSystemFontOfSize(size) } else { NSFont::systemFontOfSize(size) }
}

fn attrs(font: &NSFont, color: &NSColor) -> Retained<NSDictionary<NSString, AnyObject>> {
    let keys: [&NSString; 2] = unsafe { [NSFontAttributeName, NSForegroundColorAttributeName] };
    let values: [&AnyObject; 2] = [font.as_ref(), color.as_ref()];
    NSDictionary::from_slices(&keys, &values)
}

fn width_of(s: &str, font: &NSFont) -> f64 {
    let a = attrs(font, &NSColor::blackColor());
    unsafe { NSString::from_str(s).sizeWithAttributes(Some(&a)) }.width
}

/// Cuts `s` with `…` until it fits `max` points.
fn fit(s: &str, font: &NSFont, max: f64) -> String {
    if width_of(s, font) <= max {
        return s.to_string();
    }
    let mut chars: Vec<char> = s.chars().collect();
    while !chars.is_empty() {
        chars.pop();
        let t: String = chars.iter().collect::<String>() + "…";
        if width_of(&t, font) <= max {
            return t;
        }
    }
    String::new()
}

/// Draws `s` with its top-left at (x, y) in a flipped view, cut to `max` points. Returns the width drawn.
fn text(s: &str, x: f64, y: f64, font: &NSFont, color: &NSColor, max: f64) -> f64 {
    let s = fit(s, font, max);
    let a = attrs(font, color);
    let ns = NSString::from_str(&s);
    unsafe { ns.drawAtPoint_withAttributes(NSPoint::new(x, y), Some(&a)) };
    unsafe { ns.sizeWithAttributes(Some(&a)) }.width
}

/// Right-aligned at `right`.
fn text_right(s: &str, right: f64, y: f64, font: &NSFont, color: &NSColor) {
    let w = width_of(s, font);
    text(s, right - w, y, font, color, w + 1.0);
}

fn draw_kitten(snap: &Snap, x: f64, y: f64, px: f64) {
    for (row, line) in kitten::sprite(snap.header.pose).iter().enumerate() {
        for (col, c) in line.bytes().enumerate() {
            if let Some((r, g, b)) = kitten::rgb(c) {
                fill(rect(x + col as f64 * px, y + row as f64 * px, px, px), &rgb(Rgb(r, g, b), 1.0));
            }
        }
    }
}

/// The popover's height for a list this tall.
pub fn board_height(list_h: f64) -> f64 {
    HEADER_H + SEARCH_H + list_h + BODY_PAD + FOOTER_H
}

pub fn list_top() -> f64 {
    HEADER_H + SEARCH_H
}

pub fn footer_top(list_h: f64) -> f64 {
    HEADER_H + SEARCH_H + list_h + BODY_PAD
}

/// The status beside the kitten. Short ones sit on one centred line; longer ones (a save dialog
/// waiting, a quit that failed) wrap onto two.
fn status(s: &str, ink: &NSColor) {
    let font = number_font(13.0);
    let (x, w) = (104.0, 110.0);
    if width_of(s, &font) <= w {
        text(s, x, 38.0, &font, ink, w);
        return;
    }
    let a = attrs(&font, ink);
    unsafe { NSString::from_str(s).drawInRect_withAttributes(rect(x, 27.0, w, 40.0), Some(&a)) };
}

fn draw_board(view: &NSView, snap: &Snap) {
    let p = palette(view);
    let bounds = view.bounds();
    fill(bounds, &rgb(p.shell, 1.0));
    let ink = rgb(p.ink, 1.0);

    // Header: the kitten's LCD window, with the status line beside it.
    let window = rect(12.0, 10.0, 208.0, 72.0);
    rounded(window, 8.0, &rgb(p.lcd, 1.0));
    stroke_rounded(window, 8.0, &rgb(p.ink, 0.25), 1.0);
    draw_kitten(snap, 20.0, 22.0, 4.0);
    status(&snap.header.status, &ink);

    // The LCD body: filter and rows.
    let body = rect(INSET, HEADER_H, WIDTH - 2.0 * INSET, SEARCH_H + snap.list_h + BODY_PAD);
    rounded(body, 10.0, &rgb(p.lcd, 1.0));

    // Footer: the switch's label and count. The switch and buttons are real controls.
    let y = footer_top(snap.list_h) + 18.0;
    let shell_text = rgb(p.shell_text, 1.0);
    let w = text(snap.footer.switch_label, 62.0, y, &system_font(12.0, false), &shell_text, 100.0);
    text(&snap.footer.switch_count.to_string(), 66.0 + w, y, &number_font(13.0), &shell_text, 40.0);
}

fn draw_rows(view: &NSView, snap: &Snap) {
    let p = palette(view);
    let width = view.bounds().size.width;
    let lcd = rgb(p.lcd, 1.0);
    if snap.rows.is_empty() {
        let font = system_font(13.0, false);
        let w = width_of(snap.footer.empty_text, &font);
        text(snap.footer.empty_text, (width - w) / 2.0, 20.0, &font, &rgb(p.ink_secondary, 1.0), width);
        return;
    }
    let name_font = system_font(13.0, false);
    let detail_font = system_font(11.0, false);
    let num_font = number_font(13.0);
    for (i, row) in snap.rows.iter().enumerate() {
        let y = i as f64 * ROW_H;
        if let Some(d) = row.dust {
            draw_dust(row.pid, y, width, d, &rgb(p.ink_secondary, 1.0));
            continue;
        }
        // The cursor row is LCD-inverted.
        let (fg, dim) = if row.cursor {
            rounded(rect(4.0, y + 1.0, width - 8.0, ROW_H - 2.0), 5.0, &rgb(p.ink, 1.0));
            (lcd.clone(), rgb(p.lcd, 0.75))
        } else {
            let alpha = if row.locked { 0.55 } else { 1.0 };
            (rgb(p.ink, alpha), rgb(p.ink_secondary, alpha))
        };

        // Checkbox, or a lock for rows that can't be picked.
        let b = rect(12.0, y + 8.0, 14.0, 14.0);
        if row.locked {
            text("🔒", 11.0, y + 7.0, &system_font(11.0, false), &fg, 20.0);
        } else {
            stroke_rounded(b, 3.0, &fg, 1.5);
            if row.selected {
                rounded(rect(15.0, y + 11.0, 8.0, 8.0), 1.5, &fg);
            }
        }

        let mut x = 38.0;
        let icon = row.icon_path.as_ref().and_then(|path| snap.icons.get(path));
        if let Some(img) = icon {
            img.drawInRect(rect(x, y + 5.0, 20.0, 20.0));
        }
        x += 26.0;

        let right = width - 12.0;
        match (snap.tab, row.port) {
            (Tab::Ports, Some(port)) => {
                text(&format!(":{port}"), x, y + 7.0, &num_font, &fg, 56.0);
                x += 58.0;
                let pid_w = width_of(&row.figure, &num_font);
                let room = right - pid_w - 10.0 - x;
                let w = text(&row.name, x, y + 6.0, &name_font, &fg, room);
                if !row.detail.is_empty() && room - w > 30.0 {
                    text(&row.detail, x + w + 6.0, y + 8.0, &detail_font, &dim, room - w - 6.0);
                }
                text_right(&row.figure, right, y + 7.0, &num_font, &dim);
            }
            _ => {
                // Size on the right, the 10-segment bar left of it, name and badge in what's left.
                let size_w = 58.0;
                text_right(&row.figure, right, y + 7.0, &num_font, &fg);
                let seg_x = right - size_w - (SEGMENTS as f64) * 7.0;
                for s in 0..SEGMENTS {
                    let on = s < row.segments;
                    let c = if on { fg.clone() } else { rgb(if row.cursor { p.lcd } else { p.ink }, 0.12) };
                    fill(rect(seg_x + s as f64 * 7.0, y + 10.0, 5.0, 10.0), &c);
                }
                let room = seg_x - 10.0 - x;
                let w = text(&row.name, x, y + 6.0, &name_font, &fg, room);
                if !row.detail.is_empty() && room - w > 30.0 {
                    text(&row.detail, x + w + 6.0, y + 8.0, &detail_font, &dim, room - w - 6.0);
                }
            }
        }
    }
}

/// A gone row breaks into pixel squares that drift right and fade, then leaves a faint "gone".
fn draw_dust(pid: i32, y: f64, width: f64, progress: f32, color: &NSColor) {
    let t = progress as f64;
    if t >= 1.0 {
        text("gone", 64.0, y + 8.0, &system_font(11.0, false), color, 80.0);
        return;
    }
    let alpha = 1.0 - t;
    let c = color.colorWithAlphaComponent(alpha);
    // A fixed scatter per pid, so the dust doesn't flicker between frames.
    let mut seed = (pid as u64).wrapping_mul(2654435761) | 1;
    for _ in 0..48 {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let fx = (seed % 1000) as f64 / 1000.0;
        let fy = ((seed / 1000) % 1000) as f64 / 1000.0;
        let drift = 40.0 * t * (0.5 + fy);
        fill(rect(40.0 + fx * (width - 80.0) + drift, y + 4.0 + fy * (ROW_H - 10.0), 3.0, 3.0), &c);
    }
}

fn draw_sheet(view: &NSView, snap: &Snap) -> Option<()> {
    let sheet = snap.sheet.as_ref()?;
    let p = palette(view);
    fill(view.bounds(), &rgb(p.shell, 0.92));
    let card = sheet_card(snap);
    rounded(card, 10.0, &rgb(p.lcd, 1.0));
    let danger = rgb(p.danger, 1.0);
    stroke_rounded(card, 10.0, &danger, 1.5);
    let (x, w) = (card.origin.x + 18.0, card.size.width - 36.0);
    let mut y = card.origin.y + 16.0;
    text(&sheet.question, x, y, &system_font(15.0, true), &danger, w);
    y += 22.0;
    text(sheet.detail, x, y, &system_font(12.0, false), &rgb(p.ink, 1.0), w);
    y += 24.0;
    let secondary = rgb(p.ink_secondary, 1.0);
    for name in sheet.names.iter().chain(sheet.more.iter()) {
        text(name, x + 8.0, y, &system_font(12.0, false), &secondary, w - 8.0);
        y += 18.0;
    }
    Some(())
}

/// Where the sheet's card sits; its buttons go along the bottom 44 points.
pub fn sheet_card(snap: &Snap) -> NSRect {
    let lines = snap.sheet.as_ref().map_or(0, |s| s.names.len() + s.more.iter().count());
    let h = 16.0 + 22.0 + 24.0 + lines as f64 * 18.0 + 12.0 + 44.0;
    rect(24.0, 40.0, WIDTH - 48.0, h)
}

define_class!(
    /// The whole popover background: shell, LCD panel, kitten, status and footer label.
    #[unsafe(super(NSView, NSResponder, objc2::runtime::NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "KatBoard"]
    pub struct Board;

    impl Board {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            with_snap(|s| draw_board(self, s));
        }
    }
);

define_class!(
    /// The rows, inside a scroll view. Clicking the checkbox column toggles a row; elsewhere moves the cursor.
    #[unsafe(super(NSView, NSResponder, objc2::runtime::NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "KatRows"]
    pub struct Rows;

    impl Rows {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            with_snap(|s| draw_rows(self, s));
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            let at = self.convertPoint_fromView(event.locationInWindow(), None);
            let index = (at.y / ROW_H).floor();
            if index < 0.0 {
                return;
            }
            let Some(pid) = with_snap(|s| s.rows.get(index as usize).map(|r| r.pid)).flatten() else { return };
            super::row_clicked(pid, at.x < CHECK_W || event.clickCount() == 2);
        }
    }
);

define_class!(
    /// Covers the popover while a force quit or kill waits for an answer, and swallows clicks under it.
    #[unsafe(super(NSView, NSResponder, objc2::runtime::NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "KatSheet"]
    pub struct Sheet;

    impl Sheet {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            with_snap(|s| draw_sheet(self, s));
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _event: &NSEvent) {}
    }
);

macro_rules! view_new {
    ($t:ty) => {
        impl $t {
            pub fn new(mtm: MainThreadMarker, frame: NSRect) -> Retained<Self> {
                unsafe { msg_send![Self::alloc(mtm), initWithFrame: frame] }
            }
        }
    };
}
view_new!(Board);
view_new!(Rows);
view_new!(Sheet);
view_new!(Backdrop);

define_class!(
    /// Sits behind the popover's content, inside its frame view, so the arrow and the edge around the
    /// content are ginger too instead of the system's grey material.
    #[unsafe(super(NSView, NSResponder, objc2::runtime::NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "KatBackdrop"]
    pub struct Backdrop;

    impl Backdrop {
        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            fill(self.bounds(), &rgb(palette(self).shell, 1.0));
        }
    }
);

/// The menu bar icon: a pixel cat head, drawn as a template image so it follows the menu bar's colour.
pub fn status_image() -> Retained<NSImage> {
    const CAT: [&str; 8] = [
        "X.......X",
        "XX.....XX",
        "XXXXXXXXX",
        "XX.XXX.XX",
        "XX.XXX.XX",
        "XXXX.XXXX",
        "XXXXXXXXX",
        ".XXXXXXX.",
    ];
    const PX: f64 = 2.0;
    let size = NSSize::new(9.0 * PX, 8.0 * PX);
    let image = NSImage::initWithSize(NSImage::alloc(), size);
    #[allow(deprecated)]
    image.lockFocus();
    let black = NSColor::blackColor();
    for (row, line) in CAT.iter().enumerate() {
        for (col, c) in line.bytes().enumerate() {
            if c == b'X' {
                // Image coordinates start at the bottom.
                fill(rect(col as f64 * PX, size.height - (row as f64 + 1.0) * PX, PX, PX), &black);
            }
        }
    }
    #[allow(deprecated)]
    image.unlockFocus();
    image.setTemplate(true);
    image.setAccessibilityDescription(Some(&NSString::from_str("kat")));
    image
}
