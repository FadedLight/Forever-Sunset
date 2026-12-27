//! The bug hunter's interface check (console `bughunt ui`, `crate::bug_hunt::Ask::Ui`): the
//! HUD's tiles as they are drawn while it watches, checked for texts drawn over other texts
//! and pieces off the screen, with every shown text's place listed, to a report under
//! `<home>\bug-hunt\` [design: owner 2026-12-13, pop-ups that "dont line up right still
//! and overlap", "should be able to use the tool"]. Local only, like the rest of the bug
//! hunter: no network code.
//!
//! The check is pure ([`check`], over [`UiBox`]es); [`boxes`] reads them off the pieces the
//! HUD paints (`super::draw::Piece`), clipped as drawn.

use super::draw::{Look, Piece};
use super::layout::Rect;
use fnv_ui::Ui;
use serde::Serialize;
use std::collections::BTreeMap;

/// Two texts overlap when their common area is at least this share of the smaller one's
/// [design: past glyphs touching at a line's edge].
pub const OVERLAP_SHARE: f64 = 0.25;
/// A piece further than this past the screen's edge is off the screen, interface units
/// [design: past rounding and a drop shadow].
pub const OFF_SCREEN: f64 = 4.0;
/// Pieces fainter than this (alpha, 0 to 1) are not seen and not checked [design].
pub const SEEN_ALPHA: f32 = 0.02;

/// One shown piece: its tile's path, its text or picture, where it is drawn (clipped).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct UiBox {
    pub path: String,
    pub text: Option<String>,
    pub picture: Option<String>,
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

impl UiBox {
    fn right(&self) -> f64 {
        self.left + self.width
    }
    fn bottom(&self) -> f64 {
        self.top + self.height
    }
    fn area(&self) -> f64 {
        self.width.max(0.0) * self.height.max(0.0)
    }
    fn common(&self, o: &UiBox) -> f64 {
        let w = self.right().min(o.right()) - self.left.max(o.left);
        let h = self.bottom().min(o.bottom()) - self.top.max(o.top);
        if w > 0.0 && h > 0.0 { w * h } else { 0.0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, PartialOrd, Ord)]
pub enum UiKind {
    /// Two different texts drawn over each other.
    TextOverlap,
    /// A shown piece reaching past the screen's edge.
    OffScreen,
}

/// What a watch has seen so far. It runs its whole time: the HUD has standing findings (a
/// clock over the minimap's W) and letters that turn with the player, so stopping at the
/// first one missed the pop-up [observed: the owner's first run, 2026-12-13].
#[derive(Default)]
pub struct Watch {
    pub left: f32,
    time: f32,
    frames: u32,
    /// Each finding by its kind and tiles, at its worst, with the second it was first seen.
    findings: BTreeMap<(UiKind, String, String), (f64, f32, UiFinding)>,
    /// Each text by its tile and words: its place when first and last seen, and when.
    texts: BTreeMap<(String, String), (f32, UiBox, UiBox)>,
}

/// Texts kept at most (a counter that changes every frame is many) [design].
const MAX_TEXTS: usize = 400;

impl Watch {
    pub fn new(seconds: f32) -> Watch {
        Watch { left: seconds, ..Watch::default() }
    }

    /// One frame's pieces; `true` when the time is up. Pieces wholly off the screen are
    /// left out: mods park what they hide there.
    pub fn frame(&mut self, boxes: &[UiBox], screen: (f64, f64), dt: f32) -> bool {
        let shown: Vec<UiBox> = boxes.iter().filter(|b| b.right() > 0.0 && b.bottom() > 0.0 && b.left < screen.0 && b.top < screen.1).cloned().collect();
        for f in check(&shown, screen) {
            let key = (f.kind, f.a.path.clone(), f.b.as_ref().map_or(String::new(), |b| b.path.clone()));
            let time = self.time;
            let e = self.findings.entry(key).or_insert_with(|| (f.amount, time, f.clone()));
            if f.amount > e.0 {
                (e.0, e.2) = (f.amount, f);
            }
        }
        for b in shown {
            let Some(words) = b.text.clone() else { continue };
            let key = (b.path.clone(), words);
            if let Some(t) = self.texts.get_mut(&key) {
                t.2 = b;
            } else if self.texts.len() < MAX_TEXTS {
                self.texts.insert(key, (self.time, b.clone(), b));
            }
        }
        self.frames += 1;
        self.time += dt;
        self.left -= dt;
        self.left <= 0.0
    }

