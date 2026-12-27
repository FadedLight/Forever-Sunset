//! Triangles that are made anew each frame, built for ray tracing as clusters: NVIDIA's
//! `VK_NV_cluster_acceleration_structure`, the released Vulkan form of what DirectX previews as
//! clustered geometry [design: docs/design/rt-shadows.md "S3, clusters"].
//!
//! The triangles are cut into clusters of [`CLUSTER`] in the order they lie in, each cluster built on its
//! own, and one bottom level structure made over them. wgpu knows none of this: it makes, tracks and frees
//! the structure as any other, and the vendored wgpu-hal hands the one build over
//! (`vulkan/nvf_own_blas.rs`) when a structure is asked for with [`FLAGS`]. Whatever does not fit builds as
//! usual, in the same place.
//!
//! The device is made with the extension by [`ask`]; [`install`] then sets the builder. The caller keeps
//! [`Layout::bytes`] bytes behind its vertices in the same buffer and writes [`Layout::fixed`] there once
//! and [`Layout::frame`] before each build.

mod ffi;

use ash::vk;
use std::sync::atomic::{AtomicU64, Ordering};
use wgpu::hal::vulkan::nvf_own_blas::{self, OwnBottomLevel};

pub use nvf_own_blas::FLAGS;

/// Triangles of a cluster [design: 3 x 64 corners stay under every device's 256, and are counted in a byte].
pub const CLUSTER: u32 = 64;
/// Bytes from one vertex to the next, three to a triangle.
pub const VERTEX_BYTES: u64 = 12;
const INFO_BYTES: u64 = 64;
/// Where the pieces behind the vertices start: the indices all clusters share, the bottom level
/// structure's own description, then the clusters' addresses (written by the GPU).
const INDICES_AT: u64 = 0;
const BOTTOM_AT: u64 = 256;
const TARGET_AT: u64 = BOTTOM_AT + 16;
const ADDRESSES_AT: u64 = 512;

fn up(n: u64, to: u64) -> u64 {
    n.div_ceil(to.max(1)) * to.max(1)
}

/// The clusters of `triangles`.
pub fn clusters_of(triangles: u32) -> u32 {
    triangles.div_ceil(CLUSTER)
}

/// What the device's driver says of clusters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub vertices: u32,
    pub triangles: u32,
    pub scratch_align: u64,
    pub cluster_align: u64,
    pub bottom_align: u64,
}

/// Whether the adapter's driver builds clusters; why not otherwise.
pub fn support(adapter: &wgpu::hal::vulkan::Adapter) -> Result<Limits, String> {
    let capabilities = adapter.physical_device_capabilities();
    if !capabilities.supports_extension(ffi::EXTENSION) {
        return Err("its Vulkan driver has no VK_NV_cluster_acceleration_structure".into());
    }
    if capabilities.properties().api_version < vk::API_VERSION_1_1 {
        return Err("its Vulkan driver is older than Vulkan 1.1".into());
    }
    let (instance, physical) = (adapter.shared_instance().raw_instance(), adapter.raw_physical_device());
    let mut has = ffi::Features { s_type: ffi::FEATURES, p_next: std::ptr::null_mut(), cluster_acceleration_structure: vk::FALSE };
    let mut features = vk::PhysicalDeviceFeatures2 { p_next: std::ptr::from_mut(&mut has).cast(), ..Default::default() };
    // SAFETY: the chain holds one structure of an extension the device offers.
    unsafe { instance.get_physical_device_features2(physical, &mut features) };
    if has.cluster_acceleration_structure != vk::TRUE {
        return Err("its Vulkan driver has the extension with its feature off".into());
    }
    let mut p = ffi::Properties {
        s_type: ffi::PROPERTIES,
        p_next: std::ptr::null_mut(),
        max_vertices_per_cluster: 0,
        max_triangles_per_cluster: 0,
        cluster_scratch_byte_alignment: 0,
        cluster_byte_alignment: 0,
        cluster_template_byte_alignment: 0,
        cluster_bottom_level_byte_alignment: 0,
        cluster_template_bounds_byte_alignment: 0,
        max_cluster_geometry_index: 0,
    };
    let mut properties = vk::PhysicalDeviceProperties2 { p_next: std::ptr::from_mut(&mut p).cast(), ..Default::default() };
    // SAFETY: as above.
    unsafe { instance.get_physical_device_properties2(physical, &mut properties) };
    if p.max_vertices_per_cluster < 3 * CLUSTER || p.max_triangles_per_cluster < CLUSTER {
        return Err(format!("its clusters hold {} triangles and {} vertices at most", p.max_triangles_per_cluster, p.max_vertices_per_cluster));
    }
    Ok(Limits {
        vertices: p.max_vertices_per_cluster,
        triangles: p.max_triangles_per_cluster,
        scratch_align: p.cluster_scratch_byte_alignment.max(1).into(),
        cluster_align: p.cluster_byte_alignment.max(1).into(),
        bottom_align: p.cluster_bottom_level_byte_alignment.max(1).into(),
    })
}

