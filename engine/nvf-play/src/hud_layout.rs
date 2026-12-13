//! HUD Layout: the player's own place and size for each piece of the tile-drawn HUD, and the
//! in-game editor that sets them [design: owner 2026-12-13, "make the hud adjustable and
//! movable"].
//!
//! A *piece* is a child of `HUDMainMenu` (`HitPoints`, `ActionPoints`, `Info`, …), or, for a
//! mod's injected rect that only gathers parts (MAPMO's `MAPMO` rect), each part of that
//! rect (`MAPMO/AchievementPopUp`): a pop-up that a mod lays out on its own moves on its own.
//! A rect that is itself a window its parts stand in (its own `locus`: Modern Minimap's)
//! is one piece ([`Keys`]).
//! The moves are applied to the drawn pieces after layout ([`apply`]): the tree is left as the
//! mods and their scripts wrote it, so `GetUIFloat` reads and the mods' own XML and INI keep
//! working, and a mod update never undoes a layout.
//!
//! One place is NVForever's until the player sets it: MAPMO's clock stands left of Modern
//! Minimap's window where the two would overlap ([`clear_of_map`]).
//!
//! The layout is kept in `hud-layout.ini` beside `NVForever.ini`, one line a piece:
//! `HitPoints = 12 -4 1.1` (x and y in HUD units, scale). No file, or an empty one, changes
//! nothing.
//!
//! The editor opens from the pause menu's "HUD Layout": it holds the world and shows every
//! piece as a labelled box where it stands, hidden pop-ups included; boxes that overlap are
//! red. Mouse: click a box to pick it, drag to move, wheel to size. Keys: Tab / Shift+Tab
//! pick, arrows move (Shift: 10), `-` / `=` size, R resets the piece, Shift+R all, Enter or
//! Esc saves and closes. Pad: L1 / R1 pick, left stick or D-pad move, L2 / R2 size, Square
//! resets the piece, Triangle all, Circle or Cross saves and closes.

use crate::tiles::draw::Piece;
use crate::tiles::layout::Rect;
use crate::{PlaySet, PlayState};
use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
use bevy::prelude::*;
use fnv_ui::{TileId, Ui};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, RwLock};

/// The layout file's name, beside `NVForever.ini`.
pub const FILE: &str = "hud-layout.ini";
const SECTION: &str = "[HUD Layout]";
/// The smallest and largest size a piece takes [design].
pub const MIN_SCALE: f64 = 0.5;
pub const MAX_SCALE: f64 = 2.5;

/// One piece's move and size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Adjust {
    pub dx: f64,
    pub dy: f64,
    pub scale: f64,
}

impl Default for Adjust {
    fn default() -> Self {
        Self { dx: 0.0, dy: 0.0, scale: 1.0 }
    }
}

impl Adjust {
    pub fn is_identity(&self) -> bool {
        self.dx == 0.0 && self.dy == 0.0 && self.scale == 1.0
    }

    /// `rect` moved and sized about `pivot`.
    pub fn rect(&self, rect: Rect, pivot: (f64, f64)) -> Rect {
        Rect {
            left: pivot.0 + (rect.left - pivot.0) * self.scale + self.dx,
            top: pivot.1 + (rect.top - pivot.1) * self.scale + self.dy,
            width: rect.width * self.scale,
            height: rect.height * self.scale,
        }
    }
}

/// Every piece's adjustment, by piece key ([`Keys`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout {
    pub pieces: BTreeMap<String, Adjust>,
}

impl Layout {
    /// Read `hud-layout.ini`'s text; lines it cannot read are skipped [design].
    pub fn parse(text: &str) -> Layout {
        let mut pieces = BTreeMap::new();
        for line in text.lines() {
            let line = line.split(';').next().unwrap_or("").trim();
            if line.is_empty() || line.starts_with('[') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else { continue };
            let numbers: Vec<f64> = value.split_whitespace().filter_map(|n| n.parse().ok()).filter(|n: &f64| n.is_finite()).collect();
            let [dx, dy, scale] = numbers[..] else { continue };
            let adjust = Adjust { dx, dy, scale: scale.clamp(MIN_SCALE, MAX_SCALE) };
            if !key.trim().is_empty() && kept(key.trim(), &adjust) {
                pieces.insert(key.trim().to_string(), adjust);
            }
        }
        Layout { pieces }
    }

