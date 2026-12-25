//! The vendored auto exposure's shader with NVForever's changes (engine/vendor/README.md):
//! composed through Bevy's shader cache and validated by Naga for both of its passes. No
//! render device is created.

mod support;
use support::Compiler;

#[test]
fn the_auto_exposure_shader_compiles_with_both_passes() {
    let name = "bevy_post_process/auto_exposure/auto_exposure.wesl";
    let mut compiler = Compiler::new(&[]);
    compiler.register(name, include_str!("../../vendor/bevy_post_process/src/auto_exposure/auto_exposure.wesl").into());
    let compiled = compiler.compile(name, &[]);
    let passes: Vec<&str> = compiled
        .module
        .entry_points
        .iter()
        .filter(|e| e.stage == naga::ShaderStage::Compute)
        .map(|e| e.name.as_str())
        .collect();
    for pass in ["compute_histogram", "compute_average"] {
        assert!(passes.contains(&pass), "{pass} is not in {passes:?}");
    }
    assert!(compiled.wgsl.contains("nvf_lift_share"), "the world's share of the lift is composed in");
}
