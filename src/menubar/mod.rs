//! `kat ui`: kat in the menu bar. AppKit lives here and in `draw`; `view` is pure.
//!
//! Every control calls a `Model` action and then `render`. Nothing here calls `apps::quit`,
//! `apps::force_quit` or `ports::kill`: quitting goes through `Model::request` and `Model::confirm_yes`,
//! which take their targets from `pick_targets`.

mod draw;
pub mod view;

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::fs::File;
use std::os::fd::AsRawFd;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Instant;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject, Sel};
use objc2::{define_class, msg_send, sel, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSAccessibility, NSAutoresizingMaskOptions, NSWindowOrderingMode, NSAccessibilityElement, NSAccessibilityListRole, NSAccessibilityStaticTextRole, NSApplication, NSApplicationActivationPolicy, NSButton, NSControl, NSControlStateValueOff, NSControlStateValueOn,
    NSControlTextEditingDelegate, NSEventMask, NSEventModifierFlags, NSEventType, NSImage, NSMenu, NSMenuItem, NSPopover,
    NSPopoverBehavior, NSPopoverDelegate, NSScreen, NSScrollView, NSSearchField, NSSearchFieldDelegate, NSSegmentSwitchTracking,
    NSSegmentedControl, NSStatusBar, NSStatusItem, NSSwitch, NSTextFieldDelegate, NSTextView,
    NSViewController, NSWorkspace,
};
use objc2_foundation::{
    NSArray, NSDistributedNotificationCenter, NSNotification, NSPoint, NSRect, NSRectEdge, NSSize, NSString, NSTimer,
};

use crate::model::{Model, Sort, Tab};
use crate::{apps, config};
use draw::{Board, Rows, Sheet, WIDTH};
use view::{Footer, Header, Row};

const OPEN_NOTIFICATION: &str = "dev.pboy.kat.open";
/// The timer's period. Idle redraws happen every third tick; a closed popover only checks pending quits.
const TICK_SECS: f64 = 0.08;

/// What the views draw: worked out from `Model` once per change, read by every `drawRect:`.
pub struct Snap {
    pub tab: Tab,
    pub header: Header,
    pub rows: Vec<Row>,
    pub footer: Footer,
    pub sheet: Option<view::Sheet>,
    pub list_h: f64,
    pub icons: HashMap<String, Retained<NSImage>>,
}

struct Views {
    status_item: Retained<NSStatusItem>,
    popover: Retained<NSPopover>,
    board: Retained<Board>,
    scroll: Retained<NSScrollView>,
    rows: Retained<Rows>,
    tabs: Retained<NSSegmentedControl>,
    search: Retained<NSSearchField>,
    switch: Retained<NSSwitch>,
    force: Retained<NSButton>,
    primary: Retained<NSButton>,
    sheet: Retained<Sheet>,
    sheet_cancel: Retained<NSButton>,
    sheet_action: Retained<NSButton>,
    menu: Retained<NSMenu>,
    controller: Retained<Controller>,
}

thread_local! {
    static MODEL: RefCell<Option<Model>> = const { RefCell::new(None) };
    static SNAP: RefCell<Option<Snap>> = const { RefCell::new(None) };
    static VIEWS: OnceCell<Views> = const { OnceCell::new() };
    static TICKS: RefCell<u64> = const { RefCell::new(0) };
    /// Set by the arrow keys, so only they scroll the list to the cursor. Other redraws leave the scroll alone.
    static SCROLL_TO_CURSOR: Cell<bool> = const { Cell::new(false) };
    static CLOSED_AT: RefCell<Option<Instant>> = const { RefCell::new(None) };
}

/// Runs `f` on the model. Skips (returns None) if the model is busy, which only happens if AppKit
/// calls back into us in the middle of an action.
fn with_model<R>(f: impl FnOnce(&mut Model) -> R) -> Option<R> {
    MODEL.with(|m| m.try_borrow_mut().ok()?.as_mut().map(f))
}

pub fn with_snap<R>(f: impl FnOnce(&Snap) -> R) -> Option<R> {
    SNAP.with(|s| s.try_borrow().ok()?.as_ref().map(f))
}

