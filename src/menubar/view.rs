//! What the menu bar popover shows, worked out from `Model` with no AppKit, so it can be unit tested.
//! The drawing code only reads these structs.

use std::collections::HashSet;
use std::time::Instant;

use crate::apps::Kind;
use crate::kitten::{self, Pose};
use crate::model::{is_excluded, visible, Model, Tab};
use crate::ports;
use crate::ui::fmt_bytes;

pub const SEGMENTS: u8 = 10;
pub const SHEET_NAMES: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgb(pub u8, pub u8, pub u8);

/// Colour tokens from the direction contract (`.impeccable/surfaces/kat-ui-menubar.md`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub shell: Rgb,
    pub shell_text: Rgb,
    pub lcd: Rgb,
    pub ink: Rgb,
    pub ink_secondary: Rgb,
    pub danger: Rgb,
}

impl Palette {
    pub const LIGHT: Palette = Palette {
        shell: Rgb(0xE9, 0x82, 0x3A),
        shell_text: Rgb(0x2A, 0x16, 0x08),
        lcd: Rgb(0xDC, 0xE3, 0xC8),
        ink: Rgb(0x23, 0x2A, 0x1C),
        ink_secondary: Rgb(0x4A, 0x55, 0x38),
        danger: Rgb(0xB3, 0x26, 0x1E),
    };
    pub const DARK: Palette = Palette {
        shell: Rgb(0x7A, 0x3A, 0x14),
        shell_text: Rgb(0xFF, 0xE9, 0xD6),
        lcd: Rgb(0x26, 0x30, 0x22),
        ink: Rgb(0xD6, 0xE4, 0xB4),
        ink_secondary: Rgb(0x9D, 0xAA, 0x84),
        danger: Rgb(0xFF, 0x8A, 0x80),
    };

