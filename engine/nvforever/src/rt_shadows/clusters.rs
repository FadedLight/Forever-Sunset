//! The characters' structure built as clusters on NVIDIA GPUs (docs/design/rt-shadows.md "S3, clusters")
//! [design]: nvf-clusters' builder, asked for as the device is made and set when the first structure is.
//! Behind its own row (rt_settings.rs `CLUSTERS_KEY`, off in every preset). Without the row, or on a
//! driver without the extension, the device and every build are as they were.

use bevy::prelude::*;
use bevy::render::renderer::raw_vulkan_init::RawVulkanInitSettings;
use std::sync::OnceLock;

/// What the driver said as the device was made with the extension; empty: it was not.
static LIMITS: OnceLock<nvf_clusters::Limits> = OnceLock::new();
static READY: OnceLock<bool> = OnceLock::new();

/// Asks for the extension when Bevy makes the device, where the run's choice builds with it. Before
/// `DefaultPlugins`, after the choice is fixed.
pub(crate) fn ask_at_start(app: &mut App) {
    let c = crate::rt_settings::choice();
    if !(c.bounce && c.lamp_shadows && c.characters && c.clusters) {
        return;
    }
    let mut settings = app.world_mut().get_resource_or_init::<RawVulkanInitSettings>();
    // SAFETY: the callback adds the extension and its feature only when the adapter offers both, and
    // removes nothing.
    unsafe {
        settings.add_create_device_callback(|args, adapter, _| match nvf_clusters::support(adapter) {
            Ok(limits) => {
                if nvf_clusters::ask(args, adapter) {
                    _ = LIMITS.set(limits);
                }
            }
            Err(why) => bevy::log::warn!("rt shadows: characters are built the usual way: {why}"),
        });
    }
}

/// Whether the characters' structure of `device` is to be asked for as clusters: the builder set, once a
/// run.
pub(super) fn ready(device: &wgpu::Device, most_triangles: u32) -> bool {
    let Some(limits) = LIMITS.get() else { return false };
    *READY.get_or_init(|| match nvf_clusters::install(device, *limits, most_triangles) {
        Ok(()) => {
            bevy::log::info!("rt shadows: characters are built as clusters (VK_NV_cluster_acceleration_structure)");
            true
        }
        Err(why) => {
            bevy::log::warn!("rt shadows: characters are built the usual way: {why}");
            false
        }
    })
}

/// Whether the GPU the game draws with builds clusters (for the row); true before there is one.
pub(crate) fn offered(world: &World) -> bool {
    static OFFERED: OnceLock<bool> = OnceLock::new();
    let Some(adapter) = world.get_resource::<bevy::render::renderer::RenderAdapter>() else { return true };
    // SAFETY: the handle is borrowed for two queries.
    *OFFERED.get_or_init(|| unsafe { adapter.as_hal::<wgpu::hal::api::Vulkan>() }.is_some_and(|a| nvf_clusters::support(&a).is_ok()))
}
