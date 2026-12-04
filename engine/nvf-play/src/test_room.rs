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
}

pub struct TestRoomPlugin;

impl Plugin for TestRoomPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TestRoom>().add_systems(Update, room);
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
    // No shell chosen: the page is laid out where the player stands, on whatever ground
    // is there [observed: Light, 2026-12-04, TestDance has no floor; the items fell].
    let shell_name = r.shell.clone();
    let shell = shell_name.as_ref().and_then(|n| sim.refs.cell_edids.get(&n.to_ascii_lowercase()).copied());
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
                    if loc.as_deref().and_then(|l| l.interior) != Some(cell.0) {
                        let Some(at) = crate::player::safe::cell_spot(sim.refs, cell.0) else {
                            r.out.push(format!("Test room: {name} has no marker or door to arrive at"));
                            continue;
                        };
                        travel.write(crate::loading::TravelRequest(crate::Travel { world: None, interior: Some(cell.0), feet: at.feet, heading_deg: at.heading.to_degrees(), pitch_deg: None }));
                        r.out.push(format!("Test room: going to {name}"));
                    }
                }
                r.pending = Some((filter, page));
            }
        }
    }
    // Lay the page out once the player stands in the room.
    let arrived = shell.is_none_or(|c| loc.as_deref().and_then(|l| l.interior) == Some(c.0));
    let ready = arrived && !loading.as_deref().is_some_and(|l| l.active());
    let (Some((filter, page)), true, Some(p)) = (r.pending.clone(), ready, player.as_deref()) else { return };
    let Some(rt) = script.as_deref_mut().and_then(|s| s.rt.as_mut()) else { return };
    r.pending = None;
    let (feet, heading) = (p.feet, p.heading);
    let (items, total) = page_items(&sim, &filter, page);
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
        assert!(Ask::parse("hats").is_err());
        assert!(Ask::parse("weapons 0").is_err());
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
