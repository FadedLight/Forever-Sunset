//! The echo of the place the listener is in, worked out from the walls around it [design:
//! NVForever's own, not the original's; docs/spec-notes/audio.md §14.9]. Off by default: the Sound
//! tab's Echo from the room (`room-echo`, kept in the INI), under Reverb.
//!
//! - **Measured** ([`measure`]): [`RAYS`] rays all around the listener's eye, [`EVERY`] seconds apart,
//!   against what sound occlusion's rays meet (`crate::occlusion::sound_filter`): how far the walls
//!   are, what share of the rays meets none within [`REACH`], and how much each surface takes of a
//!   sound, low and high, by its Havok material ([`takes`]). The rays turn a little each time and the
//!   last few seconds are averaged, so a pillar or a doorway passed does not make the echo jump.
//! - **Worked out** ([`preset_of`]) as rooms are [documented: Eyring's reverberation formula and the
//!   level of a room's reverberant sound, 4/A of the source's power, as any text on room acoustics has
//!   them]: a wall-to-wall path 4/3 of the mean distance (a sphere's, heard from its middle), a decay
//!   from it and the surfaces' share, the level from the area that takes sound. An opening takes all
//!   that reaches it. The levels are set against the game's own presets: a room of 2 m around the
//!   listener comes out as Small Room, one of 8 m as Large Room, a cave as Cave [design].
//! - **Played** through the same reverb as the places' own presets (`crate::reverb`), so the sends,
//!   the voices and the switches there hold; a Code Mod's zone or listener override wins. Mostly open
//!   sky ([`OPEN_SKY`]) has no echo.
//!
//! An `echo summary` line at the end of a run with the switch on.

use std::sync::Arc;
use std::time::Instant;

use bevy::prelude::*;
use fnv_phys::{Filter, Queries};

use crate::phys::PhysState;
use crate::player::Player;
use crate::reverb::{Preset, RoomReverb};
use crate::sfx::{Sfx, SfxSettings};

/// Rays of a measurement, and the seconds from one to the next [design: about 100 rays a second, as
/// many as a busy fight's sound occlusion].
pub const RAYS: usize = 24;
pub const EVERY: f32 = 0.25;
/// Game units to a metre (`docs/spec-notes`: 70 or so; the game's own 1 unit = 1.428 cm).
const METRE: f32 = 70.0;
/// A wall farther than this is none, game units (60 m) [design].
pub const REACH: f32 = 60.0 * METRE;
/// The share of a new measurement in the average [design: two thirds after a second].
const NEW: f32 = 0.25;
/// Past this share of open directions there is no echo [design].
pub const OPEN_SKY: f32 = 0.8;
/// What furniture, people and the air take beyond the walls themselves [design].
const FURNISHED: f32 = 0.07;
const SOUND_SPEED: f32 = 343.0;

/// The share of a sound's energy a surface takes, low and high, by Havok material code; `None`: a
/// surface that says none (terrain, a plain shape) [design: the usual tables' figures at 500 Hz and
/// 4 kHz for the nearest material, rounded].
pub fn takes(material: Option<u32>) -> (f32, f32) {
    match material.map(|m| m % 32) {
        // Stone, heavy stone, broken concrete.
        Some(0 | 10 | 19) => (0.03, 0.06),
        // Cloth, skin and organic things.
        Some(1 | 6 | 7) => (0.35, 0.65),
        // Dirt, grass and sand.
        Some(2 | 4 | 18) => (0.30, 0.55),
        Some(3) => (0.04, 0.03),
        Some(8) => (0.01, 0.03),
        // Wood, heavy wood.
        Some(9 | 12) => (0.10, 0.10),
        // Metals, solid and in sheets.
        Some(5 | 11 | 13..=17 | 20..=30) => (0.05, 0.04),
        _ => (0.12, 0.25),
    }
}

/// What the rays found, averaged.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Walls {
    /// Metres to the walls that were met, in the mean, and to the nearest quarter of them.
    pub far: f32,
    pub near: f32,
    /// The share of directions that met none.
    pub open: f32,
    /// What the walls that were met take, low and high.
    pub low: f32,
    pub high: f32,
}