    pub fn write(&self) -> String {
        let mut out = format!("; NVForever HUD layout: piece = x y scale (HUD units). Delete a line to reset it.\n{SECTION}\n");
        for (key, a) in &self.pieces {
            if kept(key, a) {
                out.push_str(&format!("{key} = {} {} {:.2}\n", a.dx, a.dy, a.scale));
            }
        }
        out
    }

    pub fn get(&self, key: &str) -> Adjust {
        self.pieces.get(key).copied().unwrap_or_default()
    }

    pub fn set(&mut self, key: &str, adjust: Adjust) {
        if kept(key, &adjust) {
            self.pieces.insert(key.to_string(), adjust);
        } else {
            self.pieces.remove(key);
        }
    }
}

/// Whether the player's `adjust` of piece `key` is kept: a piece at its mod's own place needs
/// no line, but the clock's says the player wants it there ([`clear_of_map`]).
fn kept(key: &str, adjust: &Adjust) -> bool {
    !adjust.is_identity() || key == CLOCK
}

/// MAPMO's HUD clock, and Modern Minimap's window with the picture that fills it.
const CLOCK: &str = "MAPMO/Clock";
const MAP: &str = "ModernMinimap";
const MAP_BOX: &str = "HUDMainMenu/ModernMinimap/Background";

/// Where the clock's box goes when it overlaps the minimap's: left of it, as far from it as
/// the clock's own setting keeps it from the screen's top (4 to 24 units) [design]. The two
/// mods' settings in the Nuclear Sunset list put both in the top right corner, which works
/// there because Realtime Pip-Boy Map takes the minimap off the HUD [observed: its
/// `ModernMinimap.xml`]; NVForever keeps it on (`fnv_game::ui_loading`,
/// `keep_modern_minimap_on_hud`).
fn clear_of_map(clock: Rect, map: Rect) -> Adjust {
    if !overlaps(clock, map) {
        return Adjust::default();
    }
    let gap = clock.top.clamp(4.0, 24.0);
    Adjust { dx: map.left - gap - (clock.left + clock.width), ..Adjust::default() }
}

/// The clock's own adjustment ([`clear_of_map`]) from the boxes shown now, `(tile, box)`;
/// none when the player set the clock's place or one of the two is not shown.
fn clock_adjust(keys: &Keys<'_>, shown: &[(TileId, Rect)], layout: &Layout) -> Adjust {
    if layout.pieces.contains_key(CLOCK) {
        return Adjust::default();
    }
    let Some(map_tile) = keys.ui.find_tile(MAP_BOX) else { return Adjust::default() };
    let Some(&(_, map)) = shown.iter().find(|(t, _)| *t == map_tile) else { return Adjust::default() };
    let of = |key: &str| union(shown.iter().filter(|(t, _)| keys.key(*t).as_deref() == Some(key)).map(|&(_, r)| r));
    let (Some(clock), Some(window)) = (of(CLOCK), of(MAP)) else { return Adjust::default() };
    clear_of_map(clock, layout.get(MAP).rect(map, centre(window)))
}

static LAYOUT: RwLock<Layout> = RwLock::new(Layout { pieces: BTreeMap::new() });
static REVISION: AtomicU64 = AtomicU64::new(0);
static EDITING: AtomicBool = AtomicBool::new(false);
static BOXES: Mutex<Vec<PieceBox>> = Mutex::new(Vec::new());

/// The layout in use.
pub fn current() -> Layout {
    LAYOUT.read().map(|l| l.clone()).unwrap_or_default()
}

/// Put `layout` in use; the HUD is drawn again.
pub fn set_current(layout: Layout) {
    if let Ok(mut l) = LAYOUT.write() {
        *l = layout;
    }
    REVISION.fetch_add(1, Ordering::Relaxed);
}

