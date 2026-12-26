//! The motion check (the Debug tab's Motion check): shows where the upscaler is told wrong
//! about what moved. [design, for the artifacts in motion Light sees with DLSS on; NVForever's
//! own aid, not in the original.]
//!
//! DLSS, FSR 3.1 and SGSR 2 build a frame out of the frames before it: Bevy's motion vectors
//! say where each pixel's surface was. Where that is wrong they mix in the wrong pixels, which
//! is seen as a trail or a smear. This module does the same lookup itself: [`measure`], right
//! before the upscaler and on the pictures it reads, fetches each pixel's colour from the last
//! frame by the motion given and holds it against the pixel's 3x3 neighbours now; [`show`]
//! draws the answer over the finished frame:
//!
//! - **red**: the motion given leads to another colour (a wrong motion, or something drawn
//!   without one over a surface that has it: smoke, water, glass);
//! - **yellow**: said to stand still, yet the picture there changed (no motion given, or a
//!   light or a texture that changes);
//! - **blue**: hidden behind something last frame, which no upscaler can know: no fault;
//! - grey: all is well, or it was off the screen.
//!
//! Off (the default) it holds no texture and its passes return at once. It needs an upscaler
//! that keeps a history: without one there are no motion vectors to check. The upscaler itself
//! runs as always while the check is on.

use bevy::core_pipeline::{prepass::ViewPrepassTextures, Core3d, Core3dSystems};
use bevy::prelude::*;
use bevy::render::{
    camera::TemporalJitter,
    renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery},
    view::ViewTarget,
    Extract, ExtractSchedule, RenderApp,
};

use crate::upscaler::{
    prep::{fullscreen_pipeline, PreparedUpscale},
    Upscaler,
};

pub const KEY: &str = "motion-check";
pub const NOTE: &str = "On: shows where the upscaler is told wrong about movement. Red: wrong. Yellow: told it stands still, but it changed. Blue: was hidden, no fault.";

const SOURCE: &str = include_str!("motion_check.wgsl");
/// The answer, this frame's picture and its distance ([`measure`]'s targets).
const ANSWER: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const PICTURE: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const DISTANCE: wgpu::TextureFormat = wgpu::TextureFormat::R32Float;
const CHECK_BYTES: u64 = 32;
const SHOWN_BYTES: u64 = 16;

/// Whether the check is on: the row's switch (main world), copied to the render world.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MotionCheck {
    pub on: bool,
}

pub struct MotionCheckPlugin;

impl Plugin for MotionCheckPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MotionCheck>();
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else { return };
        render_app
            .init_resource::<MotionCheck>()
            .init_resource::<Kept>()
            .add_systems(ExtractSchedule, extract)
            .add_systems(
                Core3d,
                // The picture the upscaler reads: after the occlusion put on it before the
                // upscaler, before every upscaler's pass.
                measure
                    .in_set(Core3dSystems::EarlyPostProcess)
                    .after(crate::ssao::ao_before_fsr)
                    .before(crate::dlss::dlss_pass)
                    .before(crate::fsr::fsr_pass)
                    .before(crate::upscaler::sgsr2::sgsr2_pass)
                    .before(crate::upscaler::scale::scale_pass),
            )
            .add_systems(
                Core3d,
                // Over the finished frame, but not in a save's picture; under the HUD.
                show.after(Core3dSystems::PostProcess)
                    .after(nvf_play::save::SaveShotSystems)
                    .before(crate::hdr::hdr_expand)
                    .before(crate::frame_gen::capture_hudless)
                    .before(bevy::ui_render::ui_pass),
            );
    }
}

/// The switch, and with it off everything held let go.
fn extract(mut here: ResMut<MotionCheck>, mut kept: ResMut<Kept>, row: Extract<Option<Res<MotionCheck>>>) {
    let now = row.as_deref().copied().unwrap_or_default();
    if *here == now {
        return;
    }
    *here = now;
    *kept = Kept::default();
    info!("motion check: {}", if now.on { "on" } else { "off" });
}

/// The render world's state while the check is on.
#[derive(Resource, Default)]
struct Kept {
    pipelines: Option<Pipelines>,
    view: Option<ViewState>,
}

struct Pipelines {
    measure_layout: wgpu::BindGroupLayout,
    measure: wgpu::RenderPipeline,
    show_layout: wgpu::BindGroupLayout,
    /// By the finished frame's format.
    show: Vec<(wgpu::TextureFormat, wgpu::RenderPipeline)>,
    sampler: wgpu::Sampler,
}