impl Walls {
    fn mixed(self, new: Walls, share: f32) -> Walls {
        let m = |a: f32, b: f32| a + (b - a) * share;
        Walls { far: m(self.far, new.far), near: m(self.near, new.near), open: m(self.open, new.open), low: m(self.low, new.low), high: m(self.high, new.high) }
    }
}

/// Ray `i` of [`RAYS`], evenly over the sphere, the whole turned by `turn` radians.
pub fn direction(i: usize, turn: f32) -> [f32; 3] {
    let z = 1.0 - (2 * i + 1) as f32 / RAYS as f32;
    let r = (1.0 - z * z).max(0.0).sqrt();
    let a = i as f32 * 2.399_963 + turn;
    [r * a.cos(), r * a.sin(), z]
}

/// The walls around `eye`.
pub fn walls(q: &Queries<'_>, filter: &Filter, eye: [f32; 3], turn: f32) -> Walls {
    let mut met: Vec<(f32, (f32, f32))> = (0..RAYS).filter_map(|i| q.ray(eye, direction(i, turn), REACH, filter)).map(|h| (h.distance / METRE, takes(h.material))).collect();
    if met.is_empty() {
        return Walls { far: REACH / METRE, near: REACH / METRE, open: 1.0, low: 0.0, high: 0.0 };
    }
    met.sort_by(|a, b| a.0.total_cmp(&b.0));
    let n = met.len() as f32;
    let quarter = met.len().div_ceil(4);
    Walls {
        far: met.iter().map(|m| m.0).sum::<f32>() / n,
        near: met[..quarter].iter().map(|m| m.0).sum::<f32>() / quarter as f32,
        open: 1.0 - n / RAYS as f32,
        low: met.iter().map(|m| m.1 .0).sum::<f32>() / n,
        high: met.iter().map(|m| m.1 .1).sum::<f32>() / n,
    }
}

/// The reverb of a place with such walls; none under mostly open sky (module notes).
pub fn preset_of(w: &Walls) -> Option<Preset> {
    if !(w.far.is_finite() && w.near.is_finite()) || w.open > OPEN_SKY {
        return None;
    }
    let far = w.far.clamp(0.5, REACH / METRE);
    // What the whole of the surroundings takes: the openings all of it.
    let whole = |walls: f32| (w.open + (1.0 - w.open) * (walls + FURNISHED)).clamp(0.02, 0.95);
    let (low, high) = (whole(w.low), whole(w.high));
    let path = far * 4.0 / 3.0;
    let decay = 0.161 / 4.0 * path / -(1.0 - low).ln();
    // The area around the listener, a little more than a sphere's, and the part of it that takes sound.
    let taking = 1.3 * 4.0 * std::f32::consts::PI * far * far * low;
    let level = 100.0 * (15.0 - 10.0 * taking.max(0.1).log10());
    let mb = |v: f32| v.round() as i32;
    Some(
        Preset {
            name: "Measured",
            room: -1000,
            room_hf: mb(-300.0 + 1000.0 * ((1.0 - high) / (1.0 - low)).log10()).min(0),
            room_rolloff: 0.0,
            decay_time: decay.clamp(0.2, 8.0),
            decay_hf_ratio: ((1.0 - low).ln() / (1.0 - high).ln()).clamp(0.1, 1.0),
            reflections: mb(level - 900.0).min(0),
            reflections_delay: (2.0 * w.near / SOUND_SPEED).clamp(0.001, 0.3),
            reverb: mb(level).min(1000),
            reverb_delay: (path / SOUND_SPEED).clamp(0.002, 0.1),
            diffusion: 100.0 * (1.0 - 0.7 * w.open),
            density: 100.0,
            hf_reference: 5000.0,
        }
        .clamped(),
    )
}

/// Whether a sound would be heard differently through `b` than through `a`.
fn differs(a: Option<&Preset>, b: Option<&Preset>) -> bool {
    match (a, b) {
        (None, None) => false,
        (Some(a), Some(b)) => (a.decay_time / b.decay_time).ln().abs() > 0.06 || (a.reverb - b.reverb).abs() > 60 || (a.reflections_delay - b.reflections_delay).abs() > 0.004 || (a.decay_hf_ratio - b.decay_hf_ratio).abs() > 0.05,
        _ => true,
    }
}