/// Changes with the layout and the editor's state: part of the HUD's drawing cache key.
pub fn revision() -> u64 {
    REVISION.load(Ordering::Relaxed) * 2 + u64::from(editing())
}

/// The editor is open.
pub fn editing() -> bool {
    EDITING.load(Ordering::Relaxed)
}

fn set_editing(on: bool) {
    EDITING.store(on, Ordering::Relaxed);
    REVISION.fetch_add(1, Ordering::Relaxed);
}

/// Which piece each tile of the HUD belongs to (module notes).
pub struct Keys<'a> {
    ui: &'a Ui,
    menu: TileId,
    /// Mod-injected rects whose parts are pieces of their own: those without a `locus`, whose
    /// parts are placed on the screen. A rect with one is a window, and its parts are placed
    /// in it [observed: MAPMO's `MAPMO` has none, Modern Minimap's `ModernMinimap` has one].
    split: HashSet<TileId>,
}

impl<'a> Keys<'a> {
    pub fn new(ui: &'a Ui, menu: TileId) -> Self {
        // Where a mod replaces the HUD's whole file every tile counts as a mod's, so a rect
        // another file brings in is known by that file [observed: Clean Vanilla HUD's
        // `hud_main_menu.xml` in the Nuclear Sunset list: nothing was split].
        let added = ui.mod_added_tiles(menu);
        let file = |t: TileId| match &ui.tile(t).origin {
            fnv_ui::Origin::File { path, .. } => Some(path.as_str()),
            _ => None,
        };
        let split = ui
            .tile(menu)
            .children
            .iter()
            .copied()
            .filter(|&t| added.contains(&t) || (added.contains(&menu) && file(t) != file(menu) && !matches!(ui.tile(t).origin, fnv_ui::Origin::Code)))
            .filter(|&t| ui.tile(t).live && ui.tile(t).kind == "rect" && ui.tile(t).children.len() > 1 && !has_locus(ui, t))
            .collect();
        Self { ui, menu, split }
    }

    /// A tile's name, with `#n` after the first of siblings of one name.
    fn name(&self, tile: TileId) -> String {
        let t = self.ui.tile(tile);
        let n = t.parent.map_or(0, |p| {
            self.ui.tile(p).children.iter().take_while(|&&c| c != tile).filter(|&&c| self.ui.tile(c).name.eq_ignore_ascii_case(&t.name)).count()
        });
        if n == 0 {
            t.name.clone()
        } else {
            format!("{}#{}", t.name, n + 1)
        }
    }

    /// The piece `tile` belongs to: its ancestor under the menu (and under a split rect).
    pub fn key(&self, tile: TileId) -> Option<String> {
        let mut chain = vec![tile];
        let mut at = tile;
        while let Some(p) = self.ui.tile(at).parent {
            if p == self.menu {
                break;
            }
            chain.push(p);
            at = p;
        }
        if self.ui.tile(at).parent != Some(self.menu) {
            return None;
        }
        let top = *chain.last()?;
        // A loose picture or text of a split rect stays with the rect.
        let part = chain.len().checked_sub(2).map(|i| chain[i]).filter(|&p| has_locus(self.ui, p) || !self.ui.tile(p).children.is_empty() || self.ui.tile(p).kind == "rect");
        if let Some(part) = part.filter(|_| self.split.contains(&top)) {
            Some(format!("{}/{}", self.name(top), self.name(part)))
        } else {
            Some(self.name(top))
        }
    }
}

fn has_locus(ui: &Ui, tile: TileId) -> bool {
    ui.tile(tile).get("locus").is_some_and(fnv_ui::Value::truthy)
}

/// The part of `rect` inside `clip`.
fn clipped(rect: Rect, clip: Option<Rect>) -> Rect {
    let Some(c) = clip else { return rect };
    let (l, t) = (rect.left.max(c.left), rect.top.max(c.top));
    let (r, b) = ((rect.left + rect.width).min(c.left + c.width), (rect.top + rect.height).min(c.top + c.height));
    Rect { left: l, top: t, width: (r - l).max(0.0), height: (b - t).max(0.0) }
}

