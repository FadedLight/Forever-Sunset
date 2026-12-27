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

/// Buttons held with no change for this long, the window focused, look stuck (seconds).
pub const STUCK_AFTER: f64 = 15.0;

#[derive(Default)]
pub struct Pad {
    held: u32,
    next_repeat: f64,
    /// When what is down last changed with the window focused; none while it was away.
    changed_at: Option<f64>,
}

impl Pad {
    /// The buttons that act now: those newly down, and a held direction as it repeats.
    pub fn pressed(&mut self, down: u32, now: f64) -> u32 {
        if self.changed_at.is_none() || down != self.held {
            self.changed_at = Some(now);
        }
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
        self.changed_at = None;
    }

    /// The buttons held with no change for [`STUCK_AFTER`] seconds of focus; none if nothing.
    pub fn stuck(&self, now: f64) -> Option<u32> {
        let at = self.changed_at?;
        (self.held != 0 && now - at >= STUCK_AFTER).then_some(self.held)
    }
}

/// A short name for the buttons in `bits`, for the stuck warning.
pub fn names(bits: u32) -> String {
    let all = [(UP, "Up"), (DOWN, "Down"), (LEFT, "Left"), (RIGHT, "Right"), (A, "A/Cross"), (B, "B/Circle"), (LB, "LB/L1"), (RB, "RB/R1"), (LT, "LT/L2"), (RT, "RT/R2"), (VIEW, "View/Share")];
    let list: Vec<&str> = all.iter().filter(|(b, _)| bits & b != 0).map(|(_, n)| *n).collect();
    if list.is_empty() {
        "a button".into()
    } else {
        list.join(" + ")
    }
}

/// Whether DS4Windows hides a PS4 pad from the launcher: DS4Windows.exe runs and the
/// DualShock 4 reader has seen none for a while.
pub fn hidden_by_ds4windows() -> bool {
    ds4::hidden_by_ds4windows()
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

    #[test]
    fn a_button_held_unchanged_with_focus_looks_stuck() {
        let mut p = Pad::default();
        p.pressed(DOWN, 0.0);
        p.pressed(DOWN, 14.0);
        assert_eq!(p.stuck(14.0), None);
        p.pressed(DOWN, 15.5);
        assert_eq!(p.stuck(15.5), Some(DOWN));
        assert_eq!(names(DOWN | A), "Down + A/Cross");
        // A change starts the time again; nothing held is never stuck.
        p.pressed(DOWN | A, 16.0);
        assert_eq!(p.stuck(20.0), None);
        p.pressed(0, 20.0);
        assert_eq!(p.stuck(99.0), None);
        // Time away from the window does not count.
        p.pressed(RIGHT, 100.0);
        p.hold(RIGHT);
        assert_eq!(p.stuck(200.0), None);
        p.pressed(RIGHT, 200.0);
        assert_eq!(p.stuck(210.0), None);
    }
}