/// The checked camera's textures, all of the render size.
struct ViewState {
    camera: Entity,
    size: UVec2,
    answer: wgpu::TextureView,
    /// This frame's and the last frame's picture and distance, turn about.
    past: [(wgpu::TextureView, wgpu::TextureView); 2],
    /// Which of `past` the last frame wrote.
    newest: usize,
    /// The last measured frame's jitter and number.
    last: Option<(Vec2, u32)>,
    /// [`measure`] ran this frame, so [`show`] has an answer to draw.
    measured: bool,
    check: wgpu::Buffer,
    shown: wgpu::Buffer,
}

fn texture_entry(binding: u32, sample_type: wgpu::TextureSampleType) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture { sample_type, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
        count: None,
    }
}

fn uniform_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
        count: None,
    }
}

impl Pipelines {
    fn new(device: &wgpu::Device) -> Self {
        let filtered = wgpu::TextureSampleType::Float { filterable: true };
        let plain = wgpu::TextureSampleType::Float { filterable: false };
        let measure_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("nvf_motion_check_layout"),
            entries: &[
                texture_entry(0, plain),
                texture_entry(1, plain),
                texture_entry(2, wgpu::TextureSampleType::Depth),
                texture_entry(3, filtered),
                texture_entry(4, plain),
                wgpu::BindGroupLayoutEntry { binding: 5, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
                uniform_entry(6),
            ],
        });
        let show_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("nvf_motion_check_show_layout"), entries: &[texture_entry(7, plain), uniform_entry(8)] });
        let all = wgpu::ColorWrites::ALL;
        Self {
            measure: fullscreen_pipeline(device, "nvf_motion_check", SOURCE, &measure_layout, "measure", &[(ANSWER, all), (PICTURE, all), (DISTANCE, all)]),
            show: Vec::new(),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..default() }),
            measure_layout,
            show_layout,
        }
    }
}

impl ViewState {
    fn new(device: &wgpu::Device, camera: Entity, size: UVec2) -> Self {
        let texture = |label: &str, format| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d { width: size.x, height: size.y, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&default())
        };
        let uniform = |label: &str, size| device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let past = || (texture("nvf_motion_check_picture", PICTURE), texture("nvf_motion_check_distance", DISTANCE));
        Self {
            camera,
            size,
            answer: texture("nvf_motion_check_answer", ANSWER),
            past: [past(), past()],
            newest: 0,
            last: None,
            measured: false,
            check: uniform("nvf_motion_check_frame", CHECK_BYTES),
            shown: uniform("nvf_motion_check_shown", SHOWN_BYTES),
        }
    }
}

/// The last frame's jitter where its picture can be compared with this frame's: it was the
/// frame right before, and the upscaler keeps its own history over it.
fn comparable(last: Option<(Vec2, u32)>, frame: u32, reset: bool) -> Option<Vec2> {
    last.filter(|&(_, number)| !reset && number.wrapping_add(1) == frame).map(|(jitter, _)| jitter)
}

/// `motion_check.wgsl` `Check`.
fn check_bytes(jitter: Vec2, last: Option<Vec2>, size: UVec2, near: f32) -> Vec<u8> {
    let then = last.unwrap_or(jitter);
    let size = size.as_vec2();
    let there = if last.is_some() { 1.0 } else { 0.0 };
    [jitter.x, jitter.y, then.x, then.y, size.x, size.y, near, there].into_iter().flat_map(f32::to_ne_bytes).collect()
}

fn attachment(view: &wgpu::TextureView) -> Option<wgpu::RenderPassColorAttachment<'_>> {
    Some(wgpu::RenderPassColorAttachment { view, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })
}

/// The comparison (the module comment), on what the upscaler reads this frame.
fn measure(
    check: Res<MotionCheck>,
    view: ViewQuery<(Entity, &ViewTarget, &PreparedUpscale, Option<&ViewPrepassTextures>, &TemporalJitter)>,
    mut kept: ResMut<Kept>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    mut ctx: RenderContext,
) {
    if !check.on {
        return;
    }
    let (camera, target, prepared, prepass, jitter) = view.into_inner();
    if !matches!(prepared.camera.settings.upscaler(), Upscaler::Fsr | Upscaler::Dlss | Upscaler::Sgsr2 | Upscaler::MetalFx) {
        return;
    }
    let Some((depth, motion)) = prepass.and_then(|p| p.depth.as_ref().zip(p.motion_vectors.as_ref())) else { return };
    let device = device.wgpu_device();
    let Kept { pipelines, view: state } = &mut *kept;
    let pipelines = pipelines.get_or_insert_with(|| Pipelines::new(device));
    let size = prepared.render_size;
    if state.as_ref().is_none_or(|s| s.camera != camera || s.size != size) {
        info!("motion check: comparing {} x {} for {:?}", size.x, size.y, prepared.camera.settings.upscaler());
        *state = Some(ViewState::new(device, camera, size));
    }
    let Some(state) = state else { return };
    // AMD's sign, as the FSR masks use it (fsr.rs `mask_jitter`).
    let jitter = -jitter.offset;
    let last = comparable(state.last, prepared.camera.frame, prepared.reset);
    queue.write_buffer(&state.check, 0, &check_bytes(jitter, last, size, prepared.camera.near));
    let (before, now) = (state.newest, 1 - state.newest);
    let texture = |binding, view| wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(view) };
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("nvf_motion_check_group"),
        layout: &pipelines.measure_layout,
        entries: &[
            texture(0, target.main_texture_view()),
            texture(1, &motion.texture.default_view),
            texture(2, &depth.texture.default_view),
            texture(3, &state.past[before].0),
            texture(4, &state.past[before].1),
            wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&pipelines.sampler) },
            wgpu::BindGroupEntry { binding: 6, resource: state.check.as_entire_binding() },
        ],
    });
    let mut pass = ctx.command_encoder().begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("nvf_motion_check"),
        color_attachments: &[attachment(&state.answer), attachment(&state.past[now].0), attachment(&state.past[now].1)],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    pass.set_pipeline(&pipelines.measure);
    pass.set_bind_group(0, &group, &[]);
    pass.draw(0..3, 0..1);
    drop(pass);
    state.newest = now;
    state.last = Some((jitter, prepared.camera.frame));
    state.measured = true;
}