/// The smallest box holding every rect with an area.
fn union(rects: impl Iterator<Item = Rect>) -> Option<Rect> {
    let mut out: Option<(f64, f64, f64, f64)> = None;
    for r in rects.filter(|r| r.width > 0.0 && r.height > 0.0 && r.left.is_finite() && r.top.is_finite()) {
        let (l, t, rr, b) = (r.left, r.top, r.left + r.width, r.top + r.height);
        out = Some(out.map_or((l, t, rr, b), |(a, bb, c, d)| (a.min(l), bb.min(t), c.max(rr), d.max(b))));
    }
    out.map(|(l, t, r, b)| Rect { left: l, top: t, width: r - l, height: b - t })
}

fn centre(r: Rect) -> (f64, f64) {
    (r.left + r.width / 2.0, r.top + r.height / 2.0)
}

/// Move and size the drawn `pieces` of `menu` by `layout`, each piece's parts together
/// about the centre of all its parts' boxes [design].
pub fn apply(pieces: &mut [Piece], ui: &Ui, menu: TileId, layout: &Layout) {
    let clock_on_map = !layout.pieces.contains_key(CLOCK) && ui.find_tile(MAP_BOX).is_some();
    if layout.pieces.is_empty() && !clock_on_map {
        return;
    }
    let keys = Keys::new(ui, menu);
    let mut clock = Adjust::default();
    if clock_on_map {
        let shown: Vec<(TileId, Rect)> = pieces.iter().map(|p| (p.tile, clipped(p.rect, p.clip))).collect();
        clock = clock_adjust(&keys, &shown, layout);
    }
    let mut groups: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, p) in pieces.iter().enumerate() {
        if let Some(k) = keys.key(p.tile).filter(|k| layout.pieces.contains_key(k) || (k == CLOCK && !clock.is_identity())) {
            groups.entry(k).or_default().push(i);
        }
    }
    for (key, members) in groups {
        let a = layout.pieces.get(&key).copied().unwrap_or(clock);
        let Some(bounds) = union(members.iter().map(|&i| clipped(pieces[i].rect, pieces[i].clip))) else { continue };
        let pivot = centre(bounds);
        for i in members {
            adjust_piece(&mut pieces[i], a, pivot);
        }
    }
}

fn adjust_piece(p: &mut Piece, a: Adjust, pivot: (f64, f64)) {
    use crate::tiles::draw::{Fit, Look};
    p.rect = a.rect(p.rect, pivot);
    p.clip = p.clip.map(|c| a.rect(c, pivot));
    if let Some(t) = p.turn.as_mut() {
        t.pivot = (t.pivot.0 * a.scale, t.pivot.1 * a.scale);
    }
    p.crop = p.crop.map(|(x, y)| (x * a.scale, y * a.scale));
    match &mut p.look {
        Look::Text { scale, .. } => *scale *= a.scale as f32,
        Look::Picture { fit: Fit::Zoom(z) | Fit::Tiled(z), .. } => *z *= a.scale,
        _ => {}
    }
}

/// A piece as the editor shows it: where it stands with its adjustment, in HUD units.
#[derive(Clone, Debug, PartialEq)]
pub struct PieceBox {
    pub key: String,
    pub rect: Rect,
    /// Shown now (a pop-up waiting for its event is not).
    pub shown: bool,
    /// The adjustment it stands with: the player's, or NVForever's own for the clock
    /// ([`clear_of_map`]). The editor's moves start from it.
    pub adjust: Adjust,
}