/// Asks for the extension and its feature as the device is made (wgpu-hal's callback), where
/// [`support`] says the adapter has them; whether it did.
pub fn ask(args: &mut wgpu::hal::vulkan::CreateDeviceCallbackArgs<'_, '_, '_>, adapter: &wgpu::hal::vulkan::Adapter) -> bool {
    if support(adapter).is_err() {
        return false;
    }
    args.extensions.push(ffi::EXTENSION);
    // Must outlive the device's making, which only the callback's caller sees the end of: one small
    // allocation is kept for each device made.
    let chained = Box::leak(Box::new(ffi::Features { s_type: ffi::FEATURES, p_next: args.create_info.p_next.cast_mut(), cluster_acceleration_structure: vk::TRUE }));
    args.create_info.p_next = std::ptr::from_ref(chained).cast();
    true
}

/// How a caller's buffer is laid out behind its vertices, for at most `most` triangles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    most: u32,
}

impl Layout {
    pub const fn new(most: u32) -> Layout {
        Layout { most }
    }

    /// Where the pieces start: after the vertices.
    fn start(&self) -> u64 {
        up(3 * u64::from(self.most) * VERTEX_BYTES, 256)
    }

    fn infos_at(&self) -> u64 {
        up(ADDRESSES_AT + 8 * u64::from(clusters_of(self.most)), INFO_BYTES)
    }

    /// The bytes of the whole buffer, vertices and all. It must be made with STORAGE, BLAS_INPUT,
    /// INDIRECT and COPY_DST, and the vertices lie at its start.
    pub fn bytes(&self) -> u64 {
        self.start() + self.infos_at() + INFO_BYTES * u64::from(clusters_of(self.most))
    }

    /// The description of cluster `i` of `triangles` at `base`, the buffer's address.
    fn cluster(&self, base: u64, i: u32, triangles: u32) -> ffi::TriangleClusterInfo {
        ffi::TriangleClusterInfo {
            cluster_id: i,
            counts: triangles | (3 * triangles) << 9 | ffi::INDEX_8BIT << 24,
            geometry: ffi::GEOMETRY_OPAQUE,
            index_stride: 1,
            vertex_stride: VERTEX_BYTES as u16,
            indices: base + self.start() + INDICES_AT,
            vertices: base + u64::from(i) * u64::from(3 * CLUSTER) * VERTEX_BYTES,
            ..Default::default()
        }
    }

    /// What never changes while the buffer and the structure stay, as (byte offset, bytes): the shared
    /// indices, the structure's address (`structure`, `wgpu::Blas::handle`), and the full clusters.
    /// The description at place 0 is the last cluster's ([`Self::frame`]), so cluster `i` is at `i + 1`.
    pub fn fixed(&self, base: u64, structure: u64) -> Vec<(u64, Vec<u8>)> {
        let full = (0..clusters_of(self.most).saturating_sub(1)).flat_map(|i| self.cluster(base, i, CLUSTER).bytes()).collect::<Vec<u8>>();
        let mut out = vec![(self.start() + INDICES_AT, (0..3 * CLUSTER as u8).collect()), (self.start() + TARGET_AT, structure.to_le_bytes().to_vec())];
        if !full.is_empty() {
            out.push((self.start() + self.infos_at() + INFO_BYTES, full));
        }
        out
    }

    /// What a build of `triangles` (1 to the most) needs written before it.
    pub fn frame(&self, base: u64, triangles: u32) -> Vec<(u64, Vec<u8>)> {
        let clusters = clusters_of(triangles);
        let last = clusters - 1;
        let mut bottom = Vec::with_capacity(16);
        bottom.extend_from_slice(&clusters.to_le_bytes());
        bottom.extend_from_slice(&8u32.to_le_bytes());
        bottom.extend_from_slice(&(base + self.start() + ADDRESSES_AT).to_le_bytes());
        vec![(self.start() + BOTTOM_AT, bottom), (self.start() + self.infos_at(), self.cluster(base, last, triangles - last * CLUSTER).bytes().to_vec())]
    }
}

