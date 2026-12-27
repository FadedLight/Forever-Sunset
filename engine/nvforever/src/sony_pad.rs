//! A DualShock 4 read straight from its HID input reports, on Windows.
//!
//! Why: Bevy's gamepad backend (gilrs) reads pads on Windows through Windows.Gaming.Input,
//! which sees a DualShock 4 only as a generic HID pad. Once Steam (PlayStation controller
//! support) or DS4Windows has switched the pad to its extended report, that generic path
//! gets nothing, or only a stale D-pad [observed: the owner's game logs of 2026-12-04, 10:54Z
//! "only the D-pad arrives, sticks 0.00" and 23:44Z "zero events", with DS4Windows closed].
//! With DS4Windows or Steam Input running, the stale copy sits beside their virtual Xbox pad,
//! and a D-pad or trigger it holds keeps a menu key down, which the menus repeat: the list
//! scrolls by itself [observed: the owner's report of 2026-12-12].
//!
//! What: a thread finds DualShock 4 pads (vendor `054C`, products in [`DS4_PRODUCTS`]) among
//! the HID devices every [`SCAN_EVERY`], opens each without taking it from other programs,
//! and reads its reports; [`parse`] turns USB report `0x01`, Bluetooth's short `0x01` and
//! Bluetooth's extended `0x11` into one state (docs/spec-notes/dualshock4-input.md). The
//! Bevy side gives each pad a `Gamepad` entity of its own, as the Android backend does
//! (`android_controller.rs`), and sends only what changed. While a pad is open its
//! Windows.Gaming.Input copy is hidden in the vendored gilrs (`gilrs::nvf_hidden`), and a
//! copy gilrs had already given an entity is set back to rest, so nothing of it stays held.
//!
//! Input reaches the game only while one of its windows has the focus, as gilrs's does:
//! a pad in the player's hand never works a game left in the background. A pad DS4Windows
//! hides (its Hide DS4 / HidHide option) is not seen here either; its virtual pad works as
//! before. `NVF_DS4_NATIVE=0` turns the reader off.

// The reader's half (parsing, forwarding) is used only by the Windows thread.
#![cfg_attr(not(windows), allow(dead_code))]

use bevy::input::gamepad::{
    GamepadConnection, GamepadConnectionEvent, RawGamepadAxisChangedEvent,
    RawGamepadButtonChangedEvent, RawGamepadEvent,
};
use bevy::input::InputSystems;
use bevy::prelude::*;
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Mutex;
use std::time::Duration;

#[cfg(windows)]
mod windows;

/// Sony's USB vendor id.
pub const SONY: u16 = 0x054C;
/// The DualShock 4's product ids: the first model, the second model, and Sony's USB
/// wireless adapter [documented: docs/spec-notes/dualshock4-input.md].
pub const DS4_PRODUCTS: [u16; 3] = [0x05C4, 0x09CC, 0x0BA0];
/// How often the reader looks for newly connected pads.
pub const SCAN_EVERY: Duration = Duration::from_secs(2);

/// Whether `vendor`/`product` is a DualShock 4 this reader takes.
pub fn is_ds4(vendor: u16, product: u16) -> bool {
    vendor == SONY && DS4_PRODUCTS.contains(&product)
}

/// One input report's controls (docs/spec-notes/dualshock4-input.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ds4State {
    /// Sticks, 0..=255, 128 at rest; Y is 0 at the top.
    pub lx: u8,
    pub ly: u8,
    pub rx: u8,
    pub ry: u8,
    /// The D-pad: 0 up, then clockwise in eighths to 7 up-left; 8 or more none.
    pub hat: u8,
    /// Face buttons in the high nibble (square 4, cross 5, circle 6, triangle 7).
    pub face: u8,
    /// L1 0, R1 1, L2 2, R2 3, Share 4, Options 5, L3 6, R3 7.
    pub shoulder: u8,
    /// PS 0, touch pad click 1 (the rest is the report counter, dropped).
    pub system: u8,
    /// Analog triggers, 0..=255.
    pub l2: u8,
    pub r2: u8,
}

