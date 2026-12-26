//! Characters in the effects' structure (slice S3, docs/design/rt-shadows.md "S3") [design]: the
//! drawn shapes of people and creatures within reach of a slotted lamp cast its ray-traced shadow.
//! Behind its own row (rt_settings.rs `CHARACTERS_KEY`, off in every preset); without it nothing here
//! is added, made or bound.
//!
//! - **Which** ([`choose`], main world, after the slots): every shown shape of an actor or the player
//!   (nvf-assets `LimbShape`) that is no first-person arm or weapon, casts shadows at all and is not
//!   blended, whose bounds meet a slotted lamp's reach, the nearest to the eye first, at most
//!   [`MOST_SHAPES`]. Alpha-tested ones count as solid (no texture is read for them): a shadow a little
//!   fuller at hair's and cloth's edges. Their joints' matrices are worked out here and not taken from
//!   bevy_pbr's skin buffer, which holds only what some view draws: with the slotted lamps' maps not
//!   drawn, a character behind the camera is in none, and its shadow may still be in view.
//! - **Posed** (characters.wgsl, in the frame's encoder before the visibility pass): the vertices the
//!   main pass draws read from Bevy's mesh buffers and written as world positions, so what casts is
//!   where what is drawn is.
//! - **Built** (the ordinary way, or as clusters where their row and the GPU have it, clusters.rs): one bottom level structure of all of them, room for [`MOST_TRIANGLES`], built again when
//!   a character moved, placed by one instance of the effects' top level structure under
//!   [`MASK`]. Its triangles are opaque, so the lamp block of pass.wgsl never sees them as
//!   candidates and stays as it is. The bounce light look's contact rays do not meet them (the
//!   mask, half_contact.wgsl): the look stays what it was.

use bevy::camera::primitives::Aabb;
use bevy::camera::visibility::RenderLayers;
use bevy::light::NotShadowCaster;
use bevy::math::{Affine3A, Vec3, Vec4};
use bevy::mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
use bevy::mesh::{Mesh, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::mesh::allocator::MeshAllocator;
use bevy::render::mesh::{RenderMesh, RenderMeshBufferInfo};
use bevy::render::render_asset::RenderAssets;
use nvf_assets::actor::LimbShape;
use nvf_assets::nif_material::NifMaterial;
use nvf_rtgi_live::{scoped, Asked, Budget, Reservation};

const SHADER: &str = include_str!("characters.wgsl");
/// The most shapes, joints' matrices and triangles of a frame [design: about a dozen dressed people of
/// the game's own models; what is past them casts nothing, said in the log].
pub(crate) const MOST_SHAPES: usize = 256;
pub(crate) const MOST_JOINTS: usize = 16384;
pub(crate) const MOST_TRIANGLES: u32 = 200_000;
/// The instance's custom data: no segment of the geometry table, its
/// housing bit clear.
pub(crate) const CUSTOM: u32 = 0x7f_ffff;
/// The instance's mask: every slot's lamp rays and the door check meet it, the contact rays do not.
pub(crate) const MASK: u8 = super::effects::MASK_SLOTS;
/// Units a shape's bounds are widened by for the reach test: they may be a frame behind the pose.
const MARGIN: f32 = 32.0;
/// Bytes of a shape's uniform, and from one to the next (the most a device asks for an offset).
const SHAPE_WORDS: usize = 12;
const SHAPE_STEP: u64 = 256;
const TRIANGLE_BYTES: u64 = 36;
/// What lies behind the corners where they are built as clusters.
const CLUSTERS: nvf_clusters::Layout = nvf_clusters::Layout::new(MOST_TRIANGLES);
const JOINT_BYTES: u64 = 48;
/// The ordinary structure's; as clusters `nvf_clusters::FLAGS`.
const FLAGS: wgpu::AccelerationStructureFlags = wgpu::AccelerationStructureFlags::PREFER_FAST_BUILD;
/// Builds with characters after which the visit's line is said.
const SAID_AFTER: u32 = 300;

/// A shape that casts in this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Caster {
    pub(crate) mesh: AssetId<Mesh>,
    pub(crate) first_joint: u32,
    pub(crate) joint_count: u32,
    pub(crate) skinned: bool,
}

