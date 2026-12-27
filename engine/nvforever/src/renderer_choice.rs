//! The Renderer row (Display › Screen, Nuclear Sunset fork, Light 2026-12-12): which graphics
//! API the game draws with on Windows, Vulkan (the default) or DirectX 12.
//!
//! wgpu already starts on DX12 when `WGPU_BACKEND` leaves Vulkan out [documented: vendored
//! bevy_render `settings.rs`, `Backends::from_env`; backend_note.rs]. The row only sets that
//! variable for the player, once, before anything reads it: `main` calls [`apply_at_start`]
//! ahead of the first plugin, so the upscaler's and the DLSS loader's own reads of the
//! backends (upscaler.rs `vulkan_in_backends`, dlss/win.rs) see the same choice. A
//! `WGPU_BACKEND` set by hand wins over the row. The row takes effect at the next start.
//!
//! On DX12 the Vulkan-only features (DLSS, DLSS frame generation, FSR 3.1, the low-latency
//! modes) are greyed by their own rows' checks, which already read the backends (upscaler.rs
//! `Unavailable::NotVulkan`, nv_low_latency.rs). Wiring them through Streamline's D3D12 path
//! is the next step (docs/design/dx12-renderer.md).
//!
//! DX12 wants Microsoft's DXC compiler (`dxcompiler.dll`); without it wgpu falls back to FXC,
//! which cannot compile every shader the game has [documented: wgpu-types 30
//! `Dx12Compiler`: FXC "old, slow and unmaintained"; DXC needs `dxcompiler.dll` 1.8.2502 or
//! later]. Bevy looks for the DLL only in the working folder; [`dx12_compiler`] also finds it
//! beside the program, where a release puts it, so a launcher started from elsewhere finds it.

use bevy::prelude::*;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The settings key of the Renderer row.
pub const KEY: &str = "renderer";

/// The row's label.
pub const LABEL: &str = "Renderer";

/// The row's note (at most 200 characters, settings-page.md §0 rule 7).
pub const NOTE: &str = "Vulkan: the default, with DLSS, frame generation and low latency. DirectX 12: for Windows Auto HDR; those three are not there yet. Windows only. Takes effect at the next start.";

/// What the row says where it cannot apply.
pub const NOT_WINDOWS: &str = "Windows only";

/// The row's choices, as the page lists them and the INI keeps them.
pub const CHOICES: [&str; 2] = [Api::Vulkan.name(), Api::Dx12.name()];

/// Whether the saved DirectX 12 choice is honoured. Off while the DX12 path is unfinished
/// (Light, 2026-12-13): the row is greyed and Vulkan is used; a `WGPU_BACKEND` set by hand still
/// wins, so the work can go on.
const DX12_READY: bool = false;

/// The variable wgpu (through Bevy) reads for the backends it may start.
const BACKEND_ENV: &str = "WGPU_BACKEND";

/// The DXC library's file name.
const DXC_DLL: &str = "dxcompiler.dll";

/// A graphics API the row offers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Api {
    #[default]
    Vulkan,
    Dx12,
}

impl Api {
    /// The choice's name, as the page shows it and the INI keeps it.
    pub const fn name(self) -> &'static str {
        match self {
            Api::Vulkan => "Vulkan",
            Api::Dx12 => "DirectX 12",
        }
    }

    /// A choice from its INI text (any case; `dx12` and `d3d12` too, as `WGPU_BACKEND` spells it).
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "vulkan" | "vk" => Some(Api::Vulkan),
            "directx 12" | "directx12" | "dx12" | "d3d12" => Some(Api::Dx12),
            _ => None,
        }
    }
}

/// The run's API as the row decided it at the start ([`apply_at_start`]), for the log.
static RUN: OnceLock<(Api, &'static str)> = OnceLock::new();

/// The row's value: the next start's choice.
#[derive(Resource, Default)]
pub struct RendererRow(pub Api);

/// What the start does for a saved choice `stored`, with `WGPU_BACKEND` as `env` (`None`: not
/// set), on Windows or not: the value to give `WGPU_BACKEND` (`None`: leave it), and why.
fn decide(env: Option<&str>, stored: Option<Api>, windows: bool) -> (Option<&'static str>, Api, &'static str) {
    if let Some(v) = env {
        let api = if wgpu::Backends::from_comma_list(v).contains(wgpu::Backends::VULKAN) { Api::Vulkan } else { Api::Dx12 };
        return (None, api, "WGPU_BACKEND is set by hand");
    }
    match (stored.unwrap_or_default(), windows) {
        (Api::Dx12, _) if !DX12_READY => (None, Api::Vulkan, "DirectX 12 comes later"),
        (Api::Dx12, true) => (Some("dx12"), Api::Dx12, "the Renderer row"),
        (Api::Dx12, false) => (None, Api::Vulkan, "DirectX 12 is Windows only"),
        (Api::Vulkan, _) => (None, Api::Vulkan, "the Renderer row's default"),
    }
}

/// Sets `WGPU_BACKEND` for a saved DirectX 12 choice before the renderer reads it; `read_ini`:
/// a `--play` run (or a benchmark reading stored settings), whose saved row counts. Called once
/// from `main`, before the first plugin is added and while the program has no other thread
/// reading the environment.
pub fn apply_at_start(read_ini: bool) {
    RUN.get_or_init(|| {
        let stored = if read_ini { crate::settings::stored_at_start(KEY).and_then(|v| Api::parse(&v)) } else { None };
        let env = std::env::var(BACKEND_ENV).ok();
        let (set, api, why) = decide(env.as_deref(), stored, cfg!(windows));
        if let Some(value) = set {
            std::env::set_var(BACKEND_ENV, value);
        }
        (api, why)
    });
}

/// The DX12 compiler to hand wgpu when Bevy's own choice would miss the DXC beside the program
/// (module notes); `None`: Bevy's choice stands (`WGPU_DX12_COMPILER`, or the DLL in the
/// working folder, or no DLL anywhere).
pub fn dx12_compiler() -> Option<wgpu::Dx12Compiler> {
    if !cfg!(windows) || std::env::var_os("WGPU_DX12_COMPILER").is_some() {
        return None;
    }
    let beside = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf));
    dxc_beside(Path::new(DXC_DLL).exists(), beside.as_deref(), |p| p.exists()).map(|p| wgpu::Dx12Compiler::DynamicDxc { dxc_path: p.to_string_lossy().into_owned() })
}

