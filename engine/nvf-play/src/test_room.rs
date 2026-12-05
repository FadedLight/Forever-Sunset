//! The test room (Light, 2026-12-04; notes\PROP-ROOM-PLAN.md step 2): the console's
//! `testroom` takes the player to a quiet interior of the load order and lays out the load
//! order's inventory items, a page at a time, to pick up and try (in the church on display
//! counters, elsewhere on the floor in rows). The items are references made as PlaceAtMe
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
//!   crosshair), `testroom save` (the layout to `test-room-layout.txt` beside
//!   NVForever.ini; the hall is built from it from then on). `testroom instant` puts the
//!   rest of a build up at once.
//! - `testroom shell <cell>`: lay pages out in that interior (Editor ID), going there
//!   first; without one, a page is laid out where the player stands, on the ground there.
//!
//! [`DEFAULT_SHELL`], FalloutNV.esm's `TestDance` ("Mentats Test Level"), has no floor of
//! its own [observed: Light, 2026-12-04, the items fell and he floated]: the church's
//! building is copied into it ([`CHURCH`]).

use bevy::prelude::*;
use fnv_sim::forms::BaseData;
use fnv_sim::FormId;

use crate::script::ScriptState;
use crate::sim::SimState;

/// The interior the room borrows unless `testroom shell` names another.
pub const DEFAULT_SHELL: &str = "TestDance";
/// Set to 1, the room opens once the game can be played (the launcher's Open test room).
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
    /// Lay pages out where the player stands from now on (no church).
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
    /// The references laid out now.
    placed: Vec<FormId>,
    /// True while waiting for the player to arrive for the list.
    pending_list: bool,
    /// The text for actors to summon, pending.
    pending_actors: Option<String>,
    /// `testroom here`: pages are laid out where the player stands.
    here: bool,
    /// The church's pieces copied into the void room, while they last (a loaded save
    /// drops them, and they are copied again).
    church: Vec<FormId>,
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
    /// The next person and creature the stations spawn.
    next_npc: usize,
    next_creature: usize,
}

/// Feet nearer than this to where the travel went count as arrived.
const ARRIVED_WITHIN: f32 = 512.0;
/// Frames waited for the travel before laying out wherever the player is.
const ARRIVE_FRAMES: u32 = 600;

/// The building copied into the void room: Point Lookout's Ark & Dove Cathedral
/// [observed: `fnvtool world cells` over Light's load order, 2026-12-04: 468 references;
/// design: Light, "a giant church ... without the other in game characters"].
pub const CHURCH: &str = "DLC04Cathedral01";
/// What of the church is copied: its lights, and of its statics only the building (walls,
/// roof, sky), the altar and the pieces by the door; never its people, containers, doors,
/// scripts, pews, rubble or litter [design: Light, "clean it up and make it look cool",
/// 2026-12-05 "strip the props"], nor its 95 FX* light beams and mist: they are authored
/// at scales of 0.1 to 2.0, and a copy is made at scale 1 [observed: `fnvtool world refs`
/// of the cell].
fn keep_piece(sig: &[u8; 4], edid: &str) -> bool {
    let e = edid.to_ascii_lowercase();
    sig == b"LIGH" || ((sig == b"STAT" || sig == b"SCOL") && ["dlc04cathedral", "dlc04altar", "dlc04lightmansion"].iter().any(|p| e.starts_with(p)))
}

// ---- The hall's layout, in the church's own frame [observed: `fnvtool world refs` and
// `phys cell` rays over DLC04Cathedral01, 2026-12-05: the floor at z 2048; inside from x
// -1376 (the door) to 2144; the nave's and the far end's side walls at y ±471 to ±480, the
// transept's (x 160 to 1120) at ±896; the COC marker at (-1044, 2) facing east; the altar
// at x 1448]. Each piece's depth and front from its record's bounds and from which side
// the base game's own placements of it have their wall ----------------------------------

