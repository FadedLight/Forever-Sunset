//! The dashboard (Nuclear Sunset fork; Light, 2026-12-05, "sort of like the xbox 360
//! dashboard but fallout themed"): the launcher in full screen. Blades across the top,
//! large tiles below, and a cursor of its own, so a controller never jumps about.

use eframe::egui::{self, Align, Color32, CornerRadius, FontId, Frame, Margin, RichText, Sense, Stroke, StrokeKind, Vec2};

use super::*;
use crate::pad;

const fn rgb(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

/// A dashboard's colours: the page, the words, the quiet words and edges, a tile.
struct Look {
    name: &'static str,
    sub: &'static str,
    back: Color32,
    ink: Color32,
    dim: Color32,
    plate: Color32,
}

const fn look(name: &'static str, sub: &'static str, back: u32, ink: u32, dim: u32, plate: u32) -> Look {
    Look { name, sub, back: rgb(back), ink: rgb(ink), dim: rgb(dim), plate: rgb(plate) }
}

/// The themes, the first the one taken with none kept (`[Launcher]` `Theme`, by name).
const LOOKS: [Look; 6] = [
    look("Mojave Amber", "New Vegas's own HUD colour", 0x0B0804, 0xFFB642, 0x8A6324, 0x1A1207),
    look("Capital Green", "the Capital Wasteland's Pip-Boy", 0x030A05, 0x3CFF8A, 0x1F8A4A, 0x08180E),
    look("Vault Blue", "vault suit blue and yellow", 0x06101F, 0xF5D04C, 0x8C93B8, 0x0F2140),
    look("Old World Blues", "Big MT's cold light", 0x040B12, 0x6FD8FF, 0x37799A, 0x0A1A26),
    look("Dead Money", "the Sierra Madre's red and gold", 0x120506, 0xE8B25C, 0x9A4A3C, 0x240B0C),
    look("Terminal White", "plain, high contrast", 0x000000, 0xF2F2F2, 0x9A9A9A, 0x141414),
];

const BLADES: [&str; 7] = ["PLAY", "SETTINGS", "MODLIST", "MODS", "EXTRAS", "THEMES", "SYSTEM"];
const COLUMNS: usize = 4;
const NEWS: &str = "News";
const BENCH: &str = "Benchmark results";
/// The test rooms and the free camera. Not beside Play: a stray press on a controller started
/// the free camera there, which looks like a frozen game [observed: 2026-12-26].
const SCENES: &str = "Test scenes";

/// Markdown made plain enough to read as it is.
fn plain(s: &str) -> String {
    s.lines().map(|l| l.trim_start_matches('#').trim_start()).collect::<Vec<_>>().join("
").replace("**", "").replace('`', "")
}

#[derive(Default)]
pub(super) struct Dash {
    blade: usize,
    sel: usize,
    /// The Settings tab opened.
    tab: Option<String>,
    /// The selection moved: bring it into view.
    moved: bool,
    /// Presses waiting for the next frame (`pad` bits).
    pub(super) hits: u32,
    /// Left for the desktop pages while still in full screen.
    pub(super) off: bool,
    /// Test aid: shown in a window too.
    pub(super) forced: bool,
    mods: Option<Vec<(bool, String)>>,
    /// A news post or benchmark result being read: its title and words, and how far down.
    reading: Option<(String, String)>,
    scroll: f32,
    /// The pad moved it: put the page there (else the wheel's place is kept).
    scrolled: bool,
    /// The theme in [`LOOKS`], once read from the INI.
    look: Option<usize>,
}

impl Dash {
    pub(super) fn open_at(&mut self, name: &str) {
        self.forced = true;
        // `settings/Audio`: with that tab open.
        let (name, tab) = name.split_once('/').map_or((name, None), |(b, t)| (b, Some(t.to_string())));
        self.blade = BLADES.iter().position(|b| b.eq_ignore_ascii_case(name)).unwrap_or(0);
        self.tab = tab;
    }
}

#[derive(Clone)]
enum Act {
    Nothing,
    Start(Start),
    Coop,
    OpenTab(String),
    Setting(String),
    FindModlists,
    UseModlist(String, String),
    ClearModlist,
    Benchmark,
    Url(String),
    Folder,
    GameFolder,
    /// Opens a list inside Extras: [`NEWS`], [`BENCH`] or [`SCENES`].
    OpenList(&'static str),
    Read(String, String),
    Desktop(Page),
    Theme(usize),
    CloseOnPlay,
    Input,
    Window,
    Quit,
}

struct Item {
    title: String,
    sub: String,
    act: Act,
    /// Shown in the accent: the choice in use.
    on: bool,
}

fn item(title: impl Into<String>, sub: impl Into<String>, act: Act) -> Item {
    Item { title: title.into(), sub: sub.into(), act, on: false }
}

/// Where the cursor goes from `at` among `n` items in `columns`.
fn step(at: usize, n: usize, columns: usize, hit: u32) -> usize {
    let last = n.saturating_sub(1);
    let at = at.min(last);
    if hit & pad::UP != 0 {
        at.checked_sub(columns).unwrap_or(at)
    } else if hit & pad::DOWN != 0 {
        // A short last row is still reached.
        if at / columns < last / columns { (at + columns).min(last) } else { at }
    } else if columns > 1 && hit & pad::LEFT != 0 {
        at.saturating_sub(1)
    } else if columns > 1 && hit & pad::RIGHT != 0 {
        (at + 1).min(last)
    } else {
        at
    }
}

/// `i` moved by `by` among `n`, round the ends.
fn turn(i: usize, n: usize, by: i32) -> usize {
    (i as i32 + by).rem_euclid(n.max(1) as i32) as usize
}

impl App {
    /// A row's value as words.
    fn dash_value(&self, row: &Row) -> String {
        let Some(v) = self.current(&row.key).or_else(|| row.default.clone()) else { return "game default".into() };
        match &row.kind {
            Some(kind) if menu_fits(kind, &v) => match kind {
                menu::Kind::Switch => if v.trim() == "1" { "On" } else { "Off" }.into(),
                menu::Kind::Slider { steps, .. } => {
                    let f: f32 = v.trim().parse().unwrap_or(0.0);
                    menu::Step::nearest(steps, f).map_or_else(|| format!("{:.0}%", f * 100.0), |s| s.to_string())
                }
                menu::Kind::List { choices } => list_choice(choices, &v).map_or(v.clone(), |c| c.label.clone()),
            },
            _ => {
                if let Some(c) = self.display_choices(&row.key) {
                    return crate::display::chosen(&row.key, &c, &v).map_or(v.clone(), |i| c[i].label.clone());
                }
                match Kind::of_value(&v) {
                    Kind::Switch => if v.trim() == "1" { "On" } else { "Off" }.into(),
                    Kind::Slider => format!("{:.0}%", v.trim().parse::<f32>().unwrap_or(0.0) * 100.0),
                    Kind::Text => v,
                }
            }
        }
    }

    /// The row's value one step along (`by` -1 or 1), or `None` when it is not changed here.
    fn dash_next(&self, row: &Row, by: i32) -> Option<String> {
        use crate::display;
        if display::read_only(&row.key) || row.key == "reports-delete" || row.needs.iter().any(|r| !self.holds(r)) {
            return None;
        }
        let v = self.current(&row.key).or_else(|| row.default.clone())?;
        let part = |f: f32, d: f32| part_text((f + d * by as f32).clamp(0.0, 1.0));
        if row.key == "resolution" {
            let (window, full) = display::split_resolution(&v);
            let monitor = self.current("monitor");
            let c = display::full_choices(display::chosen_monitor(&self.monitors, monitor.as_deref()), &full);
            let i = display::chosen("resolution", &c, &full).unwrap_or(0);
            return c.get(turn(i, c.len(), by)).map(|c| display::join_resolution(&window, &c.stored));
        }
        if let Some(kind) = row.kind.as_ref().filter(|k| menu_fits(k, &v)) {
            return match kind {
                menu::Kind::Switch => Some(if v.trim() == "1" { "0" } else { "1" }.into()),
                menu::Kind::Slider { min, step, .. } => {
                    let f: f32 = v.trim().parse().unwrap_or(*min);
                    Some(part_text(game_fit(f + step.max(0.05) * by as f32, *min, *step)))
                }
                menu::Kind::List { choices } => {
                    let i = list_choice(choices, &v).and_then(|n| choices.iter().position(|c| c.name == n.name)).unwrap_or(0);
                    choices.get(turn(i, choices.len(), by)).map(|c| with_list_choice(&v, &c.name))
                }
            };
        }
        if let Some(c) = self.display_choices(&row.key) {
            let i = display::chosen(&row.key, &c, &v).unwrap_or(0);
            return c.get(turn(i, c.len(), by)).map(|c| c.stored.clone());
        }
        if let Some(list) = self.lists.get(row.key.as_str()) {
            let now = catalog::list_value(&row.key, &v);
            let i = list.iter().position(|c| *c == now).unwrap_or(0);
            return list.get(turn(i, list.len(), by)).map(|c| c.to_string());
        }
        match Kind::of_value(&v) {
            Kind::Switch => Some(if v.trim() == "1" { "0" } else { "1" }.into()),
            Kind::Slider => Some(part(v.trim().parse().unwrap_or(0.0), 0.05)),
            Kind::Text => None,
        }
    }

    /// Changes a row and saves it at once, unless the game is open (it would write over it).
    fn dash_change(&mut self, key: &str, by: i32, running: bool) {
        use crate::display;
        let Some(row) = self.rows.iter().find(|r| r.key == key).cloned() else { return };
        if running {
            self.message = Some(("Close the game to change settings.".into(), true));
            return;
        }
        let Some(new) = self.dash_next(&row, by) else {
            self.message = Some((format!("{} is not changed here.", row.label), true));
            return;
        };
        // As `setting_row`: a named colour writes its parts; a part moved makes it Custom.
        if let (Some(parts), Some(rgb)) = (display::colour_parts(key), display::preset_rgb(&new)) {
            for (k, c) in parts.into_iter().zip(rgb) {
                self.set_edit(k, part_text(f32::from(c) / 255.0));
            }
        }
        if let Some(colour) = display::colour_of_part(key) {
            self.set_edit(colour, display::CUSTOM.to_string());
        }
        self.set_edit(key, new);
        let r = self.save_settings();
        self.after_write(r, None);
    }

    fn dash_look(&mut self) -> usize {
        let kept = ini_get(&self.ini_text, LAUNCHER, "Theme");
        *self.dash.look.get_or_insert_with(|| kept.and_then(|n| LOOKS.iter().position(|l| l.name == n)).unwrap_or(0))
    }

    fn dash_items(&mut self, running: bool) -> Vec<Item> {
        match BLADES[self.dash.blade] {
            "PLAY" => {
                let mut v = Vec::new();
                if running {
                    v.push(item("Running…", "the game is open", Act::Nothing));
                    return v;
                }
                if let Some(s) = &self.newest {
                    v.push(item("Continue", format!("{} · {}", s.name, s.detail), Act::Start(Start::Load(s.path.clone()))));
                }
                v.push(item("Main menu", "load or start a game", Act::Start(Start::MainMenu)));
                v.push(item("New game", "straight into the opening", Act::Start(Start::NewGame)));
                v.push(item("Co-op", "the main menu: then host or join", Act::Coop));
                v
            }
            "SETTINGS" => match &self.dash.tab {
                None => self.tabs.iter().zip(&self.tab_labels).map(|(t, l)| item(l.clone(), format!("{} settings", self.rows.iter().filter(|r| &r.tab == t).count()), Act::OpenTab(t.clone()))).collect(),
                Some(t) => self
                    .rows
                    .iter()
                    .filter(|r| &r.tab == t && (!r.unlisted || self.stored.contains_key(&r.key)) && r.shown_with.as_ref().is_none_or(|rule| self.holds(rule)))
                    .map(|r| {
                        let why = r.needs.iter().find(|rule| !self.holds(rule)).map(|rule| format!("Greyed out: {}", rule.why));
                        Item { title: r.label.clone(), sub: why.unwrap_or_else(|| r.note.clone()), act: Act::Setting(r.key.clone()), on: false }
                    })
                    .collect(),
            },
            "MODLIST" => {
                let saved = self.saved_mo2();
                let mut v = vec![item(if self.mo2_scan.is_some() { "Looking…" } else { "Find my modlists" }, "search this PC's drives", Act::FindModlists)];
                if let Some((_, c)) = &saved {
                    for p in &c.profiles {
                        let on = *p == c.profile;
                        v.push(Item { title: p.clone(), sub: if on { "the profile Play uses".into() } else { "play this profile".into() }, act: Act::UseModlist(c.instance.display().to_string(), p.clone()), on });
                    }
                    v.push(item("Play without a modlist", "use the game folder alone", Act::ClearModlist));
                }
                for c in self.mo2_found.iter().flatten() {
                    let name = c.instance.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    v.push(item(name, c.instance.display().to_string(), Act::UseModlist(c.instance.display().to_string(), c.profile.clone())));
                }
                v
            }
            "MODS" => {
                if self.dash.mods.is_none() {
                    let list = self.saved_mo2().and_then(|(_, c)| fnv_install::mo2::Layout::open(&c.instance, Some(&c.profile)).ok()).and_then(|l| std::fs::read_to_string(l.profile.join("modlist.txt")).ok());
                    self.dash.mods = Some(
                        list.unwrap_or_default()
                            .lines()
                            .filter_map(|l| l.strip_prefix('+').map(|n| (true, n)).or_else(|| l.strip_prefix('-').map(|n| (false, n))))
                            .filter(|(_, n)| !n.ends_with("_separator"))
                            .map(|(on, n)| (on, n.to_string()))
                            .collect(),
                    );
                }
                let mut v = vec![item("Manage mods", "the desktop Mods page (mouse)", Act::Desktop(Page::Mods))];
                v.extend(self.dash.mods.iter().flatten().map(|(on, n)| Item { title: n.clone(), sub: if *on { "On (change it in Mod Organizer 2)".into() } else { "Off".into() }, act: Act::Nothing, on: *on }));
                v
            }
            "EXTRAS" if self.dash.tab.as_deref() == Some(NEWS) => self.news.iter().map(|(p, _)| item(p.title.clone(), p.shown_date(), Act::Read(p.title.clone(), plain(&p.body)))).collect(),
            "EXTRAS" if self.dash.tab.as_deref() == Some(BENCH) => {
                if self.bench_results.is_none() {
                    let found = self.home.as_ref().map(|h| crate::bench::last_press(&h.root.join(crate::bench::RESULTS_DIR))).unwrap_or_default();
                    self.bench_results = Some(found.into_iter().filter_map(|f| crate::bench::read_result(&f.dir).map(|text| (f, text))).collect());
                }
                let now = std::time::SystemTime::now();
                self.bench_results.iter().flatten().map(|(f, text)| item(f.suite.name(), crate::bench::age(now, f.when), Act::Read(f.suite.name().to_string(), plain(text)))).collect()
            }
            "EXTRAS" if self.dash.tab.as_deref() == Some(SCENES) => {
                let mut v = Vec::new();
                if running {
                    v.push(item("Running…", "the game is open", Act::Nothing));
                    return v;
                }
                if let Some(s) = &self.newest {
                    v.push(item("Test room (modded)", "your newest save, then the church if your mods have it", Act::Start(Start::TestRoom(s.path.clone()))));
                    v.push(item("Test room (New Vegas)", "your newest save, then New Vegas's own room", Act::Start(Start::VegasRoom(s.path.clone()))));
                }
                v.push(item("Explorer", "a free camera, no player: W A S D and the right mouse button", Act::Start(Start::Explorer)));
                v
            }
            "EXTRAS" => {
                let mut v = vec![item("Benchmark", "run the benchmark scenes", Act::Benchmark), item("NVForever folder", "settings, saves, logs", Act::Folder), item("Website", news::SITE, Act::Url(news::SITE.to_string())), item("GitHub", REPO, Act::Url(REPO.to_string()))];
                if let Some(l) = &self.latest {
                    v.push(item(format!("Update to v{}", l.version), "on the desktop pages", Act::Desktop(Page::Home)));
                }
                v.push(item(NEWS, format!("{} posts", self.news.len()), Act::OpenList(NEWS)));
                v.push(item(BENCH, "the newest runs", Act::OpenList(BENCH)));
                v.push(item(SCENES, "test rooms and the free camera", Act::OpenList(SCENES)));
                v.push(item("Game folder", "open it", Act::GameFolder));
                v.push(item("Folders and programs", "the desktop Game folder page", Act::Desktop(Page::Game)));
                v
            }
            "THEMES" => {
                let now = self.dash_look();
                LOOKS.iter().enumerate().map(|(i, l)| Item { title: l.name.into(), sub: l.sub.into(), act: Act::Theme(i), on: i == now }).collect()
            }
            _ => {
                let close = self.launcher_flag("CloseOnPlay", false);
                vec![
                    item("Controller", self.input_pick.label(), Act::Input),
                    item("Close on Play", if close { "On" } else { "Off" }, Act::CloseOnPlay),
                    item("Leave full screen", "back to the window", Act::Window),
                    item("Desktop pages", "stay full screen, use the mouse", Act::Desktop(Page::Home)),
                    item("Quit", "close the launcher", Act::Quit),
                ]
            }
        }
    }

    fn dash_do(&mut self, ctx: &egui::Context, act: Act, running: bool) {
        match act {
            Act::Nothing => {}
            Act::Start(s) => self.start(ctx, s),
            Act::Coop => self.start_coop(ctx),
            Act::OpenTab(t) => {
                self.dash.tab = Some(t);
                self.dash.sel = 0;
                self.dash.moved = true;
            }
            Act::Setting(key) => self.dash_change(&key, 1, running),
            Act::FindModlists => {
                if self.mo2_scan.is_none() {
                    self.find_modlists();
                }
            }
            Act::UseModlist(dir, profile) => {
                let r = self.write_ini(|t| ini_set(&ini_set(&t, LAUNCHER, "Mo2Instance", &dir), LAUNCHER, "Mo2Profile", &profile));
                self.after_write(r, Some("Play uses this modlist."));
                self.mo2_edit = dir;
                self.mo2_profile = profile;
                self.dash.mods = None;
            }
            Act::ClearModlist => {
                let r = self.write_ini(|t| ini_set(&ini_set(&t, LAUNCHER, "Mo2Instance", ""), LAUNCHER, "Mo2Profile", ""));
                self.after_write(r, Some("Mod Organizer 2 cleared."));
                self.mo2_edit.clear();
                self.dash.mods = None;
            }
            Act::Benchmark => {
                if !running {
                    self.start_benchmark(None);
                }
            }
            Act::Url(u) => launch::open_url(&u),
            Act::Folder => {
                if let Some(h) = &self.home {
                    launch::open_folder(&h.root);
                }
            }
            Act::OpenList(name) => {
                self.dash.tab = Some(name.to_string());
                self.dash.sel = 0;
                self.dash.moved = true;
            }
            Act::Read(title, text) => {
                self.dash.reading = Some((title, text));
                self.dash.scroll = 0.0;
                self.dash.scrolled = true;
            }
            Act::GameFolder => {
                if let Some(g) = self.game() {
                    launch::open_folder(&g.root);
                }
            }
            Act::Desktop(page) => {
                self.dash.off = true;
                self.dash.forced = false;
                self.page = page;
                if page == Page::Mods {
                    self.enter_mods();
                }
            }
            Act::Theme(i) => {
                self.dash.look = Some(i);
                self.set_launcher_key("Theme", LOOKS[i].name);
            }
            Act::CloseOnPlay => {
                let on = self.launcher_flag("CloseOnPlay", false);
                self.set_launcher_key("CloseOnPlay", if on { "0" } else { "1" });
            }
            Act::Input => {
                // Not Off here: a controller choosing it could not choose again.
                let mut all = vec![PadPick::Any];
                all.extend((0..4).filter(|s| pad::read(Some(*s)).is_some()).map(PadPick::Slot));
                let i = all.iter().position(|p| *p == self.input_pick).unwrap_or(0);
                self.input_pick = all[turn(i, all.len(), 1)];
                let stored = self.input_pick.stored();
                self.set_launcher_key("Input", &stored);
            }
            Act::Window => {
                self.dash.forced = false;
                self.set_full(ctx, false);
            }
            Act::Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
        }
    }

    pub(super) fn dashboard(&mut self, ui: &mut egui::Ui, running: bool) {
        let ctx = ui.ctx().clone();
        if let Some(found) = self.mo2_scan.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.mo2_scan = None;
            self.message = found.is_empty().then(|| ("No modlist found: pick the folder on the Game folder page.".to_string(), true));
            self.modlists_found(found);
        }
        if self.mo2_scan.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
        // The keyboard drives it as the pad does.
        let mut hit = std::mem::take(&mut self.dash.hits);
        ctx.input_mut(|i| {
            for (key, bit) in [(egui::Key::ArrowUp, pad::UP), (egui::Key::ArrowDown, pad::DOWN), (egui::Key::ArrowLeft, pad::LEFT), (egui::Key::ArrowRight, pad::RIGHT), (egui::Key::Enter, pad::A), (egui::Key::Escape, pad::B), (egui::Key::PageUp, pad::LB), (egui::Key::PageDown, pad::RB)] {
                if i.consume_key(egui::Modifiers::NONE, key) {
                    hit |= bit;
                }
            }
        });
        if self.dash.reading.is_some() {
            if hit & pad::B != 0 {
                self.dash.reading = None;
            }
            if hit & pad::UP != 0 {
                self.dash.scroll = (self.dash.scroll - 120.0).max(0.0);
                self.dash.scrolled = true;
            }
            if hit & pad::DOWN != 0 {
                self.dash.scroll += 120.0;
                self.dash.scrolled = true;
            }
            hit &= pad::LB | pad::RB;
            if hit != 0 {
                self.dash.reading = None;
            }
        }
        if hit & (pad::LB | pad::RB) != 0 {
            self.dash.blade = turn(self.dash.blade, BLADES.len(), if hit & pad::RB != 0 { 1 } else { -1 });
            self.dash.tab = None;
            self.dash.sel = 0;
            self.dash.moved = true;
            self.dash.mods = None;
            self.message = None;
        }
        if hit & pad::B != 0 {
            if let Some(t) = self.dash.tab.take() {
                self.dash.sel = self.tabs.iter().position(|x| *x == t).unwrap_or(0);

            } else {
                self.dash.sel = 0;
                self.dash.blade = 0;
            }
            self.dash.moved = true;
        }
        let list = self.dash.tab.is_some() || BLADES[self.dash.blade] == "MODS";
        let columns = if list { 1 } else { COLUMNS };
        let mut items = self.dash_items(running);
        let at = step(self.dash.sel, items.len(), columns, hit);
        self.dash.moved |= at != self.dash.sel;
        self.dash.sel = at;
        let mut act = None;
        if let Some(Item { act: Act::Setting(key), .. }) = items.get(self.dash.sel) {
            if hit & (pad::LEFT | pad::RIGHT) != 0 {
                let key = key.clone();
                self.dash_change(&key, if hit & pad::RIGHT != 0 { 1 } else { -1 }, running);
                items = self.dash_items(running);
            }
        }
        if hit & pad::A != 0 {
            act = items.get(self.dash.sel).map(|i| i.act.clone());
        }

        let look = &LOOKS[self.dash_look()];
        let (back, ink_c, dim, plate) = (look.back, look.ink, look.dim, look.plate);
        let head = |text: &str, size: f32, color| RichText::new(text).font(crate::fonts::title(size)).color(color);
        let product = crate::fork::NAME;
        egui::Panel::top("dash-top").frame(Frame::new().fill(back).inner_margin(Margin::symmetric(32, 14))).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add(egui::Image::from_bytes("bytes://nvf-logo.png", LOGO).fit_to_exact_size(Vec2::splat(52.0)));
                ui.label(head(product, 30.0, ink_c));
                ui.label(RichText::new(format!("v{}", version())).monospace().color(dim));
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                for (i, name) in BLADES.iter().enumerate() {
                    let on = i == self.dash.blade;
                    let b = theme::button(theme::Kind::Own, head(name, if on { 22.0 } else { 18.0 }, if on { back } else { ink_c })).fill(if on { ink_c } else { back }).stroke(Stroke::new(1.0, dim)).min_size(Vec2::new(122.0, 40.0));
                    if ui.add(b).clicked() {
                        self.dash.blade = i;
                        self.dash.tab = None;
                        self.dash.sel = 0;
                        self.dash.moved = true;
                        self.dash.mods = None;
                    }
                }
            });
        });
        egui::Panel::bottom("dash-foot").frame(Frame::new().fill(back).inner_margin(Margin::symmetric(32, 10))).show(ui, |ui| {
            if let Some((m, bad)) = &self.message {
                ui.label(RichText::new(m).color(if *bad { theme::p().bad } else { theme::p().good }));
            }
            let change = if self.dash.tab.is_some() && BLADES[self.dash.blade] == "SETTINGS" { "   ◀ ▶ change" } else { "" };
            ui.label(RichText::new(format!("A select   B back   LB / RB blade{change}   View leave full screen")).monospace().color(dim));
        });
        let moved = std::mem::take(&mut self.dash.moved);
        egui::CentralPanel::default().frame(Frame::new().fill(back).inner_margin(Margin::symmetric(32, 8))).show(ui, |ui| {
            if let Some((title, text)) = &self.dash.reading {
                ui.label(head(title, 22.0, ink_c));
                ui.label(RichText::new("up / down scroll   B close").monospace().color(dim));
                let mut area = egui::ScrollArea::vertical().id_salt("dash-read").auto_shrink([false, false]);
                if std::mem::take(&mut self.dash.scrolled) {
                    area = area.vertical_scroll_offset(self.dash.scroll);
                }
                let out = area.show(ui, |ui| {
                    ui.add(egui::Label::new(RichText::new(text).size(17.0).color(ink_c)).wrap());
                });
                // The wheel moves it too; never past the end.
                self.dash.scroll = out.state.unclamped_offset().y;
                return;
            }
            if let Some(t) = &self.dash.tab {
                ui.label(head(&t.to_uppercase(), 20.0, ink_c));
            }
            if BLADES[self.dash.blade] == "MODLIST" {
                let now = self.saved_mo2().map_or("Playing now: no modlist (the game folder alone)".to_string(), |(_, c)| {
                    format!("Playing now: {}  /  {}", c.instance.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), c.profile)
                });
                ui.label(head(&now, 20.0, ink_c));
                ui.add_space(6.0);
            }
            egui::ScrollArea::vertical().id_salt(("dash", self.dash.blade, self.dash.tab.clone())).auto_shrink([false, false]).show(ui, |ui| {
                let gap = 12.0;
                ui.spacing_mut().item_spacing = Vec2::splat(gap);
                let width = ((ui.available_width() - gap * (columns - 1) as f32 - 12.0) / columns as f32).max(100.0);
                let height = if list { 62.0 } else { 120.0 };
                for (row, line) in items.chunks(columns).enumerate() {
                    ui.horizontal(|ui| {
                        for (col, it) in line.iter().enumerate() {
                            let i = row * columns + col;
                            let sel = i == self.dash.sel;
                            let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
                            if sel && moved {
                                resp.scroll_to_me(Some(Align::Center));
                            }
                            if resp.clicked() {
                                self.dash.sel = i;
                                act = Some(it.act.clone());
                            }
                            let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
                            let used = plate.lerp_to_gamma(ink_c, 0.25);
                            p.rect_filled(rect, CornerRadius::same(3), if sel { ink_c } else if it.on { used } else { plate });
                            p.rect_stroke(rect, CornerRadius::same(3), Stroke::new(if it.on { 4.0 } else { 1.0 }, if it.on { ink_c } else { dim }), StrokeKind::Inside);
                            let (ink, soft) = if sel { (back, back) } else if it.on { (ink_c, ink_c) } else { (ink_c, dim) };
                            // A long name takes a second line on a tile.
                            let title = p.layout(it.title.clone(), crate::fonts::title(18.0), ink, if list { f32::INFINITY } else { width - 28.0 });
                            let below = if list { 36.0 } else { 14.0 + title.size().y };
                            p.galley(rect.left_top() + Vec2::new(14.0, 10.0), title, ink);
                            // The one in use says so, whether or not the cursor is on it.
                            if it.on && !list {
                                let badge = egui::Rect::from_min_size(rect.left_bottom() + Vec2::new(14.0, -34.0), Vec2::new(86.0, 24.0));
                                p.rect_filled(badge, CornerRadius::same(2), if sel { back } else { ink_c });
                                p.text(badge.center(), egui::Align2::CENTER_CENTER, "ACTIVE", crate::fonts::title(14.0), if sel { ink_c } else { back });
                            }
                            let value = match &it.act {
                                Act::Setting(key) => self.rows.iter().find(|r| &r.key == key).map(|r| format!("<  {}  >", self.dash_value(r))),
                                _ => None,
                            };
                            let value_w = if value.is_some() { 260.0 } else { 0.0 };
                            if let Some(v) = value {
                                p.text(rect.right_center() - Vec2::new(14.0, 0.0), egui::Align2::RIGHT_CENTER, v, crate::fonts::title(18.0), ink);
                            }
                            let wrap = (width - 28.0 - value_w).max(60.0);
                            let words = p.layout(it.sub.clone(), FontId::proportional(13.0), soft, wrap);
                            p.with_clip_rect(rect.shrink(4.0).intersect(ui.clip_rect())).galley(rect.left_top() + Vec2::new(14.0, below), words, soft);
                        }
                    });
                }
                if items.is_empty() {
                    ui.label(RichText::new("Nothing here.").color(dim));
                }
            });
            // Old screen lines over it all.
            let r = ui.ctx().content_rect();
            let p = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("dash-lines")));
            let mut y = r.top();
            while y < r.bottom() {
                p.hline(r.x_range(), y, Stroke::new(1.0, Color32::from_black_alpha(40)));
                y += 3.0;
            }
        });
        if let Some(a) = act {
            self.dash_do(&ctx, a, running);
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cursor_stays_in_the_grid_and_reaches_a_short_last_row() {
        assert_eq!(step(0, 6, 4, pad::UP), 0);
        assert_eq!(step(3, 6, 4, pad::DOWN), 5);
        assert_eq!(step(5, 6, 4, pad::DOWN), 5);
        assert_eq!(step(5, 6, 4, pad::RIGHT), 5);
        assert_eq!(step(2, 6, 1, pad::LEFT), 2, "a list: left and right change values");
        assert_eq!(turn(0, 5, -1), 4);
    }
}
