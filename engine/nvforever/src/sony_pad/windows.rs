//! The reader thread on Windows: SetupAPI lists the HID device interfaces, `hid.dll` gives
//! each one's vendor, product and top-level usage, and a DualShock 4's gamepad collection is
//! opened for reading with read and write sharing, so Steam, DS4Windows and Windows keep
//! their own access [documented: Microsoft Learn, "Finding and Opening a HID Collection",
//! "Obtaining HID Reports"]. Each open pad gets a thread of its own blocked in `ReadFile`,
//! which ends when the read fails (the pad unplugged or switched off).

use super::{is_ds4, post, Forward, Message, SCAN_EVERY};
use std::collections::HashSet;
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use windows_sys::core::GUID;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW,
    SetupDiGetDeviceInterfaceDetailW, DIGCF_DEVICEINTERFACE, DIGCF_PRESENT,
    SP_DEVICE_INTERFACE_DATA, SP_DEVICE_INTERFACE_DETAIL_DATA_W,
};
use windows_sys::Win32::Devices::HumanInterfaceDevice::{
    HidD_FreePreparsedData, HidD_GetAttributes, HidD_GetHidGuid, HidD_GetPreparsedData,
    HidP_GetCaps, HIDD_ATTRIBUTES, HIDP_CAPS, HIDP_STATUS_SUCCESS,
};
use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, ReadFile, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};

/// HID usage page and usage of a gamepad's top-level collection [documented: USB HID Usage
/// Tables 1.5, Generic Desktop page 0x01, usage 0x05 Game Pad].
const GENERIC_DESKTOP: u16 = 0x01;
const GAME_PAD: u16 = 0x05;

/// An open handle, closed when dropped.
struct Handle(HANDLE);

// SAFETY: a file handle may be used and closed from any thread.
unsafe impl Send for Handle {}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle came from CreateFileW and is closed only here.
        unsafe { CloseHandle(self.0) };
    }
}

/// Open `path` (a NUL-terminated wide string) with `access` and read/write sharing.
fn open(path: &[u16], access: u32) -> Option<Handle> {
    // SAFETY: `path` is NUL-terminated; the other arguments are plain flags.
    let h = unsafe {
        CreateFileW(path.as_ptr(), access, FILE_SHARE_READ | FILE_SHARE_WRITE, std::ptr::null(), OPEN_EXISTING, 0, std::ptr::null_mut())
    };
    (h != INVALID_HANDLE_VALUE && !h.is_null()).then_some(Handle(h))
}

/// The device's vendor and product id, top-level usage page and usage, and input report
/// length, from a handle opened with no access (which a pad held by another program allows).
fn describe(h: &Handle) -> Option<(u16, u16, u16, u16, usize)> {
    let mut attr = HIDD_ATTRIBUTES { Size: std::mem::size_of::<HIDD_ATTRIBUTES>() as u32, VendorID: 0, ProductID: 0, VersionNumber: 0 };
    // SAFETY: `attr` is a valid HIDD_ATTRIBUTES with its Size set.
    if !unsafe { HidD_GetAttributes(h.0, &mut attr) } {
        return None;
    }
    let mut pre = 0;
    // SAFETY: `pre` receives the preparsed data, freed below.
    if !unsafe { HidD_GetPreparsedData(h.0, &mut pre) } {
        return None;
    }
    let mut caps = HIDP_CAPS::default();
    // SAFETY: `pre` is valid until freed; `caps` is writable.
    let status = unsafe { HidP_GetCaps(pre, &mut caps) };
    // SAFETY: `pre` came from HidD_GetPreparsedData.
    unsafe { HidD_FreePreparsedData(pre) };
    (status == HIDP_STATUS_SUCCESS).then_some((attr.VendorID, attr.ProductID, caps.UsagePage, caps.Usage, usize::from(caps.InputReportByteLength)))
}