const FLOOR_Z: f32 = 2048.0;
/// The range's targets stand here, in front of the altar; the player shoots from the west.
const RANGE_X: f32 = 1050.0;
/// A posted target's origin is near its top: its post reaches this far under it.
const TARGET_UP: f32 = 168.0;
/// The lockers' and the stations' rows against the nave's north wall, the counters' row
/// against its south wall.
const LOCKER_Y: f32 = 447.0;
const STATION_Y: f32 = 458.0;
const COUNTER_Y: f32 = -420.0;
/// Display counters (256 wide), and the items laid on each.
const COUNTERS: usize = 5;
const ON_COUNTER: usize = 4;
/// The lights added to the hall, FalloutNV.esm's warm fill light (radius 1024): a copy of
/// a church light keeps its base's radius (200 or 256), not the larger one its own
/// reference gives it.
const HALL_LIGHT: &str = "MALightFillWarm";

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
}

impl Station {
    const ALL: [(Station, &'static str, &'static str); 3] = [
        (Station::SpawnNpc, "npc", "Spawn the next person"),
        (Station::SpawnCreature, "creature", "Spawn the next creature"),
        (Station::RemoveActors, "remove", "Remove spawned actors"),
    ];
    fn word(self) -> &'static str {
        Station::ALL.iter().find(|s| s.0 == self).map_or("npc", |s| s.1)
    }
    fn label(self) -> &'static str {
        Station::ALL.iter().find(|s| s.0 == self).map_or("", |s| s.2)
    }
    fn of_word(w: &str) -> Option<Station> {
        Station::ALL.iter().find(|s| s.1.eq_ignore_ascii_case(w)).map(|s| s.0)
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
}

impl Role {
    fn label(self) -> Option<String> {
        match self {
            Role::Station(s) => Some(s.label().to_string()),
            Role::Locker(k) => Some(KINDS[k].1.to_string()),
            Role::Building | Role::Shown => None,
        }
    }
}