/// This frame's, with their matrices (rows of world from mesh); both worlds have one.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub(crate) struct Casters {
    pub(crate) list: Vec<Caster>,
    pub(crate) joints: Vec<[Vec4; 3]>,
    /// Shapes in reach past [`MOST_SHAPES`] or [`MOST_JOINTS`].
    pub(crate) left: usize,
}

/// A matrix as the shader takes it.
pub(crate) fn rows_of(m: &Affine3A) -> [Vec4; 3] {
    let (r, t) = (m.matrix3.transpose(), m.translation);
    [Vec3::from(r.x_axis).extend(t.x), Vec3::from(r.y_axis).extend(t.y), Vec3::from(r.z_axis).extend(t.z)]
}

/// Whether shapes on `layers` are of the world the lamps light: the world's own, the player's body seen
/// or only casting; not the first-person arms, nor a menu's or a preview's.
pub(crate) fn casts_on(layers: Option<&RenderLayers>) -> bool {
    layers.is_none_or(|l| l.intersects(&RenderLayers::from_layers(&[0, crate::sky::BODY_LAYER, crate::sky::SHADOW_LAYER])))
}

/// A sphere around `bounds` under `at`, widened; without bounds (not worked out yet) one a person fits.
pub(crate) fn sphere_of(at: &Affine3A, bounds: Option<&Aabb>) -> (Vec3, f32) {
    match bounds {
        Some(b) => {
            let scale = at.matrix3.x_axis.length().max(at.matrix3.y_axis.length()).max(at.matrix3.z_axis.length());
            (at.transform_point3a(b.center).into(), scale * b.half_extents.length() + MARGIN)
        }
        None => (at.translation.into(), 128.0 + MARGIN),
    }
}

type ShapeParts = (
    &'static Mesh3d,
    &'static MeshMaterial3d<NifMaterial>,
    &'static GlobalTransform,
    Option<&'static SkinnedMesh>,
    Option<&'static Aabb>,
    &'static InheritedVisibility,
    Option<&'static RenderLayers>,
);

/// PostUpdate, after the slots: the frame's casters.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn choose(
    cams: Query<(&GlobalTransform, &super::choose::RtSlots), crate::fly::WorldCamera>,
    mode: Res<super::RtMode>,
    points: Query<(&GlobalTransform, &PointLight)>,
    spots: Query<(&GlobalTransform, &SpotLight), Without<PointLight>>,
    shapes: Query<ShapeParts, (With<LimbShape>, Without<NotShadowCaster>)>,
    joints: Query<&GlobalTransform>,
    binds: Res<Assets<SkinnedMeshInverseBindposes>>,
    materials: Res<Assets<NifMaterial>>,
    mut out: ResMut<Casters>,
    mut near: Local<Vec<(f32, usize, Caster, Affine3A)>>,
) {
    let out = &mut *out;
    out.list.clear();
    out.joints.clear();
    out.left = 0;
    near.clear();
    let Ok((eye, slots)) = cams.single() else { return };
    if mode.get() == super::Mode::Off {
        return;
    }
    let lamps: Vec<(Vec3, f32)> = slots
        .0
        .iter()
        .flatten()
        .filter_map(|e| points.get(*e).map(|(at, l)| (at.translation(), l.range)).or_else(|_| spots.get(*e).map(|(at, l)| (at.translation(), l.range))).ok())
        .collect();
    if lamps.is_empty() {
        return;
    }
    let mut skins: Vec<&SkinnedMesh> = Vec::new();
    for (mesh, material, at, skin, bounds, shown, layers) in &shapes {
        if !shown.get() || !casts_on(layers) {
            continue;
        }
        let at = at.affine();
        let (centre, radius) = sphere_of(&at, bounds);
        if !centre.is_finite() || !lamps.iter().any(|(l, range)| l.distance(centre) < range + radius) {
            continue;
        }
        if !materials.get(&material.0).is_some_and(|m| matches!(m.base.alpha_mode, AlphaMode::Opaque | AlphaMode::Mask(_) | AlphaMode::AlphaToCoverage)) {
            continue;
        }
        let caster = Caster { mesh: mesh.0.id(), first_joint: 0, joint_count: skin.map_or(1, |s| s.joints.len() as u32), skinned: skin.is_some() };
        // The skin's place in `skins`; none has the most.
        let of = skin.map_or(usize::MAX, |s| {
            skins.push(s);
            skins.len() - 1
        });
        near.push((eye.translation().distance_squared(centre), of, caster, at));
    }
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, of, mut caster, at) in near.drain(..) {
        if caster.joint_count == 0 {
            continue;
        }
        if out.list.len() >= MOST_SHAPES || out.joints.len() + caster.joint_count as usize > MOST_JOINTS {
            out.left += 1;
            continue;
        }
        let first = out.joints.len();
        match skins.get(of) {
            None => out.joints.push(rows_of(&at)),
            Some(skin) => {
                // A joint gone or a skin's poses not loaded: drawn wrongly or not at all; not cast.
                let Some(b) = binds.get(&skin.inverse_bindposes).filter(|b| b.len() >= skin.joints.len()) else { continue };
                for (joint, bind) in skin.joints.iter().zip(b.iter()) {
                    let Ok(j) = joints.get(*joint) else { break };
                    out.joints.push(rows_of(&(j.affine() * Affine3A::from_mat4(*bind))));
                }
                if out.joints.len() - first != skin.joints.len() {
                    out.joints.truncate(first);
                    continue;
                }
            }
        }
        caster.first_joint = first as u32;
        out.list.push(caster);
    }
}