    pub fn for_dark(dark: bool) -> Palette {
        if dark { Palette::DARK } else { Palette::LIGHT }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Header {
    pub apps: usize,
    pub ports: usize,
    pub status: String,
    pub pose: Pose,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub pid: i32,
    /// `:3000` on Ports, None on Apps.
    pub port: Option<u16>,
    pub name: String,
    /// Badge or project path, shown dim after the name.
    pub detail: String,
    /// Memory on Apps, pid on Ports.
    pub figure: String,
    /// Filled memory segments, 0 to `SEGMENTS`. Always 0 on Ports.
    pub segments: u8,
    pub icon_path: Option<String>,
    pub locked: bool,
    pub selected: bool,
    pub cursor: bool,
    pub pending: bool,
    /// How far the row has turned to dust, 0 to 1. None while alive; Some(1.0) once settled.
    pub dust: Option<f32>,
}

impl Row {
    /// What VoiceOver reads for the row.
    pub fn accessibility_label(&self) -> String {
        let mut parts = vec![match self.port {
            Some(p) => format!("port {p}, {}", self.name),
            None => self.name.clone(),
        }];
        if !self.figure.is_empty() {
            parts.push(self.figure.clone());
        }
        if !self.detail.is_empty() {
            parts.push(self.detail.clone());
        }
        if self.locked {
            parts.push("locked".into());
        } else if self.selected {
            parts.push("selected".into());
        }
        parts.join(", ")
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Footer {
    pub switch_label: &'static str,
    pub switch_on: bool,
    /// Background apps or locked ports the filter lets through, shown or not.
    pub switch_count: usize,
    pub force_title: &'static str,
    pub primary_title: String,
    pub enabled: bool,
    pub filter_placeholder: &'static str,
    pub empty_text: &'static str,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    pub question: String,
    pub detail: &'static str,
    pub names: Vec<String>,
    pub more: Option<String>,
    pub action: &'static str,
}

pub fn pose(m: &Model, now: Instant) -> Pose {
    let since = |t: Option<Instant>| t.map(|t| now.saturating_duration_since(t));
    kitten::pose(now.saturating_duration_since(m.born), since(m.swat_at), since(m.happy_at), m.quitting())
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// A toast worth showing: problems ("still open", "Couldn't quit", a bad exclude file). Confirmations
/// like "✓ Quitting Slack" and "↻ 12 apps" are left out, since the status line already says as much.
fn warning(m: &Model) -> Option<String> {
    let (msg, _) = m.toast.as_ref()?;
    (!msg.starts_with('✓') && !msg.starts_with('↻')).then(|| msg.replace(", try ⇧Q", ", try Kill…"))
}

pub fn status(m: &Model) -> String {
    if let Some(w) = warning(m) {
        return w;
    }
    // Something pending wins, on the current tab first.
    let pending_labels = |tab: Tab| -> Vec<String> {
        match tab {
            Tab::Apps => m
                .apps
                .iter()
                .filter(|a| m.app_pick.pending.contains_key(&a.pid))
                .map(|a| a.name.clone())
                .collect(),
            Tab::Ports => {
                let mut seen = HashSet::new();
                m.ports
                    .iter()
                    .filter(|p| m.port_pick.pending.contains_key(&p.pid) && seen.insert(p.pid))
                    .map(|p| format!(":{}", p.port))
                    .collect()
            }
        }
    };
    let other = if m.tab == Tab::Apps { Tab::Ports } else { Tab::Apps };
    for tab in [m.tab, other] {
        let labels = pending_labels(tab);
        if let Some(first) = labels.first() {
            let verb = if tab == Tab::Apps { "quitting" } else { "stopping" };
            let more = if labels.len() > 1 { format!(" +{}", labels.len() - 1) } else { String::new() };
            return format!("{verb} {first}{more}");
        }
    }
    match m.tab {
        Tab::Apps => {
            let shown = m.visible();
            let picked: Vec<_> = shown.iter().filter(|a| m.app_pick.selected.contains(&a.pid)).collect();
            if picked.is_empty() {
                let total: u64 = shown.iter().filter_map(|a| a.memory_bytes).sum();
                format!("{} · {}", plural(shown.len(), "app", "apps"), fmt_bytes(total))
            } else {
                format!("eyeing {}", fmt_bytes(picked.iter().filter_map(|a| a.memory_bytes).sum()))
            }
        }
        Tab::Ports => {
            let shown = m.visible_ports();
            let picked = shown.iter().filter(|p| m.port_pick.selected.contains(&p.pid)).count();
            if picked == 0 {
                plural(shown.len(), "port", "ports")
            } else {
                format!("eyeing {}", plural(picked, "port", "ports"))
            }
        }
    }
}

pub fn header(m: &Model, now: Instant) -> Header {
    Header { apps: m.visible().len(), ports: m.visible_ports().len(), status: status(m), pose: pose(m, now) }
}

fn app_badge(m: &Model, a: &crate::apps::App) -> &'static str {
    if m.app_pick.pending.contains_key(&a.pid) {
        "quitting…"
    } else if is_excluded(a, &m.excluded) {
        "excluded"
    } else if m.protected(a) {
        "system"
    } else {
        match a.kind {
            Kind::Regular => "",
            Kind::MenuBar => "menu bar",
            Kind::Helper => "helper",
        }
    }
}

fn dust(gone: Option<&Instant>, now: Instant) -> Option<f32> {
    gone.map(|t| (now.saturating_duration_since(*t).as_secs_f32() / kitten::PUFF_FOR.as_secs_f32()).min(1.0))
}

pub fn rows(m: &Model, now: Instant) -> Vec<Row> {
    let cursor = m.pick().list.selected();
    match m.tab {
        Tab::Apps => {
            let shown = m.visible();
            let max = shown.iter().filter_map(|a| a.memory_bytes).max().unwrap_or(1).max(1);
            shown
                .iter()
                .enumerate()
                .map(|(i, a)| {
                    let gone = m.app_pick.gone.get(&a.pid);
                    let mem = if gone.is_some() { None } else { a.memory_bytes };
                    Row {
                        pid: a.pid,
                        port: None,
                        name: a.name.clone(),
                        detail: app_badge(m, a).into(),
                        figure: mem.map(fmt_bytes).unwrap_or_default(),
                        // Round up, so any app using memory shows at least one segment.
                        segments: mem.map_or(0, |b| ((b * SEGMENTS as u64).div_ceil(max)).min(SEGMENTS as u64) as u8),
                        icon_path: Some(a.bundle_path.clone()).filter(|p| !p.is_empty()),
                        locked: m.protected(a),
                        selected: m.app_pick.selected.contains(&a.pid),
                        cursor: cursor == Some(i),
                        pending: m.app_pick.pending.contains_key(&a.pid),
                        dust: dust(gone, now),
                    }
                })
                .collect()
        }
        Tab::Ports => m
            .visible_ports()
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let protection = m.port_protection(p);
                let pending = m.port_pick.pending.contains_key(&p.pid);
                let detail = if pending {
                    "stopping…".to_string()
                } else {
                    protection.map(String::from).or_else(|| ports::project(p, &m.home)).unwrap_or_default()
                };
                Row {
                    pid: p.pid,
                    port: Some(p.port),
                    name: ports::name(p),
                    detail,
                    figure: p.pid.to_string(),
                    segments: 0,
                    icon_path: ports::app_path(p),
                    locked: protection.is_some(),
                    selected: m.port_pick.selected.contains(&p.pid),
                    cursor: cursor == Some(i),
                    pending,
                    dust: dust(m.port_pick.gone.get(&p.pid), now),
                }
            })
            .collect(),
    }
}

pub fn footer(m: &Model) -> Footer {
    let targets = m.targets().len();
    // The count only appears for ticked rows. With nothing ticked the button acts on the highlighted row,
    // like Enter in the TUI, and just says "Quit" / "Stop".
    let n = if m.pick().selected.is_empty() { 0 } else { targets };
    match m.tab {
        Tab::Apps => Footer {
            switch_label: "Background",
            switch_on: m.show_bg,
            switch_count: visible(&m.apps, true, &m.filter).len() - visible(&m.apps, false, &m.filter).len(),
            force_title: "Force Quit…",
            primary_title: if n == 0 { "Quit".into() } else { format!("Quit {n}") },
            enabled: targets > 0,
            filter_placeholder: "Filter apps",
            empty_text: "No apps match",
        },
        Tab::Ports => Footer {
            switch_label: "Locked",
            switch_on: m.show_locked,
            switch_count: m
                .ports
                .iter()
                .filter(|p| ports::matches(p, &m.filter, &m.home) && m.port_protection(p).is_some())
                .count(),
            force_title: "Kill…",
            primary_title: if n == 0 { "Stop".into() } else { format!("Stop {n}") },
            enabled: targets > 0,
            filter_placeholder: "Filter ports",
            empty_text: "No listening ports match",
        },
    }
}

pub fn sheet(m: &Model) -> Option<Sheet> {
    let (tab, targets) = m.confirm.as_ref()?;
    let n = targets.len();
    let (question, detail, action) = match tab {
        Tab::Apps => (format!("Force quit {}?", plural(n, "app", "apps")), "Unsaved work is lost.", "Force Quit"),
        Tab::Ports => (
            format!("Kill {}?", plural(n, "process", "processes")),
            if n == 1 { "It stops immediately." } else { "They stop immediately." },
            "Kill",
        ),
    };
    Some(Sheet {
        question,
        detail,
        names: targets.iter().take(SHEET_NAMES).map(|t| t.label.clone()).collect(),
        more: (n > SHEET_NAMES).then(|| format!("+{} more", n - SHEET_NAMES)),
        action,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::App;
    use crate::model::Item;
    use crate::ports::Port;

    const MB: u64 = 1024 * 1024;

    fn app(pid: i32, name: &str, bundle_id: &str, kind: Kind, mem: Option<u64>) -> App {
        App { name: name.into(), bundle_id: bundle_id.into(), pid, kind, memory_bytes: mem, bundle_path: String::new() }
    }

    fn apps_model() -> Model {
        let mut m = Model::new(vec!["com.apple.finder".into()], -1);
        m.apply_refresh(vec![
            app(1, "Slack", "com.tinyspeck.slackmacgap", Kind::Regular, Some(1000 * MB)),
            app(2, "Safari", "com.apple.Safari", Kind::Regular, Some(500 * MB)),
            app(3, "Finder", "com.apple.finder", Kind::Regular, Some(10 * MB)),
            app(5, "Spotify", "com.spotify.client", Kind::MenuBar, Some(64 * MB)),
            app(6, "loginwindow", "com.apple.loginwindow", Kind::MenuBar, Some(100 * MB)),
            app(7, "Mystery", "com.example.mystery", Kind::Regular, None),
        ]);
        m
    }

    fn port(port: u16, pid: i32, exe: &str) -> Port {
        Port { port, pid, uid: 502, exe: exe.into(), args: vec![], cwd: None }
    }

    fn ports_model() -> Model {
        let mut m = Model::new(vec![], -1);
        m.my_uid = 502;
        m.self_pid = 99;
        m.tab = Tab::Ports;
        m.apply_ports(vec![
            port(3000, 10, "/x/node"),
            port(5000, 11, "/System/Library/CoreServices/ControlCenter.app/Contents/MacOS/ControlCenter"),
            port(8000, 13, "/x/python3"),
            port(8001, 13, "/x/python3"),
        ]);
        m
    }

    #[test]
    fn segments_scale_to_the_largest_visible_row() {
        let m = apps_model();
        let r = rows(&m, Instant::now());
        let seg = |pid| r.iter().find(|r| r.pid == pid).unwrap().segments;
        assert_eq!(seg(1), 10);
        assert_eq!(seg(2), 5);
        assert_eq!(seg(3), 1, "any memory shows a segment");
        assert_eq!(seg(7), 0);
        assert!(r.iter().all(|r| r.pid != 5), "background apps hidden");
    }

    #[test]
    fn protected_rows_are_locked() {
        let m = apps_model();
        let r = rows(&m, Instant::now());
        let finder = r.iter().find(|r| r.pid == 3).unwrap();
        assert!(finder.locked && finder.detail == "excluded");
        assert!(!r.iter().find(|r| r.pid == 1).unwrap().locked);
    }

    #[test]
    fn primary_title_counts_only_gated_targets() {
        let mut m = apps_model();
        m.app_pick.selected = [1, 2, 3, 999999].into();
        let f = footer(&m);
        assert_eq!(f.primary_title, "Quit 2");
        assert!(f.enabled);
        m.app_pick.selected.clear();
        m.set_cursor_pid(3);
        let f = footer(&m);
        assert_eq!(f.primary_title, "Quit");
        assert!(!f.enabled, "Finder is protected, so there's nothing to quit");
        m.set_cursor_pid(1);
        let f = footer(&m);
        assert_eq!(f.primary_title, "Quit", "no count when nothing is ticked");
        assert!(f.enabled, "acts on the highlighted row");
    }

    #[test]
    fn ports_footer_counts_processes_once() {
        let mut m = ports_model();
        m.toggle_all();
        let f = footer(&m);
        assert_eq!(f.primary_title, "Stop 2");
        assert_eq!((f.switch_label, f.switch_count, f.switch_on), ("Locked", 1, false));
        assert_eq!(f.force_title, "Kill…");
    }

    #[test]
    fn background_switch_counts_hidden_apps() {
        let mut m = apps_model();
        assert_eq!(footer(&m).switch_count, 2);
        m.toggle_hidden();
        let f = footer(&m);
        assert!(f.switch_on);
        assert_eq!(f.switch_count, 2);
    }

    #[test]
    fn status_follows_selection_and_pending() {
        let mut m = apps_model();
        assert!(status(&m).starts_with("4 apps · "));
        m.app_pick.selected = [1, 2].into();
        assert_eq!(status(&m), "eyeing 1.5 GB");
        m.app_pick.pending.insert(2, Instant::now());
        assert_eq!(status(&m), "quitting Safari");
        let mut m = ports_model();
        assert_eq!(status(&m), "3 ports");
        m.port_pick.selected = [13].into();
        assert_eq!(status(&m), "eyeing 2 ports");
        m.port_pick.pending.insert(13, Instant::now());
        m.port_pick.pending.insert(10, Instant::now());
        assert_eq!(status(&m), "stopping :3000 +1");
    }

    #[test]
    fn status_shows_problems_but_not_confirmations() {
        let mut m = apps_model();
        m.set_toast("✓ Quitting Slack");
        assert!(status(&m).starts_with("4 apps"));
        m.set_toast("Slack still open (save dialog?)");
        assert_eq!(status(&m), "Slack still open (save dialog?)");
        m.set_toast(":3000 node still running, try ⇧Q");
        assert_eq!(status(&m), ":3000 node still running, try Kill…");
    }

    #[test]
    fn cursor_and_dust_are_per_row() {
        let mut m = ports_model();
        m.set_cursor_pid(13);
        let now = Instant::now();
        m.port_pick.gone.insert(10, now - kitten::PUFF_FOR / 2);
        let r = rows(&m, now);
        assert!(r[1].cursor && !r[0].cursor);
        assert!((r[0].dust.unwrap() - 0.5).abs() < 0.01);
        assert_eq!(r[1].dust, None);
    }

    #[test]
    fn sheet_lists_eight_names_then_a_count() {
        let mut m = Model::new(vec![], -1);
        let items = (0..10).map(|i| Item { pid: 100 + i, label: format!("App {i}"), protected: false }).collect();
        m.confirm = Some((Tab::Apps, items));
        let s = sheet(&m).unwrap();
        assert_eq!(s.question, "Force quit 10 apps?");
        assert_eq!(s.names.len(), 8);
        assert_eq!(s.more.as_deref(), Some("+2 more"));
        m.confirm = Some((Tab::Ports, vec![Item { pid: 1, label: ":3000 node".into(), protected: false }]));
        let s = sheet(&m).unwrap();
        assert_eq!((s.question.as_str(), s.detail, s.action), ("Kill 1 process?", "It stops immediately.", "Kill"));
        assert_eq!(s.more, None);
    }

    #[test]
    fn accessibility_label_reads_the_row() {
        let m = apps_model();
        let r = rows(&m, Instant::now());
        assert_eq!(r[0].accessibility_label(), "Slack, 1000 MB");
        let mut m = ports_model();
        m.show_locked = true;
        let r = rows(&m, Instant::now());
        assert_eq!(r[1].accessibility_label(), "port 5000, ControlCenter, 11, system, locked");
    }
}
