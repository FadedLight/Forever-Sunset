//! The test room (Light, 2026-12-04; notes\PROP-ROOM-PLAN.md step 2): the console's
//! `testroom` takes the player to a quiet interior of the load order and lays out the load
//! order's inventory items, a page at a time, to pick up and try (in the hall weapons
//! hung on its walls and the rest on display counters, elsewhere on the floor in rows). The
//! items are references made as PlaceAtMe
//! makes them, and the next page or `testroom clear` deletes them again. Nothing of the
//! room goes into a save: saving is refused while the player stands in it
//! ([`stands_in_room`]), and a save made elsewhere leaves out what stands in it
//! (`fnv_sim::world::Snapshot::leave_out_created_in`). What the player carries out of it is
//! theirs; what they drop or store in it is not kept, which the room says once it is up
//! [design].
//!
//! - `testroom [weapons|armor|aid|ammo|misc|books|keys|notes|mods|all] [page]` (default
//!   `weapons 1`): go there if not there, then lay out that page.
//! - `testroom find <text> [page]`: items whose name or Editor ID holds the text.
//! - `testroom clear`: take the laid-out items away.
//! - Build mode: `testroom place <EditorID>` (where the crosshair points, facing the
//!   player), `testroom turn [degrees]` and `testroom remove` (the piece under the
//!   crosshair), `testroom save` (the layout to `test-room-layout.txt`, or the New Vegas
//!   hall's `test-room-layout-vegas.txt`, beside NVForever.ini; the hall is built from it
//!   from then on). `testroom instant` puts the rest of a build up at once.
//! - `testroom shell <cell>`: lay pages out in that interior (Editor ID), going there
//!   first; without one, a page is laid out where the player stands, on the ground there.
//!
//! [`DEFAULT_SHELL`], FalloutNV.esm's `TestDance` ("Mentats Test Level"), has no floor of
//! its own [observed: Light, 2026-12-04, the items fell and he floated]: a building is
//! copied into it, the hall ([`halls`]): Point Lookout's church where the load order has
//! it, else New Vegas's own weapon test room.
//!
//! In the hall: a wall of buttons raising the skills, Health, Action Points and carry
//! weight and levelling up, and a dropper giving a random health item ([`buttons`]). The
//! Debug page's holotape ([`tape`]) opens the room from the Pip-Boy.

use bevy::prelude::*;
use fnv_sim::forms::BaseData;
use nvf_assets::model::ModelCtx;
use fnv_sim::FormId;

use crate::script::ScriptState;
use crate::sim::SimState;

mod buttons;
mod halls;
pub mod tape;
use halls::{Hall, Panel, HALLS};

/// The interior the room borrows unless `testroom shell` names another.
pub const DEFAULT_SHELL: &str = "TestDance";
/// Set to 1 (or `vegas`, [`hall_of`]), the room opens once the game can be played (the launcher's Open test room).
/// Not passed on to the run a load starts (nvforever `handoff.rs`).
pub const ENV: &str = "NVF_TEST_ROOM";

/// Said once the room is up.
const READY: &str = "Test room ready. Nothing left in here is kept";

/// The borrowed interior ([`DEFAULT_SHELL`]), when the load order has it.
pub fn room_cell(sim: &SimState) -> Option<FormId> {
    sim.refs.cell_edids.get(&DEFAULT_SHELL.to_ascii_lowercase()).copied()
}

/// Whether the player stands in the borrowed interior.
pub fn stands_in_room(world: &World) -> bool {
    let (Some(sim), Some(loc)) = (world.get_resource::<SimState>(), world.get_resource::<crate::Location>()) else { return false };
    room_cell(sim).is_some_and(|c| loc.interior == Some(c.0))
}
/// The cell whose light and image space `interior` shows: the hall's own building's, for
/// the borrowed interior (whose own is a cold, short fog over a test floor); else its own.
pub fn lit_as(interior: u32, room: Option<&TestRoom>, sim: Option<&SimState>) -> u32 {
    let (Some(r), Some(sim)) = (room, sim) else { return interior };
    if r.shell.is_some() || r.here || room_cell(sim).map(|c| c.0) != Some(interior) {
        return interior;
    }
    hall_of(sim).map_or(interior, |(_, c)| c.0)
}

/// The hall this load order gets, with the cell it is copied from: the first of [`HALLS`]
/// whose cell it has. [`ENV`] `vegas` (the launcher's New Vegas test room) passes over the
/// church to New Vegas's own room.
fn hall_of(sim: &SimState) -> Option<(&'static Hall, FormId)> {
    let skip = usize::from(std::env::var_os(ENV).is_some_and(|v| v == "vegas"));
    HALLS.iter().skip(skip).find_map(|h| sim.refs.cell_edids.get(&h.cell.to_ascii_lowercase()).map(|c| (*h, *c)))
}

/// Where the player arrives in the hall: its own spot, else its cell's marker or door.
fn arrival(sim: &SimState, hall: &Hall, cell: FormId) -> Option<([f32; 3], f32)> {
    hall.arrive.or_else(|| crate::player::safe::cell_spot(sim.refs, cell.0).map(|at| (at.feet, at.heading)))
}

/// Items laid out per page.
pub const PAGE: usize = 200;
/// Items per row, and the gap between them (game units).
const ROW: usize = 20;
const GAP: f32 = 72.0;
/// How far in front of the player the first row lies (game units).
const AHEAD: f32 = 160.0;

/// Which items a page shows.
#[derive(Clone, Debug, PartialEq)]
pub enum Filter {
    /// Record types.
    Types(&'static [&'static [u8; 4]]),
    /// Name or Editor ID holds this text (any case).
    Find(String),
}

impl Filter {
    fn word(w: &str) -> Option<Filter> {
        let t: &'static [&'static [u8; 4]] = match w.to_ascii_lowercase().as_str() {
            "weapons" | "weapon" | "weap" => &[b"WEAP"],
            "armor" | "armour" | "armo" => &[b"ARMO"],
            "aid" | "alch" => &[b"ALCH"],
            "ammo" => &[b"AMMO"],
            "misc" => &[b"MISC", b"CHIP", b"CMNY", b"CCRD"],
            "books" | "book" => &[b"BOOK"],
            "keys" | "key" | "keym" => &[b"KEYM"],
            "notes" | "note" => &[b"NOTE"],
            "mods" | "imod" => &[b"IMOD"],
            "all" => &[b"WEAP", b"ARMO", b"ALCH", b"AMMO", b"MISC", b"CHIP", b"CMNY", b"CCRD", b"BOOK", b"KEYM", b"NOTE", b"IMOD"],
            _ => return None,
        };
        Some(Filter::Types(t))
    }

    fn takes(&self, sig: &[u8; 4], edid: Option<&str>, name: Option<&str>) -> bool {
        match self {
            Filter::Types(t) => t.contains(&sig),
            Filter::Find(text) => {
                let has = |s: Option<&str>| s.is_some_and(|s| s.to_ascii_lowercase().contains(text.as_str()));
                has(edid) || has(name)
            }
        }
    }
}

/// What the console asked for.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    Go { filter: Filter, page: usize },
    Clear,
    Shell(String),
    List,
    Actors(String),
    /// Lay pages out where the player stands from now on (no hall).
    Here,
    /// Put the rest of the hall up at once.
    Instant,
    /// Build mode: a piece by Editor ID where the crosshair points.
    Place(String),
    /// Build mode: the piece under the crosshair turned by these degrees.
    Turn(f32),
    /// Build mode: the piece under the crosshair taken away.
    Remove,
    /// Build mode: the layout written to its file.
    Save,
}

impl Ask {
    pub fn parse(rest: &str) -> Result<Ask, String> {
        let w: Vec<&str> = rest.split_whitespace().collect();
        let page_at = |i: usize| -> Result<usize, String> {
            w.get(i).map_or(Ok(1), |p| p.parse::<usize>().ok().filter(|n| *n > 0).ok_or_else(|| format!("{p}: not a page number")))
        };
        match w.as_slice() {
            [] => Ok(Ask::Go { filter: Filter::word("weapons").expect("known"), page: 1 }),
            ["clear"] => Ok(Ask::Clear),
            ["shell", cell] => Ok(Ask::Shell((*cell).to_string())),
            ["find", text, ..] => Ok(Ask::Go { filter: Filter::Find(text.to_ascii_lowercase()), page: page_at(2)? }),
            ["list"] => Ok(Ask::List),
            ["here"] => Ok(Ask::Here),
            ["instant"] => Ok(Ask::Instant),
            ["place", edid] => Ok(Ask::Place((*edid).to_string())),
            ["place"] => Err("place: missing <EditorID> (for example WorkBench)".to_string()),
            ["turn"] => Ok(Ask::Turn(45.0)),
            ["turn", deg] => deg.parse::<f32>().map(Ask::Turn).map_err(|_| format!("{deg}: not a number of degrees")),
            ["remove"] => Ok(Ask::Remove),
            ["save"] => Ok(Ask::Save),
            ["actors", text, ..] => Ok(Ask::Actors(text.to_ascii_lowercase())),
            ["actors"] => Err("actors: missing <name>".to_string()),
            [word, ..] => match Filter::word(word) {
                Some(filter) => Ok(Ask::Go { filter, page: page_at(1)? }),
                None => Err(format!("{word}: not a kind of item")),
            },
        }
    }
}

