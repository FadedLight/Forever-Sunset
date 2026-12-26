//! NVForever (2026-12-25): bottom level structures built by the application's own Vulkan commands
//! (`VK_NV_cluster_acceleration_structure`, which wgpu does not know), in place of
//! `vkCmdBuildAccelerationStructuresKHR`. wgpu makes, tracks, synchronizes and frees the structure as
//! any other; only its sizes and the command that fills it are the application's.
//!
//! Nothing changes until [`set`] is called, and then only for a structure of one triangle geometry
//! without indices or a transform whose flags are exactly [`FLAGS`], on the device it was set for.

use ash::vk;
use std::{boxed::Box, sync::OnceLock};

/// The flags that ask for it: a pair no caller has another use for (both are only hints).
pub const FLAGS: wgt::AccelerationStructureFlags = wgt::AccelerationStructureFlags::PREFER_FAST_BUILD
    .union(wgt::AccelerationStructureFlags::LOW_MEMORY);

/// The application's sizes and build.
pub trait OwnBottomLevel: Send + Sync {
    /// The device it builds on.
    fn device(&self) -> vk::Device;
    /// The bytes of a structure of at most `triangles`, and of its build's scratch; none where it
    /// cannot hold as many (built as usual then).
    fn sizes(&self, triangles: u32) -> Option<(u64, u64)>;
    /// Records the build of `triangles` triangles (three `Float32x3` each, one after the other from
    /// `vertices`) into the structure at `structure`; false, with nothing recorded, to have it built as
    /// usual.
    ///
    /// # Safety
    ///
    /// The command buffer is recording outside a render pass; the addresses are of live buffers, the
    /// structure's and the scratch's at least as large as [`Self::sizes`] said for the count it was
    /// made with.
    unsafe fn build(&self, commands: vk::CommandBuffer, vertices: vk::DeviceAddress, triangles: u32, structure: vk::DeviceAddress, scratch: vk::DeviceAddress) -> bool;
}

static OWN: OnceLock<Box<dyn OwnBottomLevel>> = OnceLock::new();

/// Sets the application's builder, once a process; false when one is set already.
pub fn set(own: Box<dyn OwnBottomLevel>) -> bool {
    OWN.set(own).is_ok()
}

/// The builder and the triangles of a structure it takes over.
pub(super) fn takes<'e>(device: vk::Device, flags: wgt::AccelerationStructureFlags, entries: &'e crate::AccelerationStructureEntries<'_, super::Buffer>) -> Option<(&'static dyn OwnBottomLevel, &'e crate::AccelerationStructureTriangles<'e, super::Buffer>)> {
    if flags != FLAGS {
        return None;
    }
    let own = OWN.get().filter(|o| o.device() == device)?;
    let crate::AccelerationStructureEntries::Triangles(geometries) = entries else { return None };
    let [one] = geometries.as_slice() else { return None };
    (one.indices.is_none() && one.transform.is_none() && one.vertex_format == wgt::VertexFormat::Float32x3).then_some((&**own, one))
}