/// Where in a vertex what the shader reads lies, in words; an error names what a mesh has otherwise.
pub(crate) fn places(layout: &bevy::mesh::VertexBufferLayout, ids: &[bevy::mesh::MeshVertexAttributeId], skinned: bool) -> Result<[u32; 4], String> {
    let find = |a: &bevy::mesh::MeshVertexAttribute, format: wgpu::VertexFormat| {
        let i = ids.iter().position(|id| *id == a.id).ok_or_else(|| format!("no {}", a.name))?;
        let at = &layout.attributes[i];
        if at.format != format || !at.offset.is_multiple_of(4) {
            return Err(format!("{} as {:?} at byte {}", a.name, at.format, at.offset));
        }
        Ok((at.offset / 4) as u32)
    };
    if !layout.array_stride.is_multiple_of(4) {
        return Err(format!("vertices of {} bytes", layout.array_stride));
    }
    let position = find(&Mesh::ATTRIBUTE_POSITION, wgpu::VertexFormat::Float32x3)?;
    let (joints, weights) = if skinned { (find(&Mesh::ATTRIBUTE_JOINT_INDEX, wgpu::VertexFormat::Uint16x4)?, find(&Mesh::ATTRIBUTE_JOINT_WEIGHT, wgpu::VertexFormat::Float32x4)?) } else { (0, 0) };
    Ok([(layout.array_stride / 4) as u32, position, joints, weights])
}

/// The pose shader's pipeline, made once a run.
pub(crate) struct PosePipeline {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::ComputePipeline,
}

impl PosePipeline {
    pub(crate) fn new(device: &wgpu::Device) -> Result<PosePipeline, String> {
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::COMPUTE, ty, count: None };
        let storage = |read_only| wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only }, has_dynamic_offset: false, min_binding_size: None };
        let entries = [
            entry(0, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: true, min_binding_size: wgpu::BufferSize::new(4 * SHAPE_WORDS as u64) }),
            entry(1, storage(true)),
            entry(2, storage(true)),
            entry(3, storage(true)),
            entry(4, storage(false)),
        ];
        scoped(device, "the characters' pose pass", || {
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("rt_characters"), source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
            let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("rt_characters"), entries: &entries });
            let whole = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("rt_characters"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
            let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some("rt_characters"), layout: Some(&whole), module: &module, entry_point: Some("pose"), compilation_options: Default::default(), cache: None });
            PosePipeline { layout, pipeline }
        })
    }
}

/// What the frame gives them (render.rs).
pub(crate) struct Feed<'a> {
    pub(crate) casters: &'a Casters,
    pub(crate) meshes: &'a RenderAssets<RenderMesh>,
    pub(crate) allocator: &'a MeshAllocator,
    pub(crate) pipeline: &'a PosePipeline,
    pub(crate) device: &'a wgpu::Device,
    pub(crate) queue: &'a wgpu::Queue,
}

/// A dispatch: its shape's uniform and the mesh buffers it reads.
struct Dispatch {
    words: [u32; SHAPE_WORDS],
    vertices: wgpu::Buffer,
    indices: Option<wgpu::Buffer>,
}

