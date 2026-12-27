//! The test room holotape [design: Light, 2026-12-05, "a holo tape you get when you
//! toggle a option on in debug options"]: while the Debug page's row is on the player has
//! it among the Pip-Boy's notes, and using it there goes to the test room. It is
//! FalloutNV.esm's unused note `xOBSOLETExFFRadioSignal01Note` under our name and text.

use std::sync::atomic::{AtomicBool, Ordering};

use bevy::prelude::*;
use fnv_game::game::TEST_ROOM_TAPE;

use super::{Ask, Filter, TestRoom};
use crate::script::ScriptState;

/// The settings row's key.
pub const SETTING_KEY: &str = "test-room-holotape";
const NOTE: &str = "On: a holotape in the Pip-Boy's notes takes you to the test room when used. Off by default.";
/// What the tape reads in the Pip-Boy.
pub const TEXT: &str = "Use this tape to go to the test room.\n\nNothing can be saved there. Load a save to come back.";

/// The row's switch.
#[derive(Resource, Default)]
pub struct TestTape {
    pub on: bool,
}

/// Set by the Pip-Boy when the tape is used.
static USED: AtomicBool = AtomicBool::new(false);

/// The Pip-Boy: the tape was used.
pub fn used() {
    USED.store(true, Ordering::Relaxed);
}

pub(super) fn add(app: &mut App) {
    app.init_resource::<TestTape>().add_systems(Update, (travel, give).chain().in_set(crate::PlaySet::Activation));
    crate::settings::add_setting(
        app,
        crate::settings::Setting {
            key: SETTING_KEY,
            group: "Debug",
            label: "Test room holotape",
            note: NOTE,
            switches: "",
            get: |w| w.get_resource::<TestTape>().is_some_and(|t| t.on),
            set: |w, on| {
                if let Some(mut t) = w.get_resource_mut::<TestTape>() {
                    t.on = on;
                }
            },
            slider: None,
        },
    );
}

/// The tape given while the row is on, taken back while it is off.
fn give(tape: Res<TestTape>, mut script: Option<ResMut<ScriptState>>, loading: Option<Res<crate::loading::Loading>>, state: Option<Res<State<crate::PlayState>>>) {
    let playing = state.is_some_and(|s| *s.get() == crate::PlayState::Playing) && !loading.is_some_and(|l| l.active());
    let Some(rt) = script.as_deref().and_then(|s| s.rt.as_ref()).filter(|rt| playing && !rt.game.coop_guest) else { return };
    // Looked at first, so that the script state is only marked changed when it is.
    if rt.game.player.notes.contains(&TEST_ROOM_TAPE) == tape.on {
        return;
    }
    let Some(rt) = script.as_deref_mut().and_then(|s| s.rt.as_mut()) else { return };
    if tape.on {
        rt.game.file_note(TEST_ROOM_TAPE);
    } else {
        rt.game.player.notes.remove(&TEST_ROOM_TAPE);
    }
}

/// The tape used: the Pip-Boy is put away, and once the game runs again the room is
/// asked for.
fn travel(
    mut room: ResMut<TestRoom>,
    state: Option<Res<State<crate::PlayState>>>,
    mut menu: MessageWriter<crate::menu::MenuInput>,
    mut going: Local<bool>,
) {
    if *going && state.is_some_and(|s| *s.get() == crate::PlayState::Playing) {
        *going = false;
        info!("test room: opened by the holotape");
        room.asked.push(Ask::Go { filter: Filter::word("weapons").expect("known"), page: 1 });
    }
    if USED.swap(false, Ordering::Relaxed) {
        *going = true;
        menu.write(crate::menu::MenuInput(crate::menu::model::Command::Close));
    }
}
