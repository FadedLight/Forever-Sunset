//! What ash 0.38 has no names for: the structures, numbers and two commands of
//! `VK_NV_cluster_acceleration_structure` used here [documented: Khronos' Vulkan reference pages of the
//! extension, docs.vulkan.org, read 2026-12-25]. Laid out as C does.

use ash::vk;
use std::ffi::{c_void, CStr};

pub const EXTENSION: &CStr = c"VK_NV_cluster_acceleration_structure";

pub const FEATURES: vk::StructureType = vk::StructureType::from_raw(1_000_569_000);
pub const PROPERTIES: vk::StructureType = vk::StructureType::from_raw(1_000_569_001);
pub const BOTTOM_INPUT: vk::StructureType = vk::StructureType::from_raw(1_000_569_002);
pub const TRIANGLE_INPUT: vk::StructureType = vk::StructureType::from_raw(1_000_569_003);
pub const INPUT_INFO: vk::StructureType = vk::StructureType::from_raw(1_000_569_005);
pub const COMMANDS_INFO: vk::StructureType = vk::StructureType::from_raw(1_000_569_006);

/// `VkClusterAccelerationStructureOpTypeNV`.
pub const BUILD_BOTTOM_LEVEL: i32 = 1;
pub const BUILD_TRIANGLE_CLUSTER: i32 = 2;
/// `VkClusterAccelerationStructureOpModeNV`: the driver places the results in one piece of memory, or
/// each goes to an address given.
pub const IMPLICIT: i32 = 0;
pub const EXPLICIT: i32 = 1;
/// `VK_CLUSTER_ACCELERATION_STRUCTURE_INDEX_FORMAT_8BIT_NV`.
pub const INDEX_8BIT: u32 = 1;
/// `VK_CLUSTER_ACCELERATION_STRUCTURE_GEOMETRY_OPAQUE_BIT_NV`, in the top three bits of its word.
pub const GEOMETRY_OPAQUE: u32 = 4 << 29;

#[repr(C)]
pub struct Features {
    pub s_type: vk::StructureType,
    pub p_next: *mut c_void,
    pub cluster_acceleration_structure: vk::Bool32,
}

#[repr(C)]
pub struct Properties {
    pub s_type: vk::StructureType,
    pub p_next: *mut c_void,
    pub max_vertices_per_cluster: u32,
    pub max_triangles_per_cluster: u32,
    pub cluster_scratch_byte_alignment: u32,
    pub cluster_byte_alignment: u32,
    pub cluster_template_byte_alignment: u32,
    pub cluster_bottom_level_byte_alignment: u32,
    pub cluster_template_bounds_byte_alignment: u32,
    pub max_cluster_geometry_index: u32,
}

#[repr(C)]
pub struct BottomInput {
    pub s_type: vk::StructureType,
    pub p_next: *mut c_void,
    pub max_total_cluster_count: u32,
    pub max_cluster_count_per_acceleration_structure: u32,
}

#[repr(C)]
pub struct TriangleInput {
    pub s_type: vk::StructureType,
    pub p_next: *mut c_void,
    pub vertex_format: vk::Format,
    pub max_geometry_index_value: u32,
    pub max_cluster_unique_geometry_count: u32,
    pub max_cluster_triangle_count: u32,
    pub max_cluster_vertex_count: u32,
    pub max_total_triangle_count: u32,
    pub max_total_vertex_count: u32,
    pub min_position_truncate_bit_count: u32,
}

#[repr(C)]
pub struct InputInfo {
    pub s_type: vk::StructureType,
    pub p_next: *mut c_void,
    pub max_acceleration_structure_count: u32,
    pub flags: vk::BuildAccelerationStructureFlagsKHR,
    pub op_type: i32,
    pub op_mode: i32,
    /// `VkClusterAccelerationStructureOpInputNV`: a union of three pointers.
    pub op_input: *mut c_void,
}