fn with_views<R>(f: impl FnOnce(&Views) -> R) -> Option<R> {
    VIEWS.with(|v| v.get().map(f))
}

fn ns(s: &str) -> Retained<NSString> {
    NSString::from_str(s)
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}

/// The tallest the list may grow before it scrolls: 70% of the screen, less the rest of the popover.
fn max_list_h(mtm: MainThreadMarker) -> f64 {
    let screen = NSScreen::mainScreen(mtm).map_or(800.0, |s| s.visibleFrame().size.height);
    (screen * 0.7 - draw::board_height(0.0)).max(draw::ROW_H * 3.0)
}

/// Rebuilds the snapshot from the model, then brings every control and view up to date.
fn render() {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let now = Instant::now();
    let Some((tab, header, rows, footer, sheet, filter)) = with_model(|m| {
        (m.tab, view::header(m, now), view::rows(m, now), view::footer(m), view::sheet(m), m.filter.clone())
    }) else {
        return;
    };
    let list_h = (rows.len().max(2) as f64 * draw::ROW_H).min(max_list_h(mtm));
    // Icons load once per bundle path and stay cached.
    let mut icons = SNAP.with(|s| s.borrow_mut().take().map(|s| s.icons).unwrap_or_default());
    for path in rows.iter().filter_map(|r| r.icon_path.as_ref()) {
        if !icons.contains_key(path) {
            icons.insert(path.clone(), NSWorkspace::sharedWorkspace().iconForFile(&ns(path)));
        }
    }
    let cursor = rows.iter().position(|r| r.cursor);
    let rows_len = rows.len();
    let has_sheet = sheet.is_some();
    SNAP.with(|s| {
        *s.borrow_mut() = Some(Snap { tab, header: header.clone(), rows, footer: footer.clone(), sheet, list_h, icons })
    });

    with_views(|v| {
        let height = draw::board_height(list_h);
        v.popover.setContentSize(NSSize::new(WIDTH, height));
        v.board.setFrameSize(NSSize::new(WIDTH, height));
        v.sheet.setFrameSize(NSSize::new(WIDTH, height));

        v.tabs.setSelectedSegment(if tab == Tab::Apps { 0 } else { 1 });
        v.tabs.setLabel_forSegment(&ns(&format!("Apps {}", header.apps)), 0);
        v.tabs.setLabel_forSegment(&ns(&format!("Ports {}", header.ports)), 1);

        v.search.setPlaceholderString(Some(&ns(footer.filter_placeholder)));
        if v.search.stringValue().to_string() != filter {
            v.search.setStringValue(&ns(&filter));
        }

        v.scroll.setFrame(rect(draw::INSET, draw::list_top(), WIDTH - 2.0 * draw::INSET, list_h));
        let doc_h = (rows_len as f64 * draw::ROW_H).max(list_h);
        v.rows.setFrameSize(NSSize::new(WIDTH - 2.0 * draw::INSET, doc_h));
        if let Some(i) = cursor.filter(|_| SCROLL_TO_CURSOR.with(|f| f.replace(false))) {
            v.rows.scrollRectToVisible(rect(0.0, i as f64 * draw::ROW_H, 10.0, draw::ROW_H));
        }

        let fy = draw::footer_top(list_h);
        v.switch.setFrameOrigin(NSPoint::new(12.0, fy + 14.0));
        v.switch.setState(if footer.switch_on { NSControlStateValueOn } else { NSControlStateValueOff });
        v.switch.setAccessibilityLabel(Some(&ns(&format!("Show {} ({})", footer.switch_label, footer.switch_count))));
        v.force.setTitle(&ns(footer.force_title));
        v.force.setContentTintColor(Some(&draw::rgb(draw::palette(&v.board).danger, 1.0)));
        v.force.setEnabled(footer.enabled);
        v.force.setFrame(rect(WIDTH - 12.0 - 96.0 - 8.0 - 104.0, fy + 12.0, 104.0, 28.0));
        v.primary.setTitle(&ns(&footer.primary_title));
        v.primary.setEnabled(footer.enabled);
        v.primary.setFrame(rect(WIDTH - 12.0 - 96.0, fy + 12.0, 96.0, 28.0));

        v.sheet.setHidden(!has_sheet);
        if has_sheet {
            let card = with_snap(draw::sheet_card).unwrap_or_default();
            let by = card.origin.y + card.size.height - 40.0;
            let right = card.origin.x + card.size.width - 16.0;
            v.sheet_action.setFrame(rect(right - 110.0, by, 110.0, 28.0));
            v.sheet_cancel.setFrame(rect(right - 110.0 - 8.0 - 90.0, by, 90.0, 28.0));
            v.sheet_action.setTitle(&ns(with_snap(|s| s.sheet.as_ref().map_or("", |s| s.action)).unwrap_or("")));
            if let Some(w) = v.sheet.window() {
                w.makeFirstResponder(Some(&v.sheet_cancel));
            }
        }

        describe_rows(v);
        paint_frame(v, mtm);
        v.board.setNeedsDisplay(true);
        v.rows.setNeedsDisplay(true);
        v.sheet.setNeedsDisplay(true);
    });
}