impl Default for Ds4State {
    fn default() -> Self {
        Self { lx: 128, ly: 128, rx: 128, ry: 128, hat: 8, face: 0, shoulder: 0, system: 0, l2: 0, r2: 0 }
    }
}

/// The report's controls, or `None` for a report of another kind or one too short:
/// report `0x01` (USB, and Bluetooth before the pad is switched) has them from byte 1,
/// report `0x11` (Bluetooth once switched) from byte 3.
pub fn parse(report: &[u8]) -> Option<Ds4State> {
    let at = match report.first()? {
        0x01 => 1,
        0x11 => 3,
        _ => return None,
    };
    let d = report.get(at..at + 9)?;
    Some(Ds4State {
        lx: d[0],
        ly: d[1],
        rx: d[2],
        ry: d[3],
        hat: d[4] & 0x0F,
        face: d[4] & 0xF0,
        shoulder: d[5],
        system: d[6] & 0x03,
        l2: d[7],
        r2: d[8],
    })
}

/// The digital buttons and the bit that holds each (`face`, `shoulder`, `system`).
const BUTTONS: [(GamepadButton, Field, u8); 11] = [
    (GamepadButton::West, Field::Face, 4),
    (GamepadButton::South, Field::Face, 5),
    (GamepadButton::East, Field::Face, 6),
    (GamepadButton::North, Field::Face, 7),
    (GamepadButton::LeftTrigger, Field::Shoulder, 0),
    (GamepadButton::RightTrigger, Field::Shoulder, 1),
    (GamepadButton::Select, Field::Shoulder, 4),
    (GamepadButton::Start, Field::Shoulder, 5),
    (GamepadButton::LeftThumb, Field::Shoulder, 6),
    (GamepadButton::RightThumb, Field::Shoulder, 7),
    (GamepadButton::Mode, Field::System, 0),
];

#[derive(Clone, Copy)]
enum Field {
    Face,
    Shoulder,
    System,
}

/// The D-pad directions the hat holds: (up, right, down, left).
fn hat_dirs(hat: u8) -> (bool, bool, bool, bool) {
    match hat {
        0 => (true, false, false, false),
        1 => (true, true, false, false),
        2 => (false, true, false, false),
        3 => (false, true, true, false),
        4 => (false, false, true, false),
        5 => (false, false, true, true),
        6 => (false, false, false, true),
        7 => (true, false, false, true),
        _ => (false, false, false, false),
    }
}

/// A stick byte as Bevy's axis, -1..=1 (128 is the middle of 0..=255).
fn stick(v: u8) -> f32 {
    ((f32::from(v) - 127.5) / 127.5).clamp(-1.0, 1.0)
}

/// Every button's value in `s`, D-pad and analog triggers included.
pub fn button_values(s: &Ds4State) -> Vec<(GamepadButton, f32)> {
    let (up, right, down, left) = hat_dirs(s.hat);
    let mut out: Vec<(GamepadButton, f32)> = BUTTONS
        .iter()
        .map(|&(b, f, bit)| {
            let byte = match f {
                Field::Face => s.face,
                Field::Shoulder => s.shoulder,
                Field::System => s.system,
            };
            (b, if byte & (1 << bit) != 0 { 1.0 } else { 0.0 })
        })
        .collect();
    let on = |d: bool| if d { 1.0 } else { 0.0 };
    out.extend([
        (GamepadButton::DPadUp, on(up)),
        (GamepadButton::DPadRight, on(right)),
        (GamepadButton::DPadDown, on(down)),
        (GamepadButton::DPadLeft, on(left)),
        (GamepadButton::LeftTrigger2, f32::from(s.l2) / 255.0),
        (GamepadButton::RightTrigger2, f32::from(s.r2) / 255.0),
    ]);
    out
}

/// Every stick axis's value in `s`, Y up as Bevy has it.
pub fn axis_values(s: &Ds4State) -> [(GamepadAxis, f32); 4] {
    [
        (GamepadAxis::LeftStickX, stick(s.lx)),
        (GamepadAxis::LeftStickY, -stick(s.ly)),
        (GamepadAxis::RightStickX, stick(s.rx)),
        (GamepadAxis::RightStickY, -stick(s.ry)),
    ]
}