/// The room's state.
#[derive(Resource, Default)]
pub struct TestRoom {
    pub asked: Vec<Ask>,
    /// Lines for the console.
    pub out: Vec<String>,
    shell: Option<String>,
    /// A page waiting for the player to arrive.
    pending: Option<(Filter, usize)>,
    /// The page laid out last: its filter, number and how many there are.
    shown: Option<(Filter, usize, usize)>,
    /// The references laid out now.
    placed: Vec<FormId>,
    /// True while waiting for the player to arrive for the list.
    pending_list: bool,
    /// The text for actors to summon, pending.
    pending_actors: Option<String>,
    /// `testroom here`: pages are laid out where the player stands.
    here: bool,
    /// The hall's pieces copied into the void room, while they last (a loaded save
    /// drops them, and they are copied again).
    hall: Vec<FormId>,
    /// The bases of the page laid out now, for `testroom list`.
    page_bases: Vec<FormId>,
    /// The actors summoned now.
    actors: Vec<FormId>,
    /// Where a travel into the room was sent to, and the frames waited for the player to
    /// stand there: nothing is laid out until then (a save already in the void cell sat
    /// far from the church and the room was built where the player stood [observed:
    /// Light's log 2026-12-05, the start at (3319, 2218, 7150), the church's marker at
    /// (-1044, 2, 2048)]).
    going: Option<([f32; 3], u32)>,
    /// The hall's pieces still to put up, a few a frame, and the count put up of all.
    queue: std::collections::VecDeque<Job>,
    total: usize,
    built: usize,
    /// The tenth of the build last shown in the corner.
    shown_step: usize,
    /// `testroom instant`: put the rest up at once.
    instant: bool,
    /// The names the hall's lockers and stations go by, by reference.
    labels: std::collections::HashMap<u32, String>,
    stations: std::collections::HashMap<u32, Station>,
    /// The lockers put up, with the kind each holds, and those already filled.
    lockers: Vec<(FormId, usize)>,
    filled: std::collections::HashSet<u32>,
    /// The layout's pieces standing now, by reference: what `testroom save` writes.
    pieces: std::collections::HashMap<u32, Entry>,
    /// Where the display counters stand and how they are turned (degrees): the shown items
    /// go on them.
    counters: Vec<([f32; 3], f32)>,
    /// Pieces at the head of the queue that go up in one frame (the building, so the
    /// player has a floor).
    at_once: usize,
    /// The frames waited since the building went up, until what was in the room before is
    /// taken away and the player checked to stand on the floor.
    settle: Option<u32>,
    /// What stood in the room before this build (a save made in it, an earlier build).
    stale: Vec<FormId>,
    /// Build-mode asks waiting for the player to stand in the room.
    edits: Vec<Ask>,
    /// A station the player just used.
    station_pressed: Option<Station>,
    /// The health items the dropper has yet to give this round, its random state and
    /// what it dropped.
    bag: Vec<FormId>,
    seed: u64,
    dropped: std::collections::VecDeque<FormId>,
    /// The next person and creature the stations spawn.
    next_npc: usize,
    next_creature: usize,
}

/// Feet nearer than this to where the travel went count as arrived.
const ARRIVED_WITHIN: f32 = 512.0;
/// Frames waited for the travel before laying out wherever the player is.
const ARRIVE_FRAMES: u32 = 600;

/// Display counters (256 wide), and the items laid on each.
const COUNTERS: usize = 5;
const ON_COUNTER: usize = 4;
/// The width of wall one weapon takes; a wider one takes more.
const SLOT: f32 = 48.0;
/// How far off the wall's face a hung weapon's back lies (roots and bricks stand a few
/// units proud).
const OFF_WALL: f32 = 6.0;
/// Weapons shown a page.
const WALL_PAGE: usize = 60;
/// Dropped health items kept; the oldest goes past this.
const DROPPED: usize = 40;

/// Frames after the building goes up before the checks of [`TestRoom::settle`]: its
/// collision is added a frame or two after it is placed.
const SETTLE_FRAMES: u32 = 10;
/// Feet this far above or under the floor are not standing on it.
const OFF_FLOOR: f32 = 200.0;

/// Pieces put up a frame while the hall builds (all at once after `testroom instant`).
const PER_FRAME: usize = 4;
/// The lockers: the label and the `testroom` word of the kind each holds.
const KINDS: [(&str, &str); 9] = [
    ("weapons", "Weapons"),
    ("armor", "Armor and clothing"),
    ("aid", "Aid"),
    ("ammo", "Ammo"),
    ("mods", "Weapon mods"),
    ("misc", "Misc items"),
    ("books", "Books and magazines"),
    ("notes", "Notes and holotapes"),
    ("keys", "Keys"),
];

/// A station in the hall the player uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Station {
    SpawnNpc,
    SpawnCreature,
    RemoveActors,
    NextPage,
    /// A button raising `buttons::RAISES[i]`.
    Raise(usize),
    LevelUp,
    /// The health item dropper's button.
    DropAid,
}

impl Station {
    /// The stations that are lockers, in the order they stand from the door.
    const ALL: [(Station, &'static str, &'static str); 4] = [
        (Station::NextPage, "page", "Show the next page"),
        (Station::SpawnNpc, "npc", "Spawn the next person"),
        (Station::SpawnCreature, "creature", "Spawn the next creature"),
        (Station::RemoveActors, "remove", "Remove spawned actors"),
    ];
    fn word(self) -> &'static str {
        match self {
            Station::Raise(i) => buttons::RAISES[i].word,
            Station::LevelUp => "level",
            Station::DropAid => "drop",
            s => Station::ALL.iter().find(|a| a.0 == s).map_or("npc", |a| a.1),
        }
    }
    fn label(self) -> String {
        match self {
            Station::Raise(i) => format!("Raise {} (+{})", buttons::RAISES[i].name, buttons::RAISES[i].step),
            Station::LevelUp => "Level up".to_string(),
            Station::DropAid => "Drop a health item".to_string(),
            s => Station::ALL.iter().find(|a| a.0 == s).map_or("", |a| a.2).to_string(),
        }
    }
    fn of_word(w: &str) -> Option<Station> {
        let others = (0..buttons::RAISES.len()).map(Station::Raise).chain([Station::LevelUp, Station::DropAid]);
        Station::ALL.iter().map(|a| a.0).chain(others).find(|s| s.word().eq_ignore_ascii_case(w))
    }
}

/// What a piece put up is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Role {
    Building,
    Station(Station),
    /// A locker of [`KINDS`]`[i]`.
    Locker(usize),
    /// An item shown on the counters.
    Shown,
    /// A weapon hung on a wall: held where it is put (`PhysState::pin_created`).
    Hung,
}

impl Role {
    fn label(self) -> Option<String> {
        match self {
            Role::Station(s) => Some(s.label()),
            Role::Locker(k) => Some(KINDS[k].1.to_string()),
            Role::Building | Role::Shown | Role::Hung => None,
        }
    }
}

/// A furnishing of the hall as the layout names it: by Editor ID, where (the hall's own
/// frame), turned how far (degrees, compass), and what for. The layout is the player's
/// own file once saved (`testroom save`), so pieces placed in game stay [design: Light,
/// 2026-12-05, "build it in-game sort of"].
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub edid: String,
    pub pos: [f32; 3],
    pub deg: f32,
    role: Role,
}

/// The layout file, beside NVForever.ini.
pub const LAYOUT_FILE: &str = "test-room-layout.txt";

/// The layout as written to the file: one piece a line, `piece|locker <kind>|station
/// <npc|creature|remove|page>`, then the Editor ID, x y z and the turn in degrees.
pub fn format_layout(entries: &[Entry]) -> String {
    let mut s = String::from("# NVForever test room layout: one piece a line.\n# what EditorID x y z degrees   (what: piece, locker <kind>, station <npc|creature|remove|page>)\n");
    for e in entries {
        let what = match e.role {
            Role::Locker(k) => format!("locker {}", KINDS[k].0),
            Role::Station(st) => format!("station {}", st.word()),
            Role::Building | Role::Shown | Role::Hung => "piece".to_string(),
        };
        s.push_str(&format!("{what} {} {:.0} {:.0} {:.0} {:.0}\n", e.edid, e.pos[0], e.pos[1], e.pos[2], e.deg));
    }
    s
}

/// The layout read back; lines it cannot read are reported and left out.
pub fn parse_layout(text: &str) -> (Vec<Entry>, Vec<String>) {
    let (mut out, mut bad) = (Vec::new(), Vec::new());
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let w: Vec<&str> = line.split_whitespace().collect();
        let (role, rest) = match w.as_slice() {
            ["piece", rest @ ..] => (Some(Role::Building), rest),
            ["locker", kind, rest @ ..] => (KINDS.iter().position(|k| k.0.eq_ignore_ascii_case(kind)).map(Role::Locker), rest),
            ["station", st, rest @ ..] => (Station::of_word(st).map(Role::Station), rest),
            _ => (None, &[][..]),
        };
        let nums: Vec<f32> = rest.iter().skip(1).filter_map(|v| v.parse().ok()).collect();
        match (role, rest.first(), nums.as_slice()) {
            (Some(role), Some(edid), [x, y, z, deg]) => out.push(Entry { edid: (*edid).to_string(), pos: [*x, *y, *z], deg: *deg, role }),
            _ => bad.push(format!("line {}: {line}", n + 1)),
        }
    }
    (out, bad)
}

/// The display counter: what the shown items are laid on.
const COUNTER: &str = "GroceryDisplayCounter01";

/// The layout of `hall`: the player's saved file, else its own.
fn load_layout(hall: &Hall) -> Vec<Entry> {
    let Some(path) = layout_path(hall) else { return (hall.furnish)() };
    match std::fs::read_to_string(&path) {
        Ok(text) => {
            let (entries, bad) = parse_layout(&text);
            for b in bad {
                warn!("test room: {}: not read: {b}", path.display());
            }
            info!("test room: layout from {} ({} piece(s))", path.display(), entries.len());
            entries
        }
        Err(_) => (hall.furnish)(),
    }
}

