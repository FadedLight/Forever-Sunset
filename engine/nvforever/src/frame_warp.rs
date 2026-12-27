//! Frame warp: each finished picture turned to the newest look direction just before the HUD is
//! drawn, so looking around reaches the screen up to a frame sooner. Our own; nothing of NVIDIA's
//! Reflex 2 is used. Off by default (the settings row `frame-warp`).
//!
//! - **Why there is a newer direction.** With pipelined rendering the main world works on frame
//!   n + 1 while the render thread draws frame n, and reads its input right after the hand-off
//!   (docs/design/latency-reduction.md). [`publish`] tells that frame's look turn as soon as it is
//!   read; the pass takes it when frame n's picture is done.
//! - **Steady.** A picture turned on one frame and not on the next would shake. So the pass waits up
//!   to [`WAIT`] for the turn, goes on with the last one when it is late, and lets its share fall to
//!   nothing when it stays late ([`Lead`]): under a frame cap well below what the PC can do, the
//!   input of the next frame is not read before this one is shown, and there is nothing to gain.
//! - **What moves.** The scenery, by the turn alone: no depth is needed for that, and walking is not
//!   corrected. The arms and weapon have their own share of the depth range and stay; what they hid
//!   is filled from beside them. The HUD is drawn afterwards. The upscalers, TAA and their histories
//!   come before and never see a turned picture.
//! - **Clean edges.** The view is drawn [`MARGIN`] wider than the screen shows it ([`put_on`], before
//!   the camera's matrices, so culling and every effect agree) and the pass cuts the screen's part
//!   out. A turn is held to that margin ([`held`]): what was never drawn can never be shown. The
//!   game's own field of view is back at the next frame's start ([`give_back`]), so markers, aiming
//!   and zooms never see the margin. The same pixels cover a wider view: 6 % less sharp each way,
//!   on every frame while the row is on, menus too, so nothing zooms when one opens.
//! - **The turn is zero** in third person, in menus and while a script holds the view. The whole
//!   thing is off with split screen, and with frame generation, which works out its pictures from
//!   motion that would no longer match.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::Duration;

use bevy::camera::{CameraProjection, CameraUpdateSystems};
use bevy::core_pipeline::prepass::ViewPrepassTextures;
use bevy::core_pipeline::{Core3d, Core3dSystems, FullscreenShader};
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::render::diagnostic::RecordDiagnostics;
use bevy::render::render_resource::binding_types::{sampler, texture_2d, texture_depth_2d, texture_depth_2d_multisampled, uniform_buffer};
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy::render::view::{ExtractedView, ViewTarget};
use bevy::render::{Extract, ExtractSchedule, Render, RenderApp, RenderStartup, RenderSystems};
use bevy::ui_render::ui_pass;
use nvf_play::control::{ControlLocks, PlayerControl};
use nvf_play::player::LookTurn;
#[cfg(doc)]
use nvf_play::player::look_turn_to_scripts;
use nvf_play::PlayState;

pub const KEY: &str = "frame-warp";
pub const NOTE: &str = "Turns each finished picture to your newest look, so looking around shows sooner. The picture is a little softer. Not with frame generation. Not in the original.";

/// The longest the render thread waits for the next frame's turn [design].
pub const WAIT: Duration = Duration::from_millis(1);
/// Turns above this in one frame are jumps, not looking, radians (20 degrees) [design].
pub const MOST: f32 = 0.35;
/// How much wider the view is drawn than shown, in the angle's tangent [design: covers a turn of
/// about 200 degrees a second at 120 FPS, 100 at 60; notes in docs/design/frame-warp.md].
pub const MARGIN: f32 = 1.06;
/// What a frame adds to or takes from the share of the turn used [design: ten frames in or out].
const EASE: f32 = 0.1;

/// The newest look turn, radians: right and down positive (`nvf_play::player::LookTurn`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Turn {
    /// The main world's frame that read it.
    pub frame: u64,
    pub by: [f32; 2],
}

/// Where the main thread leaves the newest turn for the render thread.
#[derive(Default)]
pub struct Newest {
    turn: Mutex<Turn>,
    told: Condvar,
}