/// The events that take a pad from `before` (`None`: a pad just added, everything sent)
/// to `now`.
pub fn changes(pad: Entity, before: Option<&Ds4State>, now: &Ds4State) -> Vec<RawGamepadEvent> {
    let old_buttons = before.map(button_values);
    let old_axes = before.map(axis_values);
    let mut out = Vec::new();
    for (i, (b, v)) in button_values(now).into_iter().enumerate() {
        if old_buttons.as_ref().is_none_or(|o| o[i].1 != v) {
            out.push(RawGamepadEvent::Button(RawGamepadButtonChangedEvent::new(pad, b, v)));
        }
    }
    for (i, (a, v)) in axis_values(now).into_iter().enumerate() {
        if old_axes.is_none_or(|o| o[i].1 != v) {
            out.push(RawGamepadEvent::Axis(RawGamepadAxisChangedEvent::new(pad, a, v)));
        }
    }
    out
}

/// What the reader thread tells the game.
#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    /// A pad was opened: its key (unique while the game runs), ids, and whether it is on
    /// Bluetooth.
    Opened { key: u64, vendor: u16, product: u16, bluetooth: bool },
    /// A report whose controls differ from the last.
    State { key: u64, state: Ds4State },
    /// The pad is gone (unplugged, switched off, or its read failed).
    Closed { key: u64 },
    /// No DualShock 4 can be seen while DS4Windows runs: it hides the pad.
    HiddenByDs4Windows,
}

/// The pads the reader has opened and the channel from its thread.
#[derive(Resource)]
pub struct SonyPads {
    rx: Mutex<Receiver<Message>>,
    pads: HashMap<u64, Pad>,
    /// Whether one of the game's windows had the focus last frame.
    focused: bool,
}

struct Pad {
    entity: Entity,
    vendor: u16,
    product: u16,
    /// The latest controls read, sent or not.
    latest: Ds4State,
    /// The controls the game has been sent (`None`: nothing yet, or set to rest).
    sent: Option<Ds4State>,
}

impl SonyPads {
    pub fn new(rx: Receiver<Message>) -> Self {
        Self { rx: Mutex::new(rx), pads: HashMap::new(), focused: false }
    }
}

/// A pad's name, as the controller prompts read it (`nvf_play::pad::playstation_pad`).
pub const NAME: &str = "PS4 Controller (DualShock 4)";

fn emit(world: &mut World, event: RawGamepadEvent) {
    world.write_message(event);
}

fn connection(world: &mut World, entity: Entity, c: GamepadConnection) {
    let event = GamepadConnectionEvent::new(entity, c);
    world.write_message(event.clone());
    emit(world, RawGamepadEvent::Connection(event));
}

/// Send `pad` the events from what it was sent to `to` (`None`: at rest).
fn send(world: &mut World, pad: &mut Pad, to: Option<Ds4State>) {
    let target = to.unwrap_or_default();
    if pad.sent == Some(target) {
        return;
    }
    for e in changes(pad.entity, pad.sent.as_ref(), &target) {
        emit(world, e);
    }
    pad.sent = Some(target);
}

/// Set every gilrs pad with these ids back to rest: its Windows.Gaming.Input copy, which
/// gilrs no longer updates once hidden (`gilrs::nvf_hidden`), must hold nothing down.
fn rest_copies(world: &mut World, ours: &[Entity], vendor: u16, product: u16) {
    let copies: Vec<Entity> = world
        .query::<(Entity, &Gamepad)>()
        .iter(world)
        .filter(|(e, g)| !ours.contains(e) && g.vendor_id() == Some(vendor) && g.product_id() == Some(product))
        .map(|(e, _)| e)
        .collect();
    for e in copies {
        info!("controller: {e} (the same pad through Windows.Gaming.Input) set to rest and ignored");
        for event in changes(e, None, &Ds4State::default()) {
            emit(world, event);
        }
    }
}