/// The device interface paths of every present HID collection, NUL-terminated.
fn hid_paths() -> Vec<Vec<u16>> {
    let mut guid = GUID { data1: 0, data2: 0, data3: 0, data4: [0; 8] };
    // SAFETY: writes the HID class GUID.
    unsafe { HidD_GetHidGuid(&mut guid) };
    // SAFETY: plain arguments; the set is destroyed below.
    let set = unsafe { SetupDiGetClassDevsW(&guid, std::ptr::null(), std::ptr::null_mut(), DIGCF_PRESENT | DIGCF_DEVICEINTERFACE) };
    if set == -1 {
        return Vec::new();
    }
    let mut out = Vec::new();
    for index in 0.. {
        let mut iface = SP_DEVICE_INTERFACE_DATA { cbSize: std::mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32, ..Default::default() };
        // SAFETY: `set` is valid; `iface` has its cbSize set.
        if unsafe { SetupDiEnumDeviceInterfaces(set, std::ptr::null(), &guid, index, &mut iface) } == 0 {
            break;
        }
        let mut size = 0u32;
        // SAFETY: a size query (no buffer); fails with the size wanted.
        unsafe { SetupDiGetDeviceInterfaceDetailW(set, &iface, std::ptr::null_mut(), 0, &mut size, std::ptr::null_mut()) };
        if size < 8 {
            continue;
        }
        // u64 words keep the buffer aligned for the structure's cbSize.
        let mut buf = vec![0u64; (size as usize).div_ceil(8)];
        let detail = buf.as_mut_ptr().cast::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>();
        // SAFETY: `buf` holds `size` bytes, aligned; cbSize is the fixed part's size.
        unsafe { (*detail).cbSize = std::mem::size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32 };
        // SAFETY: as above, with the buffer the size query asked for.
        if unsafe { SetupDiGetDeviceInterfaceDetailW(set, &iface, detail, size, std::ptr::null_mut(), std::ptr::null_mut()) } == 0 {
            continue;
        }
        // The path starts after cbSize and runs to its NUL inside the buffer.
        let words = (size as usize - 4) / 2;
        // SAFETY: DevicePath lies inside `buf`, `words` u16s long at most.
        let path = unsafe { std::slice::from_raw_parts(std::ptr::addr_of!((*detail).DevicePath).cast::<u16>(), words) };
        let end = path.iter().position(|&c| c == 0).unwrap_or(path.len());
        let mut p = path[..end].to_vec();
        p.push(0);
        out.push(p);
    }
    // SAFETY: `set` came from SetupDiGetClassDevsW.
    unsafe { SetupDiDestroyDeviceInfoList(set) };
    out
}

fn shown(path: &[u16]) -> String {
    OsString::from_wide(&path[..path.len().saturating_sub(1)]).to_string_lossy().into_owned()
}

/// Whether a process named `DS4Windows.exe` runs [documented: Microsoft Learn, "Taking a
/// Snapshot and Viewing Processes"].
fn ds4windows_running() -> bool {
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    // SAFETY: plain arguments; the snapshot handle is closed by `Handle`'s drop.
    let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snap == INVALID_HANDLE_VALUE || snap.is_null() {
        return false;
    }
    let snap = Handle(snap);
    let mut entry = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
    // SAFETY: `snap` is a process snapshot; `entry` is writable with its dwSize set.
    let mut more = unsafe { Process32FirstW(snap.0, &mut entry) } != 0;
    while more {
        let name = &entry.szExeFile;
        let end = name.iter().position(|&c| c == 0).unwrap_or(name.len());
        if String::from_utf16_lossy(&name[..end]).eq_ignore_ascii_case("DS4Windows.exe") {
            return true;
        }
        // SAFETY: as for Process32FirstW.
        more = unsafe { Process32NextW(snap.0, &mut entry) } != 0;
    }
    false
}

