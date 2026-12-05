//! The test room's wall of buttons and its health item dropper [design: Light,
//! 2026-12-05, "a wall of buttons in the room that increase your skills and can level you
//! up or raise your health/stamina/carry weight ... a dropper ... spawn them all but at
//! random"]. Stamina is the game's Action Points. The buttons are stations: a base game
//! switch with no script, which goes by the room's own name.

use std::collections::HashMap;

use fnv_game::actor_values as av;
use fnv_sim::FormId;

use super::{Entry, Role, Station};

/// The base the buttons are: FalloutNV.esm's wall switch, no script, its back plate at its -y and its handle
/// to its +y [observed: genelecswitch01.nif].
pub(super) const BUTTON: &str = "ElectricalSwitch";

/// A raise button: the layout's word, the name shown, the actor value and the step.
pub(super) struct Raise {
    pub word: &'static str,
    pub name: &'static str,
    pub code: u16,
    pub step: f64,
}

const fn raise(word: &'static str, name: &'static str, code: u16, step: f64) -> Raise {
    Raise { word, name, code, step }
}

/// The skills' buttons (the level-up menu's thirteen: no Big Guns), then the rest.
pub(super) const SKILLS: usize = 13;
pub(super) const RAISES: [Raise; 16] = [
    raise("barter", "Barter", av::BARTER, 10.0),
    raise("energy", "Energy Weapons", av::BARTER + 2, 10.0),
    raise("explosives", "Explosives", av::BARTER + 3, 10.0),
    raise("guns", "Guns", av::BARTER + 9, 10.0),
    raise("lockpick", "Lockpick", av::BARTER + 4, 10.0),
    raise("medicine", "Medicine", av::BARTER + 5, 10.0),
    raise("melee", "Melee Weapons", av::BARTER + 6, 10.0),
    raise("repair", "Repair", av::BARTER + 7, 10.0),
    raise("science", "Science", av::BARTER + 8, 10.0),
    raise("sneak", "Sneak", av::BARTER + 10, 10.0),
    raise("speech", "Speech", av::BARTER + 11, 10.0),
    raise("survival", "Survival", av::BARTER + 12, 10.0),
    raise("unarmed", "Unarmed", av::BARTER + 13, 10.0),
    raise("health", "Health", av::HEALTH, 50.0),
    raise("ap", "Action Points", av::ACTION_POINTS, 10.0),
    raise("carry", "Carry Weight", av::CARRY_WEIGHT, 50.0),
];

/// Where a hall's buttons go: the first skill button (x, y), the step along the wall to
/// the next (seven a row, two rows) and the switch's turn (degrees); the other four (level
/// up, health, Action Points, carry weight) likewise; the dropper's button.
pub(super) struct Wall {
    pub skills: ([f32; 2], [f32; 2], f32),
    pub others: ([f32; 2], [f32; 2], f32),
    pub dropper: ([f32; 2], f32),
}

/// The buttons of `wall` over a floor at `floor`.
pub(super) fn furnish(v: &mut Vec<Entry>, wall: &Wall, floor: f32) {
    let button = |at: [f32; 2], z: f32, deg: f32, s: Station| Entry { edid: BUTTON.to_string(), pos: [at[0], at[1], z], deg, role: Role::Station(s) };
    let along = |from: [f32; 2], step: [f32; 2], n: usize| [from[0] + step[0] * n as f32, from[1] + step[1] * n as f32];
    let (from, step, deg) = wall.skills;
    for i in 0..SKILLS {
        v.push(button(along(from, step, i % 7), floor + 95.0 + (i / 7) as f32 * 50.0, deg, Station::Raise(i)));
    }
    let (from, step, deg) = wall.others;
    let others = std::iter::once(Station::LevelUp).chain((SKILLS..RAISES.len()).map(Station::Raise));
    for (n, s) in others.enumerate() {
        v.push(button(along(from, step, n), floor + 120.0, deg, s));
    }
    let (at, deg) = wall.dropper;
    v.push(button(at, floor + 120.0, deg, Station::DropAid));
}

/// The health items of the load order: named aid items flagged Medicine, one of each
/// name (the latest plugin's), in name order.
pub(super) fn medicine(sim: &crate::sim::SimState, ingestibles: &HashMap<FormId, fnv_game::data::IngestibleDef>) -> Vec<FormId> {
    let mut one: std::collections::BTreeMap<String, FormId> = std::collections::BTreeMap::new();
    for b in sim.forms.bases.values().filter(|b| b.sig == *b"ALCH") {
        let medicine = ingestibles.get(&b.id).is_some_and(|d| d.flags & fnv_game::data::IngestibleDef::MEDICINE != 0);
        let Some(name) = b.name.as_deref().filter(|n| medicine && !n.trim().is_empty()) else { continue };
        let at = one.entry(name.to_ascii_lowercase()).or_insert(b.id);
        *at = b.id.max(*at);
    }
    one.into_values().collect()
}

/// Take one at random out of `bag` (xorshift64 on `seed`, which must start non-zero).
/// Taking until it is empty gives every item once, in a random order.
pub(super) fn draw(bag: &mut Vec<FormId>, seed: &mut u64) -> Option<FormId> {
    if bag.is_empty() {
        return None;
    }
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    let i = (*seed % bag.len() as u64) as usize;
    Some(bag.swap_remove(i))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bag_gives_every_item_once_before_any_twice() {
        let all: Vec<FormId> = (1..=20).map(FormId).collect();
        let (mut bag, mut seed, mut got) = (all.clone(), 0x1234_5678_u64, Vec::new());
        while let Some(i) = draw(&mut bag, &mut seed) {
            got.push(i);
        }
        assert_ne!(got, all, "in a random order");
        got.sort();
        assert_eq!(got, all);
    }

    #[test]
    fn each_button_has_its_own_word_and_value() {
        for (i, a) in RAISES.iter().enumerate() {
            assert!(RAISES[..i].iter().all(|b| b.word != a.word && b.code != a.code), "{}", a.word);
        }
        assert!(RAISES[..SKILLS].iter().all(|r| av::SKILLS.contains(&r.code) && r.code != av::BIG_GUNS));
    }

    #[test]
    fn a_hall_gets_every_button_once() {
        let wall = Wall { skills: ([0.0, 0.0], [0.0, 40.0], 270.0), others: ([100.0, 0.0], [0.0, 60.0], 90.0), dropper: ([0.0, -300.0], 270.0) };
        let mut v = Vec::new();
        furnish(&mut v, &wall, 0.0);
        assert_eq!(v.len(), RAISES.len() + 2);
        for (i, a) in v.iter().enumerate() {
            assert!(v[..i].iter().all(|b| a.pos != b.pos && a.role != b.role), "{a:?}");
        }
    }
}
