//! Nuclear Sunset fork: the "Add to Start menu and desktop" button. The release is a folder, not
//! an installer, so its shortcuts are made only when the player asks: one on the desktop and one
//! in their own Start menu, both named as the program is.
use std::path::{Path, PathBuf};

/// Put both shortcuts to `program` in place (an older one of the same name is replaced).
pub fn add(program: &Path) -> Result<(), String> {
    let _com = Com::start()?;
    for folder in [folder(&FOLDERID_Desktop)?, folder(&FOLDERID_Programs)?] {
        let link = folder.join(format!("{}.lnk", crate::fork::NAME));
        write(&link, program).map_err(|e| format!("{}: {}", link.display(), e.message()))?;
    }
    Ok(())
}

use windows::core::{Interface, GUID, HSTRING};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Shell::{FOLDERID_Desktop, FOLDERID_Programs, IShellLinkW, SHGetKnownFolderPath, ShellLink, KF_FLAG_DEFAULT};

/// COM on this thread for as long as it lives. The window's thread has it already, in the same
/// mode, and then this only counts one more use.
struct Com;

impl Com {
    #[allow(unsafe_code)]
    fn start() -> Result<Com, String> {
        // SAFETY: no pointer is passed; a success is paired with one CoUninitialize, in drop.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.ok().map_err(|e| e.message())?;
        Ok(Com)
    }
}

impl Drop for Com {
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        // SAFETY: pairs the successful CoInitializeEx of `start`, on the same thread (`Com` is
        // only ever a local of `add`); every COM object made since has been released by then.
        unsafe { CoUninitialize() }
    }
}

/// One of the user's own folders, where Windows has it now (the desktop is often in OneDrive).
#[allow(unsafe_code)]
fn folder(id: &GUID) -> Result<PathBuf, String> {
    // SAFETY: `id` outlives the call; the text it returns is NUL-terminated and read before it is
    // freed, once, as the call's documentation asks.
    unsafe {
        let text = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).map_err(|e| e.message())?;
        let path = text.to_string();
        CoTaskMemFree(Some(text.0 as *const _));
        path.map(PathBuf::from).map_err(|e| e.to_string())
    }
}

#[allow(unsafe_code)]
fn write(link: &Path, program: &Path) -> windows::core::Result<()> {
    // SAFETY: COM is started on this thread (`add` holds `Com`), and every string is an HSTRING
    // that lives until its call returns.
    unsafe {
        let shell: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        shell.SetPath(&HSTRING::from(program))?;
        if let Some(dir) = program.parent() {
            shell.SetWorkingDirectory(&HSTRING::from(dir))?;
        }
        shell.SetDescription(&HSTRING::from(crate::fork::NAME))?;
        shell.cast::<IPersistFile>()?.Save(&HSTRING::from(link), true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shortcut_is_written_and_names_its_program() {
        let dir = std::env::temp_dir().join(format!("nvf-shortcut-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let _com = Com::start().unwrap();
        let (link, program) = (dir.join("Forever Sunset.lnk"), dir.join("Forever Sunset.exe"));
        std::fs::write(&program, "x").unwrap();
        write(&link, &program).unwrap();
        let bytes = std::fs::read(&link).unwrap();
        let wide: Vec<u8> = "Forever Sunset.exe".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert!(bytes.windows(wide.len()).any(|w| w == wide));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_players_folders_are_known() {
        assert!(folder(&FOLDERID_Desktop).unwrap().is_absolute());
        assert!(folder(&FOLDERID_Programs).unwrap().is_absolute());
    }
}