/// Bring the reader's news into Bevy's gamepad events (runs before Bevy reads them).
pub fn ingest(world: &mut World) {
    let Some(mut state) = world.remove_resource::<SonyPads>() else { return };
    let focused = world.query::<&Window>().iter(world).any(|w| w.focused);
    let messages: Vec<Message> = match state.rx.lock() {
        Ok(rx) => rx.try_iter().collect(),
        Err(_) => Vec::new(),
    };
    for m in messages {
        match m {
            Message::Opened { key, vendor, product, bluetooth } => {
                let entity = world.spawn_empty().id();
                connection(world, entity, GamepadConnection::Connected { name: NAME.to_string(), vendor_id: Some(vendor), product_id: Some(product) });
                info!(
                    "controller: {NAME} read directly ({}, {vendor:04X}:{product:04X}) as {entity}",
                    if bluetooth { "Bluetooth" } else { "USB" }
                );
                gilrs::nvf_hidden::hide(vendor, product);
                let ours: Vec<Entity> = state.pads.values().map(|p| p.entity).chain([entity]).collect();
                rest_copies(world, &ours, vendor, product);
                state.pads.insert(key, Pad { entity, vendor, product, latest: Ds4State::default(), sent: None });
            }
            Message::State { key, state: s } => {
                if let Some(pad) = state.pads.get_mut(&key) {
                    pad.latest = s;
                    if focused {
                        send(world, pad, Some(s));
                    }
                }
            }
            Message::HiddenByDs4Windows => {
                if let Some(mut watch) = world.get_resource_mut::<nvf_play::pad::input_watch::InputWatch>() {
                    watch.ds4windows_hides();
                }
            }
            Message::Closed { key } => {
                if let Some(pad) = state.pads.remove(&key) {
                    gilrs::nvf_hidden::show(pad.vendor, pad.product);
                    connection(world, pad.entity, GamepadConnection::Disconnected);
                    info!("controller: {NAME} {} closed", pad.entity);
                }
            }
        }
    }
    if focused != state.focused {
        for pad in state.pads.values_mut() {
            let to = focused.then_some(pad.latest);
            send(world, pad, to);
        }
        state.focused = focused;
    }
    world.insert_resource(state);
}

/// Starts the reader (Windows) and feeds its pads to Bevy.
pub struct SonyPadPlugin;

impl Plugin for SonyPadPlugin {
    fn build(&self, app: &mut App) {
        if crate::crash::unseen() {
            info!("controller: none is read in a run out of sight (--unseen)");
            return;
        }
        if std::env::var("NVF_DS4_NATIVE").is_ok_and(|v| v.trim() == "0") {
            info!("controller: the DualShock 4 reader is off (NVF_DS4_NATIVE=0)");
            return;
        }
        let Some(rx) = start() else { return };
        app.insert_resource(SonyPads::new(rx)).add_systems(PreUpdate, ingest.before(InputSystems));
    }
}

