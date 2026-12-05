//! The test room (Light, 2026-12-04; notes\PROP-ROOM-PLAN.md step 2): the console's
//! `testroom` takes the player to a quiet interior of the load order and lays out the load
//! order's inventory items on the floor in rows, a page at a time, to pick up and try.
//! Nothing is written to any plugin or save of the player's beyond what playing does: the
//! items are references made as PlaceAtMe makes them, and the next page or `testroom clear`
//! disables them again [design].
//!
//! - `testroom [weapons|armor|aid|ammo|misc|books|keys|notes|mods|all] [page]` (default
//!   `weapons 1`): go there if not there, then lay out that page.
//! - `testroom find <text> [page]`: items whose name or Editor ID holds the text.
//! - `testroom clear`: take the laid-out items away.
//! - `testroom shell <cell>`: lay pages out in that interior (Editor ID), going there
//!   first; without one, a page is laid out where the player stands, on the ground there.
//!
//! [`DEFAULT_SHELL`], FalloutNV.esm's `TestDance` ("Mentats Test Level"), has no floor
//! [observed: Light, 2026-12-04, the items fell and he floated], so no shell is chosen
//! by default; it stays named for `testroom shell`'s help.

use bevy::prelude::*;
use fnv_sim::forms::BaseData;
use fnv_sim::FormId;

use crate::script::ScriptState;
use crate::sim::SimState;

/// The interior the room borrows unless `testroom shell` names another.
pub const DEFAULT_SHELL: &str = "TestDance";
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
}

/// Feet nearer than this to where the travel went count as arrived.
const ARRIVED_WITHIN: f32 = 512.0;
/// Frames waited for the travel before laying out wherever the player is.
const ARRIVE_FRAMES: u32 = 600;

/// The building copied into the void room: Point Lookout's Ark & Dove Cathedral
/// [observed: `fnvtool world cells` over Light's load order, 2026-12-04: 468 references;
/// design: Light, "a giant church ... without the other in game characters"].
pub const CHURCH: &str = "DLC04Cathedral01";
/// What of the church is copied: its building, never its people, containers, doors,
/// scripts or loose clutter [design: Light, "clean it up and make it look cool"].
/// Statics, collections of statics and lights.
const CHURCH_SIGS: [&[u8; 4]; 3] = [b"STAT", b"SCOL", b"LIGH"];
/// Actors summoned at most at once.
pub const ACTORS: usize = 10;

pub struct TestRoomPlugin;

impl Plugin for TestRoomPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TestRoom>().add_systems(Update, (open_on_start, room).chain());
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
    if *done || std::env::var_os("NVF_TEST_ROOM").is_none_or(|v| v != "1") {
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

/// The page's items, in a steady order (by record type, then FormID).
pub fn page_items(sim: &SimState, filter: &Filter, page: usize) -> (Vec<FormId>, usize) {
    let mut all: Vec<(&[u8; 4], FormId)> = sim
        .forms
        .bases
        .values()
        .filter(|b| matches!(b.data, BaseData::Item(_)) && filter.takes(&b.sig, b.edid.as_deref(), b.name.as_deref()))
        .map(|b| (&b.sig, b.id))
        .collect();
    all.sort();
    let total = all.len();
    let start = (page.max(1) - 1) * PAGE;
    (all.into_iter().skip(start).take(PAGE).map(|(_, id)| id).collect(), total)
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
                let n = clear(&mut r, &mut sim, script.as_deref_mut());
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
    // Church mode: the church's building copied into the void room, once per arrival
    // (a loaded save drops the copies; they are made again).
    if church_mode && (r.pending.is_some() || r.pending_actors.is_some()) {
        if let (Some(from), Some(rt)) = (church, script.as_deref_mut().and_then(|s| s.rt.as_mut())) {
            let still = r.church.first().is_some_and(|c| rt.game.world.get(*c).is_ok());
            if !still {
                let pieces: Vec<(FormId, [f32; 3], [f32; 3])> = sim
                    .refs
                    .by_cell
                    .get(&from)
                    .into_iter()
                    .flatten()
                    .filter_map(|id| sim.refs.get(*id))
                    .filter(|p| p.sig == *b"REFR" && sim.forms.sig(p.base).is_some_and(|s| CHURCH_SIGS.contains(&&s)))
                    .map(|p| (p.base, p.pos, p.rot))
                    .collect();
                let cell = shell;
                let copied = crate::script::with_world(rt, &mut sim, |rt| {
                    pieces.iter().filter_map(|(base, pos, rot)| rt.game.place_for_test_room_rotated(*base, cell, *pos, *rot).ok()).collect::<Vec<_>>()
                });
                info!("test room: the church's building copied into the room: {} of {} piece(s)", copied.len(), pieces.len());
                r.out.push(format!("Test room: the church is up ({} pieces)", copied.len()));
                r.church = copied;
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
        let gone = std::mem::take(&mut r.actors);
        let cell = shell;
        let made = crate::script::with_world(rt, &mut sim, |rt| {
            for g in gone {
                let _ = rt.game.world.set_enabled(g, false);
            }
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
    let (items, total) = page_items(&sim, &filter, page);
    r.page_bases = items.clone();
    let gone = std::mem::take(&mut r.placed);
    let (placed, failed) = crate::script::with_world(rt, &mut sim, |rt| {
        for g in gone {
            let _ = rt.game.world.set_enabled(g, false);
        }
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

fn clear(r: &mut TestRoom, sim: &mut SimState, script: Option<&mut ScriptState>) -> usize {
    let gone = std::mem::take(&mut r.placed);
    let n = gone.len();
    if let Some(rt) = script.and_then(|s| s.rt.as_mut()) {
        crate::script::with_world(rt, sim, |rt| {
            for g in gone {
                let _ = rt.game.world.set_enabled(g, false);
            }
        });
    }
    n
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
    fn find_matches_name_or_editor_id_in_any_case() {
        let f = Filter::Find("grenade".into());
        assert!(f.takes(b"WEAP", Some("NVDLC05WeapGrenadeTin"), Some("Powder Grenade")));
        assert!(f.takes(b"WEAP", None, Some("Frag GRENADE")));
        assert!(!f.takes(b"WEAP", Some("WeapPistol"), Some("Pistol")));
    }
}