/// Every piece's box from a full layout of the menu (`items`, hidden tiles included), with
/// `layout` applied [design]. A shown piece's box holds its shown parts, as they are drawn
/// (a map's pictures only in its window); a hidden one's all its parts.
pub fn boxes(ui: &Ui, menu: TileId, items: &[crate::tiles::layout::DrawItem], layout: &Layout) -> Vec<PieceBox> {
    let keys = Keys::new(ui, menu);
    let on = |i: &crate::tiles::layout::DrawItem| i.visible && i.alpha > 0.0;
    let mut by_key: BTreeMap<String, (Vec<Rect>, Vec<Rect>)> = BTreeMap::new();
    for item in items {
        if let Some(k) = keys.key(item.tile) {
            let e = by_key.entry(k).or_default();
            let r = clipped(item.rect, item.clip);
            e.0.push(r);
            if on(item) {
                e.1.push(r);
            }
        }
    }
    let shown: Vec<(TileId, Rect)> = items.iter().filter(|i| on(i)).map(|i| (i.tile, clipped(i.rect, i.clip))).collect();
    let clock = clock_adjust(&keys, &shown, layout);
    by_key
        .into_iter()
        .filter_map(|(key, (all, seen))| {
            let shown = !seen.is_empty();
            let r = union(seen.into_iter()).or_else(|| union(all.into_iter()))?;
            let adjust = layout.pieces.get(&key).copied().unwrap_or(if key == CLOCK { clock } else { Adjust::default() });
            Some(PieceBox { rect: adjust.rect(r, centre(r)), key, shown, adjust })
        })
        .collect()
}

/// Publish the editor's boxes (`tiles::draw` lays them out while it is open).
pub fn publish_boxes(boxes: Vec<PieceBox>) {
    if let Ok(mut b) = BOXES.lock() {
        *b = boxes;
    }
}

fn read_boxes() -> Vec<PieceBox> {
    BOXES.lock().map(|b| b.clone()).unwrap_or_default()
}

fn overlaps(a: Rect, b: Rect) -> bool {
    a.left < b.left + b.width && b.left < a.left + a.width && a.top < b.top + b.height && b.top < a.top + a.height
}

/// For each box, the keys of the boxes it overlaps (both on screen) [design].
pub fn overlapping(boxes: &[PieceBox]) -> Vec<Vec<String>> {
    boxes
        .iter()
        .enumerate()
        .map(|(i, a)| boxes.iter().enumerate().filter(|&(j, b)| j != i && overlaps(a.rect, b.rect)).map(|(_, b)| b.key.clone()).collect())
        .collect()
}

/// The layout file for the settings file `ini` (`NVForever.ini`).
pub fn path_for(ini: &Path) -> PathBuf {
    ini.with_file_name(FILE)
}

pub fn load(path: &Path) -> Layout {
    std::fs::read_to_string(path).map(|t| Layout::parse(&t)).unwrap_or_default()
}

pub fn save(path: &Path, layout: &Layout) -> std::io::Result<()> {
    if layout.pieces.is_empty() {
        return match std::fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    std::fs::write(path, layout.write())
}

/// The editor's state.
#[derive(Resource, Default)]
pub struct HudEditor {
    pub open: bool,
    /// The pause menu's entry asked for it; it opens once the world is back.
    pub open_asked: bool,
    selected: Option<String>,
    dragging: Option<Vec2>,
    /// Interface units to window pixels, as the HUD is drawn.
    scale: f32,
}

#[derive(Component)]
struct EditorRoot;

pub struct HudLayoutPlugin;

impl Plugin for HudLayoutPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HudEditor>()
            .add_systems(Startup, load_at_start)
            .add_systems(Update, (toggle, edit, draw).chain().in_set(PlaySet::Ui))
            .add_systems(OnExit(PlayState::Menu), close_on_exit);
    }
}

fn file(settings: Option<&crate::settings::SettingsFile>) -> Option<PathBuf> {
    settings.and_then(|s| s.0.as_deref()).map(path_for)
}

fn load_at_start(settings: Option<Res<crate::settings::SettingsFile>>) {
    let Some(path) = file(settings.as_deref()) else { return };
    let layout = load(&path);
    if !layout.pieces.is_empty() {
        info!("hud layout: {} piece(s) moved or sized ({})", layout.pieces.len(), path.display());
    }
    set_current(layout);
}