/// The driver's commands and the device's numbers.
struct Builder {
    raw: ash::Device,
    get_sizes: ffi::GetSizes,
    build: ffi::CmdBuild,
    limits: Limits,
    layout: Layout,
    /// For the most triangles: the bottom level structure's bytes, then all clusters', and the scratch.
    bottom: u64,
    clusters: u64,
    scratch: u64,
}

/// How often clusters were built and how often a build was left to the usual command.
static BUILT: AtomicU64 = AtomicU64::new(0);
static LEFT: AtomicU64 = AtomicU64::new(0);

/// Builds so far as clusters, and as usual though clusters were asked for.
pub fn counts() -> (u64, u64) {
    (BUILT.load(Ordering::Relaxed), LEFT.load(Ordering::Relaxed))
}

#[derive(Clone, Copy, Debug, Default)]
struct Sizes {
    clusters: vk::AccelerationStructureBuildSizesInfoKHR<'static>,
    bottom: vk::AccelerationStructureBuildSizesInfoKHR<'static>,
}

impl Builder {
    fn triangle_input(triangles: u32) -> ffi::TriangleInput {
        ffi::TriangleInput {
            s_type: ffi::TRIANGLE_INPUT,
            p_next: std::ptr::null_mut(),
            vertex_format: vk::Format::R32G32B32_SFLOAT,
            max_geometry_index_value: 0,
            max_cluster_unique_geometry_count: 1,
            max_cluster_triangle_count: CLUSTER,
            max_cluster_vertex_count: 3 * CLUSTER,
            max_total_triangle_count: triangles,
            max_total_vertex_count: 3 * triangles,
            min_position_truncate_bit_count: 0,
        }
    }

    fn bottom_input(clusters: u32) -> ffi::BottomInput {
        ffi::BottomInput { s_type: ffi::BOTTOM_INPUT, p_next: std::ptr::null_mut(), max_total_cluster_count: clusters, max_cluster_count_per_acceleration_structure: clusters }
    }

    fn input(count: u32, op_type: i32, op_mode: i32, op_input: *mut std::ffi::c_void) -> ffi::InputInfo {
        ffi::InputInfo { s_type: ffi::INPUT_INFO, p_next: std::ptr::null_mut(), max_acceleration_structure_count: count, flags: vk::BuildAccelerationStructureFlagsKHR::PREFER_FAST_BUILD, op_type, op_mode, op_input }
    }

    fn sizes_for(&self, triangles: u32) -> Sizes {
        sizes_of(self.raw.handle(), self.get_sizes, triangles)
    }
}

fn sizes_of(device: vk::Device, get: ffi::GetSizes, triangles: u32) -> Sizes {
    let clusters = clusters_of(triangles);
    let (mut t, mut b) = (Builder::triangle_input(triangles), Builder::bottom_input(clusters));
    let mut out = Sizes::default();
    // SAFETY: the device was made with the extension ([`install`]); each input points at a structure of
    // its operation that outlives the call.
    unsafe {
        get(device, &Builder::input(clusters, ffi::BUILD_TRIANGLE_CLUSTER, ffi::IMPLICIT, std::ptr::from_mut(&mut t).cast()), &mut out.clusters);
        get(device, &Builder::input(1, ffi::BUILD_BOTTOM_LEVEL, ffi::EXPLICIT, std::ptr::from_mut(&mut b).cast()), &mut out.bottom);
    }
    out
}

impl OwnBottomLevel for Builder {
    fn device(&self) -> vk::Device {
        self.raw.handle()
    }

    fn sizes(&self, triangles: u32) -> Option<(u64, u64)> {
        // The structure first (its address is the one wgpu's instances take), the clusters behind it.
        (triangles == self.layout.most).then(|| (up(self.bottom, self.limits.cluster_align) + self.limits.cluster_align + self.clusters, self.scratch + self.limits.scratch_align))
    }

