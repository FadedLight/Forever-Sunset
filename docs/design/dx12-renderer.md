# DirectX 12 renderer (Nuclear Sunset fork)

Owner: Light, 2026-12-12. Vulkan stays the default until DX12 is proven.

## Step 1: the Renderer row (done, waiting on the first run in game)

- Display › Screen › Renderer: Vulkan or DirectX 12, Windows only (greyed elsewhere), at the
  next start (`engine/nvforever/src/renderer_choice.rs`). The launcher shows the same row
  (shared `SECTIONS`, `catalog::list_choices`).
- A DirectX 12 choice sets `WGPU_BACKEND=dx12` in `main` before anything reads the backends;
  a `WGPU_BACKEND` set by hand wins. wgpu already ran on DX12 when Vulkan failed to start
  [observed: player logs quoted in upstream #7294, backend_note.rs].
- Shader compiler: DXC (`dxcompiler.dll`, 1.8.2502 or later [documented: wgpu-types 30
  `Dx12Compiler`]) beside the program or in the working folder; otherwise FXC, and the log
  warns. The release should ship `dxcompiler.dll` from Microsoft's DirectXShaderCompiler
  release with its licence file (LLVM release licence; check before shipping).
- What DX12 loses for now, each greyed by its own row's check: DLSS, DLSS frame generation,
  FSR 3.1 and its frame generation, Reflex / Anti-Lag (all are Vulkan code paths).
- Windows Auto HDR: wgpu's DX12 swapchain is flip model [hypothesis: from wgpu-hal's DXGI
  swapchain creation; to be confirmed on Light's PC], which Auto HDR needs. Keep in-game
  HDR output Off and turn Auto HDR on in Windows (Settings › Display › Graphics, per app).

## Step 2: Streamline on D3D12 (next, after the first DX12 run on Light's PC)

DLSS super resolution first, then Reflex, then DLSS frame generation. Route: Streamline's
manual hooking [documented: Streamline `docs/ProgrammingGuideManualHooking.md` §3.0, §5.1]:

1. `slInit` with the D3D12 render API and `PreferenceFlag::eUseManualHooking`, before wgpu
   makes its DXGI factory (the D3D device may come before or after, §3.0 note).
2. A small vendored `wgpu-hal` DX12 change (marked like the other vendored changes): an
   optional hook the game sets that hands each new `IDXGIFactory` and `ID3D12Device` to
   `slUpgradeInterface` right after creation (`dx12/mod.rs`, where `CreateDXGIFactory2` and
   `D3D12CreateDevice` are called, and the Agility SDK route in `device_creation.rs`). A
   swapchain made from the upgraded factory is Streamline's proxy, so its `Present` reaches
   Streamline's `presentCommon` every frame, which manual hooking requires (guide §2.0
   warning); frame generation needs the same.
3. `slSetD3DDevice` with the native device (§5.1); the support check by the adapter's LUID.
4. The evaluate path: `as_hal_mut::<Dx12>` gives the `ID3D12GraphicsCommandList`; inputs are
   tagged as `ID3D12Resource` with their current `D3D12_RESOURCE_STATES` in place of Vulkan
   image, view and layout.

Each part stays behind the DX12 renderer, so Vulkan's path is untouched.

## Step 3: Vulkan vs DX12 image check

CI has no game data, so a CI check can only render the engine's own test scenes (Windows
runner: DX12 on WARP, Vulkan on a software driver). Fixed spots in the game, compared
against a Vulkan baseline with a tolerance, need Light's PC and wait on the no-test-games
rule.
