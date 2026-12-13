//! NVForever patch (sony pads): pads the engine reads itself, hidden from gilrs.
//!
//! On Windows, NVForever reads a DualShock 4 straight from its HID reports
//! (`nvforever::sony_pad`), because the Windows.Gaming.Input path gilrs uses gets nothing,
//! or only a stale D-pad, from a DualShock 4 that Steam or DS4Windows has switched to its
//! extended report. While the engine has such a pad open it hides it here by vendor and
//! product id: gilrs then neither lists it ([`crate::Gilrs::gamepads`]) nor returns its
//! events ([`crate::Gilrs::next_event`]), so the same pad never arrives twice, once of
//! them stuck. Every other pad (virtual Xbox pads included) is untouched.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

static HIDDEN: Mutex<Vec<(u16, u16)>> = Mutex::new(Vec::new());
static ANY: AtomicBool = AtomicBool::new(false);

fn list() -> std::sync::MutexGuard<'static, Vec<(u16, u16)>> {
    HIDDEN.lock().unwrap_or_else(|e| e.into_inner())
}

/// Hide the pads with this vendor and product id (counted: each `hide` wants its `show`).
pub fn hide(vendor: u16, product: u16) {
    let mut l = list();
    l.push((vendor, product));
    ANY.store(true, Ordering::Relaxed);
}

/// Undo one [`hide`] of this vendor and product id.
pub fn show(vendor: u16, product: u16) {
    let mut l = list();
    if let Some(i) = l.iter().position(|p| *p == (vendor, product)) {
        l.swap_remove(i);
    }
    ANY.store(!l.is_empty(), Ordering::Relaxed);
}

/// Whether anything is hidden (a cheap check before [`is_hidden`]).
pub fn any() -> bool {
    ANY.load(Ordering::Relaxed)
}

/// Whether a pad with these ids is hidden. A pad with no vendor or product id never is.
pub fn is_hidden(vendor: Option<u16>, product: Option<u16>) -> bool {
    match (vendor, product) {
        (Some(v), Some(p)) => list().contains(&(v, p)),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hide_and_show_are_counted_per_id() {
        assert!(!is_hidden(Some(0x054c), Some(0x09cc)));
        hide(0x054c, 0x09cc);
        hide(0x054c, 0x09cc);
        assert!(any() && is_hidden(Some(0x054c), Some(0x09cc)));
        assert!(
            !is_hidden(Some(0x054c), Some(0x05c4)),
            "another product stays"
        );
        assert!(!is_hidden(None, Some(0x09cc)), "no vendor id: never hidden");
        show(0x054c, 0x09cc);
        assert!(
            is_hidden(Some(0x054c), Some(0x09cc)),
            "one of two pads still open"
        );
        show(0x054c, 0x09cc);
        assert!(!any() && !is_hidden(Some(0x054c), Some(0x09cc)));
    }
}