    unsafe fn build(&self, commands: vk::CommandBuffer, vertices: vk::DeviceAddress, triangles: u32, structure: vk::DeviceAddress, scratch: vk::DeviceAddress) -> bool {
        let need = self.sizes_for(triangles.max(1));
        let fits = triangles > 0
            && triangles <= self.layout.most
            && structure.is_multiple_of(self.limits.bottom_align)
            && need.bottom.acceleration_structure_size <= self.bottom
            && need.clusters.acceleration_structure_size <= self.clusters
            && need.clusters.build_scratch_size.max(need.bottom.build_scratch_size) <= self.scratch;
        if !fits {
            LEFT.fetch_add(1, Ordering::Relaxed);
            return false;
        }
        let clusters = clusters_of(triangles);
        let behind = vertices + self.layout.start();
        let region = |at: u64, stride: u64, count: u32| vk::StridedDeviceAddressRegionKHR { device_address: behind + at, stride, size: stride * u64::from(count) };
        let (mut t, mut b) = (Builder::triangle_input(triangles), Builder::bottom_input(clusters));
        let command = |input, implicit, targets, infos| ffi::CommandsInfo {
            s_type: ffi::COMMANDS_INFO,
            p_next: std::ptr::null_mut(),
            input,
            dst_implicit_data: implicit,
            scratch_data: up(scratch, self.limits.scratch_align),
            dst_addresses_array: targets,
            dst_sizes_array: vk::StridedDeviceAddressRegionKHR::default(),
            src_infos_array: infos,
            src_infos_count: 0,
            address_resolution_flags: 0,
        };
        let first = command(
            Builder::input(clusters, ffi::BUILD_TRIANGLE_CLUSTER, ffi::IMPLICIT, std::ptr::from_mut(&mut t).cast()),
            up(structure + self.bottom, self.limits.cluster_align),
            region(ADDRESSES_AT, 8, clusters),
            region(self.layout.infos_at(), INFO_BYTES, clusters),
        );
        let second = command(Builder::input(1, ffi::BUILD_BOTTOM_LEVEL, ffi::EXPLICIT, std::ptr::from_mut(&mut b).cast()), 0, region(TARGET_AT, 8, 1), region(BOTTOM_AT, 16, 1));
        let builds = vk::PipelineStageFlags::ACCELERATION_STRUCTURE_BUILD_KHR;
        let wrote = vk::AccessFlags::ACCELERATION_STRUCTURE_WRITE_KHR;
        let reads = vk::AccessFlags::ACCELERATION_STRUCTURE_READ_KHR | wrote | vk::AccessFlags::SHADER_READ | vk::AccessFlags::INDIRECT_COMMAND_READ;
        // SAFETY: the caller's (recording, outside a render pass, addresses of live buffers of the sizes
        // [`Self::sizes`] gave); the descriptions were written behind the vertices ([`Layout`]); the
        // structures pointed at outlive the calls.
        unsafe {
            let wait = |from, access| {
                let barrier = vk::MemoryBarrier::default().src_access_mask(access).dst_access_mask(reads);
                self.raw.cmd_pipeline_barrier(commands, from, builds, vk::DependencyFlags::empty(), &[barrier], &[], &[]);
            };
            // The corners from the pose pass, the descriptions from the queue's writes, the last build.
            wait(vk::PipelineStageFlags::COMPUTE_SHADER | vk::PipelineStageFlags::TRANSFER | builds, vk::AccessFlags::SHADER_WRITE | vk::AccessFlags::TRANSFER_WRITE | wrote);
            (self.build)(commands, &first);
            wait(builds, wrote);
            (self.build)(commands, &second);
        }
        BUILT.fetch_add(1, Ordering::Relaxed);
        true
    }
}

/// Sets the builder for `device`, made with the extension ([`ask`]), for a structure of at most `most`
/// triangles; once a process.
pub fn install(device: &wgpu::Device, limits: Limits, most: u32) -> Result<(), String> {
    // SAFETY: the handle is used to look functions up and kept beside a clone of its loader; the builder
    // is called only from that device's own command encoders.
    let hal = unsafe { device.as_hal::<wgpu::hal::api::Vulkan>() }.ok_or("not a Vulkan device")?;
    if !hal.enabled_device_extensions().contains(&ffi::EXTENSION) {
        return Err("the device was made without VK_NV_cluster_acceleration_structure".into());
    }
    let raw = hal.raw_device().clone();
    let find = |name: &std::ffi::CStr| {
        // SAFETY: the name is one of the extension's commands.
        unsafe { hal.shared_instance().raw_instance().get_device_proc_addr(raw.handle(), name.as_ptr()) }.ok_or_else(|| format!("the driver has no {}", name.to_string_lossy()))
    };
    let sizes = find(c"vkGetClusterAccelerationStructureBuildSizesNV")?;
    let build = find(c"vkCmdBuildClusterAccelerationStructureIndirectNV")?;
    // SAFETY: the reference pages' signatures of the two.
    let (get_sizes, build) = unsafe { (std::mem::transmute::<unsafe extern "system" fn(), ffi::GetSizes>(sizes), std::mem::transmute::<unsafe extern "system" fn(), ffi::CmdBuild>(build)) };
    let most_sizes = sizes_of(raw.handle(), get_sizes, most.max(1));
    let builder = Builder {
        get_sizes,
        build,
        limits,
        layout: Layout::new(most),
        bottom: most_sizes.bottom.acceleration_structure_size,
        clusters: most_sizes.clusters.acceleration_structure_size,
        scratch: most_sizes.clusters.build_scratch_size.max(most_sizes.bottom.build_scratch_size),
        raw,
    };
    if builder.bottom == 0 || builder.clusters == 0 {
        return Err("the driver gives no sizes for clusters".into());
    }
    nvf_own_blas::set(Box::new(builder)).then_some(()).ok_or_else(|| "set already".into())
}

