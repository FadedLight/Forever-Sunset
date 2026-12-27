# Forever Sunset: Nuclear Sunset (FNV + TTW) on NVForever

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

This branch is NVForever upstream `v0.10.2` (2026-12-23, commit `5a3073b`; first built on
`v0.8.0`, `6cb47ad`) with local fixes that make the Nuclear Sunset modlist (Fallout: New Vegas + Tale of Two Wastelands, 251 plugins,
Mod Organizer 2) start and play. The charter in `CLAUDE.md` still holds: clean room, every claim
tagged `[documented]`, `[observed]` or `[hypothesis]`, no game data in the repository.

- Full notes for every change, with its evidence: [`docs/nuclear-sunset/LOCAL-CHANGES.md`](docs/nuclear-sunset/LOCAL-CHANGES.md)
  (numbered 1–38; the numbers below are the same).
- Problem → cause → fix → how to check, plus what was tried and taken back out:
  [`docs/nuclear-sunset/FIXES.md`](docs/nuclear-sunset/FIXES.md).
- Debug tools (Bug Log, `bughunt`): [`docs/debug-tools.md`](docs/debug-tools.md).

## Install and play

**If you don't have Nuclear Sunset installed, you are not ready to run this.** Install it first
with its own guide, [Nuclear Sunset setup instructions](https://nuclearsunset.com/docs/main/setup/)
([what Nuclear Sunset is](https://nuclearsunset.com/docs/main/intro)), and make sure it starts. It installs with Wabbajack
as a Mod Organizer 2 list.
NVForever only reads it; it never changes your game or MO2 folders.

1. **Unzip** the newest `NVForever-ns-*.zip` from this fork's [releases](https://github.com/FadedLight/Forever-Sunset/releases) to a folder of its own,
   **not** inside the game or the MO2 folder. Example: `C:\Games\Forever Sunset`.
2. **Start `Forever Sunset.exe`** (on Linux `nvforever-launcher`) and open the **GAME FOLDER** page; the first start
   opens there.
3. In step 1 of the first card, a Nuclear Sunset install it finds is filled in for you, or click **Find my modlists**.
   If it is not listed, click
   **Browse…** and pick your Nuclear Sunset folder: the one that holds `ModOrganizer.exe`
   (the folder you installed Nuclear Sunset to with Wabbajack, for example
   `D:\Modlists\NuclearSunset`).
   Which game folder? The one named `[NoDelete] Stock New Vegas` inside your Nuclear Sunset
   folder, **not your Steam folder**. You made that copy while installing Nuclear Sunset. The page
   shows its full path and says so when a Steam, GOG or Epic folder is picked instead.
4. Pick your **profile** from the list. These are Nuclear Sunset's own profile names, the
   ones MO2 shows top left, for example `D - Hikikomori NVR High`.
5. On the same page, set **New game start** to **TTW on**. This makes a new game start
   with Tale of Two Wastelands' opening instead of Doc Mitchell's. (This replaces the old
   step of editing `NVForever.ini` by hand.)
6. Click **Use this modlist**, then **Play**. MO2 does not need to be open.
7. Want shortcuts? **Add to Start menu and desktop** is in the same page's **Version** card (Windows).

The folder holds `Forever Sunset.exe`, `Read me first.txt`, `Game` (the game itself) and `Docs`.

**Without the launcher**: copy [`Play Nuclear Sunset.cmd`](tools/nuclear-sunset/Play%20Nuclear%20Sunset.cmd)
into the `Game` folder (a download of 2026.12.13 or older has it already, and it stays when you
update). Open it in Notepad and change the two
`set` lines at the top to your own folder and profile, for example:

```
set "MO2=D:\Modlists\NuclearSunset"
set "PROFILE=D - Hikikomori NVR High"
```

`MO2` is the folder that holds `ModOrganizer.exe`; `PROFILE` is the profile's name exactly as
MO2 shows it (it is also the folder name under `<MO2>\profiles\`). Save, then double-click
the `.cmd`. For a TTW start, do step 5 in the launcher once, or add this to
`Documents\My Games\NVForever\NVForever.ini` (made at the first start):

```
[General]
sCharGenQuest=001FFFF8
sIntroMovie=
```

**See what the game is doing**: since NVForever 0.9.0 the game opens without a console
window. Add `--console` to show one: `"Play Nuclear Sunset.cmd" --console`, or put
`--console` after the exe's path in a shortcut. Every run is also logged in
`Documents\My Games\NVForever\logs\`.

**The rework look** (Clarity, Local contrast, Bump detail and Depth cues, with Ambient light as
an optional extra) is off by default: Settings > Display > Anti-Aliasing and Picture >
**Whole rework look** turns the four on together and leaves Ambient light as you set it; each
has its own strength slider. **Colour grading** (Settings > Display > Colour Grading) adds your
own Saturation, Contrast, Brightness and Warmth, all neutral until you move them.

**Reporting bugs**: press **F8** in game, then **N** to write a note (Enter saves); it is kept
with where you stood in `Documents\My Games\NVForever\bug-log.jsonl`. [Leave a report on GitHub](https://github.com/FadedLight/Forever-Sunset/issues)
and attach that file and the newest log from `Documents\My Games\NVForever\logs`.

The launcher's **Update** button installs only this fork's releases
(`NVForever-ns-<date>-x86_64-pc-windows-msvc.zip`), never upstream's. Don't run an upstream
NVForever launcher from the same folder: its updater puts upstream's files there.

NVForever never writes into the game folder, the MO2 folders or `Documents\My Games\FalloutNV`.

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

## Playing through Steam (controller, Steam Input)

Add the launcher to Steam and Steam Input lets a PlayStation, Switch or other pad act as an
Xbox pad, for the launcher and for the game it starts.

1. In Steam: **Games** > **Add a Non-Steam Game to My Library** > **Browse**, pick
   `Forever Sunset.exe`, then **Add Selected Programs**.
2. In your **Library**, right-click it > **Properties** > **Controller**, and set the
   override to **Enable Steam Input**.
3. For a PlayStation pad, also turn on PlayStation support under **Steam** > **Settings** >
   **Controller**.
4. In the shortcut's controller layout, pick a **Gamepad** template. A keyboard and mouse
   layout will not drive the launcher.
5. Close **DS4Windows** while you play this way. Both at once can send every press twice.
6. Start it with **Play** from Steam, not by opening the file.

In the launcher: stick or D-pad moves, **A** chooses, **B** backs out, **LB / RB** change
page, **LT / RT** change the settings tab. **Full screen** is the button at the top right, **F11**, or
the pad's View (Share) button. The launcher ignores the pad while the game runs
or its window is not in front. Typing (the search box, folder paths) still needs a keyboard.
The **Input** list at the top picks which controller drives the launcher, or none. The mouse and
keyboard always work.
Without Steam, the launcher reads Xbox pads and anything DS4Windows presents as one.

## Linux (experimental)

Each release can carry `NVForever-ns-<date>-x86_64-unknown-linux-gnu.tar.gz`: the same programs
as the Windows zip, built by GitHub Actions from this branch (the `ns-linux` workflow), plus
`Play Nuclear Sunset.sh`. It needs glibc 2.39 or newer (the build stops if a program asks for
more). It has **not been run on Linux by the fork's owner**: the build checks only that it
links and that the glibc floor holds. NVForever reads your Nuclear Sunset folders directly
(`--mo2` and `--profile`); nothing runs under Wine or Proton, and MO2 does not need to be open.
Mod Organizer 2 itself does not run on Linux natively, so you need the installed Nuclear
Sunset folder (for example made with Wabbajack through Proton) where Linux can read it.

1. Unpack the archive to a folder of its own, not inside the game or MO2 folder.
2. Open `Play Nuclear Sunset.sh` and set `MO2` (the folder with `ModOrganizer.exe`) and
   `PROFILE` (the profile as MO2 shows it), or set them in the environment.
3. Run `./"Play Nuclear Sunset.sh"`. Add `--console` to see the log in the terminal.

Graphics use Vulkan, the usual graphics API on Linux. NVForever's own home, with `NVForever.ini`
and the `logs` folder, is `~/.local/share/nvforever` (or `$XDG_DATA_HOME/nvforever`, or the
folder in `NVFOREVER_HOME`). If it fails, send the newest log from its `logs` folder.

## Changelog

**2026-12-28, `ns-2026.12.28`**
- Everything here passed the automatic tests. What has not been checked in the game by hand says so in
  the README's status list; please report what looks wrong.
- **The folder looks like a normal app.** One program to start, `Forever Sunset.exe`; the game itself is in
  `Game`, guides and licences in `Docs`. Updating from an older version moves the old program files into the
  `update` folder, **Roll back** still works and old shortcuts keep working. The first setup shows which
  game folder is the right one, with an example path.
- **The launcher hands the screen to the game**: it brings the game to the front, steps aside while it runs,
  follows it when a loaded save starts a new run, and refuses a second game.
- **Options are easier to find.** The first page, **Overview**, has the most used rows and links to the rest;
  the tabs are sorted by what a row changes. The launcher uses the same order.
- **The launcher answers controller buttons at once.** Most presses took up to a second to show and short
  taps were lost; now they show in about a tenth of a second at most (measured with simulated presses).
- **Presets in the launcher**: Performance, Balanced, Quality and Cinematic, fitted to your card and screen.
  Your own settings are kept to go back to.
- **New graphics switches, all off by default** (Settings > Graphics): **Ground detail**, **Metal and rust**,
  **Rim light**, **Soft sun shadows**, and **ray-traced lamp shadows** under Physical lighting too. With
  Volumetric light and Physical lighting on, dust drifts through lamplight. Measured in Goodsprings at 1080p
  on an RTX 2080 Super: ground detail 0.12 ms, rim light 0.27 ms, metal and rust nothing.
- **No glow in the air around lights without a lamp** (the blobs in Megaton at night).
- **War at Hoover Dam**: a button in the launcher starts a big battle to watch, as a benchmark.
- **Pause and mute while the game is not in front**: two switches, off by default. The game keeps running
  when it is covered or minimized unless you turn them on.
- **Screens**: HDR10 output that works beside frame generation, brightness limits, and display sync choices
  for a 60 Hz TV. NVIDIA, upscaling and DirectX 12 rows are in one section (DirectX 12 stays greyed out).
- **Frame warp** (experimental; looking around shows up sooner) and **Echo from the room**: both new, both off by default.
- **Graphics memory**: more is given back on cards under 10 GB, and what the game lowers for itself is never
  saved over your settings.
- **Xbox pads**: sticks and triggers are read again on Windows. The free camera shows its keys and works
  with a controller.
- **Code Mods**: a second, third-party source is listed from the start (nothing is installed or switched on
  by itself), and a mod's key no longer quick loads your game as well.
- **Scripts**: more compiled scripts are read, and a line called on nothing fails alone instead of stopping
  its whole script. Fewer hitches: more is read off the main thread, and saves no longer collect dead script
  data.
- **Not in this build**: walk-through doors, DirectX 12, shadows inside a lamp's glow.

**Also new since `ns-2026.12.13`: NVForever v0.10.2 (synced 2026-12-24 and 25)**
- **Synced with upstream `v0.10.2`** (2,413 commits past the last sync). New from upstream, among much
  else: **Code Mods** (a launcher page and a Settings tab; none come with the game and none are on until you
  add one), a second settings view with columns (**Advanced**, F2 switches), **Texture streaming** (on by
  default: textures load small and sharpen as you come close), **Texture size**, **Adaptive quality**,
  a choice of graphics card, **Sprint mode** (Hold or Toggle), a free camera in conversations and
  subtitle rows.
- **Also in: upstream's `main` up to `91b57c519`** (about 800 more changes after `v0.10.2`). Among them:
  a perk added by a code mod is a real perk (level-up list, Pip-Boy, perk functions); the Mods page skips
  code mods with nothing to set and no longer spills over its box; text files that scripts read are found
  in Mod Organizer 2 mod folders; followers no longer go back and forth through a load door; fighters turn
  to whoever shoots at them; creatures keep to their own attacks up close; bodies settle against
  furniture; the Pip-Boy radio plays on through loading screens; vendor discounts and prices follow the
  original's order; long message boxes scroll.
- **A faster way to build the game to play** (`--profile play`): 3 to 4% less time in the shared game
  code, measured without the game running; not measured as frames per second yet.
- **Added from upstream's newer code**: FSR 3.1 frame generation beside DLSS upscaling, faster Pip-Boy
  lists, four speed-ups, and a crash fixed when a container's list went empty.
- **New Game asks about extra traits.** When a mod raises the trait limit (Nuclear Sunset's list allows
  99), you are asked before character creation: keep the character to 5, or allow the mod's number. The
  answer is kept in that character's saves. With no such mod there is no question.
- **New Game no longer goes on from an old save.** New Game Initialization saves the new game and loads
  that save in the same step; the load ran first, so a new game went on from the start save of an earlier
  day. A load now waits for the save asked for just before it.
- **Big Guns** can be a skill again, for perk mods that use it (Settings > Gameplay > Enable Big Guns
  skill, off by default; by La-Ralfiure).
- **Code Mods beside Mod Organizer 2**: the launcher's page counts the plugins of the profile you play.
- Not yet checked in game.

**2026-12-13, `ns-2026.12.13`**
- **Fight slow motion fixed.** One swing that hit two people ran the melee hit-stop script twice, and the
  second run "restored" the already-slowed speed, so the game stayed slow. Fixed and tested; waiting for a
  fight in the game.
- **Achievement pop-ups** go through your Smooth Notifications mod (every pop-up, stacked in rows) instead of
  the engine's own pop-up in the wrong place. **HUD Layout editor**: Modern Minimap is moved as one piece,
  and MAPMO's clock steps left of it when the two overlap. The clock shows the weekday again.
- **More mod scripts run.** Scripts without source text run from their compiled bytes (let, while, foreach,
  lambdas and the extender's call forms); anything still unread is named in `nvforever.log`.
- **Instant-travel doors are on by default** (NVF Features > World Interaction > Seamless doors); switch it
  off to get the loading screens back.
- **DirectX 12** is greyed out for now; Vulkan is used.
- Upstream's memory fixes; texture sharing by content (off by default, no switch yet).

**2026-12-12, `ns-2026.12.12`**
- **Up to date with NVForever's main branch** as of 2026-12-11 (about 370 more upstream commits).
- **Download it by hand once.** The launcher in `ns-2026.12.07` and older cannot find this
  repository's new address (renamed Forever Sunset), so its Update button will not fetch this
  build. Download the zip from the releases page and unpack it over your old folder; later
  updates work from the launcher again.
- **PS4 pad (DualShock 4)** is read directly on Windows: no more endless menu scrolling or
  a stuck second pad. The launcher reads it the same way.
- **Less stutter**: the sky's lookup table is rebuilt on its own thread (it froze the game
  about 80 ms every couple of seconds while the weather moved); a mod's script that looks
  up every object of one kind (Megaton's push-up markers) no longer searches the whole
  world each time (a 43 ms freeze every few seconds); a conversation menu that cannot lay
  itself out is no longer retried every frame (37 to 55 FPS while talking in the benchmark).
- **AP bar** and tick marks on two-layer meters land where the stock ones do.
- **Holstered melee weapons** no longer clip: with no holster bone named they go back under
  the skeleton's weapon parent.
- **Frame generation (DLSS-G)** is greyed out with "Not with HDR" while HDR output is on,
  and the ratio line says why frames were not generated.
- **Distant ground**: a mod's own distant ground is drawn where it ships one.
- Not yet checked in game: the AP bar, holstered melee and frame generation changes.

**2026-12-07, `ns-2026.12.07`**
- **Up to date with NVForever's main branch** as of 2026-12-07 (about 1,200 upstream commits,
  including everything in its v0.9.2).
- **One download for everyone**: it plays the regular game as well as a Mod Organizer 2 list.
  `START-HERE.txt` says which steps are yours, and the launcher says "Nuclear Sunset" only
  while that list is the one picked.
- **Settings**: Ambient light is marked "(optional)", and **Whole rework look** no longer
  counts or sets it: it turns Clarity, Local contrast, Bump detail and Depth cues on or off
  and shows On while those four are on, so Ambient light stays as you set it.
- **Colour Grading** (Settings > Display): your own **Saturation**, **Contrast**,
  **Brightness** and **Warmth** sliders, each neutral at its middle (so a fresh install
  changes nothing), applied last so the glow is graded with the picture. Not in the original.
  Not yet checked in game.
- **Rain effects**: the lens rain and Wet World only ran for weathers with a precipitation
  model, and none of the game's weathers has one, so they never showed. They now follow the
  weather's Rainy flag. No 3D falling drops yet. Not yet checked in game.

**2026-12-05, `ns-2026.12.05`** (full notes on the release page)
- **Controller**: tap L3 sprints and keeps sprinting until forward is released, you crouch,
  attack or tap again; hold L3 for 0.15 s to crouch (Hold times now start at 0.15 s). Prone is not built.
- **Tiled settings page**, **faster start** (one listing per MO2 mod folder), **no bloom halos**
  in Megaton (ratio capped at x1.5), **EquipMe and switched-off function scripts fixed**,
  **Yes/No prompt labels**, synced with upstream v0.9.1 and 163 more commits.

**Also in 2026-12-05 (written 2026-12-04)**
- **Launcher**: NV Forever - Nuclear Sunset; settings as tiles with search and an Audio tab;
  Find my modlists; full screen with a controller dashboard and themes; modded or New Vegas
  test room.
- **Test room**: wall buttons for skills and health, a health item dropper, a holotape from
  Debug options, boards behind the guns.
- **Distance sound** (Audio, off by default): far sounds arrive late and duller.
- **The grey Capital Wasteland is gone.** Megaton's weather region (Desert Natural Weathers)
  lists only the "Megaton destroyed" weather; the engine kept following it while that weather
  was switched off, so a save's weather (Point Lookout's lighthouse fog) never changed. A region
  with nothing available now hands over to the climate.
- **Far hills no longer flicker in and out of the height fog as you turn the camera**; the
  fog tells sky from land by true distance.
- **Random keys no longer make you lean** (True Leaning's unset keys were read as "any key";
  the same fix stops mods like BATH firing their hotkeys on every key).
- **Hardcore and the difficulty lock can be turned off and stay off**: a skip list,
  `script-runner-skip.txt` next to NVForever.ini, names Script Runner files NVForever does
  not run. A script that leaves saving disabled, or the Pip-Boy locked for over a minute
  outside a scene, no longer blocks you for good.
- **NPCs fix themselves when stuck** (way planned again, then their package chosen again),
  follow a target that moves, and give up on one that is gone or dead.
- **Outdoor Fog Distance has an "Off" end.**
- **Buying from a merchant no longer counts as theft**, and scripted mines can be disarmed
  (from Sofia Mironenko's fork).
- **Distant-terrain cache** now notices plugin changes under MO2 (one rebuild on first start).
- **Upscaler shimmer**: `NVF_UPSCALER_MIP_BIAS_OFFSET` (the Play shortcut sets 1) softens the
  upscalers' texture sharpening that made distant leaves flicker.
- **New console command `testroom`**: lays out the load order's items in rows where you stand
  (`testroom weapons 2`, `testroom find grenade`, `testroom clear`).
- Synced with upstream NVForever (v0.9.1 and 316 commits).
- Known issues: a PlayStation pad works best through Steam Input; the
  character-preset prompt's Yes/No buttons draw black; the Capital Wasteland tint is weak with
  Neutral Weathers.

**2026-12-03, second build** (`ns-2026.12.03.2`; testers' reports from the first)
- **No more Dead Money, Honest Hearts, Big MT or Lonesome Road weather in the Mojave** (nor
  the Pitt's or Anchorage's in the Capital Wasteland). Desert Natural Weathers resets its DLC
  weathers itself, but the engine gave its script a wrong climate ID, so it skipped the reset.
  The same fix corrects record IDs every mod reads through script functions.
- **The seam across the sky after 15 minutes is gone**: a weather's whole-sky picture no longer
  scrolls like a cloud layer under Cloud Upgrade.
- **Realtime Pip-Boy Map** (key **F**) raises the map, lowers it again and gives the controls
  back; before, the Pip-Boy stayed up and Tab did nothing until a reload.
- **Keybinder's "same keybind to multiple vanilla controls" box** no longer shows at every
  start (there was no duplicate; the engine erred on an empty list).
- **No wait after the loading screen**: a save's mods' load scripts now run behind it.
- **Lucky 38**: the tower no longer shows its day and night models on top of each other.
- **Tumbleweeds** stuck against something are no longer pushed by the wind, and their spin
  dies down.
- **Launcher**: build `2026.12.03.2`.

**2026-12-02** (upstream `v0.9.0` merged; the full list is under "Bug fix list" below)
- Synced with upstream **v0.9.0** (84 commits, no conflicts); this fork's `main` matches
  upstream's exactly.
- **Rivers and lakes no longer look milky gray** (the Potomac under Arefu's bridge): the
  water's mirror drew the sky but no land since a depth prepass was added to it.
- **Fewer stutters**: people's outfit textures and a cell's ground textures are read ahead on
  worker threads; route searches are faster.
- **The rest of the owner's ReShade look built in**: Ambient light, Clarity 2 and Depth cues,
  each a switch with a strength slider, and **Whole rework look** turns all six look passes
  on or off together. Strength sliders for Bloom, Sharpening, Clarity, Local contrast and Bump
  detail, and a tune file (`nvforever-tune.ini`) that changes them while the game runs.
- **Bloom on lamps fixed**: bright lights no longer bloom many times too strongly or show a
  grid round them with HDR output.
- **Launcher**: build `2026.12.03` (release `ns-2026.12.03`); its Update button still installs only this fork's releases.
- **Debug tools**: the sweep (the game flies itself round an area and checks each spot), live
  shader reload in developer builds, and where the scripts' time goes (`NVF_PLAY_TEST_SCRIPT_TIMES`).

**2026-12-01** (upstream sync; see "Sync with upstream, 2026-12-01" below)
- Synced with upstream `main` again: 771 commits since 2026-11-28 (two merges, nothing
  rewritten). New from upstream among them: screen-space bounce light (SSGI), better ambient
  occlusion, Physical lighting fixes, a Steam Deck preset, AMD FSR SDK downloads, a world
  decal limit row, original-save import on Load Game, `.nvse` co-save import, Co-op fixes,
  aiming down the sights reworked, and many quest, script and AI fixes.
- **Sneaking on a controller no longer sticks**: DisableControl now holds the control back
  on the gamepad too, so Enhanced Movement's sneak toggle isn't undone by the button.
- **Bigger caches on bigger cards**: with more than 8 GB of video memory and 16 GB of RAM
  the model and texture caches grow with the card (up to 4x). New row **Graphics memory**
  (Auto, 4 to 16 GB) caps it; never above what the driver offers.
- **Lake Mead's underwater fog is teal again, not black**: NS Weather zeroes the lake's water
  colours; an all-black water colour now falls back to the earlier definition's.
- **The "Almost Makes You Wish For A Nuclear Sunset" look as built-in rows**: Clarity, Local
  contrast and Bump detail (Settings > Display).
- **More NVR effects**: Bloom Legacy's grade, rain on the lens while it rains, and Wet World
  (what faces up gets darker and glossier in rain). Cartographer's area presets now sit over
  NVR's own file, so a section a preset leaves out keeps NVR's setting.
- UIO menu lines that aim inside a menu's templates now apply; viewer screenshots after long
  waits are taken; FNV Mod Limit Fix shows as installed (the engine has no open-file cap).
- **Launcher**: build `2026.12.01`. Its Update button still installs only this fork's
  releases; upstream's updater changes (case-only renames) are in.

**2026-11-27** (upstream sync; see "Sync with upstream, 2026-11-27" below)
- Synced with upstream `main` (577 commits, merged, nothing rewritten). New from upstream
  among them: Co-op and Photo Mode in the pause menu, the game giving graphics memory back
  when it runs short, faster terrain, many script and quest fixes.
- **The launcher no longer swaps itself for upstream's.** Upstream's launcher updates from
  upstream's releases: on 2026-11-25 its Update button replaced this fork's launcher in a
  release folder with upstream's, which has no Mod Organizer 2 card (the MO2 settings stayed
  in `NVForever.ini`, only unread). This fork's launcher now reads only this fork's
  releases for its update check and Home page news, calls itself "Nuclear Sunset" in its
  title bar, and numbers itself by the fork's build (`2026.11.27`), so an update can only
  bring this fork's next build.

**2026-11-25** (after the upstream sync; notes 39–44 in
[LOCAL-CHANGES.md](docs/nuclear-sunset/LOCAL-CHANGES.md))
- A new game reaches the world in about 6 s instead of 98 s, and the new-game scripts take
  about 5 s instead of 2.5 min: file questions go through the MO2 index (39).
- Start-up boxes gone: "Outdated xNVSE plugins" (40), "B42 Inertia missing requirement"
  (41), "enable JohnnyGuitar patches: JIP Fixes" (42), "problem compiling
  ScaledRecurringChallenges.gek" (43), TTW "falloutcustom.ini misconfigured" (44).
- Engine tests (6,106) and clippy on both workspaces pass on Windows.
- Trees in Honest Hearts (Zion) no longer draw white, and one loading screen shows: DDS
  textures with an extra alpha flag beside DXT1/DXT5 are read (45).
- No more hard straight lines where ground textures meet with **Terrain anti-tiling** on
  (46), and the Goodsprings parking-lot road's collision is back in place (47): two of our
  first-pass fixes that the upstream merge had dropped.
- NVR's **Water Lens**: water drops on the screen for a few seconds after you surface (48).
- **Launcher**: a Mod Organizer 2 card on the Game folder page (find or browse to the
  instance, choose the profile, Save; Play starts through it), and the Mods page shows that
  profile's mods and plugins.
- NVR's look now follows **Cartographer's preset per area** (Capital Wasteland → DCWorld,
  the Pitt, Dead Money, Point Lookout, the Strip…) instead of one look everywhere (49).

## Bug fix list

Status words as in the release notes below: **verified** = seen working in a game run (log line,
screenshot or measurement named here); **built** = compiles and its tests pass in the fork's CI,
not yet seen in a run. Numbers 1-49 are the notes in
[LOCAL-CHANGES.md](docs/nuclear-sunset/LOCAL-CHANGES.md); the rest are listed with their commit.

### Fixed (this fork)

| What | Commit | Status |
|---|---|---|
| Synced with upstream v0.9.0; fork `main` identical to upstream | `186cc9f` | **verified**: fork CI all six jobs green on `0ec2f00` |
| Rivers and lakes milky gray: the water mirror drew the sky without the land (depth prepass) | `3dcca4a` | **verified**: Arefu river, release build, full screen 1080p |
| Stutter: people's alternate outfit texture sets read on the main thread (up to 150 ms) | `70a438a` | **verified**: worst texture read in an Arefu fly-through 988 → 91 ms |
| Stutter: ground textures read when a cell is drawn (frames up to 64 ms) | `70a438a` | **verified**: cell loading on the main thread 1.3-4.3 s → 0.3 s a run; terrain texture frames under 5 ms |
| Stutter: route searches of 2,000-3,500 units expanded 60,000-340,000 triangles | `70a438a` | **verified**: search time in long frames halved (1,964 → 969 ms a run) |
| Route searches: a fast hasher for the search's per-triangle maps | `b530ca8` | built |
| Benchmark settings test failed on the fork's memory rows (CI "engine" red) | `0ec2f00` | **verified**: CI green |
| Developer shader reload looked at the disk on the main thread (frames of ~33 ms) | `0ec2f00` | **verified**: Megaton slowest frame 33 → 19 ms with it off |
| Bloom many times too strong round lamps, grid pattern with HDR output | `a0100c6` | **verified**: Megaton string lights |
| Look: Ambient light, Clarity 2, Depth cues, Whole rework look switch | `1b1811b` | **verified**: Arefu and Megaton photos off/on, +0.5 ms GPU |
| Look: strength sliders for five post passes, live tune file | `020f892` | built (sliders not yet photographed at 0/100/200 %) |
| Upstream #5274 VCG00 start hour, #5265 message box over the Pip-Boy, #5266 NPC furniture position | `0dccb40` | built, not seen in a run |
| Bug hunter: a static resting on another drawn model is not called floating | `f8657b4` | built |
| Sweep tool and script timing (debug tools) | `c807769`, `b530ca8` | **verified** (used for the measurements above) |
| DLC weathers in the Mojave and Capital Wasteland: script record fields read FormIDs file-local, so DNW's handler saw a wrong climate and never reset its DLC weather globals | `f24e824` | **verified**: Goodsprings and Capital Wasteland logs, only the area's weathers roll after the reset |
| Sky seam after ~15 min: ONAM-0 panorama cloud layers scrolled under CloudUpgrade.ini | `f24e824` | **verified**: 18-minute Goodsprings run under FalloutWeather8, layer speeds 0 |
| Realtime Pip-Boy Map stuck up: a play-once clip's time ran past its end | `f24e824` | **verified**: F raises and lowers the map, controls back, Tab opens the Pip-Boy |
| Keybinder duplicate-controls box at every start: Ar_Find in ar_Null erred | `f24e824` | **verified**: no box in the runs since |
| DNW's reset rolled ~40 weathers in one frame | `16c9b9d` | **verified**: one roll in the log |
| Wait after the loading screen: a save's load scripts ran after it | `f2728cb` | **verified**: they finish under the screen; longest frame after it 0.25 s |
| Lucky 38 day and night tower imposters drawn together: imposters' scripts never ran | `ed71ccb` | **verified**: log shows each hidden at its time of day |
| Tumbleweeds spinning in place | `3d9a823` | built (none got stuck in the test run) |
| New Game went on from an old save: a load asked for in the same script step as its save ran first and read the file left from an earlier day | `1f2d6e8` | built |
| A mod's raised trait limit let a new character take every trait: New Game asks first, the answer is kept in the character's saves | `4694242` | built |
| Crash when a container or barter list went empty under the pointer (upstream #9597) | `ad32823` | built |
| Everything before 2026-12-02 | notes 1-49 | see the release notes below and the changelog above |

### Still to do

Measured 2026-12-02/03 on an RTX 4060 Ti and Ryzen 7 5800XT, full screen 1920x1080, Fallout 3
saves, frame generation off.

**Frame rate and stutters**
- **Megaton is limited by the main thread** (about 77 % busy; 13 ms frames, GPU only 35-49 %
  busy): scripts take about 28 % of it in a conversation and 13 % walking about; physics 7 %.
- **Arefu is limited by the GPU** (16-17 ms; opaque pass 6 ms, depth prepass 3, volumetric
  trace 3, the water mirror's clouds 2.2 ms).
- Route searches still reach 140-175 ms when a goal is unreachable or very far (the search runs
  to its 400,000-triangle limit), several times a run.
- Freezes of 1.5-4.8 s right after a load or a fast fly-in that no game code accounts for
  (likely shaders being prepared); the start menu's 60 MenuMode frames run in one frame after
  the loading screen.
- Textures still read on the main thread: actor parts not prepared ahead, particle systems,
  shot effects, decals, distant trees, grass models.
- A conversation's first frame costs about 50 ms (the dialogue menu is built and the
  depth-of-field shader prepared then); prepare both behind the loading screen.
- Use spare video memory (memory_budget.rs): keep assets until the 85 % pressure check on cards
  with room, and read further ahead.
- A new `nvf score` baseline (last one 65.3 %, 2026-11-25, stale).

**Picture**
- **Far mountains flat orange/white**: the haze over far land saturates; Outdoor Fog Distance
  x4 and Volumetric light off do not cure it (Arefu, looking west). Parked 2026-12-03.
- Field of view showed 95° in some Goodsprings runs against 75° elsewhere; not explained.
- Testers: blood spray too bright at night, truck metal too bright at night, Goodsprings
  windmills too bright from a distance; not reproduced yet (screenshots asked for).
- The FPS counter covers the clock mod's text; an "HP: 0/100" label shows over rocks under the
  crosshair.
- NVR ImageAdjust and Tonemapping are held back (their values only make sense with NVR's own
  formula, which the clean-room rule keeps us from reading); NVR rain particles, Vanilla Plus AO
  settings and the FalloutPrefs view distances are not ported.
- Cartographer presets: bloom, sharpening, height fog, Cinema and Water Lens are used; their
  other effects are not.
- Prebaked ray-traced lighting (ambient occlusion and bounce light) for 8 GB cards: not started.

**Gameplay, scripts and collision**
- Check in game: upstream #5274, #5265 and #5266 (built only); the five strength sliders at
  0, 100 and 200 %.
- Collision: about 170 RockCanyon12/19 rocks without collision at Arefu come from the modlist's
  meshes (Optimization Patch 03); "a Goodsprings building with no collision" needs the exact
  building; the 11 small overlaps and 4 floating items the Goodsprings hunt lists; about 100
  sweep findings at Arefu not yet sorted.
- Scripts/AI: `script stubs` must stay at 0 unhandled after each merge; 17 condition uses of 6
  unnamed condition functions remain; Functional Post Game Ending's "overwritten" notice (a
  load-order question).
- More than 255 plugins: upstream #1758 (64-bit form IDs) is on its owner's "do not start"
  hold; Nuclear Sunset loads 251 of 255. FNV Mod Limit Fix shows as installed.
- Fallout 3 / TTW run-through (start, Vault 101, Megaton, travel between the wastelands).
- Blocked: the prone torso stretch needs a save where the player is prone; other modlists'
  start popups (The Frontier, STARS, MAPMO) need the tester's files.
- CI: the licence/advisory job turns red on its own when a library gets a new security notice
  or is pulled; it clears when the next upstream sync bumps the library.

**Modlist bugs, not ours** (left as they are)
- NS.esm's D.C. NPCs quest script (SCPT 0x79007E28 here) has `if GetStage <quest> 225 GetStage
  <quest> 250 ||` (no `==`), which leaves three values on the stack, so NVForever stops it there
  every 5 s as the original does [observed by upstream: observer-checks.md check 32]. The fix
  belongs in NS.esm.
- Hymn of The New West.esp's start script (SCPT 0xB402E563 here) asks Old World Blues for a
  FormID it does not have (`116A6`), then calls `SetBaseForm` on the null: the "setbaseform
  called on no reference" warnings [hypothesis: no such record].

## Sync with upstream, 2026-12-24

Upstream's release `v0.10.2` (`5a3073b`, 2026-12-23; 1,522 changes since the last sync, 2,413
commits with its merges) was merged in one merge commit, no history rewritten. 74 files had
conflicts and were settled by hand. The rule: this fork's features stay, and where upstream now
does the same job its code is the one kept.

| Part | Settled as |
|---|---|
| Extended scripts (`fnv-script` decoder) | upstream reads `Begin Function` and extended bytecode itself now, so our own reader of the parameters is gone; our rule that runs a script from its source when its bytecode lost the extended parts stays |
| Scopes | the "3D scopes (test)" row is gone, because upstream took it out (#7806); `--scope-3d` on the command line still turns them on |
| Textures | our texture size cap works on upstream's new **texture streaming**, which is on by default: a texture can sharpen as you come closer |
| Sun shafts and Wet World | our shader lines moved to upstream's new `engine/vendor/bevy_pbr/src/render/pbr_functions.wesl` |
| Settings page | our tiles in the Simple view; upstream's new Advanced view keeps its columns |
| Sprint | upstream's Hold/Toggle choice, with our tap on L3 beside it |
| Launcher | upstream's new pages (Code Mods too); its downloads, news and updates still come only from this fork, and there are no nightlies |
| Translations (de, es, fr, it, ru, zh) | both sides' lines |
| Code Mods test files (`.wasm`) | upstream's, byte for byte |

Taken early from upstream's `main`, after `v0.10.2`: FSR 3.1 frame generation beside DLSS,
faster Pip-Boy lists (`84f6f8b`), four speed-ups (#9339) and a crash with an empty container
list (#9597). Added: Big Guns (PR 2 of this repository, by La-Ralfiure), off by default.

How it was checked: every hand-settled file was read again against both sides, and two scripts
compared about 4,700 changed files line by line for lines either side had lost. They found one,
now put back: opening another settings tab lets go of the slider being changed. Every test either
side had is still there. Tests that changed, and why: the settings page lists, counts and line numbers (the
new upstream rows and ours), the packing size of the sun shafts' data (208 bytes), the launcher's
address tests (this fork's addresses only), calls whose arguments upstream changed, the shader
text's check values (our glow limit on ordinary lit shapes; with upstream's two files in place
its own values came out), and the three graphics rows only this fork has. Eight more upstream
tests failed on Windows only, or on a rare random number, and were put right as upstream did
later: `vortex_deploy` (3), the Code Mods package and test file lists, two shader text searches
(line ends), the DLSS log lines and the terrain ray at a cell's very edge.

Results on Windows, 2026-12-24: shared crates 7,323 tests, game (`nvf-play`) 4,974, engine
program (`nvforever`) 5,683, the other engine tests 1,280; none fail. Clippy is clean on both
workspaces. Not checked here: Linux, cargo-deny, and playing it.

Scripts on the Nuclear Sunset list ("E - Hikikomori NVR Balanced"): 3,489 units run from their
source, 3,586 before. The 97 others run from the mod's own bytes, as in the original game: 95
of them are the same as their source step by step, one differs in a variable's label only, and
one has source that does not compile.

## Sync with upstream, 2026-12-01

Upstream `main` (`5e96104`) was merged in two steps: `eff93b6` (349 commits, merged
2026-11-29, committed 2026-12-01) and then the 422 after it. Conflicts, all settled by keeping
both sides: the graphics plugin list (upstream's new SSGI pass beside this fork's NVR look,
height fog and Cinema passes), the Detail and Distance row order (upstream's `decal-limit`
beside this fork's `texture-size-limit` and `gpu-memory`), fnv-phys `World` (upstream's
`place_ref_body` for Co-op beside the bug hunter's `ref_boxes`), the gamepad control check
(upstream's hold/double-tap resolver after the DisableControl block) and the engine settings
switch count. The fork's lines against upstream were compared file by file before and after
the merge: the same 58 files, the same line counts, so nothing was dropped. The launcher's
update, news and GitHub addresses still all point at this fork.

## Sync with upstream, 2026-11-27

Upstream `main` (`2b7e51a`, 577 commits past the last sync) was merged in (merge commit, no
history rewritten). Upstream had taken several of this fork's fixes in its own form, so
those conflicts were settled in **upstream's code**: the painted-opacity-alone terrain and
mesh blend (#3789; our note 46), Engine Optimizations / HighResLocalMaps versions and the
Scaled Recurring Challenges `IsFormValid` fix (#4491; notes 40, 43), the HUD mod-text widths
(#4493), the Pip-Boy short clip (#4492) and top-level Data files outside the MO2 index.
**Kept from this fork**: yUI reported at 140 (Quick Select), the Mod List and Bug Log pause
entries beside upstream's Co-op and Photo Mode, the No Invisible Walls and Outdoor Fog
Distance rows, the collision view, and the texture size cap beside upstream's new memory
shedding. Both sides had added `loose_paths_under` (fnv-vfs) and `NEW_GAME_FILES_WAIT`
(nvf-play); one copy each was kept. The launcher's MO2 profile list now goes through
upstream's reworked `Layout::open`. Every fork line outside the conflicted files was checked
to be still in the merged tree (the lesson of the 2026-11-25 merge).

## Sync with upstream, 2026-11-25

Upstream `main` (`bd0c8f4`, 2,475 commits past `v0.8.0`) was merged into this branch (a merge
commit, no history rewritten). Upstream had meanwhile fixed several of the issues reported
from here in its own way; where its fix covers ours, **upstream's code was kept and ours
dropped**:

| # | Ours | Now |
|---|---|---|
| 11 | NIF size-table retry in `fnv-nif/src/file.rs` | upstream's same fallback (`size_table_ignored`) |
| 12 | Megaton railing ×7 (#3110) | upstream's identical fix in `fnv-collide/src/nif.rs` |
| 16 | stale TAA view (#2955) | upstream's `drop_stale` in `taa.rs` |
| 17 | SpeechChallengeFailure offered (#3024) | upstream's `player_links` filter in `dialogue.rs` |
| 18, 21 | karma and caps sounds (#3095) | upstream's `sound_by_edid` and `ItemAddedSound` |
| 19 | gilrs second-controller crash (#3097) | upstream's vendored `engine/vendor/gilrs` (same patch, skips to the next event) |
| 20 | interior fog 0..0 (#3038) | upstream's `interior_fog_active` in `sky.rs` |
| 22 | level-up held by searchers (#3030) | upstream's `after_combat::drawn_hunters` in `xp_meter.rs` (it replaces our loaded-cell filter in `experience.rs`, removed in the v0.10.2 sync) |
| 24 | `GetCellFlag` on a worldspace (#3757) | upstream's CELL-only check in `nvse_gaps.rs` |
| 26 | our "Distant tree distance" slider (percent) | upstream's "Tree distance" row (game units, #3016) |

Kept and merged into upstream's new code: MO2 merged-file listings (`mod_files.rs` `list` next to
upstream's `read_roots`/directory-link walk), yUI 140 next to upstream's Improved Console, the
texture size cap (now also on BC4/BC7, after upstream's `colour_shape_ok`), the terrain
layer-alpha fix (also on the new parallax path), Outdoor Fog Distance (now
`sky.rs` `apply_cell_fog_spread`), No Invisible Walls, the Pip-Boy short-clip fix (inside
upstream's `set_pipboy_layer`), the Mod List/Bug Log hold, `bughunt`, F8 Bug Log and the NVR
look. One lane moved: the emissive hold for ordinary lit emitters (#9) is now
`emissive_rule.y` on lit shapes, because upstream uses `.w` as the authored-material mark.

Checked in the cloud: `cargo check --all-targets` of both workspaces, and the tests of the
root crates this merge touched (fnv-game, fnv-nif, fnv-collide, fnv-vfs, fnv-script,
nvf-settings-layout, fnv-phys), all passing. The engine's own tests were cut short by the cloud
machine's memory; a first run had 6 of about 6,000 failing, two of them fixed since (below).
**Still to do on the PC: the engine tests, clippy, and a game run on the Nuclear Sunset install**
(smoke test, Goodsprings and Megaton bug hunt).

## Release notes

Status words: **verified** = seen working in a game run (log line or screenshot named in the
notes); **built** = compiles and its unit tests pass, not yet seen in a run.

### Collision and the bug hunter

| # | Problem | Cause | Fix (files) | Testing |
|---|---|---|---|---|
| 36 | Parking-lot road (Goodsprings `SCOLParkingLotChunk03bSandy`) had collision 3,922 units long and 1,542 off-centre | a `bhkRigidBodyT` offset was multiplied by its node's scale as well as Havok's ×7; Nuclear Sunset's SCOL meshes have scaled nodes | `crates/fnv-collide/src/nif.rs` `to_object`; `docs/spec-notes/collision.md` | fnv-collide tests pass; bug hunt Goodsprings misaligned/too-big 1 → 0, Megaton floating 4 → 0 (**verified**) |
| 37 | Bug hunter said items on the gas-station roof floated 325 units up | its ray started 1 unit over the item's bottom, under a roof the item is set into | `engine/nvf-play/src/bug_hunt.rs` `rest_gap` | `bug_hunt` tests 8 pass; Goodsprings floating 13 → 4, the roof items clear (**verified**) |
| 31 | No tool to find collision and clipping problems | — | console `bughunt` (`engine/nvf-play/src/bug_hunt.rs`, `console.rs`, `crates/fnv-phys/src/world.rs` `ref_boxes`), `docs/debug-tools.md` | **verified** in Goodsprings and Megaton |
| 12 | Invisible wall across TTW Megaton's walkway (upstream #3110) | `bhkNiTriStripsShape` vertices are game units but were scaled ×7 | `crates/fnv-collide/src/nif.rs` `strips` | collision view before/after (**verified** visually) |
| 15 | Option to walk through invisible walls | — | tweak "No Invisible Walls" (`tweaks.rs`, `fnv-phys/src/layers.rs`) | built |

### Starting the modlist, scripts and UI

| # | Problem | Cause | Fix (files) | Testing |
|---|---|---|---|---|
| 39 | New game took 98 s to the world, then ~2.5 min more for the new-game scripts (after the upstream sync) | upstream's Script Runner files ran FileExists, INI and folder reads that walked all 1,665 MO2 mod folders on disk | `fnv-game/src/mod_files.rs` `Roots::hosted_from`/`disk_roots`, `fnv-vfs` sorted loose listing, `nvf-play/src/script_input.rs` | crate tests; new game 6.2 s to the world (**verified**, log named in note 39) |
| 40 | "Outdated xNVSE plugins detected!" box | Engine Optimizations / HighResLocalMaps reported absent | `fnv-script/src/vm/jip.rs` `PLUGINS` | box gone (**verified**) |
| 41 | "B42 Inertia missing requirement" box | its check ran before the player's first-person model existed | `nvf-play/src/script.rs`, `fnv-game/src/nif_blocks.rs` | box gone after new game and load (**verified**) |
| 42 | "Please enable JohnnyGuitar patches: JIP Fixes" box | JohnnyGuitar.ini read from stock Data, not the MO2 merge | `fnv-game/src/nvse_jg7.rs` | box gone (**verified**) |
| 43 | "Problem compiling ScaledRecurringChallenges.gek" box | IsFormValid said no to CompileScript's result | `fnv-game/src/game.rs` `form_sig` | box gone (**verified**) |
| 44 | TTW "falloutcustom.ini misconfigured" box | the MO2 profile's FalloutCustom.ini was not read | `fnv-install/src/mo2.rs` `PROFILE_INIS` | box gone (**verified**) |
| 1 | Black HUD/Pip-Boy; start-up error box | mod INI/config files exist only inside the MO2 merge | `crates/fnv-game/src/mod_files.rs`, `crates/fnv-vfs`, `nvf-play/src/script_input.rs` | test `mo2_mod_files.rs`; log `script switches: colour 1 130 232 112` (**verified**) |
| 2 | JIP Companions C&C scripts failed | `RemoveFac` is an accepted alias of RemoveFromFaction | `schemas/script/functions.json` | `fnvtool ext report` |
| 3 | "Download the latest yUI" box, game stuck in menu state | yUI reported absent | `crates/fnv-script/src/vm/jip.rs` | **verified** (no box) |
| 5, 6 | Plugins without FalloutNV.esm as master; `Quest.var` reads compiled to 0 | form resolution / stale source | `fnv-script/src/compile/env.rs`, `gen.rs` | `ext report` unknown names 17 → 8 |
| 7 | Gray world, red "!" models; 67 archives not mounted | archives named `<plugin> <anything>.bsa` were not claimed | `crates/fnv-vfs/src/lib.rs`, `engine/nvforever/src/main.rs` | fnv-vfs tests; viewer `models … (failed 0)` (**verified**) |
| 8, 29, 30 | In-game Mod List and Bug Log (F8); panels closed at once | — / `hold_player` closed unknown menus | `mod_list.rs`, `bug_log.rs`, `pause.rs`, `script.rs` | Bug Log **verified**; Mod List built |
| 11 | `cherrybomb01.nif` drawn as the error marker | wrong block-size table in the mesh | `crates/fnv-nif/src/file.rs` `split_by_decoding` | `fnvtool nif decode` reads all blocks |
| 17 | TTW dialogue offered "SpeechChallengeFailure" (upstream #3024) | Link From made it a choice | `crates/fnv-game/src/dialogue.rs` | integration tests; not seen in a run |
| 18, 21 | No karma / caps sounds (upstream #3095) | SOUN not in the EDID index; script-given items had no sound | `nvf-play/src/crime.rs`, `script_events.rs`, `script.rs`, `world_sounds.rs` | log lines (**verified**) |
| 22 | "LEVEL UP" but no menu (upstream #3030) | searchers in unloaded cells held it forever | `crates/fnv-game/src/experience.rs`, `nvf-play/src/xp_meter.rs` | tests; not seen in a run |
| 23 | TTW Birch never comes to the Oasis gate (upstream #3052) | persistent actors behind a load door into another worldspace got no AI | `engine/nvforever/src/residents.rs` | **verified** (Birch arrived, 300 s run) |
| 24 | Weather mod loop, snow never starts | `GetCellFlag` on a worldspace read WRLD data | `crates/fnv-game/src/nvse_gaps.rs` | **verified** (2 moves instead of thousands) |
| 32 | Pip-Boy off screen | NS's short `pipboy.kf` held past its end | `engine/nvforever/src/player_body.rs` | screenshots 1600×900 and 4K (**verified**) |
| 34 | HUD clock/date cut off | mod HUD texts had width 0 | `crates/fnv-game/src/ui_hud.rs`, `nvf-play/src/tiles/draw.rs` | screenshot (**verified**) |

### Rendering, performance and settings

| # | Problem | Cause | Fix (files) | Testing |
|---|---|---|---|---|
| 4 | 3–7 FPS, gray textures at 4K on 8 GB | NS textures over the GPU budget | texture size cap (`nvf-assets/src/texture.rs`, `nvforever/src/memory_budget.rs`) | GPU peak ~1.1 GB in the start cave (**verified**) |
| 9 | Puddles glowing neon | emissive added on top in HDR | `nvf-assets/src/nif_spawn.rs`, `nif_material.wesl` | **verified** on one pool |
| 13 | NPCs tip over when turning (upstream #2859) | tipped root in turn clips | `nvf-assets/src/anim_play.rs` | built, not proven |
| 14, 26 | Too much fog; more settings | — | tweaks and settings rows (`tweaks.rs`, `sky.rs`, `settings*.rs`, `nvf-settings-layout`, `docs/settings-reference.md`) | tests pass |
| 16 | Ghost image after switching to FSR/DLSS (upstream #2955) | TAA view kept | `nvforever/src/taa.rs` | built |
| 19 | Crash with a second controller (upstream #3097) | gilrs index out of bounds | vendored `engine/vendor/gilrs` + `[patch.crates-io]` | built |
| 20 | Grandma Sparkle's Shack black (upstream #3038) | fog range 0..0 meant full fog | `nvforever/src/sky.rs` | screenshot (**verified**) |
| 27 | Area queue support | — | `nvforever/src/lod.rs` log line | used by the queue tools |
| 28 | Terrain seam lines | landscape layers multiplied by texture alpha (NS DXT5 textures carry other data there) | `nvforever/src/terrain.wesl`, `nvf-assets/src/nif_surface_bindings.wesl` | top-down screenshots (**verified**) |
| 33, 35, 38 | Nuclear Sunset's NVR look (bloom, sharpening, volumetric fog, Cinema) | NVR's D3D9 shaders cannot run here | own code reading NVR's settings: `nvr_look.rs`, `height_fog.rs/.wesl`, `cinema.rs/.wesl`, `graphics.rs`, `post.rs` | log lines and screenshots; see notes 33/35/38 |
| — | Balls of light in the air in Megaton at night | Megaton Lighting Overhaul's script places 116 lights without a lamp; Volumetric light drew a glow around each | such lights still light the walls and get no glow in the air (`lights.rs`, `medium_air_local.rs`) | count matches a play log; the picture not looked at yet |
| — | The launcher stays over the game, uses a processor core, and can start a second game after a save is loaded | nothing handed the screen over; a window title sent every frame; a loaded save goes on in a new process | `nvf-launcher/src/front.rs`, `watch.rs`, `app.rs`, `nvforever/src/handoff.rs`, `handoff/cover.rs` | trials with real windows; not yet with the game |
| — | A stray controller press in the launcher opens the free camera, which looks like a frozen game | the free camera and the test rooms stood beside Play on the controller screen | moved to Extras, Test scenes: `nvf-launcher/src/app/dash.rs` | launcher tests; not yet with a controller |
| — | The free camera itself says nothing and ignores a controller, so it looks frozen | its keys stood only in the last line of the small developer text, which can be off | the keys on the screen until the camera has moved, controller sticks and triggers, Start quits: `nvforever/src/fly.rs` | unit tests; not yet looked at in the game |

## Building

```
cd engine
cargo build --release -p nvforever
```

Run with the modlist: `nvforever --data "<Stock New Vegas>\Data" --mo2 "<MO2 instance>" --profile "<profile>"`
(plus the release's `--esm-schema`/`--nif-schema` folders). NVForever never writes into the
game folder or `Documents\My Games\FalloutNV`.

The Windows zip is packed on the owner's PC with `tools\nuclear-sunset\package.ps1`. The Linux
archive is built by GitHub Actions: push a tag `ns-linux-<date>` (the date must equal
`fork::BUILD`), download the workflow's artifact, check it and attach it to the release.
