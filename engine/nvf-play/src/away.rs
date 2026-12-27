//! What the game does while its window is not in front (another window has the keyboard, or
//! the game is minimised) [design: NVForever's own, both off by default, so the game plays
//! on and is heard as before]:
//!
//! - **Pause when not in front** (`pause-unfocused`, Display > Screen): after
//!   [`PAUSE_AFTER`] seconds away the pause menu opens, by the way Esc opens it
//!   (`crate::pause`), so what keeps Esc from it (the weapon wheel, photo mode, a live tool)
//!   keeps this too, until it lets go. It opens once per time away and stays open when the
//!   window is back: Continue goes on.
//! - **Mute when not in front** (`mute-unfocused`, Audio > Sound): all sound is eased to
//!   silence and back ([`SoundVolumes::set_away`]); it plays on unheard.
//!
//! The seconds count only while the game could be paused, not under a loading screen: a
//! game that comes up behind the launcher or behind the game it takes over from has the
//! screen before they are up. In split screen neither does anything: one of the two windows
//! never has the keyboard.

use crate::audio_out::{SoundVolumes, GROUP_SOUND};
use crate::split_screen::{PlayerTwo, SplitScreen};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

/// Seconds away before the pause menu opens [design: a glance at another window, or the
/// moment the screen changes hands at a start, does not pause].
pub const PAUSE_AFTER: f32 = 1.0;

/// The settings page's two rows.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct AwaySettings {
    pub pause: bool,
    pub mute: bool,
}

/// Whether the window is away now, and whether the pause menu has opened for it.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq)]
pub struct Away {
    out: bool,
    waited: f32,
    opened: bool,
}

impl Away {
    #[cfg(test)]
    pub(crate) fn out_for_tests() -> Away {
        Away { out: true, ..default() }
    }

    /// One frame of `dt` seconds in which the pause menu could open: whether it is due.
    pub(crate) fn due(&mut self, settings: &AwaySettings, dt: f32) -> bool {
        if !settings.pause || !self.out || self.opened {
            return false;
        }
        self.waited += dt;
        self.waited >= PAUSE_AFTER
    }

    /// The pause menu is open: not again until the window has been in front.
    pub(crate) fn opened(&mut self) {
        self.opened = true;
    }
}

/// The window's focus, read before the game's systems.
fn follow(
    window: Query<&Window, With<PrimaryWindow>>,
    (split, two): (Option<Res<SplitScreen>>, Option<Res<PlayerTwo>>),
    settings: Res<AwaySettings>,
    volumes: Option<Res<SoundVolumes>>,
    mut away: ResMut<Away>,
) {
    let shared = two.is_some() || split.is_some_and(|s| s.on);
    let out = !shared && window.single().is_ok_and(|w| !w.focused);
    if out != away.out {
        *away = Away { out, ..default() };
    }
    if let Some(volumes) = volumes {
        let mute = out && settings.mute;
        if volumes.away() != mute {
            volumes.set_away(mute);
            info!("sound: {}", if mute { "muted, the window is not in front" } else { "heard again" });
        }
    }
}

pub(crate) fn setup(app: &mut App) {
    use crate::settings::{add_setting, Setting};
    app.init_resource::<AwaySettings>().init_resource::<Away>().add_systems(PreUpdate, follow);
    add_setting(
        app,
        Setting {
            key: "pause-unfocused",
            group: "Display",
            label: "Pause when not in front",
            note: "On: the pause menu opens when you switch to another window or minimize the game. Off: the game goes on. Does nothing in split screen.",
            switches: "",
            get: |w| w.resource::<AwaySettings>().pause,
            set: |w, on| w.resource_mut::<AwaySettings>().pause = on,
            slider: None,
        },
    );
    add_setting(
        app,
        Setting {
            key: "mute-unfocused",
            group: GROUP_SOUND,
            label: "Mute when not in front",
            note: "On: no sound while another window is in front or the game is minimized. Off: you still hear the game. Does nothing in split screen.",
            switches: "",
            get: |w| w.resource::<AwaySettings>().mute,
            set: |w, on| w.resource_mut::<AwaySettings>().mute = on,
            slider: None,
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio_out::SoundCategory;

    const BOTH: AwaySettings = AwaySettings { pause: true, mute: true };

    fn app(settings: AwaySettings) -> (App, Entity) {
        let mut app = App::new();
        app.insert_resource(settings).init_resource::<Away>().init_resource::<SoundVolumes>().add_systems(Update, follow);
        let window = app.world_mut().spawn((Window { focused: true, ..default() }, PrimaryWindow)).id();
        app.update();
        (app, window)
    }

    fn focus(app: &mut App, window: Entity, on: bool) {
        app.world_mut().get_mut::<Window>(window).unwrap().focused = on;
        app.update();
    }

    fn gain(app: &App) -> f32 {
        app.world().resource::<SoundVolumes>().gain(SoundCategory::Effects)
    }

    fn due(app: &mut App, dt: f32) -> bool {
        let settings = *app.world().resource::<AwaySettings>();
        app.world_mut().resource_mut::<Away>().due(&settings, dt)
    }

    #[test]
    fn off_by_default_nothing_changes_while_away() {
        assert_eq!(AwaySettings::default(), AwaySettings { pause: false, mute: false });
        let (mut app, window) = app(AwaySettings::default());
        focus(&mut app, window, false);
        assert_eq!(gain(&app), 1.0);
        assert!(!due(&mut app, 100.0));
    }

    #[test]
    fn away_mutes_at_once_and_pauses_once_after_a_second() {
        let (mut app, window) = app(BOTH);
        assert_eq!(gain(&app), 1.0);
        assert!(!due(&mut app, 100.0), "in front");
        focus(&mut app, window, false);
        assert_eq!(gain(&app), 0.0);
        assert!(!due(&mut app, 0.6), "a glance");
        assert!(due(&mut app, 0.6));
        assert!(due(&mut app, 0.1), "something kept the menu from opening: still due");
        app.world_mut().resource_mut::<Away>().opened();
        assert!(!due(&mut app, 100.0), "once per time away");
        focus(&mut app, window, true);
        assert_eq!(gain(&app), 1.0);
        assert!(!due(&mut app, 100.0));
        focus(&mut app, window, false);
        assert!(!due(&mut app, 0.6), "the wait starts anew");
        assert!(due(&mut app, 0.6));
    }

    #[test]
    fn turned_off_while_away_the_sound_is_back() {
        let (mut app, window) = app(BOTH);
        focus(&mut app, window, false);
        app.insert_resource(AwaySettings::default());
        app.update();
        assert_eq!(gain(&app), 1.0);
    }

    #[test]
    fn split_screen_is_never_away() {
        for two in [false, true] {
            let (mut app, window) = app(BOTH);
            if two {
                app.insert_resource(PlayerTwo);
            } else {
                app.insert_resource(SplitScreen { on: true, ..default() });
            }
            focus(&mut app, window, false);
            assert_eq!(gain(&app), 1.0);
            assert!(!due(&mut app, 100.0));
        }
    }
}