    /// The findings, texts over texts first, the newest of each kind first: a pop-up's
    /// come after the HUD's standing ones.
    pub fn findings(&self) -> Vec<(f32, &UiFinding)> {
        let mut v: Vec<_> = self.findings.values().map(|(_, t, f)| (*t, f)).collect();
        v.sort_by(|a, b| a.1.kind.cmp(&b.1.kind).then(b.0.total_cmp(&a.0)));
        v
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct UiFinding {
    pub kind: UiKind,
    pub a: UiBox,
    pub b: Option<UiBox>,
    /// How bad: the share covered, or the units past the edge.
    pub amount: f64,
    pub detail: String,
}

/// The shown pieces as boxes, clipped as drawn; pieces not seen (no alpha, nothing left
/// after the clip, an empty text) are left out.
pub fn boxes(ui: &Ui, pieces: &[Piece]) -> Vec<UiBox> {
    let mut out = Vec::new();
    for p in pieces {
        if p.colour[3] < SEEN_ALPHA {
            continue;
        }
        let r = p.clip.map_or(p.rect, |c| clip(p.rect, c));
        if r.width <= 0.0 || r.height <= 0.0 {
            continue;
        }
        let (text, picture) = match &p.look {
            Look::Text { string, .. } if !string.trim().is_empty() => (Some(string.clone()), None),
            Look::Text { .. } => continue,
            Look::Picture { name, .. } => (None, Some(name.clone())),
            Look::Box | Look::Model { .. } => (None, None),
        };
        out.push(UiBox { path: ui.path_of(p.tile), text, picture, left: r.left, top: r.top, width: r.width, height: r.height });
    }
    out
}

fn clip(r: Rect, c: Rect) -> Rect {
    let left = r.left.max(c.left);
    let top = r.top.max(c.top);
    Rect { left, top, width: ((r.left + r.width).min(c.left + c.width) - left).max(0.0), height: ((r.top + r.height).min(c.top + c.height) - top).max(0.0) }
}

/// Texts over other texts and pieces off a screen `screen` (width, height) interface units.
/// A text drawn twice with the same words (a drop shadow) is not an overlap.
pub fn check(boxes: &[UiBox], screen: (f64, f64)) -> Vec<UiFinding> {
    let mut out = Vec::new();
    let texts: Vec<&UiBox> = boxes.iter().filter(|b| b.text.is_some()).collect();
    for (i, a) in texts.iter().enumerate() {
        for b in &texts[i + 1..] {
            if a.path == b.path || a.text == b.text {
                continue;
            }
            let common = a.common(b);
            let smaller = a.area().min(b.area());
            if smaller > 0.0 && common >= OVERLAP_SHARE * smaller {
                out.push(UiFinding { kind: UiKind::TextOverlap, a: (*a).clone(), b: Some((*b).clone()), amount: common / smaller, detail: format!("{:.0}% of the smaller text covered", 100.0 * common / smaller) });
            }
        }
    }
    for b in boxes {
        let past = [-b.left, -b.top, b.right() - screen.0, b.bottom() - screen.1];
        let worst = past.iter().copied().fold(f64::MIN, f64::max);
        if worst > OFF_SCREEN {
            let side = ["left", "top", "right", "bottom"][past.iter().position(|v| *v == worst).unwrap_or(0)];
            out.push(UiFinding { kind: UiKind::OffScreen, a: b.clone(), b: None, amount: worst, detail: format!("{worst:.0} units past the {side} edge") });
        }
    }
    out.sort_by(|x, y| x.kind.cmp(&y.kind).then(x.a.top.total_cmp(&y.a.top)).then(x.a.left.total_cmp(&y.a.left)));
    out
}

fn short(s: &str) -> String {
    let one = s.replace(['\n', '\r', '|'], " ");
    if one.chars().count() > 48 { format!("{}…", one.chars().take(47).collect::<String>()) } else { one }
}

fn place(b: &UiBox) -> String {
    format!("{:.0}, {:.0} ({:.0} x {:.0})", b.left, b.top, b.width, b.height)
}

/// The report: the findings, then every text shown, in the order they came.
pub fn report_text(menu: &str, screen: (f64, f64), w: &Watch, unix: u64) -> String {
    let findings = w.findings();
    let mut s = format!(
        "# UI hunt, {menu}\n\nUnix time {unix}; screen {:.0} x {:.0} interface units; watched {:.1} s, {} frames; {} findings.\nPlaces are left, top (width x height) in interface units from the screen's top left. \"Second\" is when it was first seen; a finding is listed once, at its worst.\n",
        screen.0,
        screen.1,
        w.time,
        w.frames,
        findings.len()
    );
    for k in [UiKind::TextOverlap, UiKind::OffScreen] {
        let of: Vec<_> = findings.iter().filter(|f| f.1.kind == k).collect();
        if of.is_empty() {
            continue;
        }
        s += &format!("\n## {k:?} ({})\n\n| Second | Tile | Shows | At | Over tile | Shows | At | Detail |\n|---|---|---|---|---|---|---|---|\n", of.len());
        for (t, f) in of {
            let what = |b: &UiBox| short(b.text.as_deref().or(b.picture.as_deref()).unwrap_or(""));
            let (bp, bw, ba) = f.b.as_ref().map_or((String::new(), String::new(), String::new()), |b| (b.path.clone(), what(b), place(b)));
            s += &format!("| {t:.1} | {} | {} | {} | {bp} | {bw} | {ba} | {} |\n", f.a.path, what(&f.a), place(&f.a), f.detail);
        }
    }
    let mut shown: Vec<_> = w.texts.values().collect();
    shown.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.top.total_cmp(&b.1.top)));
    s += "\n## Every text shown\n\n| Second | First at | Last at | Text | Tile |\n|---|---|---|---|---|\n";
    for (t, first, last) in shown {
        s += &format!("| {t:.1} | {} | {} | {} | {} |\n", place(first), place(last), short(first.text.as_deref().unwrap_or("")), first.path);
    }
    s
}

/// `<home>\bug-hunt\ui-<unix s>.md`; its path.
pub fn write_report(menu: &str, screen: (f64, f64), w: &Watch) -> Result<std::path::PathBuf, String> {
    let dir = crate::bug_log::path().and_then(|p| p.parent().map(|d| d.join("bug-hunt"))).ok_or("no home folder")?;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs();
    let md = dir.join(format!("ui-{now}.md"));
    fnv_install::guard_write(&md, None).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::write(&md, report_text(menu, screen, w, now)).map_err(|e| e.to_string())?;
    Ok(md)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(path: &str, s: &str, l: f64, t: f64, w: f64, h: f64) -> UiBox {
        UiBox { path: path.into(), text: Some(s.into()), picture: None, left: l, top: t, width: w, height: h }
    }

    #[test]
    fn overlapping_texts_and_off_screen_pieces_are_found() {
        let boxes = vec![
            text("HUD/Pop/Title", "Challenge complete", 100.0, 100.0, 200.0, 20.0),
            // Drawn half over the title: found.
            text("HUD/Pop/Name", "Unstoppable Force", 120.0, 110.0, 180.0, 20.0),
            // The title's drop shadow: the same words, not an overlap.
            text("HUD/Pop/TitleShadow", "Challenge complete", 101.0, 101.0, 200.0, 20.0),
            // Touching the title's and the name's right edge only: not an overlap.
            text("HUD/Pop/Reward", "+50 XP", 300.0, 100.0, 60.0, 20.0),
            // Past the right edge of a 1280-unit-wide screen.
            text("HUD/Pop/Far", "far away", 1270.0, 500.0, 60.0, 20.0),
            UiBox { path: "HUD/Pop/Icon".into(), text: None, picture: Some("icon.dds".into()), left: 90.0, top: 100.0, width: 32.0, height: 32.0 },
        ];
        let found = check(&boxes, (1280.0, 960.0));
        let overlaps: Vec<_> = found.iter().filter(|f| f.kind == UiKind::TextOverlap).collect();
        assert_eq!(overlaps.len(), 2, "{overlaps:#?}");
        assert!(overlaps.iter().all(|f| f.b.as_ref().is_some_and(|b| b.path == "HUD/Pop/Name") || f.a.path == "HUD/Pop/Name"));
        let off: Vec<_> = found.iter().filter(|f| f.kind == UiKind::OffScreen).collect();
        assert_eq!(off.len(), 1);
        assert_eq!(off[0].a.path, "HUD/Pop/Far");
        assert_eq!(off[0].detail, "50 units past the right edge");
    }

    #[test]
    fn a_watch_runs_its_whole_time_and_keeps_a_pop_up_shown_for_a_moment() {
        let screen = (1280.0, 960.0);
        let standing = vec![
            text("HUD/Clock", "7:12", 1000.0, 15.0, 100.0, 40.0),
            text("HUD/West", "W", 1010.0, 20.0, 17.0, 40.0),
            text("HUD/Parked", "hidden by a mod", -15000.0, 20.0, 100.0, 40.0),
        ];
        let pop = |top: f64| [standing.clone(), vec![text("HUD/Box1", "Map marker added", 25.0, 55.0, 300.0, 20.0), text("HUD/Box2", "Game saved", 25.0, top, 100.0, 20.0)]].concat();
        let mut w = Watch::new(3.0);
        assert!(!w.frame(&standing, screen, 1.0), "a standing finding does not stop it");
        assert!(!w.frame(&pop(68.0), screen, 0.5));
        assert!(!w.frame(&pop(60.0), screen, 0.5));
        assert!(w.frame(&standing, screen, 1.0));
        let found = w.findings();
        assert_eq!(found.len(), 2, "each once, nothing parked: {found:#?}");
        assert_eq!((found[0].0, found[0].1.a.path.as_str()), (1.0, "HUD/Box1"), "the pop-up first");
        assert_eq!(found[0].1.b.as_ref().unwrap().top, 60.0, "at its worst");
        let report = report_text("HUDMainMenu", screen, &w, 0);
        assert!(report.contains("watched 3.0 s, 4 frames; 2 findings"), "{report}");
        assert!(report.contains("| 1.0 | 25, 68 (100 x 20) | 25, 60 (100 x 20) | Game saved | HUD/Box2 |"), "{report}");
        assert!(!report.contains("Parked"));
    }
}
