//! Free-fly camera: W/A/S/D move, Q/E down/up, Shift faster, right mouse button drag to
//! look, mouse wheel changes speed. A controller: left stick moves, right stick looks, the
//! triggers go down and up, A (or L3) faster, Start (Menu, Options) quits.
//!
//! The explorer (`--explore`) says so on the screen ([`Help`]): nothing else there tells a
//! player that this is not the game, and without the keys it looks like a frozen one
//! [observed: 2026-12-26, Light].

use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::prelude::*;

/// Test aid: move the camera forward (horizontally) at this many units per second.
#[derive(Resource, Default)]
pub struct AutoFly(pub f32);

/// The main world camera, the player's view (docs/design/layer4-play.md §2, "The main
/// view"): put once on the camera `setup` spawns (main.rs) and never moved, with or without
/// `--play` (`nvf_play::PlayerCamera` joins it on the same entity with `--play`). Systems
/// that mean "where the player looks from" (streaming, level of detail, grass, water,
/// particles, actors' heads and feet) find the camera by [`WorldCamera`], not as the only
/// `Camera3d`: menus and scopes spawn 3D cameras of their own [design: issue #1753].
#[derive(Component)]
pub struct FlyCam {
    pub yaw: f32,
    pub pitch: f32,
    /// World units per second.
    pub speed: f32,
}

/// Query filter for the main world camera (the player's view): the [`FlyCam`] camera, never
/// the water reflection's, a scope lens's or a menu view's `Camera3d` beside it. The
/// `Without<ReflectionCamera>` keeps queries that also write the reflection camera
/// disjoint from it (`reflection::update_reflection`) [design: issue #1753].
pub type WorldCamera = (With<Camera3d>, With<FlyCam>, Without<crate::reflection::ReflectionCamera>);

#[allow(clippy::too_many_arguments)]
pub fn fly(
    time: Res<Time>,
    keys: nvf_play::pad::ActionButtons<KeyCode>,
    buttons: nvf_play::pad::ActionButtons<MouseButton>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    auto: Res<AutoFly>,
    pads: Query<&Gamepad>,
    mut cams: Query<(&mut Transform, &mut FlyCam)>,
) {
    let keys = keys.snapshot();
    let buttons = buttons.snapshot();
    let Ok((mut t, mut c)) = cams.single_mut() else { return };
    if buttons.pressed(MouseButton::Right) {
        c.yaw -= motion.delta.x * 0.003;
        c.pitch = (c.pitch - motion.delta.y * 0.003).clamp(-1.55, 1.55);
    }
    if scroll.delta.y != 0.0 {
        c.speed = (c.speed * 1.2f32.powf(scroll.delta.y)).clamp(50.0, 50_000.0);
    }
    let pad = pads.iter().map(PadFly::of).find(|p| *p != PadFly::default()).unwrap_or_default();
    c.yaw -= pad.look.x * LOOK_SPEED * time.delta_secs();
    c.pitch = (c.pitch + pad.look.y * LOOK_SPEED * time.delta_secs()).clamp(-1.55, 1.55);
    t.rotation = Quat::from_euler(EulerRot::YXZ, c.yaw, c.pitch, 0.0);
    let mut dir = Vec3::ZERO;
    let (fwd, right) = (t.forward().as_vec3(), t.right().as_vec3());
    if keys.pressed(KeyCode::KeyW) {
        dir += fwd;
    }
    if keys.pressed(KeyCode::KeyS) {
        dir -= fwd;
    }
    if keys.pressed(KeyCode::KeyD) {
        dir += right;
    }
    if keys.pressed(KeyCode::KeyA) {
        dir -= right;
    }
    if keys.pressed(KeyCode::KeyE) {
        dir += Vec3::Y;
    }
    if keys.pressed(KeyCode::KeyQ) {
        dir -= Vec3::Y;
    }
    // The keys move at full speed; a stick pushed half way at half of it.
    let dir = (dir.normalize_or_zero() + fwd * pad.go.y + right * pad.go.x + Vec3::Y * pad.up).clamp_length_max(1.0);
    let boost = if keys.pressed(KeyCode::ShiftLeft) || pad.fast { 5.0 } else { 1.0 };
    t.translation += dir * c.speed * boost * time.delta_secs();
    if auto.0 != 0.0 {
        let f = Vec3::new(fwd.x, 0.0, fwd.z).normalize_or_zero();
        t.translation += f * auto.0 * time.delta_secs();
    }
}

/// Radians a second at a full push of the right stick [our choice].
const LOOK_SPEED: f32 = 2.0;
/// A push under this counts as none, so a worn stick does not drift [our choice].
const DEAD: f32 = 0.15;

/// What a controller asks of the free camera.
#[derive(Debug, Default, PartialEq)]
struct PadFly {
    go: Vec2,
    look: Vec2,
    up: f32,
    fast: bool,
}