fn layout_path(hall: &Hall) -> Option<std::path::PathBuf> {
    fnv_install::EngineHome::user().map(|h| h.config_file().with_file_name(hall.layout_file))
}

/// One step of putting the hall up.
#[derive(Clone, Debug)]
enum Job {
    Place { base: FormId, pos: [f32; 3], rot: [f32; 3], role: Role, entry: Option<Entry> },
    /// The items shown before taken away.
    Clear(Vec<FormId>),
}

/// The hall's pieces, in the order they go up: the building, its lights, then the
/// layout's furnishings; with the number of building pieces at the head.
///
/// `edids`: every winning record's Editor ID (the script data's): the simulation's own
/// base forms leave statics out, so the building and the targets were not found by them
/// [observed: Light's log 2026-12-05 06:01, "building the hall: 18 piece(s)", no
/// TargetWall02, no GroceryDisplayCounter01; he fell, nothing under him].
fn plan_hall(sim: &SimState, edids: &std::collections::HashMap<String, FormId>, hall: &Hall, from: FormId, layout: &[Entry]) -> (Vec<Job>, usize) {
    // The statics kept, by FormID, from their Editor IDs.
    let kept: std::collections::HashSet<FormId> = edids.iter().filter(|(e, _)| hall.keeps(b"STAT", e)).map(|(_, id)| *id).collect();
    // The pieces put up as another one.
    let id_of = |edid: &str| edids.get(&edid.to_ascii_lowercase()).copied();
    let swaps: Vec<(FormId, FormId, f32)> = hall.swap.iter().filter_map(|&(from, to, deg)| Some((id_of(from)?, id_of(to)?, deg.to_radians()))).collect();
    let mut building = Vec::new();
    let mut lights = Vec::new();
    for p in sim.refs.by_cell.get(&from).into_iter().flatten().filter_map(|id| sim.refs.get(*id)) {
        let Some(sig) = sim.forms.sig(p.base) else { continue };
        let keep = sig == *b"LIGH" || ((sig == *b"STAT" || sig == *b"SCOL") && kept.contains(&p.base));
        if p.sig != *b"REFR" || !keep {
            continue;
        }
        let (mut base, mut rot) = (p.base, p.rot);
        if let Some(&(_, to, turn)) = swaps.iter().find(|s| s.0 == base) {
            base = to;
            rot[2] += turn;
        }
        let job = Job::Place { base, pos: p.pos, rot, role: Role::Building, entry: None };
        if sig == *b"LIGH" { lights.push(job) } else { building.push(job) }
    }
    let mut jobs = building;
    let shell = jobs.len();
    jobs.extend(lights);
    // The boards behind the hung weapons: not part of the saved layout.
    if let Some(&base) = edids.get(&halls::BOARD.to_ascii_lowercase()) {
        jobs.extend(halls::backing(hall.panels).into_iter().map(|(pos, deg)| Job::Place { base, pos, rot: [0.0, 0.0, deg.to_radians()], role: Role::Building, entry: None }));
    }
    for e in layout {
        match entry_job(edids, e) {
            Some(j) => jobs.push(j),
            None => warn!("test room: no {} in the load order; left out", e.edid),
        }
    }
    (jobs, shell)
}

fn entry_job(edids: &std::collections::HashMap<String, FormId>, e: &Entry) -> Option<Job> {
    let base = edids.get(&e.edid.to_ascii_lowercase()).copied()?;
    Some(Job::Place { base, pos: e.pos, rot: [0.0, 0.0, e.deg.to_radians()], role: e.role, entry: Some(e.clone()) })
}

/// Where item `i` of the shown page is dropped: above one of the counters, to settle on
/// its top; `None` past what the counters hold. The counter is 256 wide and 75 high, the
/// middle of its top 17 units to the -y side of its origin [observed: its record's bounds].
fn shown_spot(counters: &[([f32; 3], f32)], i: usize) -> Option<[f32; 3]> {
    let (c, deg) = counters.get(i / ON_COUNTER)?;
    let along = ((i % ON_COUNTER) as f32 - (ON_COUNTER as f32 - 1.0) / 2.0) * 60.0;
    let (sin, cos) = deg.to_radians().sin_cos();
    let back = -17.0;
    Some([c[0] + cos * along + sin * back, c[1] - sin * along + cos * back, c[2] + 90.0])
}

/// An item at least this long on its longest side hangs on a wall; a smaller one (a
/// grenade, a mine, knuckles) is laid on a counter.
const HANG_MIN: f32 = 24.0;

/// A model's bounds in its own frame: lowest and highest corner.
type ItemBounds = ([f32; 3], [f32; 3]);

/// The drawn bounds of the model at `path`, for hanging it: the model's, with its root's
/// transform undone (a reference's takes its place). The records' own bounds (OBND) are
/// zero for many weapons [observed: WeapNV9mmPistol, WeapGrenadeFrag].
fn drawn_bounds(models: &mut ModelCtx, path: &str) -> Option<ItemBounds> {
    let m = models.model_swapped(path, false, &[])?;
    let (lo, hi) = m.bounds?;
    let back = m.root.inverse();
    let (mut a, mut b) = (Vec3::MAX, Vec3::MIN);
    for k in 0..8 {
        let c = Vec3::new(if k & 1 == 0 { lo.x } else { hi.x }, if k & 2 == 0 { lo.y } else { hi.y }, if k & 4 == 0 { lo.z } else { hi.z });
        let p = back.transform_point3(c);
        (a, b) = (a.min(p), b.max(p));
    }
    Some((a.to_array(), b.to_array()))
}

/// Where each of the weapons of `sizes` (how long, and how wide across the wall) hangs:
/// the first row with the room for it, as many slots of [`SLOT`] side by side as its
/// width takes. For each, the point of the wall under which it is centred (its foot at
/// that height, [`OFF_WALL`] out) and the way into the room; `None` when no row takes it.
fn wall_spots(panels: &[Panel], sizes: &[(f32, f32)]) -> Vec<Option<([f32; 3], [f32; 3])>> {
    let rows: Vec<(&Panel, f32, f32)> = panels.iter().flat_map(|p| p.rows.iter().map(move |&(z, high)| (p, z, high))).collect();
    let mut used = vec![0usize; rows.len()];
    sizes
        .iter()
        .map(|&(long, wide)| {
            let need = ((wide + 4.0) / SLOT).ceil().max(1.0) as usize;
            rows.iter().enumerate().find_map(|(i, &(p, z, high))| {
                let run = [p.to[0] - p.from[0], p.to[1] - p.from[1]];
                let width = run[0].abs() + run[1].abs();
                let slots = (width / SLOT) as usize;
                if long > high || used[i] + need > slots {
                    return None;
                }
                let along = (width - slots as f32 * SLOT) / 2.0 + (used[i] as f32 + need as f32 / 2.0) * SLOT;
                used[i] += need;
                let at = |a: usize| p.from[a] + run[a] / width * along + p.out[a] * OFF_WALL;
                Some(([at(0), at(1), z], [p.out[0], p.out[1], 0.0]))
            })
        })
        .collect()
}

/// A page's placements: the items with bounds (weapons) long enough to hang go on the
/// walls, the rest on the counters, and what finds those full on the walls.
fn lay_out(panels: &[Panel], items: &[(FormId, Option<ItemBounds>)], counters: &[([f32; 3], f32)]) -> Vec<Job> {
    let room = counters.len() * ON_COUNTER;
    let sides = |(lo, hi): ItemBounds| {
        let mut s = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
        s.sort_by(f32::total_cmp);
        s
    };
    let lie = |base: FormId, i: usize| shown_spot(counters, i).map(|pos| Job::Place { base, pos, rot: [0.0; 3], role: Role::Shown, entry: None });
    let (mut jobs, mut hung, mut lying) = (Vec::new(), Vec::new(), 0);
    for &(base, bounds) in items {
        match bounds {
            Some(b) if sides(b)[2] >= HANG_MIN || lying >= room => hung.push((base, b)),
            _ => {
                jobs.extend(lie(base, lying));
                lying += 1;
            }
        }
    }
    let sizes: Vec<(f32, f32)> = hung.iter().map(|&(_, b)| (sides(b)[2], sides(b)[1])).collect();
    for ((base, (lo, hi)), at) in hung.into_iter().zip(wall_spots(panels, &sizes)) {
        if let Some((at, out)) = at {
            let (rot, offset) = hang(lo, hi, out);
            jobs.push(Job::Place { base, pos: std::array::from_fn(|i| at[i] + offset[i]), rot, role: Role::Hung, entry: None });
        } else {
            jobs.extend(lie(base, lying));
            lying += 1;
        }
    }
    jobs
}