/// What a frame asks of the top level structure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Change {
    /// As the last frame's.
    Same,
    /// None now: the instance taken out.
    Gone,
    /// To be posed and built.
    Build,
}

/// The characters' structure of a visit and its buffers.
pub(crate) struct Characters {
    pub(crate) blas: wgpu::Blas,
    /// Built as clusters (clusters.rs): the corner buffer's address, and whether what stays the same
    /// behind the corners is written.
    clusters: Option<(u64, bool)>,
    corners: wgpu::Buffer,
    joints: wgpu::Buffer,
    shapes: wgpu::Buffer,
    /// The last frame's casters and uniforms.
    last: Casters,
    words: Vec<[u32; SHAPE_WORDS]>,
    work: Vec<Dispatch>,
    triangles: u32,
    shown: bool,
    pub(crate) bytes: u64,
    // For the visit's line.
    builds: u32,
    most: [u32; 2],
    left: usize,
    pub(crate) gpu: (u32, f64),
    refused: Option<String>,
    said: bool,
}

fn geometry(triangles: u32) -> wgpu::BlasTriangleGeometrySizeDescriptor {
    wgpu::BlasTriangleGeometrySizeDescriptor { vertex_format: wgpu::VertexFormat::Float32x3, vertex_count: 3 * triangles, index_format: None, index_count: None, flags: wgpu::AccelerationStructureGeometryFlags::OPAQUE }
}

