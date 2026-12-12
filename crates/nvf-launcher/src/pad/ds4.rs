//! A PS4 pad (DualShock 4) on the launcher without DS4Windows or Steam (Nuclear Sunset fork):
//! read over HID, as the game's own reader does (`engine/nvforever/src/sony_pad.rs`,
//! docs/spec-notes/dualshock4-input.md), and turned into the XInput button bits the rest of
//! [`super`] works with. Windows only; a pad DS4Windows presents as an Xbox pad is still read
//! through XInput too, and the two give the same buttons.

use super::{A, B, DOWN, LB, LEFT, LT, RB, RIGHT, RT, UP, VIEW};

/// Sony's USB vendor id.
pub const SONY: u16 = 0x054C;
/// The DualShock 4's product ids: the first model, the second model, and Sony's USB
/// wireless adapter.
pub const DS4_PRODUCTS: [u16; 3] = [0x05C4, 0x09CC, 0x0BA0];

/// XInput's other button bits, for a DS4's Square, Triangle and Options.
const X: u32 = 0x4000;
const Y: u32 = 0x8000;
const START: u32 = 0x0010;

/// How far a stick byte (0..=255, 128 at rest) must lean to count as a direction: the same
/// share of its travel as XInput's 16 000 of 32 767.
const STICK_LEAN: i16 = 62;
/// How far an analog trigger (0..=255) must be pulled, as XInput's.
const TRIGGER_PULL: u8 = 100;

/// Whether `vendor`/`product` is a DualShock 4.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn is_ds4(vendor: u16, product: u16) -> bool {
    vendor == SONY && DS4_PRODUCTS.contains(&product)
}

/// A report's buttons as XInput bits (left stick and triggers folded in as in
/// [`super::read`]), or `None` for a report of another kind or one too short: report `0x01`
/// (USB, and Bluetooth before the pad is switched) has the controls from byte 1, report
/// `0x11` (Bluetooth once switched) from byte 3.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn buttons(report: &[u8]) -> Option<u32> {
    let at = match report.first()? {
        0x01 => 1,
        0x11 => 3,
        _ => return None,
    };
    let d = report.get(at..at + 9)?;
    let (lx, ly, hat, face, shoulder, l2, r2) = (d[0], d[1], d[4] & 0x0F, d[4] >> 4, d[5], d[7], d[8]);
    let mut b = 0;
    // The D-pad: 0 up, then clockwise in eighths to 7 up-left; 8 or more none.
    let (up, right, down, left) = match hat {
        0 => (true, false, false, false),
        1 => (true, true, false, false),
        2 => (false, true, false, false),
        3 => (false, true, true, false),
        4 => (false, false, true, false),
        5 => (false, false, true, true),
        6 => (false, false, false, true),
        7 => (true, false, false, true),
        _ => (false, false, false, false),
    };
    // Sticks are 0 at the top, so a small Y is up.
    let (sx, sy) = (i16::from(lx) - 128, i16::from(ly) - 128);
    for (on, bit) in [
        (up || sy < -STICK_LEAN, UP),
        (down || sy > STICK_LEAN, DOWN),
        (left || sx < -STICK_LEAN, LEFT),
        (right || sx > STICK_LEAN, RIGHT),
        // Face nibble: Square 0, Cross 1, Circle 2, Triangle 3.
        (face & 1 != 0, X),
        (face & 2 != 0, A),
        (face & 4 != 0, B),
        (face & 8 != 0, Y),
        // Shoulder byte: L1 0, R1 1, Share 4, Options 5.
        (shoulder & 0x01 != 0, LB),
        (shoulder & 0x02 != 0, RB),
        (shoulder & 0x10 != 0, VIEW),
        (shoulder & 0x20 != 0, START),
        (l2 > TRIGGER_PULL, LT),
        (r2 > TRIGGER_PULL, RT),
    ] {
        if on {
            b |= bit;
        }
    }
    Some(b)
}

/// The buttons of every connected DualShock 4 together, or `None` with none connected.
/// The first call starts the reader.
#[cfg(windows)]
pub fn read() -> Option<u32> {
    let pads = windows::pads();
    let pads = pads.lock().ok()?;
    (!pads.is_empty()).then(|| pads.values().fold(0, |all, b| all | b))
}

#[cfg(not(windows))]
#[allow(dead_code)] // the launcher reads a DualShock 4 on Windows only
pub fn read() -> Option<u32> {
    None
}