/// How an item with these bounds hangs flat against a wall
/// whose normal into the room is `out` (level, along an axis): its longest side up, the
/// end reaching further from its origin at the top (a hand holds it at the origin, so that
/// is a gun's muzzle or a blade's tip [hypothesis from how the models are made]), its
/// thinnest side out of the wall. Returns the reference's angles, and where its origin
/// goes from the point of the wall under which it is centred, its foot at that height.
fn hang(lo: [f32; 3], hi: [f32; 3], out: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    let size = |i: usize| hi[i] - lo[i];
    let long = (0..3).max_by(|&a, &b| size(a).total_cmp(&size(b))).unwrap_or(1);
    let thin = (0..3).filter(|&i| i != long).min_by(|&a, &b| size(a).total_cmp(&size(b))).unwrap_or(0);
    let wide = 3 - long - thin;
    let tip = if lo[long] + hi[long] >= 0.0 { 1.0 } else { -1.0 };
    // Where each of the model's axes points, as the rotation's columns.
    let mut to = [[0.0f32; 3]; 3];
    to[long] = [0.0, 0.0, tip];
    to[thin] = out;
    to[wide] = [out[1], -out[0], 0.0];
    let det = |t: &[[f32; 3]; 3]| {
        t[0][0] * (t[1][1] * t[2][2] - t[1][2] * t[2][1]) - t[1][0] * (t[0][1] * t[2][2] - t[0][2] * t[2][1]) + t[2][0] * (t[0][1] * t[1][2] - t[0][2] * t[1][1])
    };
    if det(&to) < 0.0 {
        to[wide] = [-to[wide][0], -to[wide][1], 0.0];
    }
    let mut m = [0.0f32; 9];
    for (c, col) in to.iter().enumerate() {
        for r in 0..3 {
            m[r * 3 + c] = col[r];
        }
    }
    // The model's point that goes on the spot: the foot end, the back face, centred across.
    let mut p = [0.0f32; 3];
    p[long] = if tip > 0.0 { lo[long] } else { hi[long] };
    p[thin] = lo[thin];
    p[wide] = (lo[wide] + hi[wide]) / 2.0;
    let offset = std::array::from_fn(|r| -(m[r * 3] * p[0] + m[r * 3 + 1] * p[1] + m[r * 3 + 2] * p[2]));
    (fnv_world::transform::ref_angles(&m), offset)
}

/// Run the placements, returning what each made.
fn run_jobs(rt: &mut crate::script::Runtime, cell: Option<FormId>, jobs: Vec<Job>) -> Vec<(FormId, Role, Option<Entry>)> {
    let mut made = Vec::new();
    for j in jobs {
        if let Job::Place { base, pos, rot, role, entry } = j {
            match rt.game.place_for_test_room_rotated(base, cell, pos, rot) {
                Ok(id) => made.push((id, role, entry)),
                Err(e) => debug!("test room: {base} not placed: {e}"),
            }
        }
    }
    made
}

/// Delete references of the room's, so that nothing keeps them, and tell collision and
/// drawing (as a change with no pick-up sound and no theft). Returns how many went.
fn take_out(sim: &mut SimState, changed: &mut MessageWriter<crate::RefChanged>, gone: impl IntoIterator<Item = FormId>) -> usize {
    let mut n = 0;
    for id in gone {
        if sim.world.peek(id).is_some_and(|s| !s.deleted()) && sim.world.set_deleted(id, true).is_ok() {
            changed.write(crate::RefChanged::restored(id.0));
            n += 1;
        }
    }
    n
}

/// The actors a station spawns, in name order: named ones of the record type.
fn actor_list(sim: &SimState, sig: &[u8; 4]) -> Vec<FormId> {
    let mut v: Vec<(String, FormId)> = sim
        .forms
        .bases
        .values()
        .filter(|b| b.sig == *sig && matches!(b.data, BaseData::Actor(_)))
        .filter_map(|b| Some((b.name.clone().filter(|n| !n.trim().is_empty())?, b.id)))
        .collect();
    v.sort();
    v.dedup_by(|a, b| a.0 == b.0);
    v.into_iter().map(|(_, id)| id).collect()
}

/// How far the crosshair reaches for `testroom place`.
const PLACE_REACH: f32 = 3000.0;

/// A piece of the layout let go of: no longer tracked, labelled or used as a station or
/// locker; its layout entry back.
fn forget(r: &mut TestRoom, id: FormId) -> Option<Entry> {
    r.labels.remove(&id.0);
    r.stations.remove(&id.0);
    r.lockers.retain(|(l, _)| *l != id);
    r.hall.retain(|c| *c != id);
    r.pieces.remove(&id.0)
}

fn msg(corner:&mut Option<ResMut<crate::corner_messages::CornerMessages>>, text: String) {
    info!("test room: {text}");
    if let Some(m) = corner.as_deref_mut() {
        m.push(crate::script_events::Note { text, icon: None, seconds: Some(2.0), already_queued: false, source: None });
    }
}

/// Between finding the crosshair's target and activating it: the hall's lockers and
/// stations go by their own names, and E on a station is the room's, not the locker's.
fn stations(mut r: ResMut<TestRoom>, mut target: ResMut<crate::activate::Target>, input: crate::bindings::ControlInput) {
    let Some(t) = target.0.as_mut() else { return };
    if let Some(label) = r.labels.get(&t.form_id) {
        if t.name != *label {
            t.name = label.clone();
        }
    }
    if let Some(s) = r.stations.get(&t.form_id).copied() {
        if input.just_pressed(crate::bindings::Control::Activate) {
            r.station_pressed = Some(s);
            target.0 = None;
        }
    }
}
/// Actors summoned at most at once.
pub const ACTORS: usize = 10;

pub struct TestRoomPlugin;

impl Plugin for TestRoomPlugin {
    fn build(&self, app: &mut App) {
        tape::add(app);
        // With the activation, so a fixed side of the frame's scripts and moves (#7899).
        app.init_resource::<TestRoom>().add_systems(Update, (open_on_start, room).chain().in_set(crate::PlaySet::Activation)).add_systems(
            Update,
            stations
                .in_set(crate::PlaySet::Activation)
                .after(crate::activate::find_target)
                .before(crate::activate::activate)
                .run_if(in_state(crate::PlayState::Playing)),
        );
    }
}

/// The launcher's Open test room (`NVF_TEST_ROOM=1`, nvf-launcher `Start::TestRoom`): once
/// the loaded game can be played, ask for the room's first page, once a run.
fn open_on_start(
    mut r: ResMut<TestRoom>,
    player: Option<Res<crate::player::Player>>,
    loading: Option<Res<crate::loading::Loading>>,
    script: Option<Res<ScriptState>>,
    state: Option<Res<State<crate::PlayState>>>,
    mut done: Local<bool>,
) {
    if *done || std::env::var_os(ENV).is_none_or(|v| v != "1" && v != "vegas") {
        return;
    }
    let in_game = state.as_deref().is_some_and(|s| *s.get() == crate::PlayState::Playing);
    let playing = in_game && player.is_some() && script.as_deref().is_some_and(|s| s.rt.is_some()) && !loading.as_deref().is_some_and(|l| l.active());
    if playing {
        *done = true;
        info!("test room: opened by the launcher");
        r.asked.push(Ask::Go { filter: Filter::word("weapons").expect("known"), page: 1 });
    }
}

/// The page's items, `per` a page, in a steady order (by record type, then name). Shown
/// once each: items without a name (not meant to be picked up) are left out, and of items
/// of one record type with the same name the latest plugin's is kept [design: Light,
/// 2026-12-05, the same item from several plugins shown once].
pub fn page_items(sim: &SimState, filter: &Filter, page: usize, per: usize) -> (Vec<FormId>, usize) {
    let mut one: std::collections::BTreeMap<([u8; 4], String), FormId> = std::collections::BTreeMap::new();
    for b in sim.forms.bases.values() {
        if !matches!(b.data, BaseData::Item(_)) || !filter.takes(&b.sig, b.edid.as_deref(), b.name.as_deref()) {
            continue;
        }
        let Some(name) = b.name.as_deref().map(str::trim).filter(|n| !n.is_empty()) else { continue };
        // FormIDs grow with the load order: the larger is the later plugin's.
        let e = one.entry((b.sig, name.to_ascii_lowercase())).or_insert(b.id);
        *e = (*e).max(b.id);
    }
    let total = one.len();
    let start = (page.max(1) - 1).saturating_mul(per);
    (one.into_values().skip(start).take(per).collect(), total)
}

/// Where item `i` of a page lies: rows of [`ROW`], [`GAP`] apart, starting [`AHEAD`] in
/// front of `feet` along `heading` (radians, compass: 0 north, clockwise), centred.
pub fn spot(feet: [f32; 3], heading: f32, i: usize) -> [f32; 3] {
    let (col, row) = ((i % ROW) as f32, (i / ROW) as f32);
    let (fx, fy) = (heading.sin(), heading.cos());
    let (rx, ry) = (fy, -fx);
    let side = (col - (ROW as f32 - 1.0) / 2.0) * GAP;
    let ahead = AHEAD + row * GAP;
    [feet[0] + fx * ahead + rx * side, feet[1] + fy * ahead + ry * side, feet[2] + 8.0]
}

/// Horizontal distance between two points.
fn flat_dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

