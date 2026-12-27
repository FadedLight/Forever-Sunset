//! Starting the game: which program, with which arguments. The launcher passes no `--data`:
//! the game reads its folder from `[Game] Path` of the home's INI like a start without the
//! launcher, so a player's run through the launcher is a player's run in every way.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

pub(crate) fn game_from_ini(text: &str) -> Option<fnv_install::GameInstall> {
    fnv_install::Config::from_ini(text).game_dir.and_then(|path| fnv_install::GameInstall::open(path).ok())
}

/// Serialize launcher settings saves and code-mod swaps, including the read and backup.
pub(crate) fn write_ini(
    home: &fnv_install::EngineHome,
    backup: bool,
    edit: impl FnOnce(String) -> String,
) -> Result<(), String> {
    #[cfg(feature = "desktop")]
    let _lock = crate::codemods::lock_home(home)?;
    let path = home.config_file();
    let now = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error.to_string()),
    };
    let text = edit(now.clone());
    if text == now {
        return Ok(());
    }
    let game = game_from_ini(&now);
    fnv_install::guard_write(&path, game.as_ref()).map_err(|e| e.to_string())?;
    if backup && path.is_file() {
        let bak = path.with_file_name("NVForever.ini.bak");
        fnv_install::guard_write(&bak, game.as_ref()).map_err(|e| e.to_string())?;
        std::fs::copy(&path, &bak).map_err(|e| format!("{}: {e}", bak.display()))?;
    }
    std::fs::create_dir_all(&home.root).map_err(|e| format!("{}: {e}", home.root.display()))?;
    // A new INI is one the game has not started with yet (fnv_install::FIRST_START_KEY, #3909).
    let text = if now.trim().is_empty() { fnv_install::with_first_start(&text) } else { text };
    fnv_install::write_whole(&path, text.as_bytes()).map_err(|e| e.to_string())
}

#[cfg(windows)]
pub const GAME_EXE: &str = "nvforever.exe";
#[cfg(not(windows))]
pub const GAME_EXE: &str = "nvforever";

/// How the game is started.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Start {
    /// The main menu (the same as starting the program with no arguments).
    MainMenu,
    /// The newest save, or the one given.
    Load(PathBuf),
    /// Straight into the opening at Doc Mitchell's.
    NewGame,
    /// The free-camera explorer.
    Explorer,
    /// The newest save, then straight to the test room (`testroom`, nvf-play
    /// `test_room`; Light, 2026-12-04, an Open test room button).
    TestRoom(PathBuf),
    /// [`Start::TestRoom`] in New Vegas's own room, whatever else the load order has.
    VegasRoom(PathBuf),
}

impl Start {
    pub fn args(&self) -> Vec<String> {
        match self {
            Start::MainMenu => vec!["--play".into(), "--menu".into()],
            Start::Load(p) => vec!["--play".into(), "--load".into(), p.display().to_string()],
            Start::NewGame => vec!["--play".into(), "--new-game".into()],
            Start::Explorer => vec!["--explore".into()],
            Start::TestRoom(p) | Start::VegasRoom(p) => vec!["--play".into(), "--load".into(), p.display().to_string()],
        }
    }
}

/// The game program: `[Launcher] Exe` of the INI when it is a file outside the game folder
/// (`game`), else the one of the launcher's own release (a release archive has both), else a build of
/// this checkout (developers). A program inside the game folder is the original game's
/// (`FalloutNV.exe`, `FalloutNVLauncher.exe`), never NVForever's: NVForever is unpacked outside
/// it (README-release.md), and the Steam copy's `FalloutNV.exe` started this way stops with
/// Steam's "Application load error 5:0000065434" [observed 2026-12-04: v0.9.0, `Exe=` set to
/// the Steam copy's `FalloutNV.exe`, Play pressed].
pub fn find_game(configured: Option<&Path>, game: Option<&fnv_install::GameInstall>) -> Option<PathBuf> {
    let here = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf));
    let own = here.as_deref().and_then(own_game);
    if let Some(p) = configured.filter(|p| p.is_file() && !in_game_folder(p, game)) {
        // Named before an update moved the game into `Game`: a helper has that name now.
        let moved = own.as_ref().filter(|_| here.as_ref().is_some_and(|h| *p == h.join(GAME_EXE)));
        return Some(moved.cloned().unwrap_or_else(|| p.to_path_buf()));
    }
    if own.is_some() {
        return own;
    }
    let here = here?;
    // target/release/nvforever-launcher.exe beside engine/target/release/nvforever.exe.
    let root = here.ancestors().find(|a| a.join("engine").join("Cargo.toml").is_file())?;
    ["release", "release-quick"].iter().map(|p| root.join("engine").join("target").join(p).join(GAME_EXE)).find(|p| p.is_file())
}

/// The game program of the release in `here`, the launcher's folder: in its `Game` folder, else
/// beside the launcher (releases up to 2026.12.13, and Linux).
#[cfg(feature = "desktop")]
fn own_game(here: &Path) -> Option<PathBuf> {
    crate::update::game_program(here)
}