/// Start the scanning thread, which starts one reading thread per pad.
pub(super) fn spawn(tx: Sender<Message>) {
    let open_now: Arc<Mutex<HashSet<Vec<u16>>>> = Arc::default();
    let result = std::thread::Builder::new().name("ds4-scan".into()).spawn(move || {
        let keys = AtomicU64::new(1);
        let mut refused: HashSet<Vec<u16>> = HashSet::new();
        // The DS4Windows hint: said once a session, looked for every 15th empty scan (30 s).
        let (mut hinted, mut empty_scans) = (false, 0u32);
        loop {
            let mut seen = open_now.lock().is_ok_and(|o| !o.is_empty());
            for path in hid_paths() {
                if open_now.lock().map_or(true, |o| o.contains(&path)) {
                    continue;
                }
                let Some(probe) = open(&path, 0) else { continue };
                let Some((vendor, product, page, usage, len)) = describe(&probe) else { continue };
                drop(probe);
                if !is_ds4(vendor, product) || (page, usage) != (GENERIC_DESKTOP, GAME_PAD) {
                    continue;
                }
                seen = true;
                let Some(h) = open(&path, GENERIC_READ) else {
                    if refused.insert(path.clone()) {
                        bevy::log::warn!(
                            "controller: a DualShock 4 ({vendor:04X}:{product:04X}) is held by another program only for itself \
                             (DS4Windows' Hide DS4 Controller, or HidHide); its virtual pad, if any, is used instead: {}",
                            shown(&path)
                        );
                    }
                    continue;
                };
                refused.remove(&path);
                let key = keys.fetch_add(1, Ordering::Relaxed);
                // Bluetooth's input report is far longer than USB's 64 bytes [documented:
                // docs/spec-notes/dualshock4-input.md].
                let bluetooth = len > 64;
                if !post(&tx, Message::Opened { key, vendor, product, bluetooth }) {
                    return;
                }
                if let Ok(mut o) = open_now.lock() {
                    o.insert(path.clone());
                }
                let (tx, open_now) = (tx.clone(), open_now.clone());
                let started = std::thread::Builder::new().name("ds4-read".into()).spawn(move || {
                    read(&h, len.max(64), key, &tx);
                    drop(h);
                    if let Ok(mut o) = open_now.lock() {
                        o.remove(&path);
                    }
                    post(&tx, Message::Closed { key });
                });
                if let Err(e) = started {
                    bevy::log::warn!("controller: no reading thread for the DualShock 4: {e}");
                }
            }
            // No DualShock 4 to be seen while DS4Windows runs: it hides the pad (Hide DS4
            // Controller, HidHide) and only its virtual Xbox pad is left, which the game
            // still uses [observed: Light's log nvforever-20261212-102854-25664.log].
            if seen {
                empty_scans = 0;
            } else if !hinted {
                if empty_scans % 15 == 0 && ds4windows_running() {
                    bevy::log::warn!(
                        "controller: PS4 pad hidden by DS4Windows (Hide DS4 Controller / HidHide): close DS4Windows \
                         or whitelist nvforever.exe; using its virtual Xbox pad"
                    );
                    hinted = true;
                    // On screen too (nvf_play::pad::input_watch).
                    if !post(&tx, Message::HiddenByDs4Windows) {
                        return;
                    }
                }
                empty_scans = empty_scans.wrapping_add(1);
            }
            std::thread::sleep(SCAN_EVERY);
        }
    });
    if let Err(e) = result {
        bevy::log::warn!("controller: the DualShock 4 reader did not start: {e}");
    }
}

/// Read reports until the read fails or the game stops listening.
fn read(h: &Handle, len: usize, key: u64, tx: &Sender<Message>) {
    let mut buf = vec![0u8; len];
    let mut forward = Forward::new(key);
    loop {
        let mut got = 0u32;
        // SAFETY: `buf` is `len` bytes; the handle was opened without overlapped I/O, so the
        // call blocks until a report arrives or the device goes away.
        let ok = unsafe { ReadFile(h.0, buf.as_mut_ptr(), buf.len() as u32, &mut got, std::ptr::null_mut()) };
        if ok == 0 {
            return;
        }
        if let Some(m) = forward.report(&buf[..got as usize]) {
            if !post(tx, m) {
                return;
            }
        }
    }
}