#[allow(clippy::too_many_arguments)]
fn room(
    mut r: ResMut<TestRoom>,
    mut sim: ResMut<SimState>,
    mut script: Option<ResMut<ScriptState>>,
    loc: Option<Res<crate::Location>>,
    player: Option<Res<crate::player::Player>>,
    loading: Option<Res<crate::loading::Loading>>,
    mut travel: MessageWriter<crate::loading::TravelRequest>,
    mut changed: MessageWriter<crate::RefChanged>,
    mut corner: Option<ResMut<crate::corner_messages::CornerMessages>>,
    d: Res<crate::PlayWorld>,
    mut models: ModelCtx,
    mut phys: ResMut<crate::phys::PhysState>,
) {
    // The room: a shell named with `testroom shell`; else, unless `testroom here`, the void
    // cell (TestDance has no floor of its own [observed: Light, 2026-12-04, the items fell])
    // furnished with the hall's building, arrived at where that hall says.
    let hall_mode = r.shell.is_none() && !r.here;
    let shell_name = if hall_mode { Some(DEFAULT_SHELL.to_string()) } else { r.shell.clone() };
    let shell = shell_name.as_ref().and_then(|n| sim.refs.cell_edids.get(&n.to_ascii_lowercase()).copied());
    let hall = hall_of(&sim);
    for ask in std::mem::take(&mut r.asked) {
        match ask {
            Ask::Shell(name) => {
                if sim.refs.cell_edids.contains_key(&name.to_ascii_lowercase()) {
                    r.out.push(format!("Test room: the shell is now {name}"));
                    r.shell = Some(name);
                } else {
                    r.out.push(format!("Test room: no cell named {name}"));
                }
            }
            Ask::Clear => {
                let n = take_out(&mut sim, &mut changed, std::mem::take(&mut r.placed));
                r.out.push(format!("Test room: {n} item(s) taken away"));
            }
            Ask::Go { filter, page } => {
                if let (Some(cell), Some(name)) = (shell, shell_name.as_deref()) {
                    // With a hall, the player arrives inside the copied building: also
                    // when already in the void cell but somewhere else in it.
                    let at = match (hall_mode, hall) {
                        (true, Some((h, from))) => arrival(&sim, h, from),
                        (true, None) => {
                            r.out.push("Test room: this load order has no building for it".into());
                            continue;
                        }
                        _ => crate::player::safe::cell_spot(sim.refs, cell.0).map(|at| (at.feet, at.heading)),
                    };
                    let Some((feet, heading)) = at else {
                        r.out.push(format!("Test room: {name} has no marker or door to arrive at"));
                        continue;
                    };
                    let in_cell = loc.as_deref().and_then(|l| l.interior) == Some(cell.0);
                    let far = player.as_deref().is_none_or(|p| flat_dist(p.feet, feet) > ARRIVED_WITHIN);
                    if !in_cell || (hall_mode && far) {
                        travel.write(crate::loading::TravelRequest(crate::Travel { world: None, interior: Some(cell.0), feet, heading_deg: heading.to_degrees(), pitch_deg: None }));
                        info!("test room: travel to {name} at ({:.0}, {:.0}, {:.0})", feet[0], feet[1], feet[2]);
                        r.out.push(format!("Test room: going to {name}"));
                        r.going = Some((feet, 0));
                    }
                }
                r.pending = Some((filter, page));
            }
            Ask::List => {
                r.pending_list = true;
            }
            Ask::Actors(text) => {
                r.pending_actors = Some(text);
            }
            e @ (Ask::Place(_) | Ask::Turn(_) | Ask::Remove | Ask::Save) => r.edits.push(e),
            Ask::Instant => {
                r.instant = true;
                r.out.push("Test room: the rest goes up at once".into());
            }
            Ask::Here => {
                r.here = true;
                r.shell = None;
                r.out.push("Test room: pages are laid out where you stand".into());
            }
        }
    }
    if std::mem::take(&mut r.pending_list) {
        if r.page_bases.is_empty() {
            r.out.push("Test room: nothing laid out".into());
        }
        let lines: Vec<String> = r
            .page_bases
            .iter()
            .enumerate()
            .map(|(i, b)| {
                let f = sim.forms.bases.get(b);
                format!("row {} col {}: {} ({})", i / ROW + 1, i % ROW + 1, f.and_then(|f| f.name.clone()).unwrap_or_default(), f.and_then(|f| f.edid.clone()).unwrap_or_else(|| format!("{b}")))
            })
            .collect();
        r.out.extend(lines);
    }
    let arrived = shell.is_none_or(|c| loc.as_deref().and_then(|l| l.interior) == Some(c.0));
    let ready = arrived && !loading.as_deref().is_some_and(|l| l.active());
    if !ready {
        return;
    }
    let Some(p) = player.as_deref() else { return };
    // A travel sent: wait until the player stands where it went (it goes out a frame or two
    // later, under a loading screen), or give up waiting and lay out where they are.
    if let Some((to, waited)) = r.going {
        if flat_dist(p.feet, to) > ARRIVED_WITHIN && waited < ARRIVE_FRAMES {
            r.going = Some((to, waited + 1));
            return;
        }
        if waited >= ARRIVE_FRAMES {
            warn!("test room: the player never reached ({:.0}, {:.0}, {:.0}); laying out at ({:.0}, {:.0}, {:.0})", to[0], to[1], to[2], p.feet[0], p.feet[1], p.feet[2]);
        }
        r.going = None;
    }
    let (feet, heading) = (p.feet, p.heading);
    // The hall (its building, benches, range, lockers and stations) planned once a run,
    // then put up below: the building at once, the rest a few pieces a frame.
    if hall_mode && (r.pending.is_some() || r.pending_actors.is_some() || r.station_pressed.is_some()) && r.queue.is_empty() {
        if let (Some((h, from)), Some(cell), Some(rt)) = (hall, shell, script.as_deref_mut().and_then(|s| s.rt.as_mut())) {
            // The live world sits in the simulation between script runs (`with_world`).
            let still = r.hall.first().is_some_and(|c| sim.world.peek(*c).is_some_and(|s| !s.deleted() && s.enabled()));
            if !still {
                // What a save made in the room, or an earlier build, left there goes once
                // the new building stands.
                r.stale = sim.world.created().filter(|(_, s)| s.cell == Some(cell) && !s.deleted()).map(|(id, _)| id).collect();
                r.placed.clear();
                r.actors.clear();
                r.dropped.clear();
                let layout = load_layout(h);
                r.counters = layout.iter().filter(|e| e.edid.eq_ignore_ascii_case(COUNTER)).map(|e| (e.pos, e.deg)).collect();
                let (jobs, at_once) = plan_hall(&sim, &rt.game.data.edids, h, from, &layout);
                info!("test room: building the hall from {}: {} piece(s), the building's {at_once} at once; {} left from before", h.cell, jobs.len(), r.stale.len());
                r.at_once = at_once;
                r.settle = Some(0);
                r.hall.clear();
                r.pieces.clear();
                r.labels.clear();
                r.stations.clear();
                r.lockers.clear();
                r.filled.clear();
                r.built = 0;
                r.total = jobs.len();
                r.queue = jobs.into();
            }
        }
    }
    // In the hall a page of weapons hangs on the walls (the small ones lie on the
    // counters), a page of anything else lies on the counters; queued behind the hall.
    if let (true, Some((h, _))) = (hall_mode, hall) {
        if let Some((filter, page)) = r.pending.take() {
            let per = if Filter::word("weapons") == Some(filter.clone()) { WALL_PAGE } else { (r.counters.len() * ON_COUNTER).max(1) };
            let (items, total) = page_items(&sim, &filter, page, per);
            let pages = total.div_ceil(per).max(1);
            r.page_bases = items.clone();
            r.shown = Some((filter, page, pages));
            // A page still going up goes with the one before: its items not yet placed are
            // dropped from the queue.
            let mut gone = std::mem::take(&mut r.placed);
            let mut unplaced = 0;
            r.queue.retain(|j| match j {
                Job::Clear(ids) => {
                    gone.extend_from_slice(ids);
                    false
                }
                Job::Place { role: Role::Shown | Role::Hung, .. } => {
                    unplaced += 1;
                    false
                }
                Job::Place { .. } => true,
            });
            r.total = r.total.saturating_sub(unplaced);
            r.queue.push_back(Job::Clear(gone));
            let sized: Vec<(FormId, Option<ItemBounds>)> = items
                .into_iter()
                .map(|base| {
                    let weapon = sim.forms.sig(base) == Some(*b"WEAP");
                    let path = weapon.then(|| crate::dropped::created_model_path(&d, &sim.world, base, None, 0)).flatten();
                    (base, path.and_then(|p| drawn_bounds(&mut models, &p)))
                })
                .collect();
            let jobs = lay_out(h.panels, &sized, &r.counters);
            r.total += jobs.len();
            r.queue.extend(jobs);
            let line = format!("Test room: page {page} of {pages} ({total} in all)");
            msg(&mut corner, line.clone());
            r.out.push(format!("{line}; testroom <kind> <page>, or the Next page station"));
        }
    }
    if !r.queue.is_empty() {
        let Some(rt) = script.as_deref_mut().and_then(|s| s.rt.as_mut()) else { return };
        // The building goes up in one frame, so there is a floor under the player at once.
        let at_once = std::mem::take(&mut r.at_once);
        let n = if r.instant { r.queue.len() } else if at_once > 0 { at_once } else { PER_FRAME };
        let mut jobs: Vec<Job> = (0..n).filter_map(|_| r.queue.pop_front()).collect();
        for j in &mut jobs {
            if let Job::Clear(gone) = j {
                take_out(&mut sim, &mut changed, std::mem::take(gone));
            }
        }
        let cell = shell;
        let made = crate::script::with_world(rt, &mut sim, |rt| run_jobs(rt, cell, jobs));
        for (id, role, entry) in made {
            if let Some(l) = role.label() {
                r.labels.insert(id.0, l);
            }
            if let Some(e) = entry {
                r.pieces.insert(id.0, e);
            }
            match role {
                Role::Building => r.hall.push(id),
                Role::Station(s) => {
                    r.stations.insert(id.0, s);
                    r.hall.push(id);
                }
                Role::Locker(k) => {
                    r.lockers.push((id, k));
                    r.hall.push(id);
                }
                Role::Shown => r.placed.push(id),
                Role::Hung => {
                    // Before its collision is made (`phys`'s `RefChanged` pass).
                    if let Some(at) = sim.world.peek(id).map(|s| s.pos) {
                        phys.pin_created(id.0, at);
                    }
                    r.placed.push(id);
                }
            }
            r.built += 1;
        }
        // Lockers filled once the queue is done, each once.
        let lockers: Vec<(FormId, usize)> = r.lockers.iter().filter(|(id, _)| !r.filled.contains(&id.0)).copied().collect();
        if r.queue.is_empty() && !lockers.is_empty() {
            r.filled.extend(lockers.iter().map(|(id, _)| id.0));
            let fills: Vec<(FormId, Vec<FormId>)> = lockers.iter().map(|(id, k)| (*id, page_items(&sim, &Filter::word(KINDS[*k].0).expect("known kind"), 1, usize::MAX).0)).collect();
            let given = crate::script::with_world(rt, &mut sim, |rt| fills.iter().map(|(id, items)| items.iter().filter(|i| rt.game.world.add_item(*id, **i, 1).is_ok()).count()).sum::<usize>());
            info!("test room: lockers filled: {given} item(s) in {}", lockers.len());
        }
        let step = (r.total / 10).max(1);
        if r.queue.is_empty() || r.built / step != r.shown_step {
            r.shown_step = r.built / step;
            let text = if r.queue.is_empty() { READY.to_string() } else { format!("Test room: building {}/{}", r.built, r.total) };
            let seconds = if r.queue.is_empty() { 4.0 } else { 1.0 };
            // Progress only while nothing waits to be shown (they would trail the build).
            if let Some(m) = corner.as_deref_mut().filter(|m| r.queue.is_empty() || m.waiting() == 0) {
                m.push(crate::script_events::Note { text: text.clone(), icon: None, seconds: Some(seconds), already_queued: false, source: None });
            }
            if r.queue.is_empty() {
                info!("test room: the hall is up: {} piece(s), {} station(s), {} locker(s), {} shown", r.hall.len(), r.stations.len(), r.lockers.len(), r.placed.len());
                r.out.push(READY.into());
                r.instant = false;
            }
        }
    }
    // A few frames after the building went up: what was in the room before is taken away,
    // and a player not standing on the floor goes to the door.
    if let Some(waited) = r.settle.filter(|_| r.at_once == 0) {
        if waited < SETTLE_FRAMES {
            r.settle = Some(waited + 1);
        } else {
            r.settle = None;
            let gone = take_out(&mut sim, &mut changed, std::mem::take(&mut r.stale));
            if gone > 0 {
                info!("test room: {gone} reference(s) left from before taken away");
            }
            if let (true, Some((h, from)), Some(cell)) = (hall_mode, hall, shell) {
                info!("test room: the player stands at ({:.0}, {:.0}, {:.0}), the floor at z {:.0}", feet[0], feet[1], feet[2], h.floor);
                if (feet[2] - h.floor).abs() > OFF_FLOOR {
                    if let Some((to, facing)) = arrival(&sim, h, from) {
                        warn!("test room: the player is not on the floor (z {:.0}); back to where one arrives", feet[2]);
                        travel.write(crate::loading::TravelRequest(crate::Travel { world: None, interior: Some(cell.0), feet: to, heading_deg: facing.to_degrees(), pitch_deg: None }));
                    }
                }
            }
        }
    }
    // Build mode: pieces placed, turned and taken away in the running game, and the layout
    // saved for the next time the room is built.
    for e in std::mem::take(&mut r.edits) {
        let Some(rt) = script.as_deref_mut().and_then(|s| s.rt.as_mut()) else { return };
        // The piece under the crosshair, at any range, when it is one of the layout's.
        let aimed = rt.game.senses.crosshair_far.or(rt.game.senses.crosshair_ref).filter(|id| r.pieces.contains_key(&id.0));
        match e {
            Ask::Place(edid) => {
                let at = rt.game.senses.reticle.and_then(|t| t.point(PLACE_REACH)).unwrap_or_else(|| {
                    let (fx, fy) = (heading.sin(), heading.cos());
                    [feet[0] + fx * AHEAD, feet[1] + fy * AHEAD, feet[2]]
                });
                // Facing the player, in whole degrees.
                let deg = ((heading + std::f32::consts::PI).to_degrees().rem_euclid(360.0)).round();
                let entry = Entry { edid: edid.clone(), pos: at, deg, role: Role::Building };
                match entry_job(&rt.game.data.edids, &entry) {
                    Some(j) => {
                        r.queue.push_back(j);
                        r.total += 1;
                        msg(&mut corner, format!("Placed {edid}"));
                    }
                    None => msg(&mut corner, format!("No {edid} in the load order")),
                }
            }
            Ask::Turn(_) | Ask::Remove if aimed.is_none() => {
                msg(&mut corner, "Aim at a piece of the room first".into());
            }
            Ask::Turn(by) => {
                let id = aimed.expect("checked");
                let entry = forget(&mut r, id);
                take_out(&mut sim, &mut changed, [id]);
                if let Some(mut e) = entry {
                    e.deg = (e.deg + by).rem_euclid(360.0);
                    if let Some(j) = entry_job(&rt.game.data.edids, &e) {
                        r.queue.push_back(j);
                        r.total += 1;
                        msg(&mut corner, format!("Turned {} to {:.0} degrees", e.edid, e.deg));
                    }
                }
            }
            Ask::Remove => {
                let id = aimed.expect("checked");
                let entry = forget(&mut r, id);
                take_out(&mut sim, &mut changed, [id]);
                msg(&mut corner, format!("Removed {}", entry.map_or_else(|| format!("{id}"), |e| e.edid)));
            }
            Ask::Save => {
                let mut entries: Vec<Entry> = r.pieces.values().cloned().collect();
                entries.sort_by(|a, b| (a.edid.as_str(), a.pos[0] as i32, a.pos[1] as i32).cmp(&(b.edid.as_str(), b.pos[0] as i32, b.pos[1] as i32)));
                match hall.and_then(|(h, _)| layout_path(h)).map(|p| (std::fs::write(&p, format_layout(&entries)), p)) {
                    Some((Ok(()), p)) => {
                        r.out.push(format!("Test room: {} piece(s) saved to {}", entries.len(), p.display()));
                        msg(&mut corner, format!("Layout saved ({} pieces)", entries.len()));
                    }
                    Some((Err(err), p)) => msg(&mut corner, format!("Layout not saved: {}: {err}", p.display())),
                    None => msg(&mut corner, "Layout not saved: no NVForever folder".into()),
                }
            }
            _ => {}
        }
    }
    // A station used: an actor spawned on the range, or the spawned ones taken away.
    if let Some(s) = r.station_pressed.take() {
        let Some(rt) = script.as_deref_mut().and_then(|s| s.rt.as_mut()) else { return };
        match s {
            Station::NextPage => {
                let next = r.shown.as_ref().map(|(f, page, pages)| (f.clone(), if page >= pages { 1 } else { page + 1 }));
                r.pending = next.or_else(|| Filter::word("weapons").map(|f| (f, 1)));
            }
            Station::RemoveActors => {
                let n = take_out(&mut sim, &mut changed, std::mem::take(&mut r.actors));
                msg(&mut corner, format!("{n} spawned actor(s) removed"));
            }
            Station::Raise(i) => {
                let b = &buttons::RAISES[i];
                match crate::script::with_world(rt, &mut sim, |rt| rt.game.raise_for_test_room(b.code, b.step)) {
                    Ok(now) => msg(&mut corner, format!("{} +{}: now {now:.0}", b.name, b.step)),
                    Err(e) => msg(&mut corner, format!("{} not raised: {e}", b.name)),
                }
            }
            Station::LevelUp => {
                let level = crate::script::with_world(rt, &mut sim, |rt| fnv_game::levelup::advance(&mut rt.game));
                msg(&mut corner, format!("Level {level}"));
            }
            Station::DropAid => {
                let Some((h, _)) = hall.filter(|_| hall_mode) else { return };
                if r.bag.is_empty() {
                    r.bag = buttons::medicine(&sim, &rt.game.data.ingestibles);
                }
                if r.seed == 0 {
                    r.seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64) | 1;
                }
                let r = &mut *r;
                let Some(base) = buttons::draw(&mut r.bag, &mut r.seed) else {
                    msg(&mut corner, "No health items in this load order".into());
                    return;
                };
                let cell = shell;
                match crate::script::with_world(rt, &mut sim, |rt| rt.game.place_for_test_room(base, cell, h.drop, 0.0)) {
                    Ok(id) => {
                        r.dropped.push_back(id);
                        if r.dropped.len() > DROPPED {
                            take_out(&mut sim, &mut changed, r.dropped.pop_front());
                        }
                        let name = sim.forms.bases.get(&base).and_then(|b| b.name.clone()).unwrap_or_else(|| format!("{base}"));
                        msg(&mut corner, format!("Dropped: {name}"));
                    }
                    Err(e) => msg(&mut corner, format!("Not dropped: {e}")),
                }
            }
            Station::SpawnNpc | Station::SpawnCreature => {
                let sig: &[u8; 4] = if s == Station::SpawnNpc { b"NPC_" } else { b"CREA" };
                let list = actor_list(&sim, sig);
                let at_n = if s == Station::SpawnNpc { r.next_npc } else { r.next_creature } % list.len().max(1);
                if let Some(base) = list.get(at_n).copied() {
                    if s == Station::SpawnNpc {
                        r.next_npc = at_n + 1;
                    } else {
                        r.next_creature = at_n + 1;
                    }
                    let Some((h, _)) = hall else { return };
                    let n = (r.actors.len() % 5) as f32;
                    let (first, step, facing) = h.spawn;
                    let at = [first[0] + step[0] * n, first[1] + step[1] * n, h.floor + 16.0];
                    let cell = shell;
                    let made = crate::script::with_world(rt, &mut sim, |rt| rt.game.place_for_test_room(base, cell, at, facing).ok());
                    let name = sim.forms.bases.get(&base).and_then(|b| b.name.clone()).unwrap_or_else(|| format!("{base}"));
                    if let Some(id) = made {
                        r.actors.push(id);
                        msg(&mut corner, format!("Spawned {name} ({} of {})", at_n + 1, list.len()));
                    }
                }
            }
        }
    }
    // Actors summoned in a line further ahead than the items.
    if let Some(text) = r.pending_actors.take() {
        let Some(rt) = script.as_deref_mut().and_then(|s| s.rt.as_mut()) else { return };
        let bases: Vec<FormId> = sim
            .forms
            .bases
            .values()
            .filter(|b| matches!(b.data, BaseData::Actor(_)) && Filter::Find(text.clone()).takes(&b.sig, b.edid.as_deref(), b.name.as_deref()))
            .map(|b| b.id)
            .take(ACTORS)
            .collect();
        take_out(&mut sim, &mut changed, std::mem::take(&mut r.actors));
        let cell = shell;
        let made = crate::script::with_world(rt, &mut sim, |rt| {
            let here = rt.game.world.get(FormId::PLAYER_REF).ok().and_then(|s| s.cell).or(cell);
            bases
                .iter()
                .enumerate()
                .filter_map(|(i, b)| {
                    let mut at = spot(feet, heading, i);
                    // A row of its own, past the items' ten rows.
                    let (fx, fy) = (heading.sin(), heading.cos());
                    at[0] += fx * GAP * 12.0;
                    at[1] += fy * GAP * 12.0;
                    rt.game.place_for_test_room(*b, here, at, heading + std::f32::consts::PI).ok()
                })
                .collect::<Vec<_>>()
        });
        r.out.push(format!("Test room: {} actor(s) matching \"{text}\" summoned", made.len()));
        r.actors = made;
    }
    // Lay the page out once the player stands in the room.
    let Some((filter, page)) = r.pending.clone() else { return };
    let Some(rt) = script.as_deref_mut().and_then(|s| s.rt.as_mut()) else { return };
    r.pending = None;
    let (items, total) = page_items(&sim, &filter, page, PAGE);
    r.page_bases = items.clone();
    take_out(&mut sim, &mut changed, std::mem::take(&mut r.placed));
    let (placed, failed) = crate::script::with_world(rt, &mut sim, |rt| {
        // The player's own cell: the shell, or wherever they stand.
        let cell = rt.game.world.get(FormId::PLAYER_REF).ok().and_then(|s| s.cell).or(shell);
        let (mut placed, mut failed) = (Vec::new(), 0usize);
        for (i, base) in items.iter().enumerate() {
            match rt.game.place_for_test_room(*base, cell, spot(feet, heading, i), heading) {
                Ok(id) => placed.push(id),
                Err(e) => {
                    failed += 1;
                    debug!("test room: {base} not placed: {e}");
                }
            }
        }
        (placed, failed)
    });
    let pages = total.div_ceil(PAGE).max(1);
    info!("test room: page {page} of {pages}: {} item(s) laid out, {failed} not placed, {total} in all", placed.len());
    r.out.push(format!("Test room: page {page} of {pages} ({} laid out, {failed} not placed, {total} in all)", placed.len()));
    r.placed = placed;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_console_words() {
        assert_eq!(Ask::parse("").unwrap(), Ask::Go { filter: Filter::Types(&[b"WEAP"]), page: 1 });
        assert_eq!(Ask::parse("armor 3").unwrap(), Ask::Go { filter: Filter::Types(&[b"ARMO"]), page: 3 });
        assert_eq!(Ask::parse("find Grenade").unwrap(), Ask::Go { filter: Filter::Find("grenade".into()), page: 1 });
        assert_eq!(Ask::parse("clear").unwrap(), Ask::Clear);
        assert_eq!(Ask::parse("shell TestDance").unwrap(), Ask::Shell("TestDance".into()));
        assert_eq!(Ask::parse("list").unwrap(), Ask::List);
        assert_eq!(Ask::parse("actors Brahmin").unwrap(), Ask::Actors("brahmin".into()));
        assert!(Ask::parse("actors").is_err());
        assert!(Ask::parse("hats").is_err());
        assert!(Ask::parse("weapons 0").is_err());
        assert_eq!(Ask::parse("here").unwrap(), Ask::Here);
    }

    #[test]
    fn rows_lie_ahead_and_centred() {
        // Facing north (heading 0): the first row 160 ahead (+y), centred on x.
        let a = spot([0.0, 0.0, 0.0], 0.0, 0);
        let b = spot([0.0, 0.0, 0.0], 0.0, ROW - 1);
        assert!((a[1] - AHEAD).abs() < 1e-3 && (b[1] - AHEAD).abs() < 1e-3);
        assert!((a[0] + b[0]).abs() < 1e-3, "centred: {a:?} {b:?}");
        // The next row is one gap further.
        let c = spot([0.0, 0.0, 0.0], 0.0, ROW);
        assert!((c[1] - AHEAD - GAP).abs() < 1e-3);
    }

    #[test]
    fn the_hall_keeps_the_building_and_drops_the_clutter() {
        let church = &halls::CHURCH;
        assert!(church.keeps(b"STAT", "DLC04CathedralIntWalls01"));
        assert!(!church.keeps(b"STAT", "FXLightBeam02"));
        assert!(church.keeps(b"STAT", "DLC04Altar01"));
        assert!(church.keeps(b"LIGH", "IndLightAmbWarm"));
        assert!(!church.keeps(b"STAT", "DLC04Pew01STATIC"));
        assert!(!church.keeps(b"STAT", "RockCanyonRubblePile05rad287"));
        assert!(!church.keeps(b"STAT", "COCMarkerHeading"));
        assert!(!church.keeps(b"CONT", "DLC04CathedralChest"));
        let vegas = &halls::VEGAS;
        for edid in ["OffRmWall01", "OffRmMid02", "OffRmCorIn01", "OffRmWallExSm01"] {
            assert!(vegas.keeps(b"STAT", edid), "{edid}");
        }
        assert!(vegas.keeps(b"LIGH", "VaultWarm512"));
        assert!(!vegas.keeps(b"STAT", "ruler"));
        assert!(!vegas.keeps(b"NPC_", "TestingDummy"));
        assert_eq!(Ask::parse("instant").unwrap(), Ask::Instant);
    }

    #[test]
    fn shown_items_sit_over_their_counters() {
        let counters = counters_of(&halls::CHURCH);
        assert_eq!(counters.len(), COUNTERS);
        for i in 0..COUNTERS * ON_COUNTER {
            let s = shown_spot(&counters, i).expect("on a counter");
            let c = counters[i / ON_COUNTER].0;
            // Within the counter's top: 128 either way along it, -58 to 24 across it.
            assert!((s[0] - c[0]).abs() < 128.0 && (-58.0..24.0).contains(&(s[1] - c[1])), "item {i} at {s:?}, counter at {c:?}");
            assert!(s[2] > c[2] + 75.0);
        }
        assert_eq!(shown_spot(&counters, COUNTERS * ON_COUNTER), None);
        // Turned a quarter, the row runs the other way.
        let quarter = shown_spot(&[([0.0, 0.0, 0.0], 90.0)], 0).expect("on it");
        assert!((quarter[0] + 17.0).abs() < 1e-3 && (quarter[1] - 90.0).abs() < 1e-3, "{quarter:?}");
        // Every locker kind is a word `testroom` knows.
        for (word, _) in KINDS {
            assert!(Filter::word(word).is_some(), "{word}");
        }
    }

    fn counters_of(hall: &Hall) -> Vec<([f32; 3], f32)> {
        (hall.furnish)().iter().filter(|e| e.edid == COUNTER).map(|e| (e.pos, e.deg)).collect()
    }

    /// Whether no two of the hung weapons overlap: `sizes` as given to [`wall_spots`].
    fn apart(panels: &[Panel], sizes: &[(f32, f32)]) {
        let placed: Vec<_> = wall_spots(panels, sizes).iter().zip(sizes).map(|(s, &size)| {
            let (at, out) = s.expect("room on the walls");
            (size, at, out)
        }).collect();
        for (i, a) in placed.iter().enumerate() {
            for b in &placed[i + 1..] {
                // The axis out of the wall, and the one along it.
                let n = usize::from(a.2[0] == 0.0);
                let same_wall = a.2 == b.2 && (a.1[n] - b.1[n]).abs() < 1.0;
                let across = (a.1[1 - n] - b.1[1 - n]).abs() >= (a.0 .1 + b.0 .1) / 2.0;
                let above = a.1[2] + a.0 .0 <= b.1[2] || b.1[2] + b.0 .0 <= a.1[2];
                assert!(!same_wall || across || above, "{a:?} and {b:?} overlap");
            }
        }
    }

    #[test]
    fn the_layout_file_reads_back_what_was_written() {
        let mut all = (halls::CHURCH.furnish)();
        all.extend((halls::VEGAS.furnish)());
        let text = format_layout(&all);
        let (back, bad) = parse_layout(&text);
        assert!(bad.is_empty(), "{bad:?}");
        assert_eq!(back.len(), all.len());
        for (a, b) in all.iter().zip(&back) {
            assert_eq!((a.edid.as_str(), a.role), (b.edid.as_str(), b.role));
            assert!((0..3).all(|i| (a.pos[i] - b.pos[i]).abs() <= 0.5) && (a.deg - b.deg).abs() <= 0.5);
        }
        let (some, bad) = parse_layout("# a note\npiece WorkBench 1 2 3 90\nlocker hats Locker01Empty 0 0 0 0\nstation npc LockerVault01Empty 5 6 7\n");
        assert_eq!(some.len(), 1);
        assert_eq!(bad.len(), 2, "an unknown kind and a missing number: {bad:?}");
        assert_eq!(Ask::parse("place WorkBench").unwrap(), Ask::Place("WorkBench".into()));
        assert_eq!(Ask::parse("turn").unwrap(), Ask::Turn(45.0));
        assert_eq!(Ask::parse("turn -90").unwrap(), Ask::Turn(-90.0));
        assert_eq!(Ask::parse("remove").unwrap(), Ask::Remove);
        assert_eq!(Ask::parse("save").unwrap(), Ask::Save);
        assert!(Ask::parse("place").is_err());
    }

    #[test]
    fn the_boards_cover_each_stretch_just_off_the_wall() {
        for hall in HALLS {
            let boards = halls::backing(hall.panels);
            assert!(boards.len() >= hall.panels.len(), "{}", hall.cell);
            for (at, deg) in &boards {
                // Over some panel, within it, a little into the room, facing out of it.
                assert!(hall.panels.iter().any(|p| {
                    let along = usize::from(p.out[0] != 0.0);
                    let n = 1 - along;
                    let off = (at[n] - p.from[n]) * p.out[n];
                    let (a, b) = (p.from[along].min(p.to[along]), p.from[along].max(p.to[along]));
                    let face = (p.out[0].atan2(p.out[1]).to_degrees() - 180.0).rem_euclid(360.0);
                    (0.4..1.0).contains(&off) && (a..=b).contains(&at[along]) && (face - deg).abs() < 1.0
                }), "{at:?} {deg}");
            }
        }
    }

    #[test]
    fn a_hung_weapon_lies_flat_on_the_wall_tip_up() {
        // A rifle along y, held at its origin: stock 30 behind, barrel 80 ahead.
        let rifle: ItemBounds = ([-3.0, -30.0, -10.0], [3.0, 80.0, 12.0]);
        // A blade along x pointing the other way, thinnest on z.
        let blade: ItemBounds = ([-60.0, -8.0, -2.0], [10.0, 8.0, 2.0]);
        for (bounds, out) in [(rifle, [0.0f32, 1.0, 0.0]), (rifle, [0.0, -1.0, 0.0]), (blade, [0.0, 1.0, 0.0]), (blade, [1.0, 0.0, 0.0])] {
            let (angles, offset) = hang(bounds.0, bounds.1, out);
            let m = fnv_world::transform::ref_rotation(angles);
            let spot = [100.0f32, -470.0, 2150.0];
            let mut lo = [f32::MAX; 3];
            let mut hi = [f32::MIN; 3];
            for k in 0..8 {
                let c: [f32; 3] = std::array::from_fn(|i| if k & (1 << i) == 0 { bounds.0[i] } else { bounds.1[i] });
                for r in 0..3 {
                    let w = spot[r] + offset[r] + m[r * 3] * c[0] + m[r * 3 + 1] * c[1] + m[r * 3 + 2] * c[2];
                    lo[r] = lo[r].min(w);
                    hi[r] = hi[r].max(w);
                }
            }
            let n = out.iter().position(|v| *v != 0.0).expect("a normal");
            let along = 1 - n;
            let size = |i: usize| bounds.1[i] - bounds.0[i];
            let longest = (0..3).map(size).fold(0.0, f32::max);
            let thinnest = (0..3).map(size).fold(f32::MAX, f32::min);
            // Stands on the foot height, its longest side up.
            assert!((lo[2] - spot[2]).abs() < 0.1 && (hi[2] - lo[2] - longest).abs() < 0.1, "{bounds:?} {out:?}: z {} to {}", lo[2], hi[2]);
            // Against the wall, thinnest side out of it.
            let (near, far) = if out[n] > 0.0 { (lo[n], hi[n]) } else { (-hi[n], -lo[n]) };
            assert!((near - spot[n] * out[n]).abs() < 0.1 && (far - near - thinnest).abs() < 0.1, "{bounds:?} {out:?}: out {near} to {far}");
            // Centred across.
            assert!(((lo[along] + hi[along]) / 2.0 - spot[along]).abs() < 0.1, "{bounds:?} {out:?}: across {} to {}", lo[along], hi[along]);
        }
        // The rifle's muzzle (+y 80) is up, the blade's tip (-x 60) is up.
        let up = |b: ItemBounds, model: [f32; 3]| {
            let m = fnv_world::transform::ref_rotation(hang(b.0, b.1, [0.0, 1.0, 0.0]).0);
            m[6] * model[0] + m[7] * model[1] + m[8] * model[2]
        };
        assert!(up(rifle, [0.0, 1.0, 0.0]) > 0.99);
        assert!(up(blade, [-1.0, 0.0, 0.0]) > 0.99);
    }

    #[test]
    fn wall_weapons_keep_apart_and_overflow_to_none() {
        // A page of rifles, a few wide launchers and one too long for the nave.
        let mut sizes = vec![(110.0, 22.0); 40];
        sizes.extend([(120.0, 60.0); 3]);
        sizes.push((190.0, 20.0));
        let church = halls::CHURCH.panels;
        apart(church, &sizes);
        let spots = wall_spots(church, &sizes);
        // The nave's wall fills first; the long one is not on it.
        assert!((spots[0].expect("first").0[1] + 480.0 - OFF_WALL).abs() < 1e-3);
        assert!(spots[43].expect("long").0[1].abs() > 800.0 || spots[43].expect("long").0[0] > 1100.0);
        // Longer than any row, or past the walls' room: none.
        assert_eq!(wall_spots(church, &[(500.0, 20.0)]), vec![None]);
        assert!(wall_spots(church, &vec![(100.0, 20.0); 200]).iter().any(Option::is_none));
        // The New Vegas hall holds a full page of weapons, all inside the room under its
        // ceiling (8704).
        let page: Vec<(f32, f32)> = (0..WALL_PAGE).map(|i| if i % 10 == 9 { (120.0, 40.0) } else { (90.0, 20.0) }).collect();
        apart(halls::VEGAS.panels, &page);
        for (spot, (long, _)) in wall_spots(halls::VEGAS.panels, &page).into_iter().zip(page) {
            let ([x, y, z], _) = spot.expect("room");
            assert!(x > 1936.0 && x < 3184.0 && y > 5520.0 && y < 8304.0 && z >= halls::VEGAS.floor && z + long <= 8704.0, "({x}, {y}, {z})");
        }
    }

    #[test]
    fn small_items_lie_on_the_counters_and_weapons_hang() {
        let counters = counters_of(&halls::CHURCH);
        let rifle: ItemBounds = ([-3.0, -30.0, -10.0], [3.0, 80.0, 12.0]);
        let grenade: ItemBounds = ([-5.0, -5.0, -7.0], [5.0, 5.0, 7.0]);
        let items = [(FormId(1), Some(rifle)), (FormId(2), Some(grenade)), (FormId(3), None)];
        let roles: Vec<(u32, bool)> = lay_out(halls::CHURCH.panels, &items, &counters).iter().filter_map(|j| match j {
            Job::Place { base, role, .. } => Some((base.0, *role == Role::Hung)),
            Job::Clear(_) => None,
        }).collect();
        assert_eq!(roles, vec![(2, false), (3, false), (1, true)]);
    }

    #[test]
    fn the_furnishings_stand_inside_their_hall() {
        for e in (halls::CHURCH.furnish)() {
            let [x, y, z] = e.pos;
            // The transept is wider than the nave and the far end.
            let wall = if (160.0..1120.0).contains(&x) { 896.0 } else { 471.0 };
            assert!((-1376.0..2144.0).contains(&x) && y.abs() < wall, "{} at {:?} is outside", e.edid, e.pos);
            assert!(z >= halls::CHURCH.floor, "{} under the floor", e.edid);
        }
        let vegas = (halls::VEGAS.furnish)();
        for e in &vegas {
            let [x, y, z] = e.pos;
            assert!((1936.0..3184.0).contains(&x) && (5520.0..8304.0).contains(&y), "{} at {:?} is outside", e.edid, e.pos);
            assert!((halls::VEGAS.floor..8704.0).contains(&z), "{} at {:?} is under the floor or over the ceiling", e.edid, e.pos);
        }
        // The same lockers, stations and counters as the church.
        let roles = |v: &[Entry]| v.iter().filter(|e| matches!(e.role, Role::Locker(_) | Role::Station(_))).count();
        assert_eq!(roles(&vegas), roles(&(halls::CHURCH.furnish)()));
        assert_eq!(counters_of(&halls::VEGAS).len(), COUNTERS);
        // Every item laid on a counter is over it: along y here, toward the wall in x.
        let counters = counters_of(&halls::VEGAS);
        for i in 0..COUNTERS * ON_COUNTER {
            let s = shown_spot(&counters, i).expect("on a counter");
            let c = counters[i / ON_COUNTER].0;
            assert!((-58.0..24.0).contains(&(s[0] - c[0])) && (s[1] - c[1]).abs() < 128.0, "item {i} at {s:?}, counter at {c:?}");
        }
    }

    #[test]
    fn find_matches_name_or_editor_id_in_any_case() {
        let f = Filter::Find("grenade".into());
        assert!(f.takes(b"WEAP", Some("NVDLC05WeapGrenadeTin"), Some("Powder Grenade")));
        assert!(f.takes(b"WEAP", None, Some("Frag GRENADE")));
        assert!(!f.takes(b"WEAP", Some("WeapPistol"), Some("Pistol")));
    }
}