#[allow(clippy::too_many_arguments)]
fn toggle(
    mut e: ResMut<HudEditor>,
    state: Res<State<PlayState>>,
    active: Res<crate::menu::ActiveMenu>,
    loading: Res<crate::loading::Loading>,
    mut next: ResMut<NextState<PlayState>>,
    mut commands: Commands,
    windows: Query<&Window>,
) {
    if e.open || !e.open_asked {
        return;
    }
    if *state.get() != PlayState::Playing || active.0.is_some() || loading.active() {
        return;
    }
    e.open_asked = false;
    e.open = true;
    e.scale = windows.single().map_or(1.0, |w| w.height() / 960.0) * crate::interface::ui_scale();
    set_editing(true);
    NextState::set_if_different(&mut *next, PlayState::Menu);
    commands.spawn((
        EditorRoot,
        crate::ui_pointer::PointerState::None,
        Node { position_type: PositionType::Absolute, left: Val::Px(0.0), top: Val::Px(0.0), width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() },
        GlobalZIndex(130),
    ));
    info!("hud layout: editor open");
}

fn close(e: &mut HudEditor, commands: &mut Commands, roots: &Query<Entity, With<EditorRoot>>, settings: Option<&crate::settings::SettingsFile>) {
    e.open = false;
    e.dragging = None;
    set_editing(false);
    for r in roots {
        commands.entity(r).despawn();
    }
    if let Some(path) = file(settings) {
        match save(&path, &current()) {
            Ok(()) => info!("hud layout: saved {} piece(s) to {}", current().pieces.len(), path.display()),
            Err(err) => warn!("hud layout: could not save {}: {err}", path.display()),
        }
    }
}

/// What one frame of input asks of the editor [design].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ask {
    pub pick: i32,
    pub moved: Vec2,
    pub size: f64,
    pub reset: bool,
    pub reset_all: bool,
    pub done: bool,
}

/// Apply `ask` to `layout` for the boxes `boxes`, `selected` the picked piece's key.
pub fn step(layout: &mut Layout, boxes: &[PieceBox], selected: &mut Option<String>, ask: Ask) {
    if ask.reset_all {
        layout.pieces.clear();
    }
    if !boxes.is_empty() && ask.pick != 0 {
        let at = selected.as_ref().and_then(|s| boxes.iter().position(|b| &b.key == s));
        let n = boxes.len() as i32;
        let i = at.map_or(if ask.pick > 0 { 0 } else { n - 1 }, |i| (i as i32 + ask.pick).rem_euclid(n));
        *selected = Some(boxes[i as usize].key.clone());
    }
    let Some(key) = selected.clone() else { return };
    if ask.reset {
        layout.pieces.remove(&key);
    }
    if ask.moved == Vec2::ZERO && ask.size == 0.0 {
        return;
    }
    let own = boxes.iter().find(|b| b.key == key).map(|b| b.adjust).filter(|_| !ask.reset && !ask.reset_all);
    let mut a = layout.pieces.get(&key).copied().or(own).unwrap_or_default();
    a.dx = (a.dx + f64::from(ask.moved.x)).round();
    a.dy = (a.dy + f64::from(ask.moved.y)).round();
    a.scale = ((a.scale + ask.size).clamp(MIN_SCALE, MAX_SCALE) * 100.0).round() / 100.0;
    layout.set(&key, a);
}