impl Characters {
    /// Made for a visit, its bytes (the build's scratch too: it is built in most frames) reserved where
    /// the bounce light's headroom stays free.
    pub(crate) fn new(device: &wgpu::Device, budget: &Budget) -> Result<(Characters, Vec<Reservation>), String> {
        let limits = device.limits();
        let corners_bytes = u64::from(MOST_TRIANGLES) * TRIANGLE_BYTES;
        if limits.max_storage_buffer_binding_size < corners_bytes || limits.max_blas_primitive_count < MOST_TRIANGLES {
            return Err("a limit of the device is short of them".into());
        }
        let whole = geometry(MOST_TRIANGLES);
        let clusters = super::clusters::ready(device, MOST_TRIANGLES);
        let (flags, corners_whole, indirect) = if clusters { (nvf_clusters::FLAGS, CLUSTERS.bytes(), wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::COPY_DST) } else { (FLAGS, corners_bytes, wgpu::BufferUsages::empty()) };
        let (size, measure) = nvf_rtgi_live::sizes(device, flags, Asked::Bottom(std::slice::from_ref(&whole)));
        let slack = if measure == nvf_rtgi_live::Measure::Driver { super::effects::DRIVER_SLACK_BYTES } else { super::effects::ALLOWANCE_BLAS_BYTES };
        let bytes = size.structure + size.scratch + slack + corners_whole + MOST_JOINTS as u64 * JOINT_BYTES + MOST_SHAPES as u64 * SHAPE_STEP;
        let held = budget.reserve_leaving(&[("RT effects characters", bytes)], super::effects::HEADROOM).map_err(|e| e.to_string())?;
        let made = scoped(device, "the characters' structure", || {
            let buffer = |label, size, usage| device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage, mapped_at_creation: false });
            let blas = device.create_blas(
                &wgpu::CreateBlasDescriptor { label: Some("rt_characters"), flags, update_mode: wgpu::AccelerationStructureUpdateMode::Build },
                wgpu::BlasGeometrySizeDescriptors::Triangles { descriptors: vec![whole.clone()] },
            );
            let corners = buffer("rt_characters_corners", corners_whole, wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::BLAS_INPUT | indirect);
            Characters {
                blas,
                clusters: clusters.then(|| nvf_clusters::address(device, &corners)).flatten().map(|at| (at, false)),
                corners,
                joints: buffer("rt_characters_joints", MOST_JOINTS as u64 * JOINT_BYTES, wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST),
                shapes: buffer("rt_characters_shapes", MOST_SHAPES as u64 * SHAPE_STEP, wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST),
                last: Casters::default(),
                words: Vec::new(),
                work: Vec::new(),
                triangles: 0,
                shown: false,
                bytes,
                builds: 0,
                most: [0; 2],
                left: 0,
                gpu: (0, 0.0),
                refused: None,
                said: false,
            }
        })?;
        // The builder reads what is written behind the corners: without their address nothing would be.
        if clusters && (made.clusters.is_none() || made.blas.handle().is_none()) {
            return Err("the driver gives their buffer no address".into());
        }
        Ok((made, held))
    }

    /// The frame's dispatches from its casters (`feed` none: none), and what they ask for.
    pub(crate) fn plan(&mut self, feed: Option<&Feed>) -> Change {
        self.work.clear();
        let mut total = 0;
        let mut left = 0;
        if let Some(f) = feed {
            left = f.casters.left;
            let most = f.device.limits().max_storage_buffer_binding_size;
            for c in &f.casters.list {
                match dispatch(f, c, total, most) {
                    // Not on the GPU yet, or nothing of it drawn (a cap with no triangles).
                    Ok(None) => {}
                    Ok(Some(d)) if total + d.words[7] > MOST_TRIANGLES => left += 1,
                    Ok(Some(d)) => {
                        total += d.words[7];
                        self.work.push(d);
                    }
                    Err(why) => {
                        if self.refused.is_none() {
                            bevy::log::warn!("rt shadows: a character's shape casts no ray-traced shadow: {why} (said once a visit)");
                            self.refused = Some(why);
                        }
                    }
                }
            }
        }
        self.left = self.left.max(left);
        let was = std::mem::replace(&mut self.triangles, total);
        if total == 0 {
            self.words.clear();
            return if std::mem::take(&mut self.shown) { Change::Gone } else { Change::Same };
        }
        let casters = feed.expect("casters of a feed").casters;
        let same = self.shown && was == total && self.words.iter().eq(self.work.iter().map(|d| &d.words)) && self.last == *casters;
        if same {
            return Change::Same;
        }
        self.words.clear();
        self.words.extend(self.work.iter().map(|d| d.words));
        self.last.clone_from(casters);
        self.shown = true;
        Change::Build
    }

    /// The planned shapes posed into the corner buffer.
    pub(crate) fn pose(&mut self, f: &Feed, encoder: &mut wgpu::CommandEncoder) {
        let floats: Vec<u8> = self.last.joints.iter().flatten().flat_map(|v| v.to_array()).flat_map(f32::to_le_bytes).collect();
        f.queue.write_buffer(&self.joints, 0, &floats);
        let mut uniforms = vec![0u8; self.words.len() * SHAPE_STEP as usize];
        for (words, to) in self.words.iter().zip(uniforms.chunks_mut(SHAPE_STEP as usize)) {
            for (w, b) in words.iter().zip(to.as_chunks_mut::<4>().0) {
                *b = w.to_le_bytes();
            }
        }
        f.queue.write_buffer(&self.shapes, 0, &uniforms);
        if let Some((base, written)) = &mut self.clusters {
            let fixed = if std::mem::replace(written, true) { Vec::new() } else { CLUSTERS.fixed(*base, self.blas.handle().unwrap_or_default()) };
            for (at, bytes) in fixed.into_iter().chain(CLUSTERS.frame(*base, self.triangles)) {
                f.queue.write_buffer(&self.corners, at, &bytes);
            }
        }
        // Most shapes share the allocator's few buffers: one bind group for each pair of them.
        let mut groups: Vec<(&wgpu::Buffer, Option<&wgpu::Buffer>, wgpu::BindGroup)> = Vec::new();
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("rt_characters_pose"), timestamp_writes: None });
        pass.set_pipeline(&f.pipeline.pipeline);
        for (i, d) in self.work.iter().enumerate() {
            let at = groups.iter().position(|g| g.0 == &d.vertices && g.1 == d.indices.as_ref()).unwrap_or_else(|| {
                let whole = |b: &'_ wgpu::Buffer| wgpu::BufferSize::new(b.size() & !3);
                let bound = |b| wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: b, offset: 0, size: whole(b) });
                let entries = [
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &self.shapes, offset: 0, size: wgpu::BufferSize::new(4 * SHAPE_WORDS as u64) }) },
                    wgpu::BindGroupEntry { binding: 1, resource: bound(&d.vertices) },
                    // Without indices none is read: any buffer the shader may read stands in.
                    wgpu::BindGroupEntry { binding: 2, resource: bound(d.indices.as_ref().unwrap_or(&d.vertices)) },
                    wgpu::BindGroupEntry { binding: 3, resource: self.joints.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &self.corners, offset: 0, size: wgpu::BufferSize::new(u64::from(MOST_TRIANGLES) * TRIANGLE_BYTES) }) },
                ];
                groups.push((&d.vertices, d.indices.as_ref(), f.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("rt_characters"), layout: &f.pipeline.layout, entries: &entries })));
                groups.len() - 1
            });
            pass.set_bind_group(0, &groups[at].2, &[(i as u64 * SHAPE_STEP) as u32]);
            pass.dispatch_workgroups(d.words[7].div_ceil(64), 1, 1);
        }
        self.builds += 1;
        self.most = [self.most[0].max(self.work.len() as u32), self.most[1].max(self.triangles)];
    }

    /// The structure built from the corner buffer, and `top` after it.
    pub(crate) fn build(&self, encoder: &mut wgpu::CommandEncoder, top: &wgpu::Tlas) {
        let size = geometry(self.triangles);
        let entry = wgpu::BlasBuildEntry {
            blas: &self.blas,
            geometry: wgpu::BlasGeometries::TriangleGeometries(vec![wgpu::BlasTriangleGeometry { size: &size, vertex_buffer: &self.corners, first_vertex: 0, vertex_stride: 12, index_buffer: None, first_index: None, transform_buffer: None, transform_buffer_offset: None }]),
        };
        encoder.build_acceleration_structures([&entry], [top]);
    }

    /// The visit's line, once, after enough builds.
    pub(crate) fn line(&mut self) -> Option<String> {
        if self.said || self.builds < SAID_AFTER {
            return None;
        }
        self.said = true;
        let gpu = if self.gpu.0 == 0 { "not timed on the GPU".into() } else { format!("{:.4} ms mean on the GPU over {} timed (posing, their structure and the top level)", self.gpu.1 / f64::from(self.gpu.0), self.gpu.0) };
        let how = match nvf_clusters::counts() {
            (0, 0) => String::new(),
            (built, left) => format!(" ({built} as clusters this run, {left} the usual way though asked)"),
        };
        Some(format!("characters: built {} times{how}, at most {} shapes and {} triangles at once, at most {} shapes left out of a frame; {gpu}", self.builds, self.most[0], self.most[1], self.left))
    }
}