/// Whether DS4Windows runs while no DualShock 4 can be seen (it hides the pad).
#[cfg(windows)]
pub fn hidden_by_ds4windows() -> bool {
    windows::HIDDEN.load(std::sync::atomic::Ordering::Relaxed)
}

#[cfg(not(windows))]
pub fn hidden_by_ds4windows() -> bool {
    false
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod windows {
    //! SetupAPI lists the HID device interfaces, `hid.dll` gives each one's vendor, product
    //! and top-level usage, and a DualShock 4's gamepad collection is opened for reading with
    //! read and write sharing, so Steam, DS4Windows, Windows and the game keep their own
    //! access [documented: Microsoft Learn, "Finding and Opening a HID Collection",
    //! "Obtaining HID Reports"]. Each open pad gets a thread of its own blocked in
    //! `ReadFile`, which ends when the read fails (the pad unplugged or switched off).

    use std::collections::{HashMap, HashSet};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex, OnceLock};
    use std::time::Duration;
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

    /// HID usage page and usage of a gamepad's top-level collection [documented: USB HID
    /// Usage Tables 1.5, Generic Desktop page 0x01, usage 0x05 Game Pad].
    const GENERIC_DESKTOP: u16 = 0x01;
    const GAME_PAD: u16 = 0x05;
    /// How often the reader looks for newly connected pads.
    const SCAN_EVERY: Duration = Duration::from_secs(2);

    /// Each open pad's buttons, by its device path.
    type Pads = Arc<Mutex<HashMap<Vec<u16>, u32>>>;

    /// The pads the reader has open, started on the first call.
    pub fn pads() -> Pads {
        static PADS: OnceLock<Pads> = OnceLock::new();
        PADS.get_or_init(|| {
            let pads = Pads::default();
            let scan = pads.clone();
            // No reader is no PS4 pad on the launcher; XInput still works.
            let _ = std::thread::Builder::new().name("ds4-scan".into()).spawn(move || scan_forever(&scan));
            pads
        })
        .clone()
    }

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
    /// length, from a handle opened with no access (which a pad held by another program
    /// allows).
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

    /// Look for pads every [`SCAN_EVERY`], starting a reading thread for each new one.
    fn scan_forever(pads: &Pads) {
        let reading: Arc<Mutex<HashSet<Vec<u16>>>> = Arc::default();
        let mut empty_scans = 0u32;
        loop {
            let mut seen = reading.lock().is_ok_and(|r| !r.is_empty());
            for path in hid_paths() {
                if reading.lock().map_or(true, |r| r.contains(&path)) {
                    continue;
                }
                let Some(probe) = open(&path, 0) else { continue };
                let Some((vendor, product, page, usage, len)) = describe(&probe) else { continue };
                drop(probe);
                if !super::is_ds4(vendor, product) || (page, usage) != (GENERIC_DESKTOP, GAME_PAD) {
                    continue;
                }
                seen = true;
                // Held by another program only for itself (DS4Windows' Hide DS4 Controller,
                // HidHide): its virtual Xbox pad, if any, is read through XInput instead.
                let Some(h) = open(&path, GENERIC_READ) else { continue };
                if let Ok(mut r) = reading.lock() {
                    r.insert(path.clone());
                }
                let (pads, reading) = (pads.clone(), reading.clone());
                // No thread is this pad unread until it is plugged in again.
                let _ = std::thread::Builder::new().name("ds4-read".into()).spawn(move || {
                    read_reports(&h, len.max(64), &path, &pads);
                    drop(h);
                    if let Ok(mut p) = pads.lock() {
                        p.remove(&path);
                    }
                    if let Ok(mut r) = reading.lock() {
                        r.remove(&path);
                    }
                });
            }
            // No DualShock 4 to be seen while DS4Windows runs: it hides the pad (Hide DS4
            // Controller, HidHide). Looked for every 15th empty scan (30 s).
            if seen {
                empty_scans = 0;
                HIDDEN.store(false, Ordering::Relaxed);
            } else {
                if empty_scans.is_multiple_of(15) {
                    HIDDEN.store(ds4windows_running(), Ordering::Relaxed);
                }
                empty_scans = empty_scans.wrapping_add(1);
            }
            std::thread::sleep(SCAN_EVERY);
        }
    }

    /// Set while DS4Windows runs and no DualShock 4 can be seen.
    pub static HIDDEN: AtomicBool = AtomicBool::new(false);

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

    /// Keep the pad's buttons in `pads` until a read fails.
    fn read_reports(h: &Handle, len: usize, path: &[u16], pads: &Pads) {
        let mut buf = vec![0u8; len];
        loop {
            let mut got = 0u32;
            // SAFETY: `buf` is `len` bytes; the handle was opened without overlapped I/O, so
            // the call blocks until a report arrives or the device goes away.
            let ok = unsafe { ReadFile(h.0, buf.as_mut_ptr(), buf.len() as u32, &mut got, std::ptr::null_mut()) };
            if ok == 0 {
                return;
            }
            if let Some(b) = super::buttons(&buf[..got as usize]) {
                if let Ok(mut p) = pads.lock() {
                    p.insert(path.to_vec(), b);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A USB report (64 bytes, id 0x01) with the controls from byte 1.
    fn usb(lx: u8, ly: u8, b5: u8, b6: u8, l2: u8, r2: u8) -> Vec<u8> {
        let mut r = vec![0u8; 64];
        r[..10].copy_from_slice(&[0x01, lx, ly, 128, 128, b5, b6, 0, l2, r2]);
        r
    }

    #[test]
    fn usb_report_buttons() {
        assert_eq!(buttons(&usb(128, 128, 0x08, 0, 0, 0)), Some(0), "at rest");
        // Cross and Circle, L1 and Options, both triggers pulled.
        assert_eq!(buttons(&usb(128, 128, 0x08 | 0x20 | 0x40, 0x01 | 0x20, 200, 255)), Some(A | B | LB | START | LT | RT));
        // Square, Triangle, R1, Share; triggers barely pulled.
        assert_eq!(buttons(&usb(128, 128, 0x08 | 0x10 | 0x80, 0x02 | 0x10, 50, 100)), Some(X | Y | RB | VIEW));
    }

    #[test]
    fn hat_diagonals_and_none() {
        let hat = |h: u8| buttons(&usb(128, 128, h, 0, 0, 0)).unwrap();
        assert_eq!(hat(0), UP);
        assert_eq!(hat(1), UP | RIGHT);
        assert_eq!(hat(3), RIGHT | DOWN);
        assert_eq!(hat(5), DOWN | LEFT);
        assert_eq!(hat(7), UP | LEFT);
        assert_eq!(hat(8), 0);
        assert_eq!(hat(15), 0);
    }

    #[test]
    fn stick_dead_zone() {
        let stick = |x: u8, y: u8| buttons(&usb(x, y, 0x08, 0, 0, 0)).unwrap();
        assert_eq!(stick(128 + 62, 128 - 62), 0, "inside the dead zone");
        assert_eq!(stick(127, 129), 0);
        assert_eq!(stick(255, 128), RIGHT);
        assert_eq!(stick(0, 128), LEFT);
        assert_eq!(stick(128, 0), UP, "Y is 0 at the top");
        assert_eq!(stick(128, 255), DOWN);
        assert_eq!(stick(0, 0), UP | LEFT);
    }

    #[test]
    fn bluetooth_reports() {
        // Short Bluetooth report 0x01 (before the pad is switched): laid out as USB's.
        let mut short = vec![0u8; 10];
        short.copy_from_slice(&[0x01, 128, 128, 128, 128, 0x20 | 0x02, 0, 0, 0, 0]);
        assert_eq!(buttons(&short), Some(A | RIGHT));
        // Extended report 0x11: two more bytes before the controls.
        let mut long = vec![0u8; 78];
        long[..12].copy_from_slice(&[0x11, 0xC0, 0x00, 128, 0, 128, 128, 0x08 | 0x40, 0x01, 0, 0, 0]);
        assert_eq!(buttons(&long), Some(UP | B | LB));
    }

    #[test]
    fn other_or_short_reports_are_ignored() {
        assert_eq!(buttons(&[]), None);
        assert_eq!(buttons(&[0x05, 0, 0, 0, 0, 0, 0, 0, 0, 0]), None);
        assert_eq!(buttons(&[0x11, 0, 0, 128, 128]), None);
        assert!(is_ds4(0x054C, 0x09CC) && !is_ds4(0x054C, 0x0CE6) && !is_ds4(0x045E, 0x05C4));
    }
}
