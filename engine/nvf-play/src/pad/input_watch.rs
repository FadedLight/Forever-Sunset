//! Warnings about the controller the player can act on (Light, 2026-12-12: "make a warning
//! inside the launcher/game if it detects issue with input"): each said at most once a
//! session, in the log and as a corner message (`crate::corner_messages`), never a dialog,
//! and never changing how input is read.
//!
//! - **Hidden by DS4Windows**: the DualShock 4 reader (`nvforever` `sony_pad`) sees no PS4
//!   pad while `DS4Windows.exe` runs and reports it ([`InputWatch::ds4windows_hides`]).
//! - **Stuck input**: an axis past [`STUCK_AXIS`] or a button held, while nothing at all came
//!   from that pad for [`STUCK_SECONDS`] of time with the game focused. A real stick held over
//!   still jitters and sends events; a phantom's does not.
//! - **Read twice**: two gamepads with the same vendor and product pressing the same button
//!   within [`TWIN_SECONDS`] of each other, [`TWIN_HITS`] times: one pad read through two
//!   paths. Two players' identical pads (split screen) do not press together that often.
//! - Not done: "connected but sending no input". A pad that sends nothing is also a pad left
//!   on the desk while the player uses the keyboard, so it would warn falsely.
//!
//! The detection is [`InputWatch::frame`], a pure function of a frame's events, so it is
//! tested over timelines below; [`watch`] feeds it from Bevy.

use bevy::input::gamepad::{Gamepad, RawGamepadEvent};
use bevy::prelude::*;
use std::collections::HashMap;

/// An axis further over than this counts as held over.
pub const STUCK_AXIS: f32 = 0.9;
/// A button above this counts as held.
pub const BUTTON_DOWN: f32 = 0.5;
/// Focused seconds with nothing from a pad holding an input before it is called stuck.
pub const STUCK_SECONDS: f32 = 15.0;
/// Two presses of one button on two gamepads this close together are one press read twice.
pub const TWIN_SECONDS: f32 = 0.1;
/// Presses read twice before it is said.
pub const TWIN_HITS: u32 = 3;

/// What is wrong, for the player.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Warning {
    Ds4WindowsHides,
    Stuck { pad: String, input: String },
    ReadTwice { pad: String },
}

impl Warning {
    pub fn text(&self) -> String {
        match self {
            Warning::Ds4WindowsHides => "PS4 pad hidden by DS4Windows: close DS4Windows or turn off Hide DS4 Controller \
                                         (or whitelist nvforever.exe in HidHide)"
                .to_string(),
            Warning::Stuck { pad, input } => format!("Controller input looks stuck: {input} on {pad} held with no change for {STUCK_SECONDS:.0} s"),
            Warning::ReadTwice { pad } => format!("Same controller read twice: {pad} shows up as two pads"),
        }
    }

    fn kind(&self) -> usize {
        match self {
            Warning::Ds4WindowsHides => 0,
            Warning::Stuck { .. } => 1,
            Warning::ReadTwice { .. } => 2,
        }
    }
}

/// One input of a pad changing, as the frame's events give it.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    /// The gamepad (its entity's bits).
    pub pad: u64,
    /// The input's name, for the warning.
    pub input: String,
    pub axis: bool,
    pub value: f32,
}

/// A gamepad's name and USB ids, where known.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PadInfo {
    pub name: String,
    pub ids: Option<(u16, u16)>,
}

#[derive(Default)]
struct PadWatch {
    /// Each input's last value.
    values: HashMap<String, (bool, f32)>,
    /// Focused seconds since the pad's last event.
    quiet: f32,
}

/// The session's watch over the pads.
#[derive(Resource, Default)]
pub struct InputWatch {
    said: [bool; 3],
    pads: HashMap<u64, PadWatch>,
    /// The last press of each (ids, button) and on which pad, for the twin check.
    presses: HashMap<((u16, u16), String), (u64, f32)>,
    twin_hits: u32,
    /// Set by the DualShock 4 reader; said on the next frame.
    ds4windows: bool,
}

impl InputWatch {
    /// The DualShock 4 reader saw no PS4 pad while DS4Windows runs.
    pub fn ds4windows_hides(&mut self) {
        self.ds4windows = true;
    }

    fn say(&mut self, w: Warning, out: &mut Vec<Warning>) {
        if !self.said[w.kind()] {
            self.said[w.kind()] = true;
            out.push(w);
        }
    }