/// The mobile launcher has no updater and no release folder.
#[cfg(not(feature = "desktop"))]
fn own_game(here: &Path) -> Option<PathBuf> {
    Some(here.join(GAME_EXE)).filter(|p| p.is_file())
}

/// The game folder inside a Nuclear Sunset install: its own copy of Fallout: New Vegas, which
/// its setup guide has the player make and name so [documented: nuclearsunset.com, docs/main/setup].
pub const STOCK_FOLDER: &str = "[NoDelete] Stock New Vegas";

/// What a Nuclear Sunset folder looks like: the install place its setup guide shows
/// [documented: nuclearsunset.com, docs/main/setup].
pub const EXAMPLE_FOLDER: &str = r"C:\Modding\Nuclear Sunset";

/// Nuclear Sunset's own game folder in the modlist folder `instance`, when it is there.
pub fn stock_folder(instance: &Path) -> Option<PathBuf> {
    Some(instance.join(STOCK_FOLDER)).filter(|p| p.join("Data").is_dir())
}

/// The shop whose install folder `dir` is in, by the folder names the shops use: never the one a
/// modlist plays from.
pub fn store_of(dir: &Path) -> Option<&'static str> {
    let names: Vec<String> = dir.to_string_lossy().split(['/', '\\']).map(str::to_ascii_lowercase).collect();
    let has = |n: &str| names.iter().any(|x| x == n);
    if has("steamapps") {
        Some("Steam")
    } else if has("gog games") || (has("gog galaxy") && has("games")) {
        Some("GOG")
    } else if has("epic games") {
        Some("Epic")
    } else {
        None
    }
}

/// What the setup page says about the game folder of a checked modlist: the folder's full path
/// belongs under the text. `Err` is a warning.
pub fn modlist_folder_words(c: &Mo2Check) -> Result<String, String> {
    let Some(stock) = stock_folder(&c.instance) else {
        // A modlist that keeps its game elsewhere: the folder Mod Organizer names is the right one.
        return Ok("The game folder this modlist uses. Mod Organizer names it, so you have nothing to choose:".into());
    };
    if same_text(&stock, &c.game) {
        return Ok("Found it! The game will use Nuclear Sunset's own copy, not your Steam one:".into());
    }
    let named = store_of(&c.game).map_or("another folder".to_string(), |s| format!("your {s} folder"));
    Err(format!("Mod Organizer is set to {named}, NOT to Nuclear Sunset's own copy, {STOCK_FOLDER}. Set that folder in Mod Organizer, as Nuclear Sunset's setup guide shows. It names now:"))
}

/// What the setup page says when a shop's folder was picked as the Nuclear Sunset folder: the
/// words before and after the path it should look like (the page shows that path on its own line).
pub fn wrong_folder_words(dir: &Path) -> Option<(String, String)> {
    let shop = store_of(dir)?;
    Some((
        format!("Wrong folder: this is your {shop} game. Pick your Nuclear Sunset folder instead. It should look something like this:"),
        format!("with ModOrganizer.exe and {STOCK_FOLDER} inside."),
    ))
}

/// What to say when `dir`, picked as the game folder, is not the one the Nuclear Sunset install
/// `modlist` plays from: a shop's folder, or that install's own copy picked without its mods.
pub fn picked_folder_words(dir: &Path, modlist: &Mo2Check) -> Option<String> {
    let stock = stock_folder(&modlist.instance)?;
    if same_text(dir, &stock) {
        return Some("This is Nuclear Sunset's game folder. Set here, the game starts without Nuclear Sunset's mods. To play Nuclear Sunset, use its three steps above.".into());
    }
    let shop = store_of(dir)?;
    Some(format!("This is your {shop} game. Set here, it starts without Nuclear Sunset. To play Nuclear Sunset, use its three steps above."))
}

/// Whether two paths are written alike, as Windows compares them: `/` or `\`, any case.
fn same_text(a: &Path, b: &Path) -> bool {
    let plain = |p: &Path| p.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase();
    plain(a) == plain(b)
}

/// A Mod Organizer 2 instance and profile to play through, as the Game folder page checks
/// it: the game folder MO2 names, the profiles it has and the chosen one's plugin count.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mo2Check {
    /// The instance's own folder (the one holding ModOrganizer.ini), which may differ from
    /// the folder picked (`fnv_install::mo2::resolve_instance`).
    pub instance: PathBuf,
    /// The instance's game folder (`gamePath` of its ModOrganizer.ini), the one holding Data.
    pub game: PathBuf,
    /// Every profile of the instance, by folder name, sorted.
    pub profiles: Vec<String>,
    /// The profile used: the one asked for when it exists, else the instance's selected one.
    pub profile: String,
    /// Plugins the profile enables.
    pub plugins: usize,
}

/// Check a Mod Organizer 2 instance folder and profile (`profile` empty: the instance's
/// own selected profile), in words a player can act on when something is wrong.
pub fn check_mo2(picked: &Path, profile: &str) -> Result<Mo2Check, String> {
    check_mo2_in(picked, profile, fnv_install::mo2::global_instances_dir().as_deref())
}

