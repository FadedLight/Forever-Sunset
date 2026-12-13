//! The buildings the test room is made from, and where things go in each. The church
//! first: it is Point Lookout's, so only a load order with it (Tale of Two Wastelands) has
//! it. Else New Vegas's own weapon test cell, so a game without it gets a room too
//! [design: Light, 2026-12-05, a room for players without TTW].

use super::{buttons, Entry, Role, Station, COUNTER, COUNTERS, KINDS};

/// A building the room is made from, copied into the borrowed void cell.
pub(super) struct Hall {
    /// The cell its pieces and its light are copied from (Editor ID).
    pub cell: &'static str,
    /// Its building: the statics whose lower-case Editor ID starts with one of these.
    keep: &'static [&'static str],
    /// Pieces put up as another one, turned this many degrees further: (from, to, degrees).
    pub swap: &'static [(&'static str, &'static str, f32)],
    /// The floor's height.
    pub floor: f32,
    /// Where the player arrives and faces (radians); `None`: at the cell's marker or door.
    pub arrive: Option<([f32; 3], f32)>,
    /// Where spawned actors stand: the first of a line of five (x, y), the step to the
    /// next, and their heading.
    pub spawn: ([f32; 2], [f32; 2], f32),
    /// Where the health item dropper lets its items go, over the floor beside its button.
    pub drop: [f32; 3],
    /// The walls hung with weapons, in the order they fill.
    pub panels: &'static [Panel],
    /// The player's own layout of this building (`testroom save`), beside NVForever.ini.
    pub layout_file: &'static str,
    /// The furnishings before the player saved a layout of their own.
    pub furnish: fn() -> Vec<Entry>,
}

impl Hall {
    /// Whether a record of the building's cell is copied: its lights, and the statics of
    /// the building itself; never its people, containers, doors, scripts or clutter.
    pub fn keeps(&self, sig: &[u8; 4], edid: &str) -> bool {
        let e = edid.to_ascii_lowercase();
        sig == b"LIGH" || ((sig == b"STAT" || sig == b"SCOL") && self.keep.iter().any(|p| e.starts_with(p)))
    }
}

/// The buildings, the one wanted most first.
pub(super) const HALLS: [&Hall; 2] = [&CHURCH, &VEGAS];

/// A flat stretch of wall that takes hung weapons: its face from one end to the other
/// (x, y), the way into the room, and each row's foot height and the room above it.
pub(super) struct Panel {
    pub from: [f32; 2],
    pub to: [f32; 2],
    pub out: [f32; 2],
    pub rows: &'static [(f32, f32)],
}

/// A wall running along x, its face at `y`, the room towards `out` (+1 or -1 in y).
const fn x_wall(x0: f32, x1: f32, y: f32, out: f32, rows: &'static [(f32, f32)]) -> Panel {
    Panel { from: [x0, y], to: [x1, y], out: [0.0, out], rows }
}

/// A wall running along y, its face at `x`, the room towards `out` (+1 or -1 in x).
const fn y_wall(y0: f32, y1: f32, x: f32, out: f32, rows: &'static [(f32, f32)]) -> Panel {
    Panel { from: [x, y0], to: [x, y1], out: [out, 0.0], rows }
}

/// The board behind the hung weapons [design: Light, 2026-12-05, "pegboard or something
/// behind them like they use in the shops"]: FalloutNV.esm's cork board, 104 wide, 80
/// high, 4 thick, its back at its origin and its face to its -y [observed: bulletinboard01.nif's normals].
pub(super) const BOARD: &str = "VaultBulletinBoard01";
const BOARD_SIZE: (f32, f32) = (104.0, 80.0);

