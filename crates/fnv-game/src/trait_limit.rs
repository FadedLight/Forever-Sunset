//! The question New Game asks when a mod raised the trait limit [design; asked for by the
//! fork's owner, 2026-12-24]: keep a new character to [`KEPT_LIMIT`] traits, or allow the
//! mod's `iTraitMenuMaxNumTraits`. The answer is the character's own
//! ([`crate::game::PlayerState::trait_limit`]) and is kept in its saves. The setting itself
//! is never changed, so a mod that sets it for a moment (a trait at level-up, one at a
//! time) still gets what it asked for: the menu offers the lesser of the two.

use crate::trace::EventKind;
use crate::game::{FormlessBox, Game, MessageBox};
use fnv_sim::FormId;

/// The most traits when the player keeps the limit; a setting above it is asked about.
pub const KEPT_LIMIT: u32 = 5;

/// Where the question is in this run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TraitQuestion {
    #[default]
    NotAsked,
    /// On screen or waiting its turn: the box's serial.
    Asked(u64),
    Answered,
}

impl Game<'_> {
    /// The most traits the trait menu offers now: the setting, and no more than the
    /// player's own limit.
    pub fn trait_menu_limit(&self) -> usize {
        let setting = self.trait_setting();
        self.player.trait_limit.map_or(setting, |own| setting.min(own as usize))
    }

    fn trait_setting(&self) -> usize {
        self.world.setting_f32("iTraitMenuMaxNumTraits").map_or(crate::chargen::DEFAULT_MAX_TRAITS, |v| v.max(0.0) as usize)
    }

    /// New Game was picked: whether it may go on. False while the question is on screen,
    /// which this puts there the first time when a mod raised the limit.
    pub fn trait_question_done(&mut self) -> bool {
        match self.trait_question {
            TraitQuestion::Answered => true,
            // A box taken away without an answer does not hold New Game up.
            TraitQuestion::Asked(serial) => !self.queued.iter().any(|q| q.serial == serial),
            TraitQuestion::NotAsked => {
                let limit = self.trait_setting();
                if limit <= KEPT_LIMIT as usize || !self.cfg.modal_message_boxes {
                    return true;
                }
                self.ask_trait_limit(limit);
                false
            }
        }
    }

    fn ask_trait_limit(&mut self, limit: usize) {
        let text = format!(
            "One of your mods lets a new character take up to {limit} traits.\n\nLimit this character to {KEPT_LIMIT}? The choice is kept with the character's saves."
        );
        // The first button is also the answer of a box closed without a choice.
        let labels = vec![format!("Limit to {KEPT_LIMIT} traits"), format!("Allow up to {limit}")];
        self.emit(EventKind::MessageShown { message: FormId(0), text: Some(text), buttons: labels.clone(), hidden: Vec::new() });
        let state = MessageBox { message: FormId(0), buttons: labels.len(), pressed: None, owner: None, hidden: Vec::new() };
        let serial = self.enqueue_formless_box(FormlessBox { state, labels });
        self.trait_question = TraitQuestion::Asked(serial);
        tracing::info!("new game: a mod raised the trait limit to {limit}; asking the player");
    }

    /// An answered box: whether it was the trait question.
    pub(crate) fn answer_trait_question(&mut self, serial: u64, button: i32) -> bool {
        if self.trait_question != TraitQuestion::Asked(serial) {
            return false;
        }
        self.trait_question = TraitQuestion::Answered;
        self.player.trait_limit = (button <= 0).then_some(KEPT_LIMIT);
        tracing::info!("new game: trait limit: {}", if button <= 0 { "kept low" } else { "the mod's" });
        true
    }
}
