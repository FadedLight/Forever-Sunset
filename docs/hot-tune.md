# Hot tuning (Nuclear Sunset fork)

Ways to change the look while the game runs, without rebuilding or restarting.

## The tune file (every build)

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

## Shaders and Rust code

Not live yet. Bevy's shader watcher (`bevy/file_watcher`, `bevy/embedded_watcher`) pulls in the
`notify` crate, whose CC0-1.0 licence `deny.toml` does not list; it waits on that decision.
Code and shader changes rebuild with `nvf quick` (release-quick: incremental, rust-lld,
sccache), tens of seconds for a one-file edit in the engine.