/// The rows are drawn, not real controls, so give VoiceOver one element per row with its label.
fn describe_rows(v: &Views) {
    let Some(window) = v.rows.window() else { return };
    let labels = with_snap(|s| s.rows.iter().map(Row::accessibility_label).collect::<Vec<_>>()).unwrap_or_default();
    let width = v.rows.bounds().size.width;
    let parent: &AnyObject = v.rows.as_ref();
    let elements: Vec<Retained<AnyObject>> = labels
        .iter()
        .enumerate()
        .map(|(i, label)| {
            let local = rect(0.0, i as f64 * draw::ROW_H, width, draw::ROW_H);
            let frame = window.convertRectToScreen(v.rows.convertRect_toView(local, None));
            unsafe {
                NSAccessibilityElement::accessibilityElementWithRole_frame_label_parent(
                    NSAccessibilityStaticTextRole,
                    frame,
                    Some(&ns(label)),
                    Some(parent),
                )
            }
        })
        .collect();
    let array = NSArray::from_retained_slice(&elements);
    unsafe {
        v.rows.setAccessibilityRole(Some(NSAccessibilityListRole));
        v.rows.setAccessibilityChildren(Some(&array));
    }
}

/// A click on a row: `toggle` for the checkbox column or a double click, else it only moves the cursor.
pub fn row_clicked(pid: i32, toggle: bool) {
    with_model(|m| {
        if toggle {
            m.toggle_pid(pid);
        } else {
            m.set_cursor_pid(pid);
        }
    });
    render();
}

fn show_popover() {
    with_model(|m| {
        // Picks up edits to ~/.config/kat/exclude.
        let (excluded, warning) = config::load();
        m.excluded = excluded;
        m.refresh();
        if let Some(w) = warning {
            m.set_toast(w);
        }
    });
    render();
    with_views(|v| {
        let Some(mtm) = MainThreadMarker::new() else { return };
        let Some(button) = v.status_item.button(mtm) else { return };
        v.popover.showRelativeToRect_ofView_preferredEdge(button.bounds(), &button, NSRectEdge::MinY);
        #[allow(deprecated)]
        NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
        if let Some(w) = v.search.window() {
            w.makeFirstResponder(Some(&v.search));
        }
        paint_frame(v, mtm);
    });
}

/// NSPopover draws its arrow and a thin edge around the content in the system material, outside our
/// views. Putting a ginger `Backdrop` at the back of the popover's frame view colours those too.
fn paint_frame(v: &Views, mtm: MainThreadMarker) {
    let Some(content) = v.board.window().and_then(|w| w.contentView()) else { return };
    let Some(frame) = (unsafe { content.superview() }) else { return };
    let ours = frame.subviews().iter().any(|s| s.isKindOfClass(<draw::Backdrop as objc2::ClassType>::class()));
    if ours {
        return;
    }
    // Far larger than the popover: switching tabs resizes the popover, sometimes after we've drawn,
    // and a backdrop sized to the old frame left a grey strip. The frame view clips it to the popover's shape.
    let backdrop = draw::Backdrop::new(mtm, rect(-2000.0, -2000.0, 6000.0, 6000.0));
    backdrop.setAutoresizingMask(
        NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
    );
    frame.addSubview_positioned_relativeTo(&backdrop, NSWindowOrderingMode::Below, None);
}