/// Where the boards of `panels` go: each row of each panel covered side by side and one
/// over another (they overlap where the stretch is not a whole number of boards, every
/// other one a hair further out so that their faces do not fight), with their turn in
/// degrees.
pub(super) fn backing(panels: &[Panel]) -> Vec<([f32; 3], f32)> {
    let mut v = Vec::new();
    for p in panels {
        let along = usize::from(p.out[0] != 0.0);
        let (a, b) = (p.from[along].min(p.to[along]), p.from[along].max(p.to[along]));
        let across = ((b - a) / BOARD_SIZE.0).ceil().max(1.0) as usize;
        // The board faces -y (compass 180) unturned.
        let deg = (p.out[0].atan2(p.out[1]).to_degrees() - 180.0).rem_euclid(360.0).round();
        for &(foot, high) in p.rows {
            let up = (high / BOARD_SIZE.1).round().max(1.0) as usize;
            for i in 0..across {
                let step = if across > 1 { (b - a - BOARD_SIZE.0) / (across - 1) as f32 } else { 0.0 };
                let mid = if across > 1 { a + BOARD_SIZE.0 / 2.0 + step * i as f32 } else { (a + b) / 2.0 };
                for j in 0..up {
                    let off = 0.5 + 0.25 * ((i + j) % 2) as f32;
                    let mut at = [p.from[0] + p.out[0] * off, p.from[1] + p.out[1] * off, foot + BOARD_SIZE.1 * (j as f32 + 0.5)];
                    at[along] = mid;
                    v.push((at, deg));
                }
            }
        }
    }
    v
}

/// A posted target's origin is near its top: its post reaches this far under it.
const TARGET_UP: f32 = 168.0;
/// The warm fill light added to the church, FalloutNV.esm's (radius 1024): a copy of a
/// church light keeps its base's radius (200 or 256), not the larger one its own
/// reference gives it.
const HALL_LIGHT: &str = "MALightFillWarm";

fn piece(edid: &str, x: f32, y: f32, z: f32, deg: f32, role: Role) -> Entry {
    Entry { edid: edid.to_string(), pos: [x, y, z], deg, role }
}

// ---- Point Lookout's Ark & Dove Cathedral, in its own frame [observed: `fnvtool world
// refs` and `phys cell` rays over DLC04Cathedral01, 2026-12-05: the floor at z 2048;
// inside from x -1376 (the door) to 2144; the nave's and the far end's side walls at y
// ±471 to ±480, the transept's (x 160 to 1120) at ±896; the COC marker at (-1044, 2)
// facing east; the altar at x 1448]. Each piece's depth and front from its record's bounds
// and from which side the base game's own placements of it have their wall --------------

/// The building copied: Point Lookout's cathedral [observed: `fnvtool world cells` over
/// Light's load order, 2026-12-04: 468 references; design: Light, "a giant church ...
/// without the other in game characters"]. Of its statics only the building (walls, roof,
/// sky), the altar and the pieces by the door [design: Light, "strip the props"], not its
/// 95 FX* light beams and mist: they are authored at scales of 0.1 to 2.0, and a copy is
/// made at scale 1 [observed: `fnvtool world refs` of the cell].
pub(super) const CHURCH: Hall = Hall {
    cell: "DLC04Cathedral01",
    keep: &["dlc04cathedral", "dlc04altar", "dlc04lightmansion"],
    swap: &[],
    floor: CHURCH_FLOOR,
    arrive: None,
    spawn: ([CHURCH_RANGE_X - 250.0, -240.0], [0.0, 120.0], -std::f32::consts::FRAC_PI_2),
    drop: [210.0, -720.0, CHURCH_FLOOR + 150.0],
    panels: &CHURCH_PANELS,
    layout_file: super::LAYOUT_FILE,
    furnish: church_furnishings,
};

const CHURCH_FLOOR: f32 = 2048.0;
/// The range's targets stand here, in front of the altar; the player shoots from the west.
const CHURCH_RANGE_X: f32 = 1050.0;
/// The lockers' and the stations' rows against the nave's north wall, the counters' row
/// against its south wall.
const LOCKER_Y: f32 = 447.0;
const STATION_Y: f32 = 458.0;
const COUNTER_Y: f32 = -420.0;

/// Under the nave's south windows, over the display counters.
const NAVE_ROW: &[(f32, f32)] = &[(2140.0, 158.0)];
const TWO_ROWS: &[(f32, f32)] = &[(2090.0, 158.0), (2260.0, 158.0)];
/// Over the transept's crafting stations.
const SOUTH_CENTRE: &[(f32, f32)] = &[(2180.0, 220.0)];
const NORTH_CENTRE: &[(f32, f32)] = &[(2200.0, 200.0)];
const FAR_END: &[(f32, f32)] = &[(2090.0, 200.0)];