/// A furnishing of the hall as the layout names it: by Editor ID, where (the church's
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
/// <npc|creature|remove>`, then the Editor ID, x y z and the turn in degrees.
pub fn format_layout(entries: &[Entry]) -> String {
    let mut s = String::from("# NVForever test room layout: one piece a line.\n# what EditorID x y z degrees   (what: piece, locker <kind>, station <npc|creature|remove>)\n");
    for e in entries {
        let what = match e.role {
            Role::Locker(k) => format!("locker {}", KINDS[k].0),
            Role::Station(st) => format!("station {}", st.word()),
            Role::Building | Role::Shown => "piece".to_string(),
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

/// The hall's furnishings before the player saved a layout of their own.
fn default_layout() -> Vec<Entry> {
    let z = FLOOR_Z + 2.0;
    let e = |edid: &str, x: f32, y: f32, z: f32, deg: f32, role: Role| Entry { edid: edid.to_string(), pos: [x, y, z], deg, role };
    let mut v = vec![
        // Crafting at the ends of the transept's two arms.
        e("WorkBench", 450.0, 874.0, z, 180.0, Role::Building),
        e("ReloadingBench", 800.0, 866.0, z, 0.0, Role::Building),
        e("CampfireCrafting01", 450.0, -780.0, z, 0.0, Role::Building),
        e("GSChemistrySet", 800.0, -820.0, z, 0.0, Role::Building),
        // The range: targets and two testing dummies, facing the player down the nave.
        e("MutantTarget01", RANGE_X, -180.0, FLOOR_Z + TARGET_UP, 270.0, Role::Building),
        e("MutantTarget02", RANGE_X, 180.0, FLOOR_Z + TARGET_UP, 270.0, Role::Building),
        e("TestingDummy", RANGE_X - 60.0, -360.0, z, 270.0, Role::Building),
        e("TestingDummy", RANGE_X - 60.0, 360.0, z, 270.0, Role::Building),
    ];
    // The stations by the door, to the left of where the player arrives (this locker's door
    // faces its +y).
    for (i, (s, _, _)) in Station::ALL.iter().enumerate() {
        v.push(e("LockerVault01Empty", -960.0 + i as f32 * 90.0, STATION_Y, z, 180.0, Role::Station(*s)));
    }
    // A locker of every kind further along the same wall (this one's door faces its -y).
    for i in 0..KINDS.len() {
        v.push(e("Locker01Empty", -660.0 + i as f32 * 95.0, LOCKER_Y, z, 0.0, Role::Locker(i)));
    }
    // The display counters along the south wall.
    for i in 0..COUNTERS {
        v.push(e(COUNTER, -1040.0 + i as f32 * 260.0, COUNTER_Y, z, 0.0, Role::Building));
    }
    // Light down the hall and in the transept's arms.
    for [x, y] in [[-900.0, 0.0], [-200.0, 0.0], [640.0, 0.0], [1500.0, 0.0], [640.0, 550.0], [640.0, -550.0]] {
        v.push(e(HALL_LIGHT, x, y, FLOOR_Z + 400.0, 0.0, Role::Building));
    }
    v
}

/// The display counter: what the shown items are laid on.
const COUNTER: &str = "GroceryDisplayCounter01";

/// The layout: the player's saved file, else the default.
fn load_layout() -> Vec<Entry> {
    let Some(path) = layout_path() else { return default_layout() };
    match std::fs::read_to_string(&path) {
        Ok(text) => {
            let (entries, bad) = parse_layout(&text);
            for b in bad {
                warn!("test room: {}: not read: {b}", path.display());
            }
            info!("test room: layout from {} ({} piece(s))", path.display(), entries.len());
            entries
        }
        Err(_) => default_layout(),
    }
}

fn layout_path() -> Option<std::path::PathBuf> {
    fnv_install::EngineHome::user().map(|h| h.config_file().with_file_name(LAYOUT_FILE))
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
fn plan_hall(sim: &SimState, edids: &std::collections::HashMap<String, FormId>, church: FormId, layout: &[Entry]) -> (Vec<Job>, usize) {
    // The statics kept, by FormID, from their Editor IDs.
    let kept: std::collections::HashSet<FormId> = edids.iter().filter(|(e, _)| keep_piece(b"STAT", e)).map(|(_, id)| *id).collect();
    let mut building = Vec::new();
    let mut lights = Vec::new();
    for p in sim.refs.by_cell.get(&church).into_iter().flatten().filter_map(|id| sim.refs.get(*id)) {
        let Some(sig) = sim.forms.sig(p.base) else { continue };
        let keep = sig == *b"LIGH" || ((sig == *b"STAT" || sig == *b"SCOL") && kept.contains(&p.base));
        if p.sig != *b"REFR" || !keep {
            continue;
        }
        let job = Job::Place { base: p.base, pos: p.pos, rot: p.rot, role: Role::Building, entry: None };
        if sig == *b"LIGH" { lights.push(job) } else { building.push(job) }
    }
    let mut jobs = building;
    let shell = jobs.len();
    jobs.extend(lights);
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
    r.church.retain(|c| *c != id);
    r.pieces.remove(&id.0)
}

fn msg(corner:&mut Option<ResMut<crate::corner_messages::CornerMessages>>, text: String) {
    info!("test room: {text}");
    if let Some(m) = corner.as_deref_mut() {
        m.push(crate::script_events::Note { text, icon: None, seconds: Some(2.0) });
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
        app.init_resource::<TestRoom>().add_systems(Update, (open_on_start, room).chain()).add_systems(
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
    if *done || std::env::var_os(ENV).is_none_or(|v| v != "1") {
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
) {
    // The room: a shell named with `testroom shell`; else, unless `testroom here`, the void
    // cell (TestDance has no floor of its own [observed: Light, 2026-12-04, the items fell])
    // furnished with the church's building, arrived at where the church's own door or
    // marker stands.
    let church_mode = r.shell.is_none() && !r.here;
    let shell_name = if church_mode { Some(DEFAULT_SHELL.to_string()) } else { r.shell.clone() };
    let shell = shell_name.as_ref().and_then(|n| sim.refs.cell_edids.get(&n.to_ascii_lowercase()).copied());
    let church = sim.refs.cell_edids.get(&CHURCH.to_ascii_lowercase()).copied();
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
                    // In church mode the player arrives where the church's marker or door
                    // stands, inside the copied building: also when already in the void
                    // cell but somewhere else in it.
                    let arrive_in = if church_mode { church.unwrap_or(cell) } else { cell };
                    let Some(at) = crate::player::safe::cell_spot(sim.refs, arrive_in.0) else {
                        r.out.push(format!("Test room: {name} has no marker or door to arrive at"));
                        continue;
                    };
                    let in_cell = loc.as_deref().and_then(|l| l.interior) == Some(cell.0);
                    let far = player.as_deref().is_none_or(|p| flat_dist(p.feet, at.feet) > ARRIVED_WITHIN);
                    if !in_cell || (church_mode && far) {
                        travel.write(crate::loading::TravelRequest(crate::Travel { world: None, interior: Some(cell.0), feet: at.feet, heading_deg: at.heading.to_degrees(), pitch_deg: None }));
                        info!("test room: travel to {name} at ({:.0}, {:.0}, {:.0})", at.feet[0], at.feet[1], at.feet[2]);
                        r.out.push(format!("Test room: going to {name}"));
                        r.going = Some((at.feet, 0));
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
    // Church mode: the hall (the church's building, its benches, range, lockers and
    // stations) planned once a run, then put up below: the building at once, the rest a few
    // pieces a frame.
    if church_mode && (r.pending.is_some() || r.pending_actors.is_some() || r.station_pressed.is_some()) && r.queue.is_empty() {
        if let (Some(from), Some(cell), Some(rt)) = (church, shell, script.as_deref_mut().and_then(|s| s.rt.as_mut())) {
            // The live world sits in the simulation between script runs (`with_world`).
            let still = r.church.first().is_some_and(|c| sim.world.peek(*c).is_some_and(|s| !s.deleted() && s.enabled()));
            if !still {
                // What a save made in the room, or an earlier build, left there goes once
                // the new building stands.
                r.stale = sim.world.created().filter(|(_, s)| s.cell == Some(cell) && !s.deleted()).map(|(id, _)| id).collect();
                r.placed.clear();
                r.actors.clear();
                let layout = load_layout();
                r.counters = layout.iter().filter(|e| e.edid.eq_ignore_ascii_case(COUNTER)).map(|e| (e.pos, e.deg)).collect();
                let (jobs, at_once) = plan_hall(&sim, &rt.game.data.edids, from, &layout);
                info!("test room: building the hall: {} piece(s), the building's {at_once} at once; {} left from before", jobs.len(), r.stale.len());
                r.at_once = at_once;
                r.settle = Some(0);
                r.church.clear();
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
    // Church mode: the page is shown on the display counters, queued behind the hall.
    if church_mode {
        if let Some((filter, page)) = r.pending.take() {
            let per = (r.counters.len() * ON_COUNTER).max(1);
            let (items, total) = page_items(&sim, &filter, page, per);
            let pages = total.div_ceil(per).max(1);
            r.page_bases = items.clone();
            let gone = std::mem::take(&mut r.placed);
            r.queue.push_back(Job::Clear(gone));
            let spots: Vec<(FormId, [f32; 3])> = items.into_iter().enumerate().filter_map(|(i, b)| Some((b, shown_spot(&r.counters, i)?))).collect();
            r.total += spots.len();
            for (base, pos) in spots {
                r.queue.push_back(Job::Place { base, pos, rot: [0.0, 0.0, 0.0], role: Role::Shown, entry: None });
            }
            r.out.push(format!("Test room: page {page} of {pages} on the display counters ({total} in all; testroom <kind> <page> for more)"));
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
                Role::Building => r.church.push(id),
                Role::Station(s) => {
                    r.stations.insert(id.0, s);
                    r.church.push(id);
                }
                Role::Locker(k) => {
                    r.lockers.push((id, k));
                    r.church.push(id);
                }
                Role::Shown => r.placed.push(id),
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
                m.push(crate::script_events::Note { text: text.clone(), icon: None, seconds: Some(seconds) });
            }
            if r.queue.is_empty() {
                info!("test room: the hall is up: {} piece(s), {} station(s), {} locker(s), {} shown", r.church.len(), r.stations.len(), r.lockers.len(), r.placed.len());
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
            info!("test room: the player stands at ({:.0}, {:.0}, {:.0}), the floor at z {FLOOR_Z:.0}", feet[0], feet[1], feet[2]);
            if church_mode && (feet[2] - FLOOR_Z).abs() > OFF_FLOOR {
                if let (Some(c), Some(cell)) = (church, shell) {
                    if let Some(at) = crate::player::safe::cell_spot(sim.refs, c.0) {
                        warn!("test room: the player is not on the floor (z {:.0}); to the door", feet[2]);
                        travel.write(crate::loading::TravelRequest(crate::Travel { world: None, interior: Some(cell.0), feet: at.feet, heading_deg: at.heading.to_degrees(), pitch_deg: None }));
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
                match layout_path().map(|p| (std::fs::write(&p, format_layout(&entries)), p)) {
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
            Station::RemoveActors => {
                let n = take_out(&mut sim, &mut changed, std::mem::take(&mut r.actors));
                msg(&mut corner, format!("{n} spawned actor(s) removed"));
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
                    let i = r.actors.len();
                    let at = [RANGE_X - 250.0, ((i % 5) as f32 - 2.0) * 120.0, FLOOR_Z + 16.0];
                    let cell = shell;
                    let made = crate::script::with_world(rt, &mut sim, |rt| rt.game.place_for_test_room(base, cell, at, -std::f32::consts::FRAC_PI_2).ok());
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
        assert!(keep_piece(b"STAT", "DLC04CathedralIntWalls01"));
        assert!(!keep_piece(b"STAT", "FXLightBeam02"));
        assert!(keep_piece(b"STAT", "DLC04Altar01"));
        assert!(keep_piece(b"LIGH", "IndLightAmbWarm"));
        assert!(!keep_piece(b"STAT", "DLC04Pew01STATIC"));
        assert!(!keep_piece(b"STAT", "RockCanyonRubblePile05rad287"));
        assert!(!keep_piece(b"STAT", "COCMarkerHeading"));
        assert!(!keep_piece(b"CONT", "DLC04CathedralChest"));
        assert_eq!(Ask::parse("instant").unwrap(), Ask::Instant);
    }

    #[test]
    fn shown_items_sit_over_their_counters() {
        let counters: Vec<([f32; 3], f32)> = default_layout().iter().filter(|e| e.edid == COUNTER).map(|e| (e.pos, e.deg)).collect();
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

    #[test]
    fn the_layout_file_reads_back_what_was_written() {
        let all = default_layout();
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
    fn the_furnishings_stand_inside_the_church() {
        for e in default_layout() {
            let [x, y, z] = e.pos;
            // The transept is wider than the nave and the far end.
            let wall = if (160.0..1120.0).contains(&x) { 896.0 } else { 471.0 };
            assert!((-1376.0..2144.0).contains(&x) && y.abs() < wall, "{} at {:?} is outside", e.edid, e.pos);
            assert!(z >= FLOOR_Z, "{} under the floor", e.edid);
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
