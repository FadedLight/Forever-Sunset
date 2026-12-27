# Forever Sunset

*Built on NVForever.*

An open-source, clean-room reimplementation of the **Fallout: New Vegas** engine, in the
spirit of OpenMW. It runs on the data files of *your own copy* of the game; it ships no
Bethesda content and contains no Bethesda or Gamebryo code.

NVForever is not affiliated with or endorsed by Bethesda Softworks, ZeniMax Media,
Microsoft or Obsidian Entertainment. See [LEGAL.md](LEGAL.md).

> **Please do not bug the Nuclear Sunset developers about this.** This is an unofficial
> solo project: I am one developer helping Nuclear Sunset run on NVForever. The Nuclear
> Sunset team did not make it and does not support it.
>
> **Found a bug? [Leave a report here on GitHub](https://github.com/FadedLight/Forever-Sunset/issues).** For questions and chat, join the
> [NVForever Discord](https://discord.gg/ECAY3KHFq) and say you are using Forever Sunset.
>
> **This is experimental.** It is open season right now, so things will probably change between updates.
>
> **Updates:** because of usage limits, updates generally come on weekends. Lighter updates and
> hotfixes may come during the week when I have usage left.
>
> **Coming from `ns-2026.12.07` or older?** Its launcher cannot find this repository's new
> address, so download the newest zip from the
> [releases page](https://github.com/FadedLight/Forever-Sunset/releases) by hand once.

> **This fork (branch `nuclear-sunset`)** is NVForever with fixes for the **Nuclear Sunset**
> modlist (Fallout: New Vegas + Tale of Two Wastelands, Mod Organizer 2). How to install and
> play it, and every change with how it was tested: [NUCLEAR-SUNSET.md](NUCLEAR-SUNSET.md).
> Builds: [this fork's releases](https://github.com/FadedLight/Forever-Sunset/releases).

## Status

Rough percentages by the author, updated as work lands. "Done" means seen working in game.

**Done (100%)**: launcher with a Fallout look, MO2 profile and path setup and its own updater; load time cut from 98 s to 6 s; Pip-Boy off-screen fix, Pip-Boy map key, HUD date fix; New Vegas Reloaded-style shaders (bloom, sharpen, height fog, Cinema, Water Lens, Cartographer); collision and parking-lot fixes, ground anti-tiling, Honest Hearts white trees, Lucky 38 towers, sky seam, tumbleweeds; stuck fog fixes and a fog Off option; Simms/Burke AI fix; blood moon fix; AI self-fixes and save-block/Pip-Boy self-heal; distant mountains textured to the horizon; PS4 pad over Bluetooth; HP/AP bars in place; holstered melee no longer clipping.

**Built, waiting for an in-game check**: up to date with NVForever v0.10.2 and part of its newer code (90%: Code Mods, texture streaming and about 2,500 more changes); the launcher hands the screen to the game and steps aside (85%); Forever Sunset in a tidy folder with one program to start (90%); options menu with an Overview page and tabs by topic (85%); launcher presets Performance, Balanced, Quality and Cinematic (75%, their frame rates are not measured); graphics switches, all off by default: ground detail, metal and rust, rim light (80%, seen in automatic test runs), soft sun shadows, ray-traced lamp shadows, drifting dust in lamplight (65%); war at Hoover Dam to watch as a benchmark (70%); room echo (60%); frame warp for quicker looking around (50%); display sync for a 60 Hz TV (60%); HDR10 output with frame generation (60%); graphics memory given back on 8 GB cards (75%); Xbox pad sticks and triggers read again (85%); New Game asks about a mod's raised trait limit (90%); New Game no longer goes on from an old save (90%); slow-motion fight fix (90%); achievement pop-ups placed by your Smooth Notifications mod (85%); in-game HUD Layout editor (85%); Modern Minimap and MAPMO's clock (75 to 85%); mod scripts without source run from their compiled bytes (85%); instant-travel doors on by default (60%); weapon and armor condition icons (85%); Big Guns as a skill for the perk mods that use it (80%, off by default).

**In progress**: FPS toward 120 at 1440p (40%: about 57 in Goodsprings at 1080p on an RTX 2080 Super, limited by the processor in busy places); engram cache for less RAM and faster loads (15%: texture sharing written, no switch yet, on-disk cache is design only); seamless doors (55%: instant-travel doors work; the walk-through doors are not in this build); character creation flicker (20%: a likely fix is in, not confirmed); clock overlapping the minimap's compass letter (60%); DLSS motion artifacts (40%: a likely cause is fixed, not confirmed; native AA is the workaround); lights inside fog casting shadows (0%: next).

**Planned, not started (0-10%)**: DX12 renderer (the switch is greyed out, Vulkan is used), power armor and settlements, whole-world simulation, open cities, bug hunter sweep.

Overall: about 60% of a stable, fully playable Nuclear Sunset, about 35% of the whole vision. This is not the finished port.

## Getting started

**If you don't have Nuclear Sunset installed, you are not ready to run this.**

### Step 1: install Nuclear Sunset

Follow the [Nuclear Sunset setup instructions](https://nuclearsunset.com/docs/main/setup/)
([what Nuclear Sunset is](https://nuclearsunset.com/docs/main/intro)) and make sure it starts.

### Step 2: set up Forever Sunset

1. Download the newest `NVForever-ns-*.zip` from the [releases page](https://github.com/FadedLight/Forever-Sunset/releases).
2. Unzip it to a folder of its own, for example `C:\Games\ForeverSunset`. **Not** inside the game
   or the Nuclear Sunset folder.
3. Run `Forever Sunset.exe` and open the **Game folder** page (the first start opens there).
4. Your Nuclear Sunset folder is usually filled in. If not, click **Find my modlists**, or **Browse…**
   and pick the folder that holds `ModOrganizer.exe`.
   Which game folder? The one named `[NoDelete] Stock New Vegas` inside your Nuclear Sunset
   folder, **not your Steam folder**. You made that copy while installing Nuclear Sunset. The page
   shows its full path and says so when a Steam, GOG or Epic folder is picked instead.
5. Pick your **profile** (the same names Mod Organizer 2 shows top left).
6. Set **New game start** to **TTW on**.
7. Click **Use this modlist**, then **Play**. Mod Organizer 2 does not need to be open.

### Updating Nuclear Sunset

1. Read the changelog first, in case that update needs extra steps
   ([Nuclear Sunset's updating page](https://nuclearsunset.com/docs/main/updating)).
2. **Protect your own mods.** An update resets any changes you made to the list. In Mod Organizer 2,
   rename each mod you added so it starts with `[NoDelete]`, for example `[NoDelete] My Mod`. Back up
   your own settings and profiles too, because that prefix only protects the mod folders.
3. Close Mod Organizer 2 and the game.
4. Open Wabbajack, go to **Browse Lists**, tick **Non-featured**, search **Nuclear Sunset** and click
   **Download & Install**.
5. Pick the **same install folder and downloads folder** as before, so it only fetches what changed.
6. Check your added mods are still turned on, then play. Forever Sunset needs nothing extra.

Nuclear Sunset says updates are save safe unless the changelog says otherwise. Backing up your saves
first is still a good idea.

More options and help: [the full guide](NUCLEAR-SUNSET.md#install-and-play).

The Windows programs are not code-signed yet, so the first start may bring up SmartScreen's
**Windows protected your PC** with an unknown publisher. That is about the missing
signature, not a detection. Download only from the releases page above and, if you want to
be sure, compare the archive's checksum with `SHA256SUMS.txt` on the same release
(`Get-FileHash` in PowerShell). If they match, open the prompt's details and choose to run
the program.

NVForever never writes into the game folder. Its settings, saves and logs live in
`Documents\My Games\NVForever`. To keep them elsewhere (another drive, or out of a
OneDrive-synced Documents), use **Home folder → Change…** on the launcher's Game folder
page: it copies your settings, load order, saves and mods to the new folder (or starts
empty there) and leaves the old folder as it was.

Optional: NVIDIA DLSS upscaling on an RTX graphics card (Windows), with files downloaded
from NVIDIA: see [docs/dlss.md](docs/dlss.md).

Optional: the launcher's look, from its built-in themes to your own colours: see
[docs/launcher-themes.md](docs/launcher-themes.md).

## Mods

- **Mod Organizer 2:** add `nvforever.exe` to MO2's executables (the drop-down beside
  **Run**, then **<Edit…>**) and start it from there. It loads the plugins ticked in MO2,
  in MO2's order, and the game folder MO2 manages. See
  [docs/mod-organizer-2.md](docs/mod-organizer-2.md). `--mo2` only reads that instance.
  Started from MO2, NVForever leaves out the launcher's own mods folder.
- **Without a mod manager:** put the mod in the game's `Data` folder, then turn its plugin
  on in `Documents\My Games\NVForever\plugins.txt` with a `*` in front of its line. The
  order of the lines is the load order. NVForever keeps its own list, so the original
  game's mod list is not changed. A plugin, archive, or loose file in `Data` is still read.

The launcher's Mods page is its own manager. Mod folders live in the launcher
home's `mods` folder, not in the game folder: `Documents\My Games\NVForever\mods`
on Windows, `~/.local/share/nvforever/mods` on Linux, or under `NVFOREVER_HOME`
when it is set.

- Drop a folder or an archive on the mod list. An installer that needs a choice
  opens its own window. New plugins from that folder appear in the list.
- Drag a folder to move it. The bottom checked folder wins when two share a file.
  **Conflicts** marks a shared file green when this folder's copy is used, and red
  when a lower folder's copy wins (**Hide conflicts** turns the marks off).
- Drag plugins the same way. **Apply** writes the plugin list and the folder
  order the launcher uses. It does not link or copy files into the game folder.
  The base game and a mod installed in `Data` are still read from there. A file
  of the same name in the mods folder is the one opened.

A profile is a name you type, plus the folder order and the plugin order on the
page. The name is one folder name, not a path.

- **Save** updates the open profile. **Add profile**, or Enter in the name, stores
  the same lists under that name in `profiles` next to the mods folder, and asks
  before it replaces one that already exists. There is no save-location picker.
  **Save backup** keeps a dated copy of the mod list and the load order.
  Lowering how many are kept asks before the oldest backups are deleted.
  The mods themselves stay. **Load backup** writes that copy into a profile.
  None of these copy mod files.
  A profile folder holds:
  - `modlist.txt` — one mod a line, in Mod Organizer 2's form, so MO2 can read it.
    `+` is enabled, `-` is disabled, and a separator is `-Name_separator`.
    Right-click a row for a separator above or below it. Double-click a separator to
    rename it. The winning mod is first in the file. The page shows that mod last.
  - `locks.txt` — the locked mods, one a line (MO2's list has no lock mark).
  - `plugins.txt` — plugins that are enabled, a `*` before the name.
  - `loadorder.txt` — every plugin on the page, first loaded first.
  - `note.txt` — the note on the profile.
  - `archives.txt` — archive names stored with the profile, one a line.
- **Load** puts that profile's mod list and load order on the page. It does not
  copy a mod. Profiles are saved only in the launcher's `profiles` folder. A
  profiles folder dropped on the path line (an older instance's) can be read and
  loaded, and nothing is written into it.

**Apply** and **Load** do not write the game `Data` folder. Loose files in the
launcher's Overwrite folder become a mod from the mod list's right-click menu,
**Make mod below**. The new mod sits under that row. The game folder is not
used. Reading another program's instance with `--mo2` stays read-only.

You can still drop an archive onto the Mods page. **Quick Install** opens.
OK uses the archive as it is. Manual lists the files, and `<data>` is the
folder that becomes the mod. Nothing is copied until OK, and it is not copied
into Data. The install runs in the background with a progress bar and a **Stop**
button; the rest of the Mods page and Play wait until it ends. After an install, a copy of the archive (or of a single file installed by
itself, such as a plugin) is kept in the launcher's `downloads` folder (the **Downloads**
tab). **Saves** is a tab on the right of the Mods page.

Script extenders (xNVSE, JIP LN, JohnnyGuitar and several smaller ones) are built into the
engine: their script functions run without the plugin `.dll` files, which NVForever never
loads. A mod that needs a plugin's engine patches, or a function not built yet, may not work.

## Building from source

Needs [Rust](https://rustup.rs) and Python 3.11+.

On Apple Silicon, use a native Rust toolchain and Xcode Command Line Tools. The command
below builds the macOS executable; it uses Metal and reads the same `Data` directory as
the Windows version. You don't need to run `FalloutNV.exe`. Settings, saves and logs on
macOS go in `~/Library/Application Support/NVForever`.

```bash
cd engine
cargo run --release --bin nvforever -- --data "<path to Fallout New Vegas>/Data"
```

The launcher is a separate program, from the repository root:

```bash
cargo build --release --locked -p nvf-launcher
```

The program is `target/release/nvforever-launcher` (`nvforever-launcher.exe` on Windows).

Experimental Android source builds: [docs/android.md](docs/android.md) (device qualification pending).

More: [docs/development.md](docs/development.md) (build, test, options, tools) ·
[docs/status.md](docs/status.md) (what's built and what's left) ·
[open issues](https://github.com/LootJunkieAzza/NVForever/issues) (the work to do).

## Community

Chat, questions and playtesting: [Discord](https://discord.gg/AGVJQRSUrH).

## Bugs

[Leave a report on this GitHub](https://github.com/FadedLight/Forever-Sunset/issues), not on the original NVForever or with the Nuclear
Sunset developers. Say what happened and where. Crash logs are in
`Documents\My Games\NVForever\logs`. Never attach game files.

ReShade is not supported: it runs inside the game and can crash it. To remove it, run
ReShade's own setup program again, choose `nvforever.exe` and uninstall.

## Contributing

Pull requests are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) first: the clean-room
rules there decide what can be merged.

## Support

NVForever is free. If you'd like to support it: [ko-fi.com/lootjunkieazza](https://ko-fi.com/lootjunkieazza).
Donations buy nothing extra; you still need your own copy of the game.

## Licence

GPL-3.0-or-later; see [LICENSE](LICENSE) and [LEGAL.md](LEGAL.md#licence).
