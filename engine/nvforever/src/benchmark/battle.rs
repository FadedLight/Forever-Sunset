//! A battle scene (#5421): the play-mode process's view held by the benchmark, the battle
//! staged once loading is done, and how its sides stood when measuring started and ended.
//!
//! The view is the play mode's free camera (`nvf_play::free_cam`, the console's `tfc`),
//! turned on through the game's own request and held (`FreeCam::scripted`) so the viewer's
//! keys and mouse move nothing; each frame it takes the benchmark's pose of the path. The
//! HUD is hidden (`tm`'s state) and nobody detects the player (`tdetect`'s state) through
//! the game's state, not the test aids the driver strips (`NVF_PLAY_TEST_*`). The fighters
//! are put down by the stress battle aid's staging (`nvf_play::stress::stage_battle`), in
//! its strict form: a base that does not resolve to a fixed NPC or creature fails the scene
//! before anything is placed.
//!
//! A battle may also set off explosions and hang up lamps of its own (`blasts` and `lamps`,
//! path.rs), each at its second and place of the measured path. They exist only here: nothing
//! of them is written into the load order or a save.

use super::path::{Lamp, Scene, Spot, Waypoint, FLOOR_NEAR};
use super::report::{fighters_digest, BattleOutcome, BattleSide};
use super::runtime::{Phase, Runtime};
use bevy::ecs::system::SystemParam;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;
use fnv_sim::FormId;
use nvf_play::combat::Combat;
use nvf_play::free_cam::FreeCam;
use nvf_play::phys::PhysState;
use nvf_play::player::Player;
use nvf_play::script::ScriptState;
use nvf_play::sim::SimState;
use nvf_play::stress::{Group, Staging};

/// The staging the benchmark asks of `stage_battle`.
const STAGING: Staging = Staging {
    label: "benchmark battle",
    group: "side",
    strict: true,
};

/// What a battle scene staged, and its tallies once taken.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Tally {
    sides: Vec<StagedSide>,
    digest: String,
    /// Alive per side when measuring started.
    start: Option<Vec<u32>>,
    /// Alive per side when measuring ended, and the others in combat then.
    end: Option<(Vec<u32>, u32)>,
    /// The scene's explosions, soonest first, and how many have gone off.
    shots: Vec<Shot>,
    fired: usize,
}

/// One explosion: its second of the measured path, its form and its place.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Shot {
    at: f64,
    explosion: FormId,
    place: [f32; 3],
}

/// The scene's explosions in the order they go off, each form found by `find`; an error
/// names the entry whose form is no explosion.
fn shots(scene: &Scene, find: impl Fn(&str) -> Result<FormId, String>) -> Result<Vec<Shot>, String> {
    let mut out = Vec::new();
    for (i, b) in scene.battle.iter().flat_map(|b| &b.blasts).enumerate() {
        let explosion = find(&b.explosion).map_err(|e| format!("blast {}: {e}", i + 1))?;
        out.extend(b.shots().map(|(at, place)| Shot { at, explosion, place }));
    }
    out.sort_by(|a, b| a.at.total_cmp(&b.at));
    Ok(out)
}

/// The explosions due by second `elapsed` that have not gone off yet.
fn due(shots: &[Shot], fired: usize, elapsed: f64) -> &[Shot] {
    let rest = shots.get(fired..).unwrap_or_default();
    &rest[..rest.partition_point(|s| s.at <= elapsed)]
}

#[derive(Debug, Clone, PartialEq)]
struct StagedSide {
    base: String,
    form: FormId,
    asked: u32,
    made: Vec<FormId>,
}