#[allow(clippy::too_many_arguments)]
fn edit(
    mut e: ResMut<HudEditor>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut wheel: MessageReader<MouseWheel>,
    pads: crate::pad::ActionPads,
    windows: Query<&Window>,
    time: Res<Time<Real>>,
    settings: Option<Res<crate::settings::SettingsFile>>,
    mut next: ResMut<NextState<PlayState>>,
    mut commands: Commands,
    roots: Query<Entity, With<EditorRoot>>,
) {
    if !e.open {
        wheel.clear();
        return;
    }
    let boxes = read_boxes();
    let shift = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    let pad_now = |b: GamepadButton| pads.iter().any(|g| g.just_pressed(b));
    let mut ask = Ask {
        done: keys.just_pressed(KeyCode::Escape) || keys.just_pressed(KeyCode::Enter) || pad_now(GamepadButton::East) || pad_now(GamepadButton::South),
        reset: (keys.just_pressed(KeyCode::KeyR) && !shift) || pad_now(GamepadButton::West),
        reset_all: (keys.just_pressed(KeyCode::KeyR) && shift) || pad_now(GamepadButton::North),
        ..default()
    };
    if keys.just_pressed(KeyCode::Tab) || pad_now(GamepadButton::RightTrigger) {
        ask.pick += if shift && keys.just_pressed(KeyCode::Tab) { -1 } else { 1 };
    }
    if pad_now(GamepadButton::LeftTrigger) {
        ask.pick -= 1;
    }
    let step_by = if shift { 10.0 } else { 1.0 };
    for (k, d) in [(KeyCode::ArrowLeft, Vec2::NEG_X), (KeyCode::ArrowRight, Vec2::X), (KeyCode::ArrowUp, Vec2::NEG_Y), (KeyCode::ArrowDown, Vec2::Y)] {
        if keys.just_pressed(k) {
            ask.moved += d * step_by;
        }
    }
    for (b, d) in [(GamepadButton::DPadLeft, Vec2::NEG_X), (GamepadButton::DPadRight, Vec2::X), (GamepadButton::DPadUp, Vec2::NEG_Y), (GamepadButton::DPadDown, Vec2::Y)] {
        if pad_now(b) {
            ask.moved += d;
        }
    }
    // The stick moves 300 units a second at full tilt (screen y down).
    let stick = crate::pad::stick(&pads, true);
    ask.moved += Vec2::new(stick.x, -stick.y) * 300.0 * time.delta_secs();
    if keys.just_pressed(KeyCode::Equal) || keys.just_pressed(KeyCode::NumpadAdd) || pad_now(GamepadButton::RightTrigger2) {
        ask.size += 0.05;
    }
    if keys.just_pressed(KeyCode::Minus) || keys.just_pressed(KeyCode::NumpadSubtract) || pad_now(GamepadButton::LeftTrigger2) {
        ask.size -= 0.05;
    }
    for w in wheel.read() {
        let notch = if w.unit == MouseScrollUnit::Line { w.y } else { w.y / 40.0 };
        ask.size += f64::from(notch.signum()) * 0.05;
    }
    // The mouse: a press on a box picks it (the smallest under the pointer), a drag moves it.
    let scale = e.scale.max(0.01);
    if let Some(cursor) = windows.single().ok().and_then(|w| w.cursor_position()) {
        let at = cursor / scale;
        if mouse.just_pressed(MouseButton::Left) {
            let hit = boxes
                .iter()
                .filter(|b| (b.rect.left..=b.rect.left + b.rect.width).contains(&f64::from(at.x)) && (b.rect.top..=b.rect.top + b.rect.height).contains(&f64::from(at.y)))
                .min_by(|a, b| (a.rect.width * a.rect.height).total_cmp(&(b.rect.width * b.rect.height)));
            if let Some(b) = hit {
                e.selected = Some(b.key.clone());
                e.dragging = Some(at);
            }
        }
        if mouse.pressed(MouseButton::Left) {
            if let Some(from) = e.dragging {
                let d = at - from;
                let whole = d.round();
                if whole != Vec2::ZERO {
                    ask.moved += whole;
                    e.dragging = Some(from + whole);
                }
            }
        } else {
            e.dragging = None;
        }
    }
    let mut layout = current();
    let before = layout.clone();
    let mut selected = e.selected.clone();
    step(&mut layout, &boxes, &mut selected, ask);
    e.selected = selected;
    if layout != before {
        set_current(layout);
    }
    if ask.done {
        close(&mut e, &mut commands, &roots, settings.as_deref());
        next.set(PlayState::Playing);
    }
}