/// [`check_mo2`] with the folder of global instances given (tests).
fn check_mo2_in(picked: &Path, profile: &str, global: Option<&Path>) -> Result<Mo2Check, String> {
    let instance = &fnv_install::mo2::resolve_instance(picked, global).ok_or_else(|| {
        if let Some(shop) = store_of(picked) {
            return format!("The modlist folder is set to your {shop} game. Pick your Nuclear Sunset folder instead, the one with ModOrganizer.exe and {STOCK_FOLDER} inside.");
        }
        format!(
            "No Mod Organizer 2 instance found for {}: pick the folder that holds ModOrganizer.exe (a portable instance), or press Find it while MO2 is set to this instance (a global instance keeps its ModOrganizer.ini in %LOCALAPPDATA%\\ModOrganizer).",
            picked.display()
        )
    })?;
    let ini = fnv_install::mo2::read_ini(instance).ok_or_else(|| format!("{}'s ModOrganizer.ini could not be read.", instance.display()))?;
    let game = fnv_install::mo2::ini_game_path(&ini).ok_or("This Mod Organizer 2 instance names no game folder (gamePath).")?;
    // The profiles folder: the selected profile's parent, else the one upstream's `open`
    // falls back to (an only or "Default" profile), else the instance's `profiles`.
    let dir = fnv_install::mo2::Layout::from_ini(instance, &ini)
        .or_else(|| fnv_install::mo2::Layout::open(instance, None).ok())
        .and_then(|l| l.profile.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| instance.join("profiles"));
    let mut profiles: Vec<String> = std::fs::read_dir(dir)
        .ok()
        .map(|rd| rd.flatten().filter(|e| e.path().join("modlist.txt").is_file()).map(|e| e.file_name().to_string_lossy().into_owned()).collect())
        .unwrap_or_default();
    profiles.sort_by_key(|p| p.to_ascii_lowercase());
    if profiles.is_empty() {
        return Err("This Mod Organizer 2 instance has no profiles.".into());
    }
    let asked = profiles.iter().find(|p| p.eq_ignore_ascii_case(profile.trim())).cloned();
    let layout = fnv_install::mo2::Layout::open(instance, asked.as_deref()).map_err(|e| e.to_string())?;
    let plugins = layout.profile_plugins().map(|p| p.len()).unwrap_or(0);
    if !game.join("Data").is_dir() {
        return Err(format!("Mod Organizer 2's game folder {} has no Data folder.", game.display()));
    }
    Ok(Mo2Check { instance: instance.clone(), game, profiles, profile: layout.profile_name(), plugins })
}

/// The Mod Organizer 2 instance and profile the Game folder page saved in NVForever.ini
/// (`ini`), when they check out: Play starts the game through them.
pub(crate) fn mo2_from_ini(ini: &str) -> Option<(PathBuf, Mo2Check)> {
    mo2_saved(ini)?.ok()
}

/// What Play says when the saved modlist cannot be read.
pub(crate) fn mo2_missing(why: &str) -> String {
    format!("Not started: your Mod Organizer 2 modlist could not be read, and the game would run without its mods. {why} Choose it again on the Game folder page, or press Clear there to play without it.")
}

/// What the Game folder page saved in NVForever.ini, checked: `None` when no Mod Organizer 2
/// folder is saved, else the folder with its check, or why it cannot be played now.
pub(crate) fn mo2_saved(ini: &str) -> Option<Result<(PathBuf, Mo2Check), String>> {
    let saved = |key| fnv_install::ini_get(ini, "Launcher", key);
    let dir = saved("Mo2Instance").filter(|s| !s.trim().is_empty())?;
    let dir = PathBuf::from(dir.trim());
    Some(check_mo2(&dir, &saved("Mo2Profile").unwrap_or_default()).map(|c| (dir, c)))
}

/// Folders under `roots` that look like a Mod Organizer 2 instance (they hold its program or
/// INI), and the global instances in `global`. Looks two folders down from a root, three
/// under a folder whose name says mods or games; it reads names only and stops at a find.
pub fn find_instances(roots: &[PathBuf], global: Option<&Path>) -> Vec<PathBuf> {
    fn folders(dir: &Path) -> Vec<PathBuf> {
        let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
        // `file_type` does not follow links, so a link or junction is never walked into.
        rd.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()).collect()
    }
    fn walk(dir: &Path, depth: u8, out: &mut Vec<PathBuf>) {
        if dir.join("ModOrganizer.exe").is_file() || dir.join("ModOrganizer.ini").is_file() {
            out.push(dir.to_path_buf());
            return;
        }
        let name = dir.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        if name.starts_with('$') || name == "windows" || name.starts_with('.') {
            return;
        }
        let deeper = ["mod", "games", "wabbajack", "mo2"].iter().any(|w| name.contains(w));
        let depth = if deeper { depth.max(1) } else { depth };
        if depth == 0 {
            return;
        }
        for d in folders(dir) {
            walk(&d, depth - 1, out);
        }
    }
    let mut out = Vec::new();
    for d in global.map(folders).unwrap_or_default() {
        if d.join("ModOrganizer.ini").is_file() {
            out.push(d);
        }
    }
    for root in roots {
        for d in folders(root) {
            walk(&d, 1, &mut out);
        }
    }
    out
}