fn update_menu(v: &Views) {
    let Some((sort, bg, locked)) = with_model(|m| (m.sort, m.show_bg, m.show_locked)) else { return };
    let state = |on: bool| if on { NSControlStateValueOn } else { NSControlStateValueOff };
    for item in v.menu.itemArray().iter() {
        let Some(action) = item.action() else { continue };
        if action == sel!(sortMemory:) {
            item.setState(state(sort == Sort::Memory));
        } else if action == sel!(sortName:) {
            item.setState(state(sort == Sort::Name));
        } else if action == sel!(toggleBackground:) {
            item.setState(state(bg));
        } else if action == sel!(toggleLocked:) {
            item.setState(state(locked));
        }
    }
}

fn open_exclusions() {
    let Some(path) = config::path() else { return };
    if !path.exists() {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(
            &path,
            "# Bundle IDs kat never quits, one per line. Finder is always protected.\n# com.example.app\n",
        );
    }
    let _ = Command::new("open").arg("-t").arg(&path).spawn();
}

define_class!(
    /// Target of every control, menu item, the timer and the "open" notification.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "KatController"]
    struct Controller;

    impl Controller {
        #[unsafe(method(statusClicked:))]
        fn status_clicked(&self, _sender: Option<&AnyObject>) {
            let right = NSApplication::sharedApplication(self.mtm()).currentEvent().is_some_and(|e| {
                e.r#type() == NSEventType::RightMouseUp || e.modifierFlags().contains(NSEventModifierFlags::Control)
            });
            let Some(shown) = with_views(|v| v.popover.isShown()) else { return };
            if right {
                with_views(|v| {
                    unsafe { v.popover.performClose(None) };
                    update_menu(v);
                    #[allow(deprecated)]
                    v.status_item.popUpStatusItemMenu(&v.menu);
                });
            } else if shown {
                with_views(|v| unsafe { v.popover.performClose(None) });
            } else if !just_closed() {
                show_popover();
            }
        }

        #[unsafe(method(tabChanged:))]
        fn tab_changed(&self, sender: &NSSegmentedControl) {
            let tab = if sender.selectedSegment() == 1 { Tab::Ports } else { Tab::Apps };
            with_model(|m| m.set_tab(tab));
            render();
        }

        #[unsafe(method(filterChanged:))]
        fn filter_changed(&self, sender: &NSSearchField) {
            let text = sender.stringValue().to_string();
            with_model(|m| m.set_filter(&text));
            render();
        }

        #[unsafe(method(switchChanged:))]
        fn switch_changed(&self, _sender: Option<&AnyObject>) {
            with_model(|m| m.toggle_hidden());
            render();
        }

        #[unsafe(method(quit:))]
        fn quit(&self, _sender: Option<&AnyObject>) {
            with_model(|m| m.request(false));
            render();
        }

        #[unsafe(method(force:))]
        fn force(&self, _sender: Option<&AnyObject>) {
            with_model(|m| m.request(true));
            render();
        }

        #[unsafe(method(confirmYes:))]
        fn confirm_yes(&self, _sender: Option<&AnyObject>) {
            with_model(|m| m.confirm_yes());
            render();
        }

        #[unsafe(method(confirmNo:))]
        fn confirm_no(&self, _sender: Option<&AnyObject>) {
            with_model(|m| m.confirm_no());
            render();
        }

        #[unsafe(method(refresh:))]
        fn refresh(&self, _sender: Option<&AnyObject>) {
            with_model(|m| m.refresh_with_toast());
            render();
        }

        #[unsafe(method(sortMemory:))]
        fn sort_memory(&self, _sender: Option<&AnyObject>) {
            with_model(|m| m.set_sort(Sort::Memory));
            render();
        }

        #[unsafe(method(sortName:))]
        fn sort_name(&self, _sender: Option<&AnyObject>) {
            with_model(|m| m.set_sort(Sort::Name));
            render();
        }

        #[unsafe(method(toggleBackground:))]
        fn toggle_background(&self, _sender: Option<&AnyObject>) {
            with_model(|m| m.toggle_background());
            render();
        }

        #[unsafe(method(toggleLocked:))]
        fn toggle_locked(&self, _sender: Option<&AnyObject>) {
            with_model(|m| m.toggle_locked());
            render();
        }

        #[unsafe(method(openTerminal:))]
        fn open_terminal(&self, _sender: Option<&AnyObject>) {
            if let Ok(exe) = std::env::current_exe() {
                let _ = Command::new("open").arg("-a").arg("Terminal").arg(exe).spawn();
            }
        }

        #[unsafe(method(editExclusions:))]
        fn edit_exclusions(&self, _sender: Option<&AnyObject>) {
            open_exclusions();
        }

        #[unsafe(method(quitKat:))]
        fn quit_kat(&self, _sender: Option<&AnyObject>) {
            NSApplication::sharedApplication(self.mtm()).terminate(None);
        }

        #[unsafe(method(openFromOther:))]
        fn open_from_other(&self, _note: &NSNotification) {
            if with_views(|v| !v.popover.isShown()).unwrap_or(false) {
                show_popover();
            }
        }

        #[unsafe(method(tick:))]
        fn tick(&self, _timer: &NSTimer) {
            let n = TICKS.with(|t| {
                *t.borrow_mut() += 1;
                *t.borrow()
            });
            let shown = with_views(|v| v.popover.isShown()).unwrap_or(false);
            let Some((quitting, animating)) = with_model(|m| (m.quitting(), m.animating())) else { return };
            let due = if shown {
                animating || n.is_multiple_of(3)
            } else {
                // Closed: only settle pending quits, about once a second, so the status is right on reopen.
                quitting && n.is_multiple_of(12)
            };
            if due {
                with_model(|m| m.tick());
                if shown {
                    render();
                }
            }
        }
    }

    unsafe impl NSObjectProtocol for Controller {}

    unsafe impl NSControlTextEditingDelegate for Controller {
        /// Arrow keys move the cursor and Return quits or stops while typing in the filter.
        #[unsafe(method(control:textView:doCommandBySelector:))]
        fn do_command(&self, _control: &NSControl, _view: &NSTextView, command: Sel) -> bool {
            let handled = with_model(|m| {
                let items = m.items();
                let at = m.pick().list.selected().unwrap_or(0);
                if command == sel!(moveUp:) {
                    if let Some(i) = items.get(at.saturating_sub(1)) {
                        m.set_cursor_pid(i.pid);
                    }
                } else if command == sel!(moveDown:) {
                    if let Some(i) = items.get((at + 1).min(items.len().saturating_sub(1))) {
                        m.set_cursor_pid(i.pid);
                    }
                } else if command == sel!(insertNewline:) {
                    m.request(false);
                } else if command == sel!(cancelOperation:) && !m.filter.is_empty() {
                    m.set_filter("");
                } else {
                    return false;
                }
                true
            })
            .unwrap_or(false);
            if handled {
                SCROLL_TO_CURSOR.with(|f| f.set(true));
                render();
            }
            handled
        }
    }

    unsafe impl NSTextFieldDelegate for Controller {}
    unsafe impl NSSearchFieldDelegate for Controller {}

    unsafe impl NSPopoverDelegate for Controller {
        #[unsafe(method(popoverDidClose:))]
        fn popover_did_close(&self, _note: &NSNotification) {
            CLOSED_AT.with(|c| *c.borrow_mut() = Some(Instant::now()));
            // Esc or a click outside leaves no half-answered sheet behind.
            with_model(|m| m.confirm_no());
        }
    }
);