/// Start the reader thread; `None` where there is none (not Windows).
fn start() -> Option<Receiver<Message>> {
    #[cfg(windows)]
    {
        let (tx, rx) = std::sync::mpsc::channel();
        windows::spawn(tx);
        Some(rx)
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Sends a pad's reports as [`Message`]s: only those whose controls changed.
pub struct Forward {
    key: u64,
    last: Option<Ds4State>,
}

impl Forward {
    pub fn new(key: u64) -> Self {
        Self { key, last: None }
    }

    /// The message for `report`, if it is one of the pad's and changes anything.
    pub fn report(&mut self, report: &[u8]) -> Option<Message> {
        let s = parse(report)?;
        if self.last == Some(s) {
            return None;
        }
        self.last = Some(s);
        Some(Message::State { key: self.key, state: s })
    }
}

/// Send `m`; `false` once the game has stopped listening.
pub fn post(tx: &Sender<Message>, m: Message) -> bool {
    tx.send(m).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[allow(clippy::too_many_arguments)]
    fn usb(lx: u8, ly: u8, rx: u8, ry: u8, b5: u8, b6: u8, b7: u8, l2: u8, r2: u8) -> Vec<u8> {
        let mut r = vec![0u8; 64];
        r[..10].copy_from_slice(&[0x01, lx, ly, rx, ry, b5, b6, b7, l2, r2]);
        r
    }

    #[test]
    fn usb_and_both_bluetooth_reports_give_the_same_controls() {
        let u = usb(10, 20, 30, 40, 0x24, 0x41, 0xFD, 50, 60);
        let short_bt = u[..10].to_vec();
        let mut long_bt = vec![0u8; 78];
        long_bt[0] = 0x11;
        long_bt[1] = 0xC0;
        long_bt[3..12].copy_from_slice(&u[1..10]);
        let want = Ds4State { lx: 10, ly: 20, rx: 30, ry: 40, hat: 4, face: 0x20, shoulder: 0x41, system: 0x01, l2: 50, r2: 60 };
        assert_eq!(parse(&u), Some(want));
        assert_eq!(parse(&short_bt), Some(want));
        assert_eq!(parse(&long_bt), Some(want), "0x11: the counter bits are dropped too");
    }

    #[test]
    fn other_and_short_reports_are_ignored() {
        assert_eq!(parse(&[]), None);
        assert_eq!(parse(&[0x05, 1, 2, 3, 4, 5, 6, 7, 8, 9]), None);
        assert_eq!(parse(&[0x01, 1, 2, 3]), None);
        assert_eq!(parse(&[0x11, 0, 0, 1, 2]), None);
    }

    #[test]
    fn buttons_map_to_their_places() {
        let s = parse(&usb(128, 128, 128, 128, 0x20 | 0x08, 0x01 | 0x20 | 0x40, 0x01, 255, 0)).unwrap();
        let v: HashMap<GamepadButton, f32> = button_values(&s).into_iter().collect();
        assert_eq!(v[&GamepadButton::South], 1.0, "cross");
        assert_eq!(v[&GamepadButton::East], 0.0);
        assert_eq!(v[&GamepadButton::LeftTrigger], 1.0, "L1");
        assert_eq!(v[&GamepadButton::Start], 1.0, "Options");
        assert_eq!(v[&GamepadButton::LeftThumb], 1.0, "L3");
        assert_eq!(v[&GamepadButton::Mode], 1.0, "PS");
        assert_eq!(v[&GamepadButton::LeftTrigger2], 1.0);
        assert_eq!(v[&GamepadButton::RightTrigger2], 0.0);
        assert_eq!(v[&GamepadButton::DPadUp], 0.0, "hat 8: none");
        assert_eq!(v[&GamepadButton::DPadDown], 0.0);
    }

    #[test]
    fn the_hat_gives_diagonals_and_rest() {
        for (hat, want) in [(0, (true, false, false, false)), (3, (false, true, true, false)), (7, (true, false, false, true)), (8, (false, false, false, false)), (15, (false, false, false, false))] {
            assert_eq!(hat_dirs(hat), want, "hat {hat}");
        }
    }

    #[test]
    fn sticks_rest_inside_bevys_dead_zone_and_y_is_up() {
        let s = Ds4State::default();
        for (_, v) in axis_values(&s) {
            assert!(v.abs() < 0.01, "rest {v}");
        }
        let up = Ds4State { ly: 0, rx: 255, ..s };
        let a: HashMap<GamepadAxis, f32> = axis_values(&up).into_iter().collect();
        assert_eq!(a[&GamepadAxis::LeftStickY], 1.0, "pushed up");
        assert_eq!(a[&GamepadAxis::RightStickX], 1.0);
    }

    #[test]
    fn only_changes_are_sent_after_the_first_report() {
        let pad = Entity::from_raw_u32(7).unwrap();
        let first = Ds4State::default();
        assert_eq!(changes(pad, None, &first).len(), 21, "17 buttons and 4 axes");
        let pressed = Ds4State { face: 0x20, ..first };
        let c = changes(pad, Some(&first), &pressed);
        assert_eq!(c, vec![RawGamepadEvent::Button(RawGamepadButtonChangedEvent::new(pad, GamepadButton::South, 1.0))]);
        assert!(changes(pad, Some(&pressed), &pressed).is_empty());
    }

    #[test]
    fn forward_drops_repeats_of_the_same_controls() {
        let mut f = Forward::new(3);
        let r = usb(128, 128, 128, 128, 0x08, 0, 0x04, 0, 0);
        assert!(matches!(f.report(&r), Some(Message::State { key: 3, .. })));
        let mut counted = r.clone();
        counted[7] = 0x08; // only the report counter moved
        assert_eq!(f.report(&counted), None);
        assert_eq!(f.report(&[0x05; 10]), None, "not an input report");
    }

    fn app() -> (App, Sender<Message>) {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::input::InputPlugin));
        let (tx, rx) = std::sync::mpsc::channel();
        app.insert_resource(SonyPads::new(rx)).add_systems(PreUpdate, ingest.before(InputSystems));
        app.world_mut().spawn(Window { focused: true, ..default() });
        (app, tx)
    }

    fn ours(app: &mut App) -> Entity {
        let names: Vec<(Entity, Option<String>)> =
            app.world_mut().query::<(Entity, &Gamepad, Option<&Name>)>().iter(app.world()).map(|(e, _, n)| (e, n.map(|n| n.as_str().to_string()))).collect();
        names.into_iter().find(|(_, n)| n.as_deref() == Some(NAME)).map(|(e, _)| e).expect("our pad")
    }

    #[test]
    fn a_pad_is_connected_pressed_and_closed() {
        let (mut app, tx) = app();
        tx.send(Message::Opened { key: 1, vendor: SONY, product: 0x09CC, bluetooth: true }).unwrap();
        app.update();
        let pad = ours(&mut app);
        assert!(gilrs::nvf_hidden::is_hidden(Some(SONY), Some(0x09CC)), "its Windows.Gaming.Input copy is hidden");
        tx.send(Message::State { key: 1, state: Ds4State { face: 0x20, ly: 0, ..default() } }).unwrap();
        app.update();
        let g = app.world().get::<Gamepad>(pad).unwrap();
        assert!(g.pressed(GamepadButton::South));
        assert!(g.left_stick().y > 0.9);
        tx.send(Message::Closed { key: 1 }).unwrap();
        app.update();
        app.update();
        assert!(app.world().get::<Gamepad>(pad).is_none(), "disconnected");
        assert!(!gilrs::nvf_hidden::is_hidden(Some(SONY), Some(0x09CC)));
    }

    #[test]
    fn a_background_game_gets_nothing_and_the_old_copy_is_set_to_rest() {
        let (mut app, tx) = app();
        // The same pad as gilrs gave it, stuck on the D-pad.
        let copy = app.world_mut().spawn(Gamepad::default()).id();
        app.world_mut().write_message(GamepadConnectionEvent::new(copy, GamepadConnection::Connected { name: "Wireless Controller".into(), vendor_id: Some(SONY), product_id: Some(0x05C4) }));
        app.update();
        app.world_mut().write_message(RawGamepadEvent::Button(RawGamepadButtonChangedEvent::new(copy, GamepadButton::DPadDown, 1.0)));
        app.update();
        assert!(app.world().get::<Gamepad>(copy).unwrap().pressed(GamepadButton::DPadDown));
        tx.send(Message::Opened { key: 2, vendor: SONY, product: 0x05C4, bluetooth: false }).unwrap();
        app.update();
        assert!(!app.world().get::<Gamepad>(copy).unwrap().pressed(GamepadButton::DPadDown), "the stuck copy lets go");
        let pad = ours(&mut app);
        let mut w = app.world_mut().query::<&mut Window>();
        w.single_mut(app.world_mut()).unwrap().focused = false;
        tx.send(Message::State { key: 2, state: Ds4State { face: 0x40, ..default() } }).unwrap();
        app.update();
        assert!(!app.world().get::<Gamepad>(pad).unwrap().pressed(GamepadButton::East), "not while unfocused");
        let mut w = app.world_mut().query::<&mut Window>();
        w.single_mut(app.world_mut()).unwrap().focused = true;
        app.update();
        assert!(app.world().get::<Gamepad>(pad).unwrap().pressed(GamepadButton::East), "the held button arrives on focus");
        gilrs::nvf_hidden::show(SONY, 0x05C4);
    }
}
