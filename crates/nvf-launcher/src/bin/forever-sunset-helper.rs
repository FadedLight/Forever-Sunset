//! Nuclear Sunset fork: the small program a Windows release carries twice beside
//! `Forever Sunset.exe`, under the names its programs had up to 2026.12.13 (update.rs `helpers`):
//! as `nvforever-launcher.exe` it starts `Forever Sunset.exe`, as `nvforever.exe` it starts
//! `Game\nvforever.exe`. Old launchers' updates, shortcuts, Mod Organizer entries and start files
//! go on working through it. It starts nothing else and changes nothing.
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const APP: &str = "Forever Sunset";
const GAME_DIR: &str = "Game";
const LAUNCHER: &str = "nvforever-launcher";
const GAME: &str = "nvforever";

/// The program to start for a helper running as `me`, and whether to wait for it (Mod Organizer
/// takes the game as closed when the program it started ends). `None` under any other name.
fn target(me: &Path) -> Option<(PathBuf, bool)> {
    let here = me.parent()?;
    let file = |stem: &str| format!("{stem}{}", std::env::consts::EXE_SUFFIX);
    let stem = me.file_stem()?.to_str()?;
    if stem.eq_ignore_ascii_case(LAUNCHER) {
        Some((here.join(file(APP)), false))
    } else if stem.eq_ignore_ascii_case(GAME) {
        Some((here.join(GAME_DIR).join(file(GAME)), true))
    } else {
        None
    }
}

/// An argument naming a file or folder of the old release beside the helper (the start files pass
/// `schemas\fnv` so), as its new place below `Game`; any other argument as it is.
fn moved(here: &Path, arg: &OsStr) -> OsString {
    let path = Path::new(arg);
    match path.strip_prefix(here) {
        Ok(rel) if !rel.as_os_str().is_empty() && !path.exists() && here.join(GAME_DIR).join(rel).exists() => here.join(GAME_DIR).join(rel).into(),
        _ => arg.to_os_string(),
    }
}

fn main() -> ExitCode {
    let Ok(me) = std::env::current_exe() else { return ExitCode::FAILURE };
    let (Some((program, wait)), Some(here)) = (target(&me), me.parent()) else { return ExitCode::FAILURE };
    let mut start = Command::new(&program);
    start.args(std::env::args_os().skip(1).map(|a| moved(here, &a)));
    // The one path "Play Nuclear Sunset.cmd" passes outside the arguments.
    if let Some(list) = std::env::var_os("NVF_PLAY_SCRIPT_FUNCTIONS") {
        start.env("NVF_PLAY_SCRIPT_FUNCTIONS", moved(here, &list));
    }
    match start.spawn() {
        Ok(mut child) if wait => match child.wait() {
            Ok(status) if status.success() => ExitCode::SUCCESS,
            Ok(status) => ExitCode::from(status.code().and_then(|c| u8::try_from(c).ok()).filter(|c| *c != 0).unwrap_or(1)),
            Err(_) => ExitCode::FAILURE,
        },
        Ok(_) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_old_name_starts_its_program() {
        let s = std::env::consts::EXE_SUFFIX;
        let here = Path::new("Forever Sunset");
        assert_eq!(target(&here.join(format!("nvforever-launcher{s}"))), Some((here.join(format!("Forever Sunset{s}")), false)));
        assert_eq!(target(&here.join(format!("nvforever{s}"))), Some((here.join("Game").join(format!("nvforever{s}")), true)));
        assert_eq!(target(&here.join(format!("something{s}"))), None);
    }

    #[test]
    fn only_a_path_that_moved_is_changed() {
        let here = std::env::temp_dir().join(format!("nvf-helper-{}", std::process::id()));
        std::fs::create_dir_all(here.join("Game").join("schemas")).unwrap();
        std::fs::create_dir_all(here.join("mine")).unwrap();
        assert_eq!(moved(&here, here.join("schemas").as_os_str()), here.join("Game").join("schemas").into_os_string());
        for same in [here.join("mine"), here.join("nowhere"), PathBuf::from("--play")] {
            assert_eq!(moved(&here, same.as_os_str()), same.into_os_string());
        }
        let _ = std::fs::remove_dir_all(&here);
    }
}