impl Tally {
    fn new(scene: &Scene, staged: Vec<nvf_play::stress::Staged>) -> Result<Self, String> {
        let battle = scene.battle.as_ref().ok_or("not a battle scene")?;
        let sides: Vec<StagedSide> = battle
            .sides
            .iter()
            .zip(staged)
            .map(|(side, s)| StagedSide {
                base: side.base.clone(),
                form: s.base,
                asked: side.count,
                made: s.made,
            })
            .collect();
        if let Some(i) = sides.iter().position(|s| s.made.is_empty()) {
            return Err(format!(
                "battle side {}: none of its fighters could be placed",
                i + 1
            ));
        }
        let digest = fighters_digest(
            sides
                .iter()
                .flat_map(|s| s.made.iter().map(move |r| (r.0, s.form.0))),
        );
        Ok(Self {
            sides,
            digest,
            start: None,
            end: None,
            shots: Vec::new(),
            fired: 0,
        })
    }

    pub(super) fn started(&self) -> bool {
        self.start.is_some()
    }

    pub(super) fn ended(&self) -> bool {
        self.end.is_some()
    }

    fn placed(&self) -> impl Iterator<Item = FormId> + '_ {
        self.sides.iter().flat_map(|s| s.made.iter().copied())
    }

    /// The fighters still alive, per side (`dead`: whether a reference is dead).
    fn standing(&self, dead: impl Fn(FormId) -> bool) -> Vec<u32> {
        self.sides
            .iter()
            .map(|s| s.made.iter().filter(|r| !dead(**r)).count() as u32)
            .collect()
    }

    /// The report's descriptor, once both tallies are taken.
    pub(super) fn outcome(&self) -> Result<BattleOutcome, String> {
        let start = self
            .start
            .as_ref()
            .ok_or("battle standing at the start of measuring not taken")?;
        let (end, others) = self
            .end
            .as_ref()
            .ok_or("battle standing at the end of measuring not taken")?;
        Ok(BattleOutcome {
            sides: self
                .sides
                .iter()
                .enumerate()
                .map(|(i, s)| BattleSide {
                    base: s.base.clone(),
                    form: s.form.to_string(),
                    asked: s.asked,
                    placed: s.made.len() as u32,
                    standing_at_start: start.get(i).copied().unwrap_or(0),
                    standing_at_end: end.get(i).copied().unwrap_or(0),
                })
                .collect(),
            fighters_digest: self.digest.clone(),
            others_in_combat: *others,
        })
    }
}

/// The stress aid's groups for a scene's battle.
fn groups(scene: &Scene) -> Vec<Group> {
    scene
        .battle
        .iter()
        .flat_map(|b| &b.sides)
        .map(|s| Group {
            base: s.base.clone(),
            count: s.count as usize,
            at: [s.x, s.y],
            army: s.army,
            spots: Vec::new(),
        })
        .collect()
}

/// A lamp of the scene (`path::Lamp`), moved along its circle while the scene is measured.
#[derive(Component)]
pub(super) struct ShowLamp(Lamp);

/// The size of a lamp's bulb, game units [our choice: seen from the lake, small on the road].
const BULB: f32 = 14.0;

fn lamp_at(lamp: &Lamp, elapsed: f64) -> Vec3 {
    crate::world::game_to_bevy().transform_point(Vec3::from(lamp.place(elapsed)))
}

/// What hangs up the scene's lamps.
#[derive(SystemParam)]
pub(super) struct Lamps<'w, 's> {
    commands: Commands<'w, 's>,
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<StandardMaterial>>,
}