/// The nave first (seen on arrival), the transept's arms, then the far end behind the
/// range [observed: `fnvtool phys cell` rays and the wall meshes of DLC04Cathedral01,
/// 2026-12-05: the nave's and far end's walls at y ±480 with windows from z 2304 and piers
/// between these stretches; the transept's end walls at y ±896 with windows from z 2432].
const CHURCH_PANELS: [Panel; 15] = [
    x_wall(-1120.0, -928.0, -480.0, 1.0, NAVE_ROW),
    x_wall(-864.0, -672.0, -480.0, 1.0, NAVE_ROW),
    x_wall(-608.0, -416.0, -480.0, 1.0, NAVE_ROW),
    x_wall(-352.0, -160.0, -480.0, 1.0, NAVE_ROW),
    x_wall(-96.0, 96.0, -480.0, 1.0, NAVE_ROW),
    x_wall(424.0, 856.0, 896.0, -1.0, NORTH_CENTRE),
    x_wall(184.0, 344.0, 896.0, -1.0, TWO_ROWS),
    x_wall(936.0, 1096.0, 896.0, -1.0, TWO_ROWS),
    x_wall(424.0, 856.0, -896.0, 1.0, SOUTH_CENTRE),
    x_wall(184.0, 344.0, -896.0, 1.0, TWO_ROWS),
    x_wall(936.0, 1096.0, -896.0, 1.0, TWO_ROWS),
    x_wall(1188.0, 1372.0, 480.0, -1.0, FAR_END),
    x_wall(1444.0, 1628.0, 480.0, -1.0, FAR_END),
    x_wall(1188.0, 1372.0, -480.0, 1.0, FAR_END),
    x_wall(1444.0, 1628.0, -480.0, 1.0, FAR_END),
];

/// The buttons on the side walls of the transept's arms (x 160 and 1120, flat from y ±600
/// to ±896 [observed: `fnvtool phys cell` rays, 2026-12-05]): the skills on the north
/// arm's west wall, the other four across from them, the dropper in the south arm.
const CHURCH_BUTTONS: buttons::Wall = buttons::Wall {
    skills: ([166.5, 620.0], [0.0, 40.0], 90.0),
    others: ([1113.5, 650.0], [0.0, 60.0], 270.0),
    dropper: ([166.5, -720.0], 90.0),
};