impl Newest {
    pub fn tell(&self, turn: Turn) {
        *self.turn.lock().unwrap_or_else(|e| e.into_inner()) = turn;
        self.told.notify_all();
    }

    /// The turn of `frame` or a later one, waited for up to `wait`.
    pub fn of(&self, frame: u64, wait: Duration) -> Option<Turn> {
        let turn = self.turn.lock().unwrap_or_else(|e| e.into_inner());
        let (turn, _) = self.told.wait_timeout_while(turn, wait, |t| t.frame < frame).unwrap_or_else(|e| e.into_inner());
        (turn.frame >= frame).then_some(*turn)
    }
}

/// How much of the turn is used, and the last one seen (module notes, "Steady").
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lead {
    share: f32,
    last: [f32; 2],
}

impl Lead {
    /// The turn to draw with, from this frame's `newest` (`None`: late).
    pub fn next(&mut self, newest: Option<[f32; 2]>) -> [f32; 2] {
        let step = if newest.is_some() { EASE } else { -EASE };
        self.share = (self.share + step).clamp(0.0, 1.0);
        if let Some(t) = newest {
            self.last = t;
        }
        self.last.map(|t| if t.is_finite() && t.abs() <= MOST { t * self.share } else { 0.0 })
    }

    /// Late so often that waiting is no use: look without waiting until one is there again.
    pub fn given_up(&self) -> bool {
        self.share <= 0.0
    }
}

/// A direction the turned camera sees, as the camera `world_from_view` sees it.
fn old_from_new(world_from_view: Quat, by: [f32; 2]) -> Mat4 {
    let up = world_from_view.inverse() * Vec3::Y;
    // To the right is clockwise from above; down is negative about the camera's right.
    Mat4::from_quat(Quat::from_axis_angle(up.normalize_or(Vec3::Y), -by[0]) * Quat::from_rotation_x(-by[1]))
}

/// Where the turned camera's place `ndc` on the screen lies in the picture drawn, both -1 to 1.
/// `scale`: the drawn projection's. The shader does the same.
fn place(turn: Mat4, scale: Vec2, ndc: Vec2) -> Option<Vec2> {
    let v = turn.transform_vector3((ndc / (scale * MARGIN)).extend(-1.0));
    (v.z < -1e-4).then(|| v.truncate() / -v.z * scale)
}

/// The turn as far as the drawn margin covers it: all of it, or the largest share whose four
/// corners stay in the picture. A turn keeps straight lines straight, so the corners speak for
/// every edge.
fn held(world_from_view: Quat, by: [f32; 2], scale: Vec2) -> [f32; 2] {
    let fits = |share: f32| {
        let turn = old_from_new(world_from_view, by.map(|t| t * share));
        [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)]
            .into_iter()
            .all(|(x, y)| place(turn, scale, Vec2::new(x, y)).is_some_and(|p| p.abs().max_element() <= 0.999))
    };
    if fits(1.0) {
        return by;
    }
    let (mut inside, mut outside) = (0.0, 1.0);
    for _ in 0..12 {
        let middle = (inside + outside) * 0.5;
        *if fits(middle) { &mut inside } else { &mut outside } = middle;
    }
    by.map(|t| t * inside)
}
/// The settings row (`settings.rs`), off at the start.
#[derive(Resource, Default)]
pub struct FrameWarp {
    pub on: bool,
}

/// The main world's frame count and whether its picture has the margin.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
struct Now {
    frame: u64,
    on: bool,
}

static NEWEST: Newest = Newest { turn: Mutex::new(Turn { frame: 0, by: [0.0; 2] }), told: Condvar::new() };
/// The pass has been drawn once (the log's line).
static DRAWN: AtomicBool = AtomicBool::new(false);

pub struct FrameWarpPlugin;

