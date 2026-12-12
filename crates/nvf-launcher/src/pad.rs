//! A controller on the launcher (Nuclear Sunset fork): XInput read on Windows, turned into
//! the keys egui already moves its focus with. An Xbox pad, any pad DS4Windows presents
//! as one, and a PS4 pad (DualShock 4) read over HID ([`ds4`]); other pads are not read.

mod ds4;

/// The pad's buttons, as XInput's `wButtons` bits, with the left stick and the triggers
/// folded in.
pub const UP: u32 = 0x0001;
pub const DOWN: u32 = 0x0002;
pub const LEFT: u32 = 0x0004;
pub const RIGHT: u32 = 0x0008;
pub const LB: u32 = 0x0100;
pub const RB: u32 = 0x0200;
/// View (Share): full screen.
pub const VIEW: u32 = 0x0020;
pub const A: u32 = 0x1000;
pub const B: u32 = 0x2000;
// Read only by the Windows (XInput) pad code below.
#[cfg_attr(not(windows), allow(dead_code))]
pub const LT: u32 = 0x1_0000;
#[cfg_attr(not(windows), allow(dead_code))]
pub const RT: u32 = 0x2_0000;

/// A held direction repeats after this long, then this often (seconds).
const REPEAT_AFTER: f64 = 0.4;
const REPEAT_EVERY: f64 = 0.12;

#[derive(Default)]
pub struct Pad {
    held: u32,
    next_repeat: f64,
}

impl Pad {
    /// The buttons that act now: those newly down, and a held direction as it repeats.
    pub fn pressed(&mut self, down: u32, now: f64) -> u32 {
        let new = down & !self.held;
        let moves = down & (UP | DOWN | LEFT | RIGHT);
        let mut out = new;
        if new != 0 {
            self.next_repeat = now + REPEAT_AFTER;
        } else if moves != 0 && now >= self.next_repeat {
            self.next_repeat = now + REPEAT_EVERY;
            out |= moves;
        }
        self.held = down;
        out
    }

    /// Forget what is held, so a button down while the window was away does not act.
    pub fn hold(&mut self, down: u32) {
        self.held = down;
        self.next_repeat = f64::MAX;
    }
}

/// The buttons of the pad in XInput slot `slot` (0 to 3); with no slot, those of the first
/// connected XInput pad and of every DualShock 4 together. `None` with no such pad.
#[cfg(windows)]
pub fn read(slot: Option<u32>) -> Option<u32> {
    let xinput = read_xinput(slot);
    if slot.is_some() {
        return xinput;
    }
    match (xinput, ds4::read()) {
        (Some(a), Some(b)) => Some(a | b),
        (a, b) => a.or(b),
    }
}

/// The buttons of the pad in XInput slot `slot` (0 to 3), or of the first connected one.
#[cfg(windows)]
#[allow(unsafe_code)]
fn read_xinput(slot: Option<u32>) -> Option<u32> {
    use windows_sys::Win32::UI::Input::XboxController::{XInputGetState, XINPUT_STATE};
    (0..4).filter(|i| slot.is_none_or(|s| s == *i)).find_map(|i| {
        // SAFETY: XINPUT_STATE is plain integers, so zero is a value of it.
        let mut s: XINPUT_STATE = unsafe { std::mem::zeroed() };
        // SAFETY: `s` is a live XINPUT_STATE the call writes into.
        if unsafe { XInputGetState(i, &mut s) } != 0 {
            return None;
        }
        let g = s.Gamepad;
        let mut b = u32::from(g.wButtons);
        for (on, bit) in [(g.sThumbLY > 16_000, UP), (g.sThumbLY < -16_000, DOWN), (g.sThumbLX < -16_000, LEFT), (g.sThumbLX > 16_000, RIGHT), (g.bLeftTrigger > 100, LT), (g.bRightTrigger > 100, RT)] {
            if on {
                b |= bit;
            }
        }
        Some(b)
    })
}

#[cfg(not(windows))]
pub fn read(_slot: Option<u32>) -> Option<u32> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_acts_once_and_a_held_direction_repeats() {
        let mut p = Pad::default();
        assert_eq!(p.pressed(A | DOWN, 0.0), A | DOWN);
        assert_eq!(p.pressed(A | DOWN, 0.2), 0);
        assert_eq!(p.pressed(A | DOWN, 0.5), DOWN);
        assert_eq!(p.pressed(0, 0.6), 0);
        p.hold(A);
        assert_eq!(p.pressed(A, 9.0), 0, "held from before the window had focus");
    }
}