impl Controller {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        unsafe { msg_send![Self::alloc(mtm), init] }
    }
}

/// A transient popover closes on the mouse-down that lands on the status item, before our action runs
/// on mouse-up. Without this check, that click would close it and then open it again.
fn just_closed() -> bool {
    CLOSED_AT.with(|c| c.borrow().is_some_and(|t| t.elapsed().as_millis() < 300))
}

fn button(title: &str, controller: &Controller, action: Sel, mtm: MainThreadMarker) -> Retained<NSButton> {
    unsafe { NSButton::buttonWithTitle_target_action(&ns(title), Some(controller), Some(action), mtm) }
}

fn menu_item(title: &str, action: Sel, controller: &Controller, mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    let item =
        unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(mtm), &ns(title), Some(action), &ns("")) };
    unsafe { item.setTarget(Some(controller)) };
    item
}

fn build(mtm: MainThreadMarker) -> Views {
    let controller = Controller::new(mtm);
    let target: &AnyObject = controller.as_ref();
    let height = draw::board_height(draw::ROW_H * 2.0);

    let board = Board::new(mtm, rect(0.0, 0.0, WIDTH, height));

    // Header: tabs and refresh, right of the kitten's window.
    let labels = NSArray::from_retained_slice(&[ns("Apps"), ns("Ports")]);
    let tabs = unsafe {
        NSSegmentedControl::segmentedControlWithLabels_trackingMode_target_action(
            &labels,
            NSSegmentSwitchTracking::SelectOne,
            Some(target),
            Some(sel!(tabChanged:)),
            mtm,
        )
    };
    tabs.setFrame(rect(232.0, 14.0, 156.0, 24.0));
    board.addSubview(&tabs);
    let refresh = button("↻", &controller, sel!(refresh:), mtm);
    refresh.setFrame(rect(352.0, 48.0, 36.0, 28.0));
    refresh.setToolTip(Some(&ns("Refresh")));
    refresh.setAccessibilityLabel(Some(&ns("Refresh")));
    board.addSubview(&refresh);

    // The LCD body: filter and rows.
    let search = NSSearchField::initWithFrame(NSSearchField::alloc(mtm), rect(14.0, draw::HEADER_H + 8.0, WIDTH - 28.0, 24.0));
    unsafe {
        search.setTarget(Some(target));
        search.setAction(Some(sel!(filterChanged:)));
    }
    search.setSendsSearchStringImmediately(true);
    // Weak: the controller lives in VIEWS for the life of the app.
    unsafe { search.setDelegate(Some(ProtocolObject::from_ref(&*controller))) };
    board.addSubview(&search);

    let scroll = NSScrollView::initWithFrame(NSScrollView::alloc(mtm), rect(draw::INSET, draw::list_top(), WIDTH - 12.0, 60.0));
    scroll.setDrawsBackground(false);
    scroll.setHasVerticalScroller(true);
    scroll.setAutohidesScrollers(true);
    let rows = Rows::new(mtm, rect(0.0, 0.0, WIDTH - 12.0, 60.0));
    scroll.setDocumentView(Some(&rows));
    board.addSubview(&scroll);

    // Footer: the switch, Force Quit… and the primary button.
    let switch = NSSwitch::initWithFrame(NSSwitch::alloc(mtm), rect(12.0, 0.0, 40.0, 22.0));
    unsafe {
        switch.setTarget(Some(target));
        switch.setAction(Some(sel!(switchChanged:)));
    }
    board.addSubview(&switch);
    let force = button("Force Quit…", &controller, sel!(force:), mtm);
    board.addSubview(&force);
    let primary = button("Quit", &controller, sel!(quit:), mtm);
    primary.setKeyEquivalent(&ns("\r"));
    board.addSubview(&primary);

    // The force quit / kill sheet, hidden until `confirm` opens.
    let sheet = Sheet::new(mtm, rect(0.0, 0.0, WIDTH, height));
    sheet.setHidden(true);
    let sheet_cancel = button("Cancel", &controller, sel!(confirmNo:), mtm);
    sheet_cancel.setKeyEquivalent(&ns("\u{1b}"));
    sheet.addSubview(&sheet_cancel);
    let sheet_action = button("Force Quit", &controller, sel!(confirmYes:), mtm);
    sheet.addSubview(&sheet_action);
    board.addSubview(&sheet);

    // The LCD's olive ink instead of the stock blue accent. Danger colours follow the appearance in `render`.
    let ink = draw::rgb(view::Palette::LIGHT.ink, 1.0);
    primary.setBezelColor(Some(&ink));
    tabs.setSelectedSegmentBezelColor(Some(&ink));
    sheet_action.setBezelColor(Some(&draw::rgb(view::Palette::LIGHT.danger, 1.0)));

    let vc = NSViewController::new(mtm);
    vc.setView(&board);
    let popover = NSPopover::new(mtm);
    popover.setContentViewController(Some(&vc));
    popover.setBehavior(NSPopoverBehavior::Transient);
    popover.setDelegate(Some(ProtocolObject::from_ref(&*controller)));
    popover.setAnimates(false);
    popover.setContentSize(NSSize::new(WIDTH, height));

    // The status item: left click toggles the popover, right click (or control-click) shows the menu.
    let status_item = NSStatusBar::systemStatusBar().statusItemWithLength(-1.0);
    if let Some(b) = status_item.button(mtm) {
        b.setImage(Some(&draw::status_image()));
        unsafe {
            b.setTarget(Some(target));
            b.setAction(Some(sel!(statusClicked:)));
        }
        b.sendActionOn(NSEventMask::LeftMouseUp | NSEventMask::RightMouseUp);
        b.setAccessibilityLabel(Some(&ns("kat")));
    }

    let menu = NSMenu::new(mtm);
    let items: [Option<(&str, Sel)>; 11] = [
        Some(("Open kat in Terminal", sel!(openTerminal:))),
        Some(("Refresh", sel!(refresh:))),
        None,
        Some(("Sort by Memory", sel!(sortMemory:))),
        Some(("Sort by Name", sel!(sortName:))),
        None,
        Some(("Show Background Apps", sel!(toggleBackground:))),
        Some(("Show Locked Ports", sel!(toggleLocked:))),
        Some(("Edit Exclusions…", sel!(editExclusions:))),
        None,
        Some(("Quit kat", sel!(quitKat:))),
    ];
    for item in items {
        match item {
            Some((title, action)) => menu.addItem(&menu_item(title, action, &controller, mtm)),
            None => menu.addItem(&NSMenuItem::separatorItem(mtm)),
        }
    }

    Views {
        status_item,
        popover,
        board,
        scroll,
        rows,
        tabs,
        search,
        switch,
        force,
        primary,
        sheet,
        sheet_cancel,
        sheet_action,
        menu,
        controller,
    }
}