impl Plugin for FrameWarpPlugin {
    fn build(&self, app: &mut App) {
        bevy::asset::embedded_asset!(app, "frame_warp.wesl");
        app.init_resource::<FrameWarp>()
            .init_resource::<Now>()
            .add_systems(First, give_back)
            .add_plugins(publish_in_time)
            .add_systems(PostUpdate, put_on.after(nvf_play::kill_cam::KillCamPlace).before(CameraUpdateSystems));
        let Some(render) = app.get_sub_app_mut(RenderApp) else { return };
        render
            .init_resource::<Now>()
            .init_resource::<Warped>()
            .add_systems(ExtractSchedule, |now: Extract<Res<Now>>, mut here: ResMut<Now>| *here = **now)
            .add_systems(RenderStartup, init_pipelines)
            .add_systems(Render, prepare.in_set(RenderSystems::PrepareResources))
            .add_systems(
                Core3d,
                // Before the HUD, and before the picture is put in the HDR screen's own values.
                warp_pass
                    .after(Core3dSystems::PostProcess)
                    .after(nvf_play::save::SaveShotSystems)
                    .before(crate::hdr::hdr_expand)
                    .before(crate::frame_gen::capture_hudless)
                    .before(ui_pass),
            );
    }
}

/// Tell the render thread this frame's look turn, as soon as the input is read.
/// After the look input and before the scripts take the turn away ([`look_turn_to_scripts`]).
fn publish_in_time(app: &mut App) {
    app.add_systems(Update, publish.after(nvf_play::PlaySet::Input).before(nvf_play::player::MoveStep::Scripts));
}

fn publish(
    row: Res<FrameWarp>,
    mut now: ResMut<Now>,
    turn: Option<Res<LookTurn>>,
    state: Option<Res<State<PlayState>>>,
    control: Option<Res<PlayerControl>>,
    locks: Option<Res<ControlLocks>>,
) {
    now.frame += 1;
    if !row.on {
        return;
    }
    // A script that holds the view is told the turn asked for, which the view does not make.
    let turns = state.is_some_and(|s| *s.get() == PlayState::Playing) && control.is_some_and(|c| !c.third_person_view()) && !locks.is_some_and(|l| l.looking);
    let by = turn.filter(|_| turns).map_or([0.0; 2], |t| t.0);
    NEWEST.tell(Turn { frame: now.frame, by });
}

/// On the player's camera while the wider view is on it: the game's own field of view and the
/// one drawn.
#[derive(Component, Clone, Copy, Debug)]
pub struct Wider {
    base: f32,
    drawn: f32,
}

/// `fov` with the margin round it.
fn wider(fov: f32) -> f32 {
    2.0 * ((fov * 0.5).tan() * MARGIN).atan()
}

/// The matrix of what the screen shows, for whatever puts something on the HUD after
/// [`CameraUpdateSystems`]: the camera's own, or without the margin while it draws wider.
pub fn shown(camera: &Camera, wide: Option<&Wider>) -> Mat4 {
    let mut clip = camera.clip_from_view();
    if wide.is_some() {
        clip.x_axis.x *= MARGIN;
        clip.y_axis.y *= MARGIN;
    }
    clip
}

/// The frame's start: the game's own field of view back, in the camera's matrix too, which the
/// markers on the screen are placed with. A field of view set since is left alone.
fn give_back(mut commands: Commands, mut cams: Query<(Entity, &mut Projection, &mut Camera, &Wider)>) {
    for (e, mut projection, mut camera, wide) in &mut cams {
        if let Projection::Perspective(p) = &mut *projection {
            if p.fov == wide.drawn {
                p.fov = wide.base;
                camera.computed.clip_from_view = p.get_clip_from_view();
            }
        }
        commands.entity(e).remove::<Wider>();
    }
}

/// Before the camera's matrices: the wider view, while the pass will cut the screen's part out.
fn put_on(
    mut commands: Commands,
    row: Res<FrameWarp>,
    mut now: ResMut<Now>,
    p1: Option<Res<nvf_play::split_screen::SplitScreen>>,
    p2: Option<Res<nvf_play::split_screen::PlayerTwo>>,
    frame_gen: Option<Res<crate::frame_gen::FrameGeneration>>,
    mut cams: Query<(Entity, &mut Projection), With<nvf_play::PlayerCamera>>,
) {
    now.on = false;
    if !row.on || p2.is_some() || p1.is_some_and(|s| s.on) || frame_gen.is_some_and(|f| f.kind != crate::frame_gen::FrameGenKind::Off) {
        return;
    }
    let Ok((e, mut projection)) = cams.single_mut() else { return };
    let Projection::Perspective(p) = &mut *projection else { return };
    let (base, drawn) = (p.fov, wider(p.fov));
    p.fov = drawn;
    commands.entity(e).insert(Wider { base, drawn });
    now.on = true;
}