impl Lamps<'_, '_> {
    /// Each lamp as a script's attached light (`SourceKind::Attached`), so it takes part in
    /// the lamp shadows as the game's own do, and marked for the bounce light outdoors, with
    /// a bulb in its colour for the eye and the water to see.
    fn hang(&mut self, scene: &Scene) {
        let Some(battle) = &scene.battle else { return };
        if battle.lamps.is_empty() {
            return;
        }
        let bulb = self.meshes.add(Sphere::new(BULB));
        for lamp in &battle.lamps {
            let [r, g, b] = lamp.color;
            let color = Color::srgb_u8(r, g, b);
            self.commands
                .spawn((
                    Name::new("Benchmark lamp"),
                    PointLight {
                        color,
                        intensity: crate::lights::lumens(lamp.brightness, crate::sky::light_unit()),
                        range: lamp.radius,
                        shadow_maps_enabled: false,
                        ..default()
                    },
                    crate::light_shadows::ShadowSource(crate::light_shadows::SourceKind::Attached),
                    Transform::from_translation(lamp_at(lamp, 0.0)),
                    Visibility::default(),
                    ShowLamp(lamp.clone()),
                    crate::rtgi_collect::capture::WindowLamp,
                ))
                .with_child((
                    Mesh3d(bulb.clone()),
                    MeshMaterial3d(self.materials.add(StandardMaterial { base_color: color, unlit: true, ..default() })),
                    // The light is inside the bulb.
                    NotShadowCaster,
                    NotShadowReceiver,
                ));
        }
        info!("benchmark battle: {} lamps", battle.lamps.len());
    }
}

/// The lamps' places while the scene is measured: by the path's clock, so every run has them
/// at the same place at the same second.
pub(super) fn turn_lamps(run: Res<Runtime>, mut lamps: Query<(&ShowLamp, &mut Transform)>) {
    let Phase::Measuring { start, previous } = run.phase else { return };
    let elapsed = (previous - start).as_secs_f64();
    for (lamp, mut at) in &mut lamps {
        if lamp.0.orbit.is_some() {
            at.translation = lamp_at(&lamp.0, elapsed);
        }
    }
}

/// The most one frame moves the game's clock on in this scene (`Battle::full_speed_from`).
fn longest_frame(scene: &Scene) -> Option<std::time::Duration> {
    let from = scene.battle.as_ref()?.full_speed_from?;
    Some(std::time::Duration::from_secs_f32(1.0 / from))
}

/// How far in front of the view each kind of explosion is set off once during warm-up, so
/// its pipelines are built before measuring, game units [our choice: out of reach of the
/// fighters at a first key that stands back from them].
const TRY_AHEAD: f32 = 2500.0;

/// The point [`TRY_AHEAD`] in front of a pose, game units (heading 0 north, clockwise).
fn ahead(p: Waypoint) -> [f32; 3] {
    let (sin, cos) = p.yaw.to_radians().sin_cos();
    let (up, flat) = p.pitch.to_radians().sin_cos();
    [p.x + sin * flat * TRY_AHEAD, p.y + cos * flat * TRY_AHEAD, p.z + up * TRY_AHEAD]
}

/// The free camera's place for a pose of the path (Bevy space), as `runtime::pose` puts
/// the explorer's camera.
fn free_pose(free: &mut FreeCam, p: Waypoint) {
    free.pos = crate::world::game_to_bevy().transform_point(Vec3::new(p.x, p.y, p.z));
    free.yaw = -p.yaw.to_radians();
    free.pitch = p.pitch.to_radians();
}