fn church_furnishings() -> Vec<Entry> {
    let z = CHURCH_FLOOR + 2.0;
    let e = piece;
    let mut v = vec![
        // Crafting at the ends of the transept's two arms.
        e("WorkBench", 450.0, 874.0, z, 180.0, Role::Building),
        e("ReloadingBench", 800.0, 866.0, z, 0.0, Role::Building),
        e("CampfireCrafting01", 450.0, -780.0, z, 0.0, Role::Building),
        e("GSChemistrySet", 800.0, -820.0, z, 0.0, Role::Building),
        // The range: targets and two testing dummies, facing the player down the nave.
        e("MutantTarget01", CHURCH_RANGE_X, -180.0, CHURCH_FLOOR + TARGET_UP, 270.0, Role::Building),
        e("MutantTarget02", CHURCH_RANGE_X, 180.0, CHURCH_FLOOR + TARGET_UP, 270.0, Role::Building),
        e("TestingDummy", CHURCH_RANGE_X - 60.0, -360.0, z, 270.0, Role::Building),
        e("TestingDummy", CHURCH_RANGE_X - 60.0, 360.0, z, 270.0, Role::Building),
    ];
    // The stations by the door, to the left of where the player arrives (this locker's door
    // faces its +y).
    for (i, (s, _, _)) in Station::ALL.iter().enumerate() {
        v.push(e("LockerVault01Empty", -1050.0 + i as f32 * 90.0, STATION_Y, z, 180.0, Role::Station(*s)));
    }
    // A locker of every kind further along the same wall (this one's door faces its -y).
    for i in 0..KINDS.len() {
        v.push(e("Locker01Empty", -660.0 + i as f32 * 95.0, LOCKER_Y, z, 0.0, Role::Locker(i)));
    }
    // The display counters along the south wall.
    for i in 0..COUNTERS {
        v.push(e(COUNTER, -1016.0 + i as f32 * 260.0, COUNTER_Y, z, 0.0, Role::Building));
    }
    // Light down the hall, in the transept's arms and along the nave's weapon wall.
    for [x, y] in [[-900.0, 0.0], [-200.0, 0.0], [640.0, 0.0], [1500.0, 0.0], [640.0, 550.0], [640.0, -550.0], [-760.0, -300.0], [-120.0, -300.0]] {
        v.push(e(HALL_LIGHT, x, y, CHURCH_FLOOR + 400.0, 0.0, Role::Building));
    }
    // The hall dressed up: a runner down the nave, chandeliers, fire barrels by the altar
    // and the door, banners on the transept's end walls and trophies over the door
    // [design: Light, "spruce up the room to look cooler"; placed from the rays on the
    // walls and ceiling (3369) and each record's bounds].
    for i in 0..7 {
        v.push(e("dlc04mhallrug01", -768.0 + i as f32 * 256.0, 0.0, CHURCH_FLOOR + 1.0, 0.0, Role::Building));
    }
    v.push(e("dlc04mhallrugend01", -1024.0, 0.0, CHURCH_FLOOR + 1.0, 0.0, Role::Building));
    v.push(e("dlc04mhallrugend02", 1024.0, 0.0, CHURCH_FLOOR + 1.0, 0.0, Role::Building));
    for x in [-640.0, 640.0, 1500.0] {
        v.push(e("TenPennyChandelier", x, 0.0, 3116.0, 0.0, Role::Building));
    }
    for [x, y] in [[1500.0, 260.0], [1500.0, -260.0], [-1060.0, 300.0], [-1060.0, -300.0]] {
        v.push(e("Barrel02Fire256", x, y, CHURCH_FLOOR, 0.0, Role::Building));
    }
    for [x, y] in [[170.0, 690.0], [1110.0, 690.0], [170.0, -690.0], [1110.0, -690.0]] {
        v.push(e("BrotherhoodOfSteelBanner", x, y, 2450.0, 90.0, Role::Building));
    }
    for y in [300.0, -300.0] {
        v.push(e("MountedBrahminhead01", -1152.0, y, 2450.0, 180.0, Role::Building));
    }
    buttons::furnish(&mut v, &CHURCH_BUTTONS, CHURCH_FLOOR);
    v
}

// ---- FalloutNV.esm's TestJoshWeapons, a developer weapon test cell: one long office
// room, x 1936 to 3184, y 5520 to 8304, floor 8448, ceiling 8704, with two doorways into
// nothing, closed here with plain wall pieces [observed: `fnvtool world refs` and `phys
// cell` rays, 2026-12-05]. The player arrives at the north end facing south down the room:
// crafting behind, stations and lockers on the left (east), counters on the right, the
// range at the far end ------------------------------------------------------------------

pub(super) const VEGAS: Hall = Hall {
    cell: "TestJoshWeapons",
    keep: &["offrm"],
    // The doorway piece faces a quarter turn from the plain wall [observed: their
    // placements side by side in the cell].
    swap: &[("OffRmWallExSm01", "OffRmWall01", -90.0)],
    floor: VEGAS_FLOOR,
    arrive: Some(([2560.0, 7950.0, VEGAS_FLOOR], std::f32::consts::PI)),
    spawn: ([2320.0, 5900.0], [120.0, 0.0], 0.0),
    drop: [2000.0, 5850.0, VEGAS_FLOOR + 150.0],
    panels: &VEGAS_PANELS,
    layout_file: "test-room-layout-vegas.txt",
    furnish: vegas_furnishings,
};

const VEGAS_FLOOR: f32 = 8448.0;
/// The long walls by the range, from near the floor.
const VEGAS_LOW: &[(f32, f32)] = &[(VEGAS_FLOOR + 40.0, 200.0)];
/// Over the display counters, and over the crafting stations.
const VEGAS_OVER_COUNTERS: &[(f32, f32)] = &[(VEGAS_FLOOR + 104.0, 144.0)];
const VEGAS_OVER_CRAFTING: &[(f32, f32)] = &[(VEGAS_FLOOR + 120.0, 130.0)];