#[derive(ShaderType, Clone, Copy)]
struct Uniform {
    old_from_new: Mat4,
    /// xy: the projection's scales; z: [`MARGIN`].
    scale: Vec4,
}

/// The turn's course and the run's counts.
#[derive(Resource, Default)]
struct Warped(Mutex<(Lead, u64, u64)>);

#[derive(Resource)]
struct Pipelines {
    /// With a single-sampled and a multisampled depth.
    layouts: [BindGroupLayoutDescriptor; 2],
    sampler: Sampler,
    base: RenderPipelineDescriptor,
    made: HashMap<(bool, TextureFormat), CachedRenderPipelineId>,
}

#[derive(Component)]
struct WarpView {
    pipeline: CachedRenderPipelineId,
    multi: bool,
    format: TextureFormat,
}

fn init_pipelines(mut commands: Commands, device: Res<RenderDevice>, assets: Res<AssetServer>, fullscreen: Res<FullscreenShader>) {
    let layout = |multi: bool| {
        let depth = if multi { texture_depth_2d_multisampled() } else { texture_depth_2d() };
        BindGroupLayoutDescriptor::new(
            "frame_warp_layout",
            &BindGroupLayoutEntries::sequential(
                ShaderStages::FRAGMENT,
                (texture_2d(TextureSampleType::Float { filterable: true }), sampler(SamplerBindingType::Filtering), uniform_buffer::<Uniform>(false), depth),
            ),
        )
    };
    let sampler = device.create_sampler(&SamplerDescriptor { mag_filter: FilterMode::Linear, min_filter: FilterMode::Linear, ..default() });
    let base = RenderPipelineDescriptor {
        label: Some("frame_warp_pipeline".into()),
        vertex: fullscreen.to_vertex_state(),
        fragment: Some(FragmentState { shader: assets.load("embedded://nvforever/frame_warp.wesl"), entry_point: Some("composite".into()), ..default() }),
        ..default()
    };
    commands.insert_resource(Pipelines { layouts: [layout(false), layout(true)], sampler, base, made: HashMap::default() });
}

/// The player's view only: its camera is the one with the height fog's component.
#[allow(clippy::type_complexity)]
fn prepare(mut commands: Commands, now: Res<Now>, cache: Res<PipelineCache>, mut pipelines: ResMut<Pipelines>, views: Query<(Entity, &ExtractedView, &Msaa), With<crate::height_fog::HeightFog>>) {
    if !now.on {
        return;
    }
    for (entity, view, msaa) in &views {
        let (multi, format) = (msaa.samples() > 1, view.target_format);
        let pipelines = &mut *pipelines;
        let pipeline = *pipelines.made.entry((multi, format)).or_insert_with(|| {
            let mut d = pipelines.base.clone();
            d.layout = vec![pipelines.layouts[usize::from(multi)].clone()];
            if let Some(f) = d.fragment.as_mut() {
                f.targets = vec![Some(ColorTargetState { format, blend: None, write_mask: ColorWrites::ALL })];
                if multi {
                    f.shader_defs.push("MULTISAMPLED".into());
                }
            }
            cache.queue_render_pipeline(d)
        });
        commands.entity(entity).insert(WarpView { pipeline, multi, format });
    }
}