/// Every instance [`find_instances`] turns up on this PC that [`check_mo2`] accepts: on each
/// drive, and on the Desktop, in Documents and in Downloads.
pub fn find_modlists() -> Vec<Mo2Check> {
    let mut roots: Vec<PathBuf> = if cfg!(windows) { ('B'..='Z').map(|c| PathBuf::from(format!("{c}:\\"))).filter(|p| p.is_dir()).collect() } else { Vec::new() };
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from) {
        roots.extend(["Desktop", "Documents", "Downloads", "OneDrive/Desktop", "OneDrive/Documents"].map(|d| home.join(d)));
        if !cfg!(windows) {
            roots.push(home);
        }
    }
    let mut found: Vec<Mo2Check> = Vec::new();
    for dir in find_instances(&roots, fnv_install::mo2::global_instances_dir().as_deref()) {
        if let Ok(c) = check_mo2(&dir, "") {
            if !found.iter().any(|f| f.instance == c.instance) {
                found.push(c);
            }
        }
    }
    found
}

/// The game's arguments for playing through an MO2 instance and profile: its game folder's
/// Data, the instance and the profile (the engine's `--data`, `--mo2`, `--profile`).
/// `_picked` is the folder saved, kept for the callers; the instance used is the check's.
pub fn mo2_args(_picked: &Path, check: &Mo2Check) -> Vec<String> {
    vec![
        "--data".into(),
        check.game.join("Data").display().to_string(),
        "--mo2".into(),
        check.instance.display().to_string(),
        "--profile".into(),
        check.profile.clone(),
    ]
}

/// Whether `program` is inside the game folder `game`, so [`find_game`] passes over it.
pub fn in_game_folder(program: &Path, game: Option<&fnv_install::GameInstall>) -> bool {
    game.is_some_and(|g| g.contains(program))
}

/// Start `exe` with `start`'s arguments, in its own folder (it finds `schemas/` beside itself).
/// `mod_layers` are the enabled mod folders, lowest priority first. The game does not
/// read `mod-order.txt`; these arguments are that list. Its stderr is piped for the
/// launcher's watch ([`crate::watch`], #6520: read to its end off the window's thread, for a
/// lost graphics device); its stdin and stdout are not used. The game's console lines are
/// all in its run log too. [`fnv_install::LAUNCHER_STDERR_ENV`] tells the game its stderr is
/// this pipe, so a load handoff does not pass it on to the new run (#8657).
/// `extra` follows the start's own arguments (an MO2 instance's, [`mo2_args`], Nuclear Sunset
/// fork; code-mod developer mode's flag).
pub fn spawn(exe: &Path, start: &Start, extra: &[String], mod_layers: &[PathBuf]) -> std::io::Result<Child> {
    let args = [start.args(), extra.to_vec()].concat();
    check_command_line(exe, &args, mod_layers, cfg!(windows))?;
    let mut c = Command::new(exe);
    c.args(args);
    if mod_layers.is_empty() {
        c.arg("--no-mod-layers");
    } else {
        for layer in mod_layers {
            c.arg("--mod-layer");
            c.arg(layer);
        }
    }
    // The test room: the game goes there once the save is loaded (nvf-play `test_room`).
    match start {
        Start::TestRoom(_) => {
            c.env("NVF_TEST_ROOM", "1");
        }
        Start::VegasRoom(_) => {
            c.env("NVF_TEST_ROOM", "vegas");
        }
        _ => {}
    }
    if let Some(dir) = exe.parent() {
        c.current_dir(dir);
    }
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
    // The pipe is read only until this process ends: a load handoff's new run must not
    // inherit it (#8657, engine/nvforever/src/handoff.rs).
    c.env(fnv_install::LAUNCHER_STDERR_ENV, "1");
    c.spawn()
}

/// The longest command line Windows starts a program with, in UTF-16 units with the closing
/// null [documented: Microsoft's CreateProcessW reference, `lpCommandLine`: "The maximum
/// length of this string is 32,767 characters, including the Unicode terminating null
/// character"].
pub const WINDOWS_COMMAND_LINE_MAX: usize = 32_767;

/// How long the command line for `exe` with `args` and one `--mod-layer <folder>` per mod is,
/// in UTF-16 units, counting each part quoted with a space after it and the closing null: at
/// least what the standard library builds, so a line this says fits does fit [design].
pub fn command_line_units(exe: &Path, args: &[String], mod_layers: &[PathBuf]) -> usize {
    let units = |s: &std::ffi::OsStr| s.to_string_lossy().encode_utf16().count() + 3;
    let layers: usize = mod_layers.iter().map(|p| units("--mod-layer".as_ref()) + units(p.as_os_str())).sum();
    units(exe.as_os_str()) + args.iter().map(|a| units(a.as_ref())).sum::<usize>() + layers + 1
}