/// The average so far and the run's counts.
#[derive(Resource, Default)]
pub struct RoomEcho {
    walls: Option<Walls>,
    /// Where the last measurement was: a jump (a door, a load) starts the average again.
    at: [f32; 3],
    wait: f32,
    turn: f32,
    pub measured: u64,
    pub changes: u64,
    seconds: f64,
    decay: Option<(f32, f32)>,
}

/// Farther than this between two measurements is no walk, game units [design].
const JUMP: f32 = 700.0;

#[allow(clippy::too_many_arguments)]
fn measure(mut echo: ResMut<RoomEcho>, settings: Option<Res<SfxSettings>>, room: Option<ResMut<RoomReverb>>, sfx: Option<ResMut<Sfx>>, phys: Option<ResMut<PhysState>>, player: Option<Res<Player>>, time: Res<Time<Real>>) {
    let (Some(mut room), Some(mut sfx)) = (room, sfx) else { return };
    let on = settings.is_some_and(|s| s.room_echo && s.reverb);
    let (true, Some(mut phys), Some(player)) = (on, phys, player) else {
        if room.measured.is_some() {
            room.set_measured(&mut sfx, None);
        }
        echo.walls = None;
        return;
    };
    echo.wait -= time.delta_secs();
    let eye = player.eye();
    let jumped = echo.at.iter().zip(eye).map(|(a, b)| (a - b) * (a - b)).sum::<f32>() > JUMP * JUMP;
    if (echo.wait > 0.0 && !jumped) || !eye.iter().all(|c| c.is_finite()) {
        return;
    }
    let started = Instant::now();
    echo.wait = EVERY;
    echo.turn = (echo.turn + 0.7) % std::f32::consts::TAU;
    let new = walls(&phys.world.queries_no_hitvol(), &crate::occlusion::sound_filter(), eye, echo.turn);
    let now = echo.walls.filter(|_| !jumped).map_or(new, |w| w.mixed(new, NEW));
    echo.walls = Some(now);
    echo.at = eye;
    echo.measured += 1;
    let preset = preset_of(&now);
    let before = room.measured.as_ref();
    if before.is_none() || differs(before.and_then(|p| p.as_deref()), preset.as_ref()) {
        if let Some(p) = &preset {
            let (least, most) = echo.decay.unwrap_or((p.decay_time, p.decay_time));
            echo.decay = Some((least.min(p.decay_time), most.max(p.decay_time)));
        }
        debug!("echo: {now:?} -> {preset:?}");
        room.set_measured(&mut sfx, Some(preset.map(Arc::new)));
        echo.changes += 1;
    }
    echo.seconds += started.elapsed().as_secs_f64();
}

fn report(mut exit: MessageReader<AppExit>, echo: Res<RoomEcho>) {
    if exit.read().last().is_some() && echo.measured > 0 {
        let (least, most) = echo.decay.unwrap_or_default();
        info!("echo summary: {} measurements (mean {:.0} us), {} changes, decay {least:.2} to {most:.2} s", echo.measured, echo.seconds / echo.measured as f64 * 1e6, echo.changes);
    }
}