#[allow(clippy::too_many_arguments)]
fn warp_pass(
    view: ViewQuery<(&ViewTarget, &ExtractedView, &WarpView, &ViewPrepassTextures)>,
    now: Res<Now>,
    warped: Res<Warped>,
    pipelines: Res<Pipelines>,
    cache: Res<PipelineCache>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    mut ctx: RenderContext,
) {
    let (target, seen, wv, prepass) = view.into_inner();
    if !now.on || crate::ssao::depth_multisampled(prepass) != Some(wv.multi) || !crate::ssao::format_matches(target, wv.format) {
        return;
    }
    let (Some(depth), Some(pipeline)) = (prepass.depth_only_view(), cache.get_render_pipeline(wv.pipeline)) else { return };
    let by = {
        let mut w = warped.0.lock().unwrap_or_else(|e| e.into_inner());
        let wait = if w.0.given_up() { Duration::ZERO } else { WAIT };
        let newest = NEWEST.of(now.frame + 1, wait).map(|t| t.by);
        w.1 += 1;
        w.2 += u64::from(newest.is_none());
        if w.1.is_multiple_of(3600) {
            info!("frame warp: {} of the last {} frames came before the next frame's look was read", w.2, w.1);
            (w.1, w.2) = (0, 0);
        }
        w.0.next(newest)
    };
    // Turned or not: the margin has to come off every picture.
    let (rotation, scale) = (seen.world_from_view.rotation(), Vec2::new(seen.clip_from_view.x_axis.x, seen.clip_from_view.y_axis.y));
    let by = held(rotation, by, scale);
    let mut uniform = UniformBuffer::from(Uniform { old_from_new: old_from_new(rotation, by), scale: scale.extend(MARGIN).extend(0.0) });
    uniform.write_buffer(&device, &queue);
    let Some(binding) = uniform.binding() else { return };
    if !DRAWN.swap(true, Ordering::Relaxed) {
        info!("frame warp: on, the picture follows the newest look direction");
    }
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let span = diagnostics.time_span(ctx.command_encoder(), "nvf_frame_warp");
    let post = target.post_process_write();
    let layout = cache.get_bind_group_layout(&pipelines.layouts[usize::from(wv.multi)]);
    let bg = device.create_bind_group("frame_warp", &layout, &BindGroupEntries::sequential((post.source, &pipelines.sampler, binding, depth)));
    {
        let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
            label: Some("frame_warp_pass"),
            color_attachments: &[Some(RenderPassColorAttachment { view: post.destination, depth_slice: None, resolve_target: None, ops: Operations::default() })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &bg, &[]);
        pass.draw(0..3, 0..1);
    }
    span.end(ctx.command_encoder());
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    /// The camera's rotation at a heading to the right and a pitch down.
    fn camera(right: f32, down: f32) -> Quat {
        Quat::from_rotation_y(-right) * Quat::from_rotation_x(-down)
    }

    #[test]
    fn the_turn_is_the_cameras_own() {
        for (r, d) in [(0.0, 0.0), (1.2, 0.6), (-2.5, -1.1)] {
            for by in [[0.1, 0.0], [0.0, -0.08], [-0.2, 0.15]] {
                let (old, new) = (camera(r, d), camera(r + by[0], d + by[1]));
                for v in [Vec3::NEG_Z, Vec3::new(0.7, -0.4, -1.0)] {
                    let want = old.inverse() * (new * v);
                    let got = old_from_new(old, by).transform_vector3(v);
                    assert!((want - got).length() < 1e-5, "{r} {d} {by:?}: {got} not {want}");
                }
            }
        }
    }

    #[test]
    fn looking_right_shows_what_was_right_of_the_middle() {
        let v = old_from_new(camera(0.4, 0.0), [0.1, 0.0]).transform_vector3(Vec3::NEG_Z);
        assert!(v.x > 0.0 && v.z < 0.0);
        let v = old_from_new(camera(0.4, 0.0), [0.0, 0.1]).transform_vector3(Vec3::NEG_Z);
        assert!(v.y < 0.0);
    }

    #[test]
    fn the_share_comes_and_goes_slowly() {
        let mut l = Lead::default();
        let first = l.next(Some([0.1, 0.0]))[0];
        assert!(first > 0.0 && first < 0.02);
        for _ in 0..12 {
            l.next(Some([0.1, 0.0]));
        }
        assert_eq!(l.next(Some([0.1, 0.0]))[0], 0.1);
        // One late frame goes on with nearly the same turn; many end it.
        let late = l.next(None)[0];
        assert!(late > 0.08);
        for _ in 0..12 {
            l.next(None);
        }
        assert!(l.given_up() && l.next(None) == [0.0; 2]);
        // A jump is not warped.
        let mut l = Lead { share: 1.0, last: [0.0; 2] };
        assert_eq!(l.next(Some([2.0, f32::NAN])), [0.0; 2]);
    }

    #[test]
    fn a_turn_is_waited_for_but_not_long() {
        let newest = std::sync::Arc::new(Newest::default());
        let began = Instant::now();
        assert_eq!(newest.of(3, WAIT), None);
        assert!(began.elapsed() < Duration::from_millis(500));
        let teller = newest.clone();
        let t = std::thread::spawn(move || teller.tell(Turn { frame: 3, by: [0.1, 0.0] }));
        assert_eq!(newest.of(3, Duration::from_secs(10)).map(|t| t.by), Some([0.1, 0.0]));
        t.join().unwrap();
        assert!(newest.of(4, Duration::ZERO).is_none());
    }

    fn scale() -> Vec2 {
        let p = PerspectiveProjection { fov: wider(60f32.to_radians()), aspect_ratio: 16.0 / 9.0, near: 5.0, ..default() }.get_clip_from_view();
        Vec2::new(p.x_axis.x, p.y_axis.y)
    }

    /// Whatever the turn, no place on the screen looks up a pixel that was not drawn.
    #[test]
    fn nothing_undrawn_is_ever_shown() {
        for (r, d) in [(0.0, 0.0), (0.7, 1.2), (-2.0, -1.4)] {
            for right in -7..=7 {
                for down in -7..=7 {
                    let by = [right as f32 * 0.05, down as f32 * 0.05];
                    let turn = old_from_new(camera(r, d), held(camera(r, d), by, scale()));
                    for x in -10..=10 {
                        for y in -10..=10 {
                            let p = place(turn, scale(), Vec2::new(x as f32, y as f32) / 10.0).expect("in front");
                            assert!(p.abs().max_element() <= 1.0, "{r} {d} {by:?} at {x} {y}: {p}");
                        }
                    }
                }
            }
        }
    }

    /// An ordinary turn is followed in full: 180 degrees a second at 120 FPS. Without a turn the
    /// screen shows the game's own field of view.
    #[test]
    fn the_margin_covers_an_ordinary_turn() {
        let by = [1.5f32.to_radians(), 0.0];
        assert_eq!(held(camera(0.3, 0.0), by, scale()), by);
        let still = place(Mat4::IDENTITY, scale(), Vec2::ONE).unwrap();
        assert!((still - Vec2::splat(1.0 / MARGIN)).length() < 1e-5, "{still}");
        let fast = held(camera(0.3, 0.0), [0.3, 0.0], scale());
        assert!(fast[0] > by[0] && fast[0] < 0.05, "{fast:?}");
    }

    /// The game never sees the margin: its own field of view and matrix are back when a frame
    /// starts, and one it sets itself is the next base.
    #[test]
    fn the_games_own_view_is_back_each_frame() {
        #[derive(Resource, Default)]
        struct Seen(f32, Mat4);
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Seen>()
            .init_resource::<Now>()
            .insert_resource(FrameWarp { on: true })
            .add_systems(First, give_back)
            .add_systems(PostUpdate, put_on)
            .add_systems(Update, |mut seen: ResMut<Seen>, cam: Query<(&Projection, &Camera)>| {
                let Ok((Projection::Perspective(p), c)) = cam.single() else { return };
                *seen = Seen(p.fov, c.computed.clip_from_view);
            });
        let own = PerspectiveProjection { fov: 1.0, ..default() };
        let matrix = own.get_clip_from_view();
        let cam = app.world_mut().spawn((nvf_play::PlayerCamera, Camera::default(), Projection::Perspective(own))).id();
        app.update();
        for _ in 0..3 {
            let Some(Projection::Perspective(p)) = app.world().get::<Projection>(cam) else { panic!("a perspective") };
            assert_eq!(p.fov, wider(1.0));
            app.update();
            let seen = app.world().resource::<Seen>();
            assert_eq!((seen.0, seen.1), (1.0, matrix));
        }
        app.world_mut().resource_mut::<FrameWarp>().on = false;
        app.update();
        assert!(!app.world().resource::<Now>().on && app.world().get::<Wider>(cam).is_none());
        let Some(Projection::Perspective(p)) = app.world().get::<Projection>(cam) else { panic!("a perspective") };
        assert_eq!(p.fov, 1.0);
    }

    /// Something put on the HUD by the camera's matrix stands where the screen shows the thing,
    /// not where the wider picture has it.
    #[test]
    fn the_hud_uses_what_the_screen_shows() {
        let own = PerspectiveProjection { fov: 1.0, ..default() };
        let mut camera = Camera::default();
        camera.computed.clip_from_view = PerspectiveProjection { fov: wider(1.0), ..own.clone() }.get_clip_from_view();
        let wide = Wider { base: 1.0, drawn: wider(1.0) };
        assert!(shown(&camera, Some(&wide)).abs_diff_eq(own.get_clip_from_view(), 1e-5));
        assert_eq!(shown(&camera, None), camera.computed.clip_from_view);
    }

    /// The turn is told before the scripts' hand-over empties it, whatever order the two were
    /// added in.
    #[test]
    fn the_turn_is_read_before_the_scripts_take_it() {
        #[derive(Resource, Default)]
        struct Told(Option<[f32; 2]>);
        for scripts_first in [true, false] {
            let mut app = App::new();
            app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin))
                .insert_state(PlayState::Playing)
                .init_resource::<PlayerControl>()
                .init_resource::<Now>()
                .init_resource::<Told>()
                .insert_resource(FrameWarp { on: true })
                .configure_sets(Update, nvf_play::player::MoveStep::Scripts.after(nvf_play::PlaySet::Input).before(nvf_play::PlaySet::Scripts))
                .add_systems(Update, (|mut t: ResMut<LookTurn>| t.0 = [0.25, -0.5]).in_set(nvf_play::PlaySet::Input));
            if scripts_first {
                app.add_plugins((nvf_play::player::look_turn_to_scripts, publish_in_time));
            } else {
                app.add_plugins((publish_in_time, nvf_play::player::look_turn_to_scripts));
            }
            // A frame no other test tells, as they share the one turn.
            app.world_mut().resource_mut::<Now>().frame = 1 << 40;
            app.add_systems(Last, |now: Res<Now>, mut told: ResMut<Told>| told.0 = NEWEST.of(now.frame, Duration::ZERO).map(|t| t.by));
            app.update();
            assert_eq!(app.world().resource::<Told>().0, Some([0.25, -0.5]), "scripts first: {scripts_first}");
            assert_eq!(app.world().resource::<LookTurn>().0, [0.0; 2]);
        }
    }

    /// The shader is valid for both kinds of depth, and its copies of the engine's figures hold.
    #[test]
    fn the_shader_is_valid() {
        let source = include_str!("frame_warp.wesl").replace("\r\n", "\n");
        assert!(source.contains(&format!("const FIRST_PERSON_DEPTH_SHARE: f32 = {:?};", nvf_assets::nif_material::FIRST_PERSON_DEPTH_SHARE)));
        for multi in [false, true] {
            let mut out = String::from("struct FullscreenVertexOutput { @builtin(position) position: vec4<f32>, @location(0) uv: vec2<f32>, };\n");
            for line in source.lines().filter(|l| !l.starts_with("import ")) {
                let line = match (line.strip_prefix("@if(MULTISAMPLED) "), line.strip_prefix("@if(!MULTISAMPLED) ")) {
                    (Some(l), _) if multi => l,
                    (_, Some(l)) if !multi => l,
                    (None, None) => line,
                    _ => continue,
                };
                out.push_str(line);
                out.push('\n');
            }
            let module = wgpu::naga::front::wgsl::parse_str(&out).unwrap_or_else(|e| panic!("{}", e.emit_to_string(&out)));
            wgpu::naga::valid::Validator::new(wgpu::naga::valid::ValidationFlags::all(), wgpu::naga::valid::Capabilities::all()).validate(&module).expect("valid");
        }
    }
}