    /// One frame `dt` seconds long ending at `now`: its events, whether the game had the
    /// focus, and the pads connected. The warnings to give now.
    pub fn frame(&mut self, now: f32, dt: f32, focused: bool, events: &[Event], pads: &HashMap<u64, PadInfo>) -> Vec<Warning> {
        let mut out = Vec::new();
        if std::mem::take(&mut self.ds4windows) {
            self.say(Warning::Ds4WindowsHides, &mut out);
        }
        self.pads.retain(|id, _| pads.contains_key(id));
        for e in events {
            let w = self.pads.entry(e.pad).or_default();
            w.quiet = 0.0;
            let was = w.values.insert(e.input.clone(), (e.axis, e.value)).map_or(0.0, |v| v.1);
            // A press (not a change while held), for the twin check.
            if !e.axis && e.value > BUTTON_DOWN && was <= BUTTON_DOWN {
                if let Some(ids) = pads.get(&e.pad).and_then(|p| p.ids) {
                    let key = (ids, e.input.clone());
                    if let Some(&(other, at)) = self.presses.get(&key) {
                        if other != e.pad && now - at <= TWIN_SECONDS {
                            self.twin_hits += 1;
                        }
                    }
                    self.presses.insert(key, (e.pad, now));
                }
            }
        }
        if self.twin_hits >= TWIN_HITS {
            let pad = events.iter().find_map(|e| pads.get(&e.pad)).map_or_else(|| "a controller".to_string(), |p| p.name.clone());
            self.say(Warning::ReadTwice { pad }, &mut out);
        }
        for (id, w) in &mut self.pads {
            if focused && !events.iter().any(|e| e.pad == *id) {
                w.quiet += dt;
            }
        }
        let stuck = self.pads.iter().filter(|(_, w)| w.quiet >= STUCK_SECONDS).find_map(|(id, w)| {
            let held = w.values.iter().find(|(_, (axis, v))| if *axis { v.abs() > STUCK_AXIS } else { *v > BUTTON_DOWN });
            held.map(|(input, _)| (*id, input.clone()))
        });
        if let Some((id, input)) = stuck {
            let pad = pads.get(&id).map_or_else(|| "a controller".to_string(), |p| p.name.clone());
            self.say(Warning::Stuck { pad, input }, &mut out);
        }
        out
    }
}