/// A battle scene's frame, after [`super::runtime::tick`] and before the play mode puts the
/// view where the free camera is: the game's switches, the view, the staging on the first
/// frame of warm-up, and the tallies on the first measured frame and the first after.
#[allow(clippy::too_many_arguments)]
pub(super) fn drive(
    mut run: ResMut<Runtime>,
    script: Option<ResMut<ScriptState>>,
    mut sim: Option<ResMut<SimState>>,
    phys: Option<ResMut<PhysState>>,
    player: Option<ResMut<Player>>,
    free: Option<ResMut<FreeCam>>,
    mut combat: Option<ResMut<Combat>>,
    keys: Res<ButtonInput<KeyCode>>,
    mut lamps: Lamps,
    mut exit: MessageWriter<AppExit>,
    mut clock_set: Local<bool>,
    virt: Option<ResMut<Time<Virtual>>>,
) {
    if run.done() {
        return;
    }
    // Whoever watches can end it (`--benchmark-watch`); a measured run takes no input.
    if run.watched() && keys.just_pressed(KeyCode::Escape) {
        run.fail(&mut exit, "stopped with Escape".into());
        return;
    }
    let Some(mut script) = script else { return };
    let off = script.off.clone();
    let Some(rt) = script.rt.as_mut() else {
        if run.phase != Phase::Loading {
            let why = off.unwrap_or_else(|| "they did not start".into());
            run.fail(&mut exit, format!("battle: the game's scripts are not running ({why}), so no battle can be staged"));
        }
        return;
    };
    // The game's own switches: nobody detects the player (`tdetect`), no HUD (`tm`).
    rt.game.toggles.detection_off = true;
    rt.game.ui.camera.menus_hidden = true;
    // The game clock starts at the scene's hour, as the play mode sets it when its sky
    // follows the clock (main.rs `sky_follows_game`); the sky keeps that hour
    // (`battle_args`: --still-sky) while the clock runs on for the AI.
    if !*clock_set {
        if let Some(sim) = sim.as_mut() {
            *clock_set = true;
            let hour = run.scene().hour;
            if let Some((id, _)) = sim.world.forms.global_by_edid(fnv_sim::clock::GAME_HOUR) {
                if let Err(e) = sim.world.set_global(id, hour) {
                    warn!("benchmark battle: game clock: {e}");
                }
            }
        }
    }
    if let Some(mut free) = free {
        // The console's `tfc` request, again whenever none is waiting and the camera is not
        // on (a request taken in a frame without the camera is lost): the free camera leaves
        // the player, which is then shown from outside (`free_cam::take_requests`).
        if !free.on && rt.game.ui.camera.fly_toggles.is_empty() {
            rt.game.ui.camera.fly_toggles.push(0);
        }
        if free.on {
            free.scripted = true;
            free_pose(&mut free, run.view);
        }
    }
    let scene = run.scene().clone();
    let phase = run.phase;
    match phase {
        Phase::Warmup(_) if run.battle.is_none() => {
            let (Some(mut sim), Some(mut phys)) = (sim, phys) else {
                run.fail(&mut exit, "battle: the play mode's world is not running".into());
                return;
            };
            if let (Some(spot), Some(mut player)) = (scene.player_spot(), player) {
                land(&mut phys, &mut player, spot);
            }
            // What the scene sets off, before anything is placed.
            let known = |id: FormId| combat.as_ref().is_some_and(|c| c.forms.explosions.contains_key(&id));
            let found = shots(&scene, |name| {
                let id = fnv_game::runner::resolve(&rt.game, name)?;
                known(id).then_some(id).ok_or_else(|| format!("{name} ({id}) is not an explosion"))
            });
            let mut staging = groups(&scene);
            let staged = found.and_then(|shots| {
                for (i, side) in scene.battle.iter().flat_map(|b| &b.sides).enumerate() {
                    if let Some(z) = side.z {
                        nvf_play::stress::find_floors(&mut phys, &mut staging, i, z, FLOOR_NEAR).map_err(|e| format!("side {}: {e}", i + 1))?;
                    }
                }
                let (sides, _) = nvf_play::stress::stage_battle(rt, &mut sim, &phys, &staging, STAGING)?;
                Ok(Tally { shots, ..Tally::new(&scene, sides)? })
            });
            match staged {
                Ok(tally) => {
                    lamps.hang(&scene);
                    if let (Some(longest), Some(mut virt)) = (longest_frame(&scene), virt) {
                        virt.set_max_delta(longest);
                        info!("benchmark battle: a frame moves the game's clock on by {} ms at most", longest.as_millis());
                    }
                    if let Some(c) = combat.as_mut() {
                        let mut kinds: Vec<FormId> = tally.shots.iter().map(|s| s.explosion).collect();
                        kinds.sort_unstable();
                        kinds.dedup();
                        for kind in kinds {
                            let _ = c.stage_blast(kind, ahead(scene.waypoints[0]));
                        }
                    }
                    // Every actor's AI held (`tai`'s state) until measuring starts, so each
                    // run measures from the same point of the fight; the staging stays early
                    // so the fighters' pipelines are built during warm-up.
                    rt.game.toggles.actors_ai_off = true;
                    info!("benchmark battle: actors' AI held until measuring starts");
                    run.battle = Some(tally);
                }
                // A base the load order lacks, a leveled one, nobody placed: a data error.
                Err(e) => run.fail_or_skip(&mut exit, format!("battle {e}")),
            }
        }
        Phase::Measuring { start, previous } => {
            if let (Some(tally), Some(c)) = (run.battle.as_mut(), combat.as_mut()) {
                let now = due(&tally.shots, tally.fired, (previous - start).as_secs_f64());
                for shot in now {
                    let _ = c.stage_blast(shot.explosion, shot.place);
                }
                tally.fired += now.len();
            }
            if let Some(tally) = run.battle.as_mut().filter(|t| !t.started()) {
                let standing = tally.standing(|r| rt.game.is_dead(r));
                rt.game.toggles.actors_ai_off = false;
                info!("benchmark battle: actors' AI released; measuring starts with {} standing", list(&standing, tally));
                tally.start = Some(standing);
            }
        }
        Phase::Drain { .. } => {
            if let Some(tally) = run.battle.as_mut().filter(|t| !t.ended()) {
                let g = &rt.game;
                let standing = tally.standing(|r| g.is_dead(r));
                let placed: std::collections::HashSet<FormId> = tally.placed().collect();
                let others = g
                    .awareness
                    .actors
                    .keys()
                    .filter(|&&a| {
                        a != FormId::PLAYER_REF
                            && !placed.contains(&a)
                            && !g.is_dead(a)
                            && g.awareness.state(a).in_combat()
                    })
                    .count() as u32;
                info!(
                    "benchmark battle: measuring ends with {} standing, {others} others in combat",
                    list(&standing, tally)
                );
                tally.end = Some((standing, others));
            }
        }
        _ => {}
    }
}