/// [`dx12_compiler`]'s rule: the DLL beside the program when the working folder has none.
fn dxc_beside(in_working_folder: bool, program_dir: Option<&Path>, exists: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    if in_working_folder {
        return None;
    }
    program_dir.map(|d| d.join(DXC_DLL)).filter(|p| exists(p))
}

/// Registers the Renderer row (Display; nvf-settings-layout places it), greyed away from
/// Windows, and says at the start which API the run asked for.
pub fn add_row(app: &mut App, group: &'static str) {
    use nvf_play::settings::{add_choice_list, set_applies_at_start, set_disabled_status, ChoiceList, Setting};
    let (api, why) = RUN.get().copied().unwrap_or((Api::Vulkan, "the Renderer row's default"));
    app.insert_resource(RendererRow(api));
    app.add_systems(Startup, move || {
        info!("renderer choice: {} ({why})", api.name());
        if api == Api::Dx12 && cfg!(windows) && std::env::var_os("WGPU_DX12_COMPILER").is_none() && !Path::new(DXC_DLL).exists() && dx12_compiler().is_none() {
            warn!("renderer choice: no {DXC_DLL} beside the program or in the working folder; DX12 falls back to the FXC compiler, which some shaders need more than");
        }
    });
    add_choice_list(
        app,
        Setting { key: KEY, group, label: LABEL, note: NOTE, switches: "", get: |_| false, set: |_, _| {}, slider: None },
        ChoiceList { names: |_| CHOICES.map(String::from).to_vec(), chosen, pick, save: chosen, load: pick, ask_keep: false },
    );
    set_applies_at_start(app, KEY);
    if !cfg!(windows) {
        set_disabled_status(app, KEY, |_| Some(NOT_WINDOWS));
    }
}

fn chosen(w: &World) -> String {
    w.get_resource::<RendererRow>().map_or(Api::Vulkan, |r| r.0).name().to_string()
}

fn pick(w: &mut World, text: &str) -> bool {
    let Some(api) = Api::parse(text) else { return false };
    if let Some(mut row) = w.get_resource_mut::<RendererRow>() {
        row.0 = api;
    } else {
        w.insert_resource(RendererRow(api));
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_read_back_by_name_and_by_wgpu_spelling() {
        for api in [Api::Vulkan, Api::Dx12] {
            assert_eq!(Api::parse(api.name()), Some(api));
        }
        assert_eq!(Api::parse(" DX12 "), Some(Api::Dx12));
        assert_eq!(Api::parse("vulkan"), Some(Api::Vulkan));
        assert_eq!(Api::parse("metal"), None);
    }

    #[test]
    fn dx12_is_asked_for_only_on_windows_and_never_over_a_hand_set_variable() {
        assert_eq!(decide(None, Some(Api::Dx12), true), (None, Api::Vulkan, "DirectX 12 comes later"), "greyed for now: a saved choice does not start DX12");
        assert_eq!(decide(None, Some(Api::Dx12), false).1, Api::Vulkan);
        assert_eq!(decide(None, None, true).0, None, "no saved row: Vulkan, the default");
        assert_eq!(decide(None, Some(Api::Vulkan), true).0, None);
        assert_eq!(decide(Some("vulkan"), Some(Api::Dx12), true), (None, Api::Vulkan, "WGPU_BACKEND is set by hand"));
        assert_eq!(decide(Some("dx12"), Some(Api::Vulkan), true).1, Api::Dx12);
    }

    #[test]
    fn dxc_is_found_beside_the_program_only_when_the_working_folder_has_none() {
        let dir = Path::new("C:/Games/NVForever");
        assert_eq!(dxc_beside(false, Some(dir), |_| true), Some(dir.join(DXC_DLL)));
        assert_eq!(dxc_beside(true, Some(dir), |_| true), None, "Bevy's own lookup finds it");
        assert_eq!(dxc_beside(false, Some(dir), |_| false), None);
        assert_eq!(dxc_beside(false, None, |_| true), None);
    }

    #[test]
    fn the_note_fits_the_page() {
        assert!(NOTE.chars().count() <= 200, "{} characters", NOTE.chars().count());
        assert!(nvf_play::settings::note_says_next_start(NOTE));
    }
}