/// Feeds [`InputWatch`] from the frame's raw gamepad events and gives its warnings.
pub fn watch(
    time: Res<Time<Real>>,
    mut state: ResMut<InputWatch>,
    mut raw: MessageReader<RawGamepadEvent>,
    gamepads: Query<(Entity, &Gamepad, Option<&Name>)>,
    windows: Query<&Window>,
    mut corner: Option<ResMut<crate::corner_messages::CornerMessages>>,
) {
    let events: Vec<Event> = raw
        .read()
        .filter_map(|e| match e {
            RawGamepadEvent::Button(b) => Some(Event { pad: b.gamepad.to_bits(), input: format!("{:?}", b.button), axis: false, value: b.value }),
            RawGamepadEvent::Axis(a) => Some(Event { pad: a.gamepad.to_bits(), input: format!("{:?}", a.axis), axis: true, value: a.value }),
            RawGamepadEvent::Connection(_) => None,
        })
        .collect();
    let pads: HashMap<u64, PadInfo> = gamepads
        .iter()
        .map(|(e, g, name)| {
            let ids = g.vendor_id().zip(g.product_id());
            (e.to_bits(), PadInfo { name: name.map_or_else(|| format!("controller {e}"), |n| n.to_string()), ids })
        })
        .collect();
    let focused = windows.iter().any(|w| w.focused);
    for w in state.frame(time.elapsed_secs(), time.delta_secs(), focused, &events, &pads) {
        let text = w.text();
        warn!("controller: {text}");
        if let Some(c) = corner.as_deref_mut() {
            c.push(crate::script_events::Note::from(text));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pads(list: &[(u64, Option<(u16, u16)>)]) -> HashMap<u64, PadInfo> {
        list.iter().map(|(id, ids)| (*id, PadInfo { name: format!("pad {id}"), ids: *ids })).collect()
    }

    fn button(pad: u64, value: f32) -> Event {
        Event { pad, input: "South".into(), axis: false, value }
    }

    fn axis(pad: u64, value: f32) -> Event {
        Event { pad, input: "LeftStickY".into(), axis: true, value }
    }

    /// Runs `secs` of frames of 0.1 s with no events; the warnings given.
    fn idle(w: &mut InputWatch, from: f32, secs: f32, focused: bool, p: &HashMap<u64, PadInfo>) -> Vec<Warning> {
        let mut out = Vec::new();
        let mut t = from;
        while t < from + secs {
            t += 0.1;
            out.extend(w.frame(t, 0.1, focused, &[], p));
        }
        out
    }

    #[test]
    fn ds4windows_hint_once() {
        let mut w = InputWatch::default();
        let p = pads(&[]);
        w.ds4windows_hides();
        assert_eq!(w.frame(1.0, 0.1, true, &[], &p), vec![Warning::Ds4WindowsHides]);
        w.ds4windows_hides();
        assert!(w.frame(1.1, 0.1, true, &[], &p).is_empty(), "said once a session");
    }

    #[test]
    fn a_stick_held_over_with_nothing_else_is_stuck() {
        let mut w = InputWatch::default();
        let p = pads(&[(1, None)]);
        assert!(w.frame(0.0, 0.1, true, &[axis(1, -1.0)], &p).is_empty());
        assert!(idle(&mut w, 0.0, 14.0, true, &p).is_empty());
        let out = idle(&mut w, 14.0, 2.0, true, &p);
        assert_eq!(out, vec![Warning::Stuck { pad: "pad 1".into(), input: "LeftStickY".into() }]);
    }

    #[test]
    fn not_stuck_when_centred_moving_or_unfocused() {
        let p = pads(&[(1, None)]);
        // Centred: nothing is held.
        let mut w = InputWatch::default();
        w.frame(0.0, 0.1, true, &[axis(1, 0.02)], &p);
        assert!(idle(&mut w, 0.0, 30.0, true, &p).is_empty());
        // Held over but jittering (a real stick): events keep coming.
        let mut w = InputWatch::default();
        let mut t = 0.0;
        while t < 30.0 {
            t += 0.1;
            let v = if (t * 10.0) as i32 % 2 == 0 { -1.0 } else { -0.99 };
            assert!(w.frame(t, 0.1, true, &[axis(1, v)], &p).is_empty());
        }
        // Held over while the game is in the background: not counted.
        let mut w = InputWatch::default();
        w.frame(0.0, 0.1, true, &[axis(1, -1.0)], &p);
        assert!(idle(&mut w, 0.0, 60.0, false, &p).is_empty());
        // A button held, then let go before the time is up.
        let mut w = InputWatch::default();
        w.frame(0.0, 0.1, true, &[button(1, 1.0)], &p);
        assert!(idle(&mut w, 0.0, 10.0, true, &p).is_empty());
        w.frame(10.1, 0.1, true, &[button(1, 0.0)], &p);
        assert!(idle(&mut w, 10.1, 30.0, true, &p).is_empty());
    }

    #[test]
    fn a_held_button_is_stuck_once() {
        let mut w = InputWatch::default();
        let p = pads(&[(1, None)]);
        w.frame(0.0, 0.1, true, &[button(1, 1.0)], &p);
        let out = idle(&mut w, 0.0, 40.0, true, &p);
        assert_eq!(out.len(), 1, "{out:?}");
        assert!(matches!(&out[0], Warning::Stuck { input, .. } if input == "South"));
    }

    #[test]
    fn one_pad_read_twice() {
        let mut w = InputWatch::default();
        let ds4 = Some((0x054C, 0x09CC));
        let p = pads(&[(1, ds4), (2, ds4)]);
        let mut out = Vec::new();
        for i in 0..3 {
            let t = i as f32;
            out.extend(w.frame(t, 0.1, true, &[button(1, 1.0), button(2, 1.0)], &p));
            out.extend(w.frame(t + 0.5, 0.1, true, &[button(1, 0.0), button(2, 0.0)], &p));
        }
        assert_eq!(out, vec![Warning::ReadTwice { pad: "pad 1".into() }]);
    }

    #[test]
    fn two_players_or_unknown_ids_are_not_twins() {
        let ds4 = Some((0x054C, 0x09CC));
        // Two identical pads pressing at different times (two players).
        let mut w = InputWatch::default();
        let p = pads(&[(1, ds4), (2, ds4)]);
        for i in 0..10 {
            let t = i as f32;
            assert!(w.frame(t, 0.1, true, &[button(1, 1.0)], &p).is_empty());
            assert!(w.frame(t + 0.3, 0.1, true, &[button(2, 1.0), button(1, 0.0)], &p).is_empty());
            assert!(w.frame(t + 0.6, 0.1, true, &[button(2, 0.0)], &p).is_empty());
        }
        // Pads with no ids are never paired.
        let mut w = InputWatch::default();
        let p = pads(&[(1, None), (2, None)]);
        for i in 0..5 {
            let t = i as f32;
            assert!(w.frame(t, 0.1, true, &[button(1, 1.0), button(2, 1.0)], &p).is_empty());
            assert!(w.frame(t + 0.5, 0.1, true, &[button(1, 0.0), button(2, 0.0)], &p).is_empty());
        }
    }
}