/// `side 1 17 of 25, side 2 12 of 25`.
fn list(standing: &[u32], tally: &Tally) -> String {
    standing
        .iter()
        .zip(&tally.sides)
        .enumerate()
        .map(|(i, (n, s))| format!("side {} {n} of {}", i + 1, s.made.len()))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The player on the ground at the battle's spot, out of the picture.
fn land(phys: &mut PhysState, player: &mut Player, spot: Spot) {
    match nvf_play::stress::land_player(phys, player, [spot.x, spot.y]) {
        Some(z) => info!("benchmark battle: the player stands at ({:.0}, {:.0}, {z:.0})", spot.x, spot.y),
        None => warn!("benchmark battle: no ground under the player's spot ({:.0}, {:.0}); the player stays where it started", spot.x, spot.y),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The show slows down instead of catching up: a frame of it runs three physics steps at
    /// most, not fifteen; a battle that measures keeps the game's own limit.
    #[test]
    fn the_show_goes_into_slow_motion_instead_of_catching_up() {
        let of = |suite: &str| longest_frame(&super::super::path::Suite::load(suite).unwrap().0[0]);
        // To the microsecond: the rate is a 32-bit number.
        assert_eq!(of("war").map(|d| d.as_micros()), Some(50_000));
        assert_eq!(of("battle-goodsprings"), None);
        let mut scene = super::super::path::Suite::load("war").unwrap().0.remove(0);
        for (from, fine) in [(4.0, true), (60.0, true), (3.0, false), (0.0, false), (f32::NAN, false)] {
            scene.battle.as_mut().unwrap().full_speed_from = Some(from);
            assert_eq!(scene.battle.as_ref().unwrap().validate().is_ok(), fine, "{from}");
        }
    }

    /// The show's explosions go off in order, each once, when their second has come, however
    /// long a frame was; an entry whose form is missing is named.
    #[test]
    fn a_shows_explosions_go_off_once_each_in_order() {
        let scene = super::super::path::Suite::load("war").unwrap().0.remove(0);
        let all = shots(&scene, |_| Ok(FormId(7))).unwrap();
        assert!(all.len() > 80 && all.is_sorted_by(|a, b| a.at <= b.at));
        let (mut fired, mut seen) = (0, 0);
        for frame in 0..=scene.duration() as u32 * 3 {
            let now = due(&all, fired, f64::from(frame) / 3.0);
            assert!(now.iter().all(|s| s.at <= f64::from(frame) / 3.0));
            seen += now.len();
            fired += now.len();
        }
        assert_eq!(seen, all.len());
        assert!(due(&all, fired, 1e9).is_empty());
        let why = shots(&scene, |name| if name == "NVDynamiteExplosion" { Err("gone".into()) } else { Ok(FormId(7)) }).unwrap_err();
        assert_eq!(why, "blast 4: gone");
        // The tries of warm-up go off over the lake, away from every side.
        let at = ahead(scene.waypoints[0]);
        assert!(scene.battle.unwrap().sides.iter().all(|s| (s.x - at[0]).hypot(s.y - at[1]) > 2500.0), "{at:?}");
    }

    fn staged(base: u32, refs: std::ops::Range<u32>) -> nvf_play::stress::Staged {
        nvf_play::stress::Staged {
            base: FormId(base),
            made: refs.map(FormId).collect(),
        }
    }

    /// #5421: the staging becomes the report's descriptor: per side asked, placed and
    /// standing at the start and end of measuring, the others in combat, and a digest of the
    /// placed fighters in order.
    #[test]
    fn the_tally_becomes_the_reports_battle_descriptor() {
        let scene = super::super::path::tests::battle_fixture();
        let tally = Tally::new(&scene, vec![staged(0xF01, 0xFF00_0000..0xFF00_0019), staged(0xABCDEF, 0xFF00_0019..0xFF00_0030)]).unwrap();
        assert_eq!(tally.placed().count(), 25 + 23);
        assert!(tally.outcome().unwrap_err().contains("start of measuring"));
        let mut t = tally.clone();
        let dead = |r: FormId| r.0.is_multiple_of(5);
        t.start = Some(t.standing(|_| false));
        assert!(t.outcome().unwrap_err().contains("end of measuring"));
        t.end = Some((t.standing(dead), 3));
        let o = t.outcome().unwrap();
        assert_eq!(o.sides.len(), 2);
        assert_eq!((o.sides[0].base.as_str(), o.sides[0].form.as_str()), ("SideOneBase", "0x00000F01"));
        assert_eq!((o.sides[1].asked, o.sides[1].placed, o.sides[1].standing_at_start), (25, 23, 23));
        assert_eq!(o.sides[0].standing_at_end, 20, "every fifth reference dead");
        assert_eq!(o.others_in_combat, 3);
        assert_eq!(
            o.fighters_digest,
            fighters_digest(t.placed().enumerate().map(|(i, r)| (r.0, if i < 25 { 0xF01 } else { 0xABCDEF })))
        );
        // The same staging in another run: the same digest, whatever the outcome.
        let again = Tally::new(&scene, vec![staged(0xF01, 0xFF00_0000..0xFF00_0019), staged(0xABCDEF, 0xFF00_0019..0xFF00_0030)]).unwrap();
        assert_eq!(again.digest, tally.digest);
        let shifted = Tally::new(&scene, vec![staged(0xF01, 0xFF00_0001..0xFF00_001A), staged(0xABCDEF, 0xFF00_001A..0xFF00_0031)]).unwrap();
        assert_ne!(shifted.digest, tally.digest, "other references: other fighters");
        // A side that placed nobody fails the scene.
        let none = Tally::new(&scene, vec![staged(0xF01, 0xFF00_0000..0xFF00_0019), staged(0xABCDEF, 0..0)]).unwrap_err();
        assert_eq!(none, "battle side 2: none of its fighters could be placed");
        assert_eq!(groups(&scene).len(), 2);
        assert_eq!(groups(&scene)[1].at, [-67375.0, 4800.0]);
    }
}
