# Hot tuning and live reload (Nuclear Sunset fork)

Ways to change the look while the game runs, without rebuilding or restarting.

## 1. The tune file (every build)

Make `nvforever-tune.ini` beside the settings INI (`Documents\My Games\NVForever`), or point
`NVF_TUNE` at another file. While the game runs it is checked twice a second; saving it applies
the values at once (`engine/nvforever/src/hot_tune.rs`).

```ini
# Factors on the engine's own strength: 1 (or 100%) as tuned, 0 none, up to 2 (200%).
bloom = 1.0
sharpen = 120%
clarity = 0.8
local-contrast = 1.25
bump-detail = 0.5
```

The same values are the strength sliders in Settings (Display and Graphics), so what the file
sets shows there and is saved with the settings. A line the game cannot read is skipped with a
`tune:` line in the log; a name taken out of the file keeps its last value.

## 2. Shader hot reload (local iteration builds)

Build with the `hot-reload` feature (`nvf quick` does):

```text
cargo build --profile release-quick -p nvforever --features hot-reload
```

Bevy then watches each embedded shader (`*.wesl` in `engine/*/src`) at its source file; saving
one recompiles that pipeline in the running game. A shader that fails to compile logs the error
and the old pipeline keeps drawing. Not for release builds: it watches the build machine's
source tree.

## 3. Rust code

Code changes still need a rebuild. `nvf quick` (release-quick: incremental, rust-lld, sccache)
keeps a one-file edit in the engine to tens of seconds. Bevy's hot-patching of systems
(`bevy/hotpatching`, Dioxus `subsecond`) needs the `dx` tool to launch the game; not set up yet.