/// The address of `buffer` (made with BLAS_INPUT) on the GPU.
pub fn address(device: &wgpu::Device, buffer: &wgpu::Buffer) -> Option<u64> {
    // SAFETY: the handles are borrowed for one query.
    unsafe {
        let hal = device.as_hal::<wgpu::hal::api::Vulkan>()?;
        let of = buffer.as_hal::<wgpu::hal::api::Vulkan>()?;
        let functions = ash::khr::buffer_device_address::Device::new(hal.shared_instance().raw_instance(), hal.raw_device());
        Some(functions.get_buffer_device_address(&vk::BufferDeviceAddressInfo::default().buffer(of.raw_handle())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: u64 = 0x1_0000_0000;

    fn word(b: &[u8], at: usize) -> u32 {
        u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
    }

    fn long(b: &[u8], at: usize) -> u64 {
        u64::from_le_bytes(b[at..at + 8].try_into().unwrap())
    }

    /// The buffer as a frame of `n` triangles leaves it, and its layout.
    fn written(most: u32, n: u32) -> (Vec<u8>, Layout) {
        let layout = Layout::new(most);
        let mut buffer = vec![0; layout.bytes() as usize];
        for (at, bytes) in layout.fixed(BASE, 0xABCD00).into_iter().chain(layout.frame(BASE, n)) {
            assert_eq!((at % 4, bytes.len() % 4), (0, 0), "a queue's write is of whole words");
            assert!(at >= 36 * u64::from(most), "behind the vertices");
            buffer[at as usize..at as usize + bytes.len()].copy_from_slice(&bytes);
        }
        (buffer, layout)
    }

    /// Whatever the count, the first clusters' descriptions cover each triangle once.
    #[test]
    fn a_frames_clusters_cover_its_triangles_once() {
        for (most, n) in [(1000, 1), (1000, 63), (1000, 64), (1000, 65), (1000, 128), (1000, 999), (1000, 1000), (64, 64), (1, 1)] {
            let (b, layout) = written(most, n);
            let infos = (layout.start() + layout.infos_at()) as usize;
            let mut seen = vec![0; n as usize];
            for c in 0..clusters_of(n) as usize {
                let at = infos + 64 * c;
                let (counts, vertices) = (word(&b, at + 8), long(&b, at + 32));
                let (triangles, corners) = (counts & 511, counts >> 9 & 511);
                assert_eq!((corners, counts >> 24 & 15), (3 * triangles, ffi::INDEX_8BIT));
                assert_eq!(long(&b, at + 24), BASE + layout.start(), "the shared indices");
                assert_eq!((vertices - BASE) % 36, 0);
                let first = ((vertices - BASE) / 36) as usize;
                seen[first..first + triangles as usize].iter_mut().for_each(|s| *s += 1);
            }
            assert!(seen.iter().all(|s| *s == 1), "{n} of {most}: {seen:?}");
        }
    }

    #[test]
    fn the_structure_is_told_its_clusters_and_where_it_goes() {
        let (b, layout) = written(1000, 130);
        let at = (layout.start() + BOTTOM_AT) as usize;
        assert_eq!((word(&b, at), word(&b, at + 4), long(&b, at + 8)), (3, 8, BASE + layout.start() + ADDRESSES_AT));
        assert_eq!(long(&b, (layout.start() + TARGET_AT) as usize), 0xABCD00);
        assert!(b[layout.start() as usize..][..192].iter().enumerate().all(|(i, v)| i == *v as usize));
        assert!(ADDRESSES_AT + 8 * 16 <= layout.infos_at(), "the addresses end before the descriptions");
    }
}