fn cache_dir() -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("HOME")?).join("Library/Caches/kat");
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

/// Takes the single-instance lock. None if another `kat ui` holds it.
fn lock() -> Option<File> {
    let file = File::create(cache_dir()?.join("ui.lock")).ok()?;
    let ok = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0;
    ok.then_some(file)
}

/// Tells the running `kat ui` to open its popover.
fn notify_running() {
    let center = NSDistributedNotificationCenter::defaultCenter();
    unsafe { center.postNotificationName_object_userInfo_deliverImmediately(&ns(OPEN_NOTIFICATION), None, None, true) };
}

/// `kat ui`: detaches unless `foreground`, then runs the menu bar app until Quit kat.
pub fn run(foreground: bool) -> std::io::Result<()> {
    let Some(lock_file) = lock() else {
        notify_running();
        println!("kat is already in the menu bar.");
        return Ok(());
    };
    if !foreground {
        // Hand the lock to a detached child, so closing this terminal doesn't close the menu bar app.
        drop(lock_file);
        let mut cmd = Command::new(std::env::current_exe()?);
        cmd.args(["ui", "--foreground"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        unsafe {
            cmd.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }
        cmd.spawn()?;
        println!("kat is in the menu bar. Right-click the cat for options.");
        return Ok(());
    }
    // Held for the life of the process.
    let _lock = lock_file;

    let Some(mtm) = MainThreadMarker::new() else {
        return Err(std::io::Error::other("kat ui must run on the main thread"));
    };
    apps::PUMP.store(false, std::sync::atomic::Ordering::Relaxed);

    let (excluded, warning) = config::load();
    // Nothing launched us from a terminal, so there's no "this terminal" to protect.
    let mut m = Model::new(excluded, -1);
    if let Some(w) = warning {
        m.set_toast(w);
    }
    MODEL.with(|cell| *cell.borrow_mut() = Some(m));

    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    let views = build(mtm);
    let controller = views.controller.clone();
    VIEWS.with(|v| {
        let _ = v.set(views);
    });

    unsafe {
        NSDistributedNotificationCenter::defaultCenter().addObserver_selector_name_object(
            &controller,
            sel!(openFromOther:),
            Some(&ns(OPEN_NOTIFICATION)),
            None,
        );
        NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(
            TICK_SECS,
            &controller,
            sel!(tick:),
            None,
            true,
        );
    }
    app.run();
    Ok(())
}