impl PadFly {
    fn of(pad: &Gamepad) -> PadFly {
        let trigger = |b| past_dead(pad.get(b).unwrap_or(0.0));
        PadFly {
            go: stick(pad.left_stick()),
            look: stick(pad.right_stick()),
            up: trigger(GamepadButton::RightTrigger2) - trigger(GamepadButton::LeftTrigger2),
            fast: pad.pressed(GamepadButton::South) || pad.pressed(GamepadButton::LeftThumb),
        }
    }
}

/// `v` from 0 at the dead zone's edge to 1 at a full push.
fn past_dead(v: f32) -> f32 {
    ((v - DEAD) / (1.0 - DEAD)).clamp(0.0, 1.0)
}

/// A stick's push with the dead zone taken out, its direction kept.
fn stick(v: Vec2) -> Vec2 {
    v.normalize_or_zero() * past_dead(v.length())
}

/// The explorer's words for its keys, on the screen until the camera has been moved for a while.
#[derive(Component)]
pub struct Help {
    /// Where the camera stood last.
    at: Option<Transform>,
    /// Seconds of moving left before the words go.
    left: f32,
}

/// How long the camera moves before the words go [our choice].
const HELP_SECS: f32 = 6.0;
const HELP: &str = "Free camera: there is no player here\n\
    Keyboard: W A S D move, Q / E down and up, Shift faster, hold the right mouse button to look, wheel changes the speed, Esc quits\n\
    Controller: left stick moves, right stick looks, triggers down and up, A faster, Start quits";

/// Puts the words up (Startup, `--explore` only).
pub fn show_help(mut commands: Commands) {
    commands
        .spawn((
            Node { position_type: PositionType::Absolute, bottom: Val::Vh(5.0), width: Val::Percent(100.0), justify_content: JustifyContent::Center, ..default() },
            GlobalZIndex(1000),
            Help { at: None, left: HELP_SECS },
        ))
        .with_children(|p| {
            p.spawn((Node { padding: UiRect::all(Val::Vh(1.5)), max_width: Val::Percent(90.0), ..default() }, BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.7)))).with_children(|p| {
                p.spawn((Text::new(HELP), TextFont { font_size: FontSize::Vh(2.2), ..default() }, TextLayout::justify(Justify::Center)));
            });
        });
}

/// Takes the words away once the camera has moved for [`HELP_SECS`].
pub fn hide_help(mut commands: Commands, time: Res<Time>, cam: Query<&Transform, With<FlyCam>>, mut help: Query<(Entity, &mut Help)>) {
    let (Ok(cam), Ok((e, mut help))) = (cam.single(), help.single_mut()) else { return };
    if help.at.is_some_and(|at| at != *cam) {
        help.left -= time.delta_secs();
        if help.left <= 0.0 {
            commands.entity(e).despawn();
            return;
        }
    }
    help.at = Some(*cam);
}

/// A controller's way out of the explorer, as Esc is the keyboard's (main.rs `keys`).
pub fn pad_quits(pads: Query<&Gamepad>, mut exit: MessageWriter<AppExit>) {
    if pads.iter().any(|p| p.just_pressed(GamepadButton::Start)) {
        exit.write(AppExit::Success);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stick_at_rest_does_not_move_the_camera_and_a_full_push_does() {
        assert_eq!(stick(Vec2::ZERO), Vec2::ZERO);
        assert_eq!(stick(Vec2::new(0.1, -0.1)), Vec2::ZERO, "a worn stick");
        assert!((stick(Vec2::Y) - Vec2::Y).length() < 1e-6);
        let half = stick(Vec2::new(0.4, 0.4));
        assert!(half.x > 0.0 && (half.x - half.y).abs() < 1e-6 && half.length() < 1.0, "{half}");
        assert!(stick(Vec2::ONE).length() <= 1.0 + 1e-6, "a corner is no faster");
        assert_eq!(PadFly::of(&Gamepad::default()), PadFly::default());
    }

    #[test]
    fn the_words_stay_until_the_camera_has_moved_for_a_while() {
        let mut app = App::new();
        app.init_resource::<Time>().add_systems(Startup, show_help).add_systems(Update, hide_help);
        let cam = app.world_mut().spawn((FlyCam { yaw: 0.0, pitch: 0.0, speed: 1.0 }, Transform::default())).id();
        let second = |app: &mut App, moves: bool| {
            app.world_mut().resource_mut::<Time>().advance_by(std::time::Duration::from_secs(1));
            if moves {
                app.world_mut().get_mut::<Transform>(cam).unwrap().translation.x += 1.0;
            }
            app.update();
            app.world_mut().query::<&Help>().iter(app.world()).count()
        };
        for _ in 0..60 {
            assert_eq!(second(&mut app, false), 1, "nobody has moved yet");
        }
        for _ in 1..HELP_SECS as u32 {
            assert_eq!(second(&mut app, true), 1);
        }
        assert_eq!(second(&mut app, true), 0);
    }
}