/// The dispatch of a caster whose mesh is on the GPU, its triangles at `first_out`; none where there is
/// nothing to pose.
fn dispatch(f: &Feed, c: &Caster, first_out: u32, most: u64) -> Result<Option<Dispatch>, String> {
    let (Some(mesh), Some(vertices)) = (f.meshes.get(c.mesh), f.allocator.mesh_vertex_slice(&c.mesh)) else { return Ok(None) };
    if mesh.primitive_topology() != PrimitiveTopology::TriangleList {
        return Err(format!("its mesh is a {:?}", mesh.primitive_topology()));
    }
    let layout = &mesh.layout.0;
    let [stride, position, joints, weights] = places(layout.layout(), layout.attribute_ids(), c.skinned)?;
    let (indices, first_index, kind, count) = match &mesh.buffer_info {
        RenderMeshBufferInfo::Indexed { count, index_format } => {
            let Some(s) = f.allocator.mesh_index_slice(&c.mesh) else { return Ok(None) };
            let kind = if *index_format == wgpu::IndexFormat::Uint16 { 1 } else { 2 };
            (Some(wgpu::Buffer::clone(s.buffer)), s.range.start, kind, *count)
        }
        RenderMeshBufferInfo::NonIndexed => (None, 0, 0, mesh.vertex_count),
    };
    if count < 3 {
        return Ok(None);
    }
    for b in [Some(&**vertices.buffer), indices.as_ref()].into_iter().flatten() {
        if b.size() > most || !b.usage().contains(wgpu::BufferUsages::STORAGE) {
            return Err(format!("its mesh's buffer of {} bytes cannot be read by a shader here", b.size()));
        }
    }
    let words = [vertices.range.start * stride, stride, position, joints, weights, first_index, kind, count / 3, c.first_joint, c.joint_count, u32::from(c.skinned), first_out];
    Ok(Some(Dispatch { words, vertices: wgpu::Buffer::clone(vertices.buffer), indices }))
}