const AMBER: Color = Color::srgb(1.0, 0.71, 0.26);
const PICKED: Color = Color::srgb(0.35, 0.78, 1.0);
const CLASH: Color = Color::srgb(1.0, 0.27, 0.2);

fn draw(e: Res<HudEditor>, mut commands: Commands, roots: Query<Entity, With<EditorRoot>>) {
    if !e.open {
        return;
    }
    let Ok(root) = roots.single() else { return };
    let boxes = read_boxes();
    let clashes = overlapping(&boxes);
    let s = e.scale;
    let font = |size: f32| TextFont { font_size: FontSize::Px(size), ..default() };
    let layout = current();
    commands.entity(root).despawn_related::<Children>().with_children(|p| {
        for (b, clash) in boxes.iter().zip(&clashes) {
            let picked = e.selected.as_deref() == Some(b.key.as_str());
            let colour = if picked { PICKED } else if clash.is_empty() { AMBER } else { CLASH };
            let label = if b.shown { b.key.clone() } else { format!("{} (hidden until shown)", b.key) };
            p.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(b.rect.left as f32 * s),
                    top: Val::Px(b.rect.top as f32 * s),
                    width: Val::Px((b.rect.width as f32 * s).max(4.0)),
                    height: Val::Px((b.rect.height as f32 * s).max(4.0)),
                    border: UiRect::all(Val::Px(if picked { 3.0 } else { 1.0 })),
                    ..default()
                },
                BorderColor::all(colour),
            ))
            .with_children(|b2| {
                b2.spawn((
                    Node { position_type: PositionType::Absolute, left: Val::Px(0.0), top: Val::Px(-18.0), padding: UiRect::horizontal(Val::Px(3.0)), ..default() },
                    BackgroundColor(colour),
                    children![(Text::new(label), font(12.0), TextColor(Color::srgb(0.08, 0.06, 0.03)))],
                ));
            });
        }
        // The panel: the picked piece's numbers and the keys.
        let picked = e.selected.as_deref().and_then(|k| boxes.iter().position(|b| b.key == k));
        let mut lines = vec!["HUD LAYOUT".to_string()];
        match picked {
            Some(i) => {
                let b = &boxes[i];
                let a = layout.get(&b.key);
                lines.push(format!("PIECE     {}", b.key));
                lines.push(format!("X         {:+}", a.dx));
                lines.push(format!("Y         {:+}", a.dy));
                lines.push(format!("SCALE     {:.0}%", a.scale * 100.0));
                lines.push(format!("OVERLAPS  {}", if clashes[i].is_empty() { "None".to_string() } else { clashes[i].join(", ") }));
            }
            None => lines.push("Pick a piece: click a box, Tab, or L1 / R1".into()),
        }
        lines.push(String::new());
        lines.push("Move: drag, arrows (Shift x10), left stick, D-pad".into());
        lines.push("Size: wheel, - / =, L2 / R2".into());
        lines.push("Reset piece: R or Square    Reset all: Shift+R or Triangle".into());
        lines.push("Save and close: Enter, Esc, Cross or Circle".into());
        p.spawn((
            Node {
                position_type: PositionType::Absolute,
                right: Val::Px(24.0),
                top: Val::Percent(28.0),
                padding: UiRect::all(Val::Px(12.0)),
                border: UiRect::all(Val::Px(2.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.05, 0.04, 0.02, 0.85)),
            BorderColor::all(AMBER),
            children![(Text::new(lines.join("\n")), font(15.0), TextColor(AMBER))],
        ));
    });
}

/// Something else left the menu state (a travel, a dialogue): the editor closes and saves.
fn close_on_exit(mut e: ResMut<HudEditor>, mut commands: Commands, roots: Query<Entity, With<EditorRoot>>, settings: Option<Res<crate::settings::SettingsFile>>) {
    if e.open {
        close(&mut e, &mut commands, &roots, settings.as_deref());
    }
}

#[cfg(test)]
#[path = "hud_layout_tests.rs"]
mod tests;