#[repr(C)]
pub struct CommandsInfo {
    pub s_type: vk::StructureType,
    pub p_next: *mut c_void,
    pub input: InputInfo,
    pub dst_implicit_data: vk::DeviceAddress,
    pub scratch_data: vk::DeviceAddress,
    pub dst_addresses_array: vk::StridedDeviceAddressRegionKHR,
    pub dst_sizes_array: vk::StridedDeviceAddressRegionKHR,
    pub src_infos_array: vk::StridedDeviceAddressRegionKHR,
    /// The address of the count; 0: the input's most.
    pub src_infos_count: vk::DeviceAddress,
    pub address_resolution_flags: u32,
}

/// `VkClusterAccelerationStructureBuildTriangleClusterInfoNV`, read by the GPU.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TriangleClusterInfo {
    pub cluster_id: u32,
    pub cluster_flags: u32,
    /// Triangles (9 bits), vertices (9), position bits cut (6), index type (4), micromap index type (4).
    pub counts: u32,
    /// Geometry index (24 bits), reserved (5), flags (3).
    pub geometry: u32,
    pub index_stride: u16,
    pub vertex_stride: u16,
    pub geometry_stride: u16,
    pub micromap_stride: u16,
    pub indices: u64,
    pub vertices: u64,
    pub geometries: u64,
    pub micromaps: u64,
    pub micromap_indices: u64,
}

impl TriangleClusterInfo {
    pub fn bytes(&self) -> [u8; 64] {
        let mut out = [0; 64];
        for (i, w) in [self.cluster_id, self.cluster_flags, self.counts, self.geometry].iter().enumerate() {
            out[4 * i..4 * i + 4].copy_from_slice(&w.to_le_bytes());
        }
        for (i, s) in [self.index_stride, self.vertex_stride, self.geometry_stride, self.micromap_stride].iter().enumerate() {
            out[16 + 2 * i..18 + 2 * i].copy_from_slice(&s.to_le_bytes());
        }
        for (i, a) in [self.indices, self.vertices, self.geometries, self.micromaps, self.micromap_indices].iter().enumerate() {
            out[24 + 8 * i..32 + 8 * i].copy_from_slice(&a.to_le_bytes());
        }
        out
    }
}

pub type GetSizes = unsafe extern "system" fn(vk::Device, *const InputInfo, *mut vk::AccelerationStructureBuildSizesInfoKHR<'static>);
pub type CmdBuild = unsafe extern "system" fn(vk::CommandBuffer, *const CommandsInfo);

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{offset_of, size_of};

    #[cfg(target_pointer_width = "64")]
    /// The sizes and places C gives them on a 64-bit machine.
    #[test]
    fn the_structures_are_laid_out_as_the_header_has_them() {
        assert_eq!(size_of::<Features>(), 24);
        assert_eq!(size_of::<Properties>(), 48);
        assert_eq!(size_of::<BottomInput>(), 24);
        assert_eq!(size_of::<TriangleInput>(), 48);
        assert_eq!((size_of::<InputInfo>(), offset_of!(InputInfo, op_input)), (40, 32));
        assert_eq!((offset_of!(CommandsInfo, input), offset_of!(CommandsInfo, dst_implicit_data), offset_of!(CommandsInfo, src_infos_count)), (16, 56, 144));
        assert_eq!(size_of::<CommandsInfo>(), 160);
        assert_eq!((size_of::<TriangleClusterInfo>(), offset_of!(TriangleClusterInfo, index_stride), offset_of!(TriangleClusterInfo, indices)), (64, 16, 24));
    }

    #[test]
    fn a_clusters_bytes_are_its_fields_in_place() {
        let c = TriangleClusterInfo { cluster_id: 1, cluster_flags: 2, counts: 3, geometry: GEOMETRY_OPAQUE, index_stride: 1, vertex_stride: 12, geometry_stride: 0, micromap_stride: 0, indices: 0x1122_3344_5566_7788, vertices: 9, geometries: 0, micromaps: 0, micromap_indices: 10 };
        let b = c.bytes();
        assert_eq!((b[0], b[4], b[8], b[15]), (1, 2, 3, 0x80));
        assert_eq!((b[16], b[18]), (1, 12));
        assert_eq!((b[24], b[31], b[32], b[56]), (0x88, 0x11, 9, 10));
    }
}