/// Refuses a start whose command line Windows would not take (`windows` is the platform; the
/// check is skipped elsewhere, where the limit is far larger). Every mod that is on adds its
/// folder's full path, so a long list fails here with a message that says so, rather than
/// in the system's own words.
pub fn check_command_line(exe: &Path, args: &[String], mod_layers: &[PathBuf], windows: bool) -> std::io::Result<()> {
    let units = command_line_units(exe, args, mod_layers);
    if windows && units > WINDOWS_COMMAND_LINE_MAX {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!(
                "the game was not started: the {} mods that are on make its command line {units} characters long, and Windows takes at most {WINDOWS_COMMAND_LINE_MAX}. Turn some mods off, or move the mods folder to a shorter path.",
                mod_layers.len()
            ),
        ));
    }
    Ok(())
}

/// The game's folder inside a Steam library.
const STEAM_GAME: [&str; 3] = ["steamapps", "common", "Fallout New Vegas"];

/// Where the game usually is, most likely first, to fill the Game folder box with when
/// none is set [our choice, #2938: Steam's default library, and GOG's default folder on
/// Windows as the game's own folder dialog starts there (engine `setup.rs`)]. `home` is
/// the user's home folder (Linux: Steam keeps its library under it); `windows` picks the
/// platform's list, so both are tested everywhere.
pub fn usual_game_folders(home: Option<&Path>, windows: bool) -> Vec<PathBuf> {
    if windows {
        return vec![PathBuf::from(r"C:\Program Files (x86)\Steam").join(STEAM_GAME.iter().collect::<PathBuf>()), PathBuf::from(r"C:\GOG Games\Fallout New Vegas")];
    }
    let Some(home) = home else { return Vec::new() };
    [".local/share/Steam", ".steam/steam"].iter().map(|s| home.join(s).join(STEAM_GAME.iter().collect::<PathBuf>())).collect()
}

/// The first of `folders` that `usable` accepts (a folder holding the game).
pub fn first_usable(folders: &[PathBuf], usable: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    folders.iter().find(|f| usable(f)).cloned()
}

/// The user's home folder, for [`usual_game_folders`].
pub fn user_home() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).filter(|h| !h.is_empty()).map(PathBuf::from)
}

/// Whether the game would find its folder when started now: the INI names a usable one,
/// Mod Organizer 2 started the launcher (the game then takes MO2's, `fnv_install::mo2`),
/// or the development variable `NVFOREVER_DATA` is set (docs/development.md).
pub fn folder_known(ini_folder_usable: bool, mo2: bool, data_var: Option<&std::ffi::OsStr>) -> bool {
    ini_folder_usable || mo2 || data_var.is_some_and(|v| !v.is_empty())
}

/// What to say when the game has ended: nothing for a clean exit, else the exit code and
/// where its logs are (#2938: a start that fails at once was left as "The game is
/// starting…"). `code` is `None` when the system gave none (ended by a signal).
pub fn exit_message(code: Option<i32>, success: bool, logs: Option<&Path>) -> Option<String> {
    if success {
        return None;
    }
    let how = match code {
        // Windows reports a crash as a large unsigned code (0xC0000005): shown in hex.
        Some(c) if !(-255..=255).contains(&c) => format!("exit code 0x{:08X}", c as u32),
        Some(c) => format!("exit code {c}"),
        None => "no exit code".to_string(),
    };
    Some(match logs {
        Some(l) => format!("The game stopped with an error ({how}). Its logs are in {}.", l.display()),
        None => format!("The game stopped with an error ({how})."),
    })
}

/// Open a folder with the system's file browser: one of the launcher's own, or the game's
/// `Data` for Open Origin on a plugin. Opening writes nothing.
pub fn open_folder(dir: &Path) {
    open(&dir.display().to_string());
}

/// Whether `url` may be handed to the system: an `https://` web page and nothing else. URLs
/// come from the network (`news.json`, GitHub), and the system opener runs whatever it is
/// given: a local program, a `\\host\share` path, a `file:` or other protocol handler.
/// Only URL characters are let through (RFC 3986's, no spaces, controls, quotes, backslashes
/// or commas, which explorer reads as its own switches); a page whose address needs others
/// is refused rather than guessed at.
pub fn is_web_url(url: &str) -> bool {
    let u = url.trim();
    let url_char = |c: char| c.is_ascii_alphanumeric() || "-._~:/?#[]@!$&'()*+;=%".contains(c);
    u.len() > 8 && u.get(..8).is_some_and(|s| s.eq_ignore_ascii_case("https://")) && u.chars().all(url_char)
}

/// Open a web page in the browser; anything but an `https://` URL is refused.
pub fn open_url(url: &str) {
    if is_web_url(url) {
        open(url.trim());
    } else {
        eprintln!("launcher: not opening {url:?}: only https:// pages are opened");
    }
}