/// The answer over the finished frame of the camera it was measured for.
fn show(check: Res<MotionCheck>, view: ViewQuery<(Entity, &ViewTarget)>, mut kept: ResMut<Kept>, device: Res<RenderDevice>, queue: Res<RenderQueue>, mut ctx: RenderContext) {
    if !check.on {
        return;
    }
    let (camera, target) = view.into_inner();
    let Kept { pipelines: Some(pipelines), view: Some(state) } = &mut *kept else { return };
    if state.camera != camera || !std::mem::take(&mut state.measured) {
        return;
    }
    let device = device.wgpu_device();
    let format = target.main_texture_format();
    if !pipelines.show.iter().any(|(f, _)| *f == format) {
        let made = fullscreen_pipeline(device, "nvf_motion_check_show", SOURCE, &pipelines.show_layout, "show", &[(format, wgpu::ColorWrites::ALL)]);
        pipelines.show.push((format, made));
    }
    let Some((_, pipeline)) = pipelines.show.iter().find(|(f, _)| *f == format) else { return };
    let size = target.main_texture().size();
    let bytes: Vec<u8> = [size.width as f32, size.height as f32, 0.0, 0.0].into_iter().flat_map(f32::to_ne_bytes).collect();
    queue.write_buffer(&state.shown, 0, &bytes);
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("nvf_motion_check_show_group"),
        layout: &pipelines.show_layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::TextureView(&state.answer) },
            wgpu::BindGroupEntry { binding: 8, resource: state.shown.as_entire_binding() },
        ],
    });
    let mut pass = ctx.command_encoder().begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("nvf_motion_check_show"),
        color_attachments: &[attachment(target.main_texture_view())],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, &group, &[]);
    pass.draw(0..3, 0..1);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shader_is_valid_and_the_uniforms_are_its_sizes() {
        use wgpu::naga;
        let module = naga::front::wgsl::parse_str(SOURCE).unwrap_or_else(|e| panic!("{}", e.emit_to_string(SOURCE)));
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty()).validate(&module).unwrap_or_else(|e| panic!("{e:?}"));
        for entry in ["vertex", "measure", "show"] {
            assert!(module.entry_points.iter().any(|e| e.name == entry), "{entry}");
        }
        assert_eq!(check_bytes(Vec2::ZERO, None, UVec2::ONE, 5.0).len() as u64, CHECK_BYTES);
    }

    #[test]
    fn the_first_person_share_is_the_materials() {
        let line = format!("const FIRST_PERSON_DEPTH_SHARE: f32 = {:?};", nvf_assets::nif_material::FIRST_PERSON_DEPTH_SHARE);
        assert!(SOURCE.contains(&line), "motion_check.wgsl must declare `{line}`");
    }

    #[test]
    fn only_the_frame_right_before_is_compared() {
        let jitter = Vec2::new(0.25, -0.125);
        assert_eq!(comparable(None, 5, false), None, "the first frame");
        assert_eq!(comparable(Some((jitter, 4)), 5, false), Some(jitter));
        assert_eq!(comparable(Some((jitter, 3)), 5, false), None, "a frame was left out");
        assert_eq!(comparable(Some((jitter, 4)), 5, true), None, "the upscaler starts over");
        assert_eq!(comparable(Some((jitter, u32::MAX)), 0, false), Some(jitter), "the count wraps");
    }

    #[test]
    fn the_check_is_off_by_default() {
        assert!(!MotionCheck::default().on);
        assert!(NOTE.chars().count() <= 200);
    }
}