/// Added by [`crate::sfx::SfxPlugin`].
pub(crate) fn build(app: &mut App) {
    app.init_resource::<RoomEcho>().add_systems(Update, measure.after(crate::reverb::follow).before(crate::PlaySet::Activation)).add_systems(Last, report);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reverb::preset;

    fn room(far: f32, near: f32, open: f32, material: Option<u32>) -> Preset {
        let (low, high) = takes(material);
        preset_of(&Walls { far, near, open, low, high }).expect("an echo")
    }

    #[test]
    fn the_rays_go_all_around() {
        let mut sum = [0.0f32; 3];
        for i in 0..RAYS {
            let d = direction(i, 0.3);
            assert!((d.iter().map(|c| c * c).sum::<f32>() - 1.0).abs() < 1e-4);
            (0..3).for_each(|k| sum[k] += d[k]);
        }
        assert!(sum.iter().all(|s| s.abs() < 1.0), "no side is favoured: {sum:?}");
    }

    /// The level of a small and a large room, and of a cave, near the game's own presets for them.
    #[test]
    fn rooms_come_out_near_the_games_own_presets() {
        for (name, p) in [("Small Room", room(2.0, 1.2, 0.0, Some(9))), ("Large Room", room(8.0, 3.0, 0.0, Some(9))), ("Cave", room(6.0, 2.5, 0.0, Some(0)))] {
            let game = preset(Some(name)).unwrap();
            assert!((p.reverb - game.reverb).abs() < 500, "{name}: {} beside {}", p.reverb, game.reverb);
            assert!((p.decay_time / game.decay_time).ln().abs() < 1.0, "{name}: {} s beside {}", p.decay_time, game.decay_time);
        }
    }

    #[test]
    fn a_larger_harder_more_closed_place_rings_longer() {
        let base = room(4.0, 2.0, 0.0, Some(9));
        assert!(room(9.0, 2.0, 0.0, Some(9)).decay_time > base.decay_time);
        assert!(room(4.0, 2.0, 0.0, Some(0)).decay_time > base.decay_time);
        assert!(room(4.0, 2.0, 0.4, Some(9)).decay_time < base.decay_time);
        let soft = room(4.0, 2.0, 0.0, Some(1));
        assert!(soft.decay_time < base.decay_time && soft.reverb < base.reverb && soft.decay_hf_ratio < base.decay_hf_ratio);
        assert!(room(4.0, 3.0, 0.0, Some(9)).reflections_delay > base.reflections_delay);
    }

    /// Whatever is measured, the reverb is one the processor can play; under the sky there is none.
    #[test]
    fn every_measurement_gives_a_playable_reverb_or_none() {
        for far in [0.0, 0.5, 3.0, 60.0, f32::NAN] {
            for open in [0.0, 0.3, 0.79, 0.81, 1.0] {
                for (low, high) in [(0.0, 0.0), (0.03, 0.06), (0.9, 1.0)] {
                    let p = preset_of(&Walls { far, near: far, open, low, high });
                    assert_eq!(p.is_some(), far.is_finite() && open <= OPEN_SKY, "{far} {open}");
                    if let Some(p) = p {
                        assert_eq!(p, p.clamped());
                        assert!(p.decay_time.is_finite() && p.decay_hf_ratio.is_finite());
                    }
                }
            }
        }
    }

    #[test]
    fn a_small_change_is_not_a_new_echo() {
        let a = room(4.0, 2.0, 0.0, Some(9));
        assert!(!differs(Some(&a), Some(&room(4.05, 2.0, 0.0, Some(9)))));
        assert!(differs(Some(&a), Some(&room(6.0, 2.0, 0.0, Some(9)))));
        assert!(differs(Some(&a), None) && !differs(None, None));
    }

    /// The measured echo takes the place of the cell's, open sky is dry, a Code Mod's zone wins,
    /// and with the switch off the cell's own is back.
    #[test]
    fn the_measured_echo_stands_in_for_the_cells_own() {
        let mut room = RoomReverb::default();
        let mut sfx = Sfx::new(default());
        room.vanilla_preset = preset(Some("Cave"));
        let name = |s: &Sfx| s.room_reverb.as_ref().map(|p| p.name);
        let here = super::tests::room(4.0, 2.0, 0.0, Some(9));
        room.set_measured(&mut sfx, Some(Some(Arc::new(here))));
        assert_eq!(name(&sfx), Some("Measured"));
        room.set_mod_override(&mut sfx, preset(Some("Large Room")).map(crate::reverb::static_preset_arc), 1.0);
        assert_eq!(name(&sfx), Some("Large Room"));
        room.clear_mod_override(&mut sfx);
        assert_eq!(name(&sfx), Some("Measured"));
        room.set_measured(&mut sfx, Some(None));
        assert_eq!(name(&sfx), None);
        room.set_measured(&mut sfx, None);
        assert_eq!(name(&sfx), Some("Cave"));
    }
}