fn open(target: &str) {
    #[cfg(windows)]
    let r = Command::new("explorer").arg(target).spawn();
    #[cfg(target_os = "macos")]
    let r = Command::new("open").arg(target).spawn();
    #[cfg(all(not(windows), not(target_os = "macos")))]
    let r = Command::new("xdg-open").arg(target).spawn();
    if let Err(e) = r {
        eprintln!("launcher: could not open {target}: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_setup_page_tells_the_right_game_folder() {
        let d = std::env::temp_dir().join(format!("nvf-launcher-stock-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (ns, steam) = (d.join("Nuclear Sunset"), d.join("steamapps").join("common").join("Fallout New Vegas"));
        std::fs::create_dir_all(ns.join(STOCK_FOLDER).join("Data")).unwrap();
        let check = |instance: &Path, game: &Path| Mo2Check { instance: instance.into(), game: game.into(), profiles: vec!["A".into()], profile: "A".into(), plugins: 1 };

        let good = check(&ns, &ns.join(STOCK_FOLDER));
        let words = modlist_folder_words(&good).unwrap();
        assert!(words.starts_with("Found it!"), "{words}");
        let words = modlist_folder_words(&check(&ns, &steam)).unwrap_err();
        assert!(words.contains("your Steam folder") && words.contains(STOCK_FOLDER), "{words}");
        // A modlist that keeps its game elsewhere: the folder it names, without a warning.
        assert!(!modlist_folder_words(&check(&d.join("Other"), &d.join("Game"))).unwrap().contains(STOCK_FOLDER));

        assert!(picked_folder_words(&steam, &good).unwrap().contains("your Steam game"));
        assert!(picked_folder_words(&ns.join(STOCK_FOLDER), &good).unwrap().contains("without Nuclear Sunset's mods"));
        assert_eq!(picked_folder_words(&d.join("My copy"), &good), None);
        assert_eq!(picked_folder_words(&steam, &check(&d.join("Other"), &steam)), None, "no Nuclear Sunset, nothing to say");
        // Steam's folder picked as the modlist.
        assert!(check_mo2_in(&steam, "", None).unwrap_err().contains("your Steam game"));
        let (before, after) = wrong_folder_words(&steam).unwrap();
        assert!(before.starts_with("Wrong folder: this is your Steam game.") && after.contains(STOCK_FOLDER));
        assert!(wrong_folder_words(Path::new(r"C:\GOG Games\Fallout New Vegas")).unwrap().0.contains("your GOG game"));
        assert_eq!(wrong_folder_words(Path::new(EXAMPLE_FOLDER)), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn shops_are_told_by_their_folders() {
        for (p, shop) in [
            (r"C:\Program Files\Steam\steamapps\common\Fallout New Vegas", Some("Steam")),
            (r"D:\SteamLibrary\SteamApps\common\Fallout New Vegas enplczru", Some("Steam")),
            (r"C:\GOG Games\Fallout New Vegas", Some("GOG")),
            (r"C:\Program Files\Epic Games\FalloutNewVegas", Some("Epic")),
            (r"C:\Modding\Nuclear Sunset\[NoDelete] Stock New Vegas", None),
            ("", None),
        ] {
            assert_eq!(store_of(Path::new(p)), shop, "{p}");
        }
    }

    /// A saved modlist that is gone is told apart from none saved, so the Mods page can say why
    /// it shows no mods (Light, 2026-12-26: "mods tab isnt working").
    #[test]
    fn a_saved_modlist_that_is_gone_says_why() {
        assert!(mo2_saved("").is_none());
        assert!(mo2_saved("[Launcher]\nMo2Instance=\n").is_none());
        let gone = std::env::temp_dir().join("nvf-no-such-modlist");
        let ini = format!("[Launcher]\nMo2Instance={}\n", gone.display());
        let why = mo2_saved(&ini).expect("a folder is saved").expect_err("it is not there");
        assert!(why.contains("nvf-no-such-modlist"), "{why}");
        assert!(mo2_from_ini(&ini).is_none());
        let said = mo2_missing(&why);
        assert!(said.starts_with("Not started") && said.contains("nvf-no-such-modlist"), "{said}");
    }

    #[test]
    fn an_mo2_instance_is_checked_and_gives_the_games_arguments() {
        let root = std::env::temp_dir().join(format!("nvf-launcher-mo2-{}", std::process::id()));
        let game = root.join("Stock Game");
        let inst = root.join("MO2");
        std::fs::create_dir_all(game.join("Data")).unwrap();
        // A real instance has these; upstream's `Layout::open` asks for them (2026-11-27 sync).
        for d in ["mods", "overwrite"] {
            std::fs::create_dir_all(inst.join(d)).unwrap();
        }
        for p in ["Default", "Modlist High"] {
            let dir = inst.join("profiles").join(p);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("modlist.txt"), "+A Mod\n").unwrap();
            std::fs::write(dir.join("plugins.txt"), "*FalloutNV.esm\n*Mod.esp\n").unwrap();
        }
        let doubled = game.display().to_string().replace('\\', "\\\\");
        std::fs::write(inst.join("ModOrganizer.ini"), format!("[General]\ngamePath=@ByteArray({doubled})\nselected_profile=@ByteArray(Default)\n")).unwrap();
        // The profile asked for, matched without regard to case; the instance's own otherwise.
        let c = check_mo2(&inst, "modlist high").unwrap();
        assert_eq!(c.profile, "Modlist High");
        assert_eq!(c.profiles, ["Default", "Modlist High"]);
        assert_eq!(c.game, game);
        assert_eq!(check_mo2(&inst, "").unwrap().profile, "Default");
        let args = mo2_args(&inst, &c);
        assert_eq!(args[0], "--data");
        assert_eq!(PathBuf::from(&args[1]), game.join("Data"));
        assert_eq!(&args[2..], ["--mo2".to_string(), inst.display().to_string(), "--profile".into(), "Modlist High".into()]);
        // A folder that is no instance says so in words a player can act on.
        assert!(check_mo2(&game, "").unwrap_err().contains("ModOrganizer.ini"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_global_instances_base_folder_finds_its_ini() {
        let root = std::env::temp_dir().join(format!("nvf-launcher-mo2-global-{}", std::process::id()));
        let (game, base, global) = (root.join("TTW Game"), root.join("MO2").join("INSTANCIA TTW"), root.join("AppData").join("ModOrganizer"));
        std::fs::create_dir_all(game.join("Data")).unwrap();
        for d in ["mods", "overwrite", "profiles/Default"] {
            std::fs::create_dir_all(base.join(d)).unwrap();
        }
        std::fs::write(base.join("profiles/Default/modlist.txt"), "+A Mod\n").unwrap();
        let inst = global.join("TTW");
        std::fs::create_dir_all(&inst).unwrap();
        let ini = format!("[General]\ngamePath={}\nselected_profile=Default\n[Settings]\nbase_directory={}\n", game.display(), base.display());
        std::fs::write(inst.join("ModOrganizer.ini"), ini.replace('\\', "/")).unwrap();
        let c = check_mo2_in(&base, "", Some(&global)).unwrap();
        assert_eq!(c.instance, inst);
        assert_eq!(c.profile, "Default");
        assert!(mo2_args(&base, &c).contains(&inst.display().to_string()));
        assert!(check_mo2_in(&base, "", None).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_command_line_counts_every_mod_folder() {
        let exe = Path::new("C:/Games/nvforever.exe");
        let args = vec!["--play".to_string(), "--menu".to_string()];
        let none = command_line_units(exe, &args, &[]);
        // Each part quoted with a space after it, and the closing null.
        assert_eq!(none, (22 + 3) + (6 + 3) + (6 + 3) + 1);
        let one = vec![PathBuf::from("C:/Mods/A")];
        assert_eq!(command_line_units(exe, &args, &one), none + (11 + 3) + (9 + 3));
        // Non-ASCII names count in UTF-16 units, as Windows counts them.
        assert_eq!(command_line_units(exe, &args, &[PathBuf::from("C:/Mods/É")]), none + (11 + 3) + (9 + 3));
    }

    #[test]
    fn a_line_windows_would_refuse_is_refused_there_only() {
        let exe = Path::new("C:/Games/nvforever.exe");
        let args = vec!["--play".to_string(), "--menu".to_string()];
        // 400 mods under a 90-character path: well past Windows' limit.
        let long: Vec<PathBuf> = (0..400).map(|i| PathBuf::from(format!("C:/Users/Someone/Documents/My Games/NVForever/mods/{i:03} A mod with a fairly long folder name"))).collect();
        assert!(command_line_units(exe, &args, &long) > WINDOWS_COMMAND_LINE_MAX);
        let err = check_command_line(exe, &args, &long, true).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
        assert!(err.to_string().contains("400 mods"));
        assert!(check_command_line(exe, &args, &long, false).is_ok());
        // A short list passes on Windows.
        assert!(check_command_line(exe, &args, &long[..10], true).is_ok());
    }

    #[test]
    fn arguments() {
        assert_eq!(Start::MainMenu.args(), ["--play", "--menu"]);
        assert_eq!(Start::NewGame.args(), ["--play", "--new-game"]);
        assert_eq!(Start::Explorer.args(), ["--explore"]);
        assert_eq!(Start::TestRoom(PathBuf::from("s.nvfsave")).args(), ["--play", "--load", "s.nvfsave"]);
        let a = Start::Load(PathBuf::from("s").join("q.nvfsave")).args();
        assert_eq!(&a[..2], ["--play", "--load"]);
        assert!(a[2].ends_with("q.nvfsave"));
    }

    /// #2938: the Game folder box's first guess.
    #[test]
    fn usual_folders() {
        let home = Path::new("/home/courier");
        let linux = usual_game_folders(Some(home), false);
        assert_eq!(
            linux,
            [home.join(".local/share/Steam/steamapps/common/Fallout New Vegas"), home.join(".steam/steam/steamapps/common/Fallout New Vegas")]
        );
        assert!(usual_game_folders(None, false).is_empty());
        let windows = usual_game_folders(None, true);
        assert_eq!(windows[0], PathBuf::from(r"C:\Program Files (x86)\Steam").join("steamapps").join("common").join("Fallout New Vegas"));
        assert_eq!(windows.len(), 2);
        // The first that holds the game; none when the game is in neither.
        assert_eq!(first_usable(&linux, |p| p.starts_with(home.join(".steam"))), Some(linux[1].clone()));
        assert_eq!(first_usable(&linux, |_| true), Some(linux[0].clone()));
        assert_eq!(first_usable(&linux, |_| false), None);
    }

    /// #2938: when the game would find its folder.
    #[test]
    fn folder_known_cases() {
        use std::ffi::OsStr;
        assert!(!folder_known(false, false, None));
        assert!(!folder_known(false, false, Some(OsStr::new(""))));
        assert!(folder_known(true, false, None));
        assert!(folder_known(false, true, None));
        assert!(folder_known(false, false, Some(OsStr::new("/games/fnv/Data"))));
    }

    /// #2938: a game that ends with an error is reported.
    #[test]
    fn exit_messages() {
        let logs = Path::new("home").join("logs");
        assert_eq!(exit_message(Some(0), true, Some(&logs)), None);
        let m = exit_message(Some(1), false, Some(&logs)).unwrap();
        assert!(m.starts_with("The game stopped with an error (exit code 1). Its logs are in ") && m.contains("logs"), "{m}");
        assert_eq!(exit_message(Some(-1073741819), false, None).unwrap(), "The game stopped with an error (exit code 0xC0000005).");
        assert_eq!(exit_message(None, false, None).unwrap(), "The game stopped with an error (no exit code).");
    }

    /// The original game's program set as `[Launcher] Exe` is passed over: Play would start
    /// `FalloutNV.exe`, which Steam refuses when it is started this way.
    #[test]
    fn configured_program_inside_the_game_folder_is_passed_over() {
        let root = std::env::temp_dir().join(format!("nvf-launcher-exe-{}", std::process::id()));
        let game_dir = root.join("Fallout New Vegas");
        std::fs::create_dir_all(game_dir.join("Data")).unwrap();
        std::fs::write(game_dir.join("Data").join("FalloutNV.esm"), "TES4").unwrap();
        std::fs::write(game_dir.join("FalloutNV.exe"), "MZ").unwrap();
        let elsewhere = root.join("NVForever");
        std::fs::create_dir_all(&elsewhere).unwrap();
        std::fs::write(elsewhere.join(GAME_EXE), "MZ").unwrap();
        let game = fnv_install::GameInstall::open(&game_dir).unwrap();
        let original = game_dir.join("FalloutNV.exe");
        assert!(in_game_folder(&original, Some(&game)));
        assert_ne!(find_game(Some(&original), Some(&game)), Some(original.clone()));
        // Without a game folder known, or for a program outside it, the INI's choice stands.
        assert_eq!(find_game(Some(&original), None), Some(original.clone()));
        assert_eq!(find_game(Some(&elsewhere.join(GAME_EXE)), Some(&game)), Some(elsewhere.join(GAME_EXE)));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn only_https_pages_are_opened() {
        assert!(is_web_url("https://nv-forever.com/news/070"));
        assert!(is_web_url("HTTPS://github.com/LootJunkieAzza/NVForever/releases/tag/v0.7.0"));
        for bad in [
            "",
            "https://",
            "http://nv-forever.com",
            r"C:\Windows\System32\calc.exe",
            r"\\host\share\x.exe",
            "file:///C:/x.exe",
            "ms-settings:",
            "javascript:alert(1)",
            "https://x.com\" a.exe",
            "https://x.com/a b",
            "https://x.com/a\tb",
            "https://x.com/a,/select,C:\\x.exe",
            "https://x.com/\\x",
            "https://x.com/é",
            "aéééé…",
            "httpsé://x.com",
        ] {
            assert!(!is_web_url(bad), "{bad}");
        }
    }
}

#[cfg(test)]
mod find_tests {
    #[test]
    fn instances_are_found_in_mod_folders_and_not_deeper() {
        let root = std::env::temp_dir().join(format!("nvf-find-mo2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for at in ["Modlists/Sunset", "stuff/Other", "stuff/a/TooDeep", "global/FNV"] {
            std::fs::create_dir_all(root.join(at)).unwrap();
            std::fs::write(root.join(at).join("ModOrganizer.ini"), "").unwrap();
        }
        let mut found = super::find_instances(std::slice::from_ref(&root), Some(&root.join("global")));
        found.sort();
        found.dedup();
        assert_eq!(found, ["Modlists/Sunset", "global/FNV", "stuff/Other"].map(|p| root.join(p)));
        let _ = std::fs::remove_dir_all(&root);
    }
}