const VEGAS_PANELS: [Panel; 4] = [
    y_wall(6000.0, 6620.0, 3184.0, -1.0, VEGAS_LOW),
    y_wall(5920.0, 6660.0, 1936.0, 1.0, VEGAS_LOW),
    y_wall(6740.0, 8020.0, 1936.0, 1.0, VEGAS_OVER_COUNTERS),
    x_wall(2000.0, 3120.0, 8304.0, -1.0, VEGAS_OVER_CRAFTING),
];

/// The buttons at the range end, before the weapons begin: the skills on the east wall,
/// the other four and the dropper on the west.
const VEGAS_BUTTONS: buttons::Wall = buttons::Wall {
    skills: ([3177.5, 5640.0], [0.0, 45.0], 270.0),
    others: ([1942.5, 5640.0], [0.0, 50.0], 90.0),
    dropper: ([1942.5, 5850.0], 90.0),
};

fn vegas_furnishings() -> Vec<Entry> {
    let z = VEGAS_FLOOR + 2.0;
    let e = piece;
    let mut v = vec![
        // Crafting along the wall behind where the player arrives.
        e("WorkBench", 2140.0, 8282.0, z, 180.0, Role::Building),
        e("ReloadingBench", 2420.0, 8274.0, z, 0.0, Role::Building),
        e("GSChemistrySet", 2720.0, 8228.0, z, 180.0, Role::Building),
        e("CampfireCrafting01", 2990.0, 8188.0, z, 180.0, Role::Building),
        // The range at the south end, facing the player.
        e("MutantTarget01", 2440.0, 5640.0, VEGAS_FLOOR + TARGET_UP, 0.0, Role::Building),
        e("MutantTarget02", 2680.0, 5640.0, VEGAS_FLOOR + TARGET_UP, 0.0, Role::Building),
        e("TestingDummy", 2200.0, 5700.0, z, 0.0, Role::Building),
        e("TestingDummy", 2920.0, 5700.0, z, 0.0, Role::Building),
    ];
    // The stations on the east wall by the arrival (door faces the room).
    for (i, (s, _, _)) in Station::ALL.iter().enumerate() {
        v.push(e("LockerVault01Empty", 3162.0, 8000.0 - i as f32 * 90.0, z, 270.0, Role::Station(*s)));
    }
    // A locker of every kind further along the same wall.
    for i in 0..KINDS.len() {
        v.push(e("Locker01Empty", 3151.0, 7620.0 - i as f32 * 115.0, z, 90.0, Role::Locker(i)));
    }
    // The display counters along the west wall.
    for i in 0..COUNTERS {
        v.push(e(COUNTER, 1996.0, 7900.0 - i as f32 * 260.0, z, 90.0, Role::Building));
    }
    // Dressed up: a runner down the middle, the NCR's flag and two trophies behind the
    // range, a fire barrel in each far corner (each from its record's bounds).
    for i in 0..9 {
        v.push(e("NVULRugPiece01", 2560.0, 6100.0 + i as f32 * 226.0, VEGAS_FLOOR + 1.0, 90.0, Role::Building));
    }
    v.push(e("NVULRugPieceEnd01", 2560.0, 6100.0 + 8.0 * 226.0, VEGAS_FLOOR + 1.0, 90.0, Role::Building));
    v.push(e("NVULRugPieceEnd02", 2560.0, 6100.0, VEGAS_FLOOR + 1.0, 90.0, Role::Building));
    v.push(e("NVNCRFlagHangFromTop", 2560.0, 5530.0, VEGAS_FLOOR + 20.0, 0.0, Role::Building));
    for x in [2200.0, 2920.0] {
        v.push(e("MountedBrahminhead01", x, 5521.0, VEGAS_FLOOR + 200.0, 90.0, Role::Building));
    }
    for x in [1990.0, 3120.0] {
        v.push(e("Barrel02Fire256", x, 5580.0, VEGAS_FLOOR, 0.0, Role::Building));
    }
    buttons::furnish(&mut v, &VEGAS_BUTTONS, VEGAS_FLOOR);
    v
}
