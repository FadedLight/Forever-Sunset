//! Looks for this PC: four buttons on the Settings page that set the graphics rows at once,
//! Performance, Balanced, Quality and Cinematic [design: Nuclear Sunset fork].
//!
//! - **Only graphics rows** ([`TABLE`], the upscaler's two, and those of [`rows`] that go by the
//!   card and the screen). Never the mod list, keys, controller, HUD, sound or gameplay, and not
//!   the rows that are a taste (colours, HDR, the rework look) or that hold video memory
//!   (texture size, the memory limit).
//! - **Experimental rows are never turned on**; the cheaper looks turn some of them off.
//! - **By card and screen**: how far the upscaler goes down, and what Cinematic adds, follow the
//!   card's class ([`power`], read from its name) and the display's size. A card this does not
//!   know is taken for a slow one. The card's memory is not read, so nothing here goes by it.
//! - **The player's own settings come back**: the first look taken keeps the rows as they were in
//!   the INI ([`OWN_KEY`]), and "My own settings" puts them back.
//!
//! The values are weighed on the costs beside `quality.rs`' table (GTX 1050, Radeon 780M). The
//! frame rates of the four looks are not measured on any PC yet.

use fnv_install::{ini_get, ini_set};

const SETTINGS: &str = "Settings";
const LAUNCHER: &str = "Launcher";
/// `[Launcher]`: the rows as the player had them before the first look, `key=value|key=value`; a
/// key alone was not in the INI.
pub const OWN_KEY: &str = "own-graphics";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Performance,
    Balanced,
    Quality,
    Cinematic,
}

impl Look {
    pub const ALL: [Look; 4] = [Look::Performance, Look::Balanced, Look::Quality, Look::Cinematic];

    pub fn name(self) -> &'static str {
        match self {
            Look::Performance => "Performance",
            Look::Balanced => "Balanced",
            Look::Quality => "Quality",
            Look::Cinematic => "Cinematic",
        }
    }

    pub fn note(self) -> &'static str {
        match self {
            Look::Performance => "The highest frame rate and the least input lag. Shorter distances, simple shadows.",
            Look::Balanced => "For every day: most of the look, still quick.",
            Look::Quality => "Sharper shadows, more detail far away, steadier picture.",
            Look::Cinematic => "The best look this PC should still play well: clouds, light in the air and, on a card that has the room, ray-traced bounce light.",
        }
    }
}

/// How strong a graphics card is, as far as its name says.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Power {
    Slow,
    Middle,
    Fast,
}

/// The card's class by the number in its name [design]: RTX x060 to x090 and RX x600 and up; a
/// laptop's card one class lower; anything else is slow.
pub fn power(name: &str) -> Power {
    let upper = name.to_ascii_uppercase();
    let number = |word: &str| -> Option<u32> {
        let rest = upper.split_once(word)?.1.trim_start();
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        (digits.len() == 4).then(|| digits.parse().ok()).flatten()
    };
    let class = if let Some(n) = number("RTX") {
        match (n / 1000, n / 10 % 10) {
            (3, 8..) | (4.., 7..) => Power::Fast,
            (2.., 6..) => Power::Middle,
            _ => Power::Slow,
        }
    } else if let Some(n) = number("RX") {
        match (n / 1000, n / 100 % 10, n / 10 % 10) {
            (6..=8, 8.., _) | (9.., _, 7..) => Power::Fast,
            (5..=8, 6.., _) | (9.., _, 6) => Power::Middle,
            _ => Power::Slow,
        }
    } else {
        Power::Slow
    };
    match class {
        Power::Fast if upper.contains("LAPTOP") => Power::Middle,
        Power::Middle if upper.contains("LAPTOP") => Power::Slow,
        c => c,
    }
}

/// What the looks go by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pc {
    pub power: Power,
    pub rtx: bool,
    /// DLSS can run: an RTX card on Windows with all its files there.
    pub dlss: bool,
    /// The game's display.
    pub size: (u32, u32),
    /// Its refresh rate; 0: not known.
    pub hz: u32,
}

impl Pc {
    /// The picture's pixels for this card's strength, 1.0 being 1920x1080 on a middle card.
    fn load(&self) -> f32 {
        let pixels = self.size.0 as f32 * self.size.1 as f32 / (1920.0 * 1080.0);
        pixels / match self.power {
            Power::Slow => 0.5,
            Power::Middle => 1.0,
            Power::Fast => 2.0,
        }
    }

    /// How far the upscaler goes down in `look`, a place in [`MODES`].
    fn mode(&self, look: Look) -> usize {
        let load = self.load();
        let base = match load {
            l if l <= 0.6 => 0,
            l if l <= 2.0 => 1,
            l if l <= 2.5 => 2,
            _ => 3,
        };
        match look {
            // Below Performance only for a very large picture, where it still has 720 lines.
            Look::Performance => (base + 1).min(if self.size.1 >= 2160 { 4 } else { 3 }),
            Look::Balanced | Look::Quality => base,
            Look::Cinematic => (base + 1).min(3),
        }
    }

    /// Room for ray-traced bounce light: an RTX card whose picture is no more than 1440p on a
    /// middle card.
    fn traces(&self) -> bool {
        self.rtx && self.power >= Power::Middle && self.load() <= 2.0
    }
}

/// The upscaler's modes, from the full size down (`upscaler-quality`).
const MODES: [&str; 5] = ["Native AA", "Quality", "Balanced", "Performance", "Ultra Performance"];

/// Leave the row as it is.
const KEEP: &str = "";

/// The rows every PC gets, per look in [`Look::ALL`]'s order, as the game keeps them.
pub const TABLE: [(&str, [&str; 4]); 34] = [
    ("sun-shadows", ["Performance", "Quality", "Quality", "Quality"]),
    ("shadow-filter", ["Fast", "Smooth", "Smooth", "Smooth"]),
    ("shadow-resolution", ["2048", "2048", "4096", "4096"]),
    ("shadow-distance", ["60%", "100%", "100%", "100%"]),
    ("fine-shadows", ["0", "0", "1", "1"]),
    ("cloud-shadows", ["0", "0", "0", "1"]),
    ("terrain-shadows", ["0", "0", "1", "1"]),
    ("light-shadows", ["Off", "Performance", "Quality", "Quality"]),
    ("ambient-occlusion", ["Off", "Performance", "Quality", "Quality"]),
    ("volumetric-clouds", ["Off", "Off", "Off", "Normal"]),
    ("light-shafts", ["0", "1", "1", "1"]),
    ("heat-haze", ["0", "0", "1", "1"]),
    ("desert-haze", ["0", "0", "0", "1"]),
    ("volumetric-light", ["0", "0", "0", "1"]),
    // Off in all four: it pales the far mountains.
    ("aerial-perspective", ["0", "0", "0", "0"]),
    ("night-sky-detail", ["0", "1", "1", "1"]),
    // Ray tracing does not run with it yet.
    ("physical-pbr", ["0", "0", "0", "0"]),
    ("ssgi", ["0", "0", KEEP, KEEP]),
    ("bloom", ["1", "1", "1", "1"]),
    ("water-reflections", ["0", "1", "1", "1"]),
    ("water-mirror", ["0", "1", "1", "1"]),
    ("water-effects", ["0", "1", "1", "1"]),
    ("full-detail", ["Off", "Off", "7 x 7", "7 x 7"]),
    ("distant-objects", ["Off", "Off", "8 cells", "12 cells"]),
    ("anisotropic", ["1", "1", "1", "1"]),
    ("terrain-anti-tiling", ["0", "0", "1", "1"]),
    ("terrain-parallax", ["0", "0", KEEP, KEEP]),
    ("mesh-terrain-blend", ["0", "0", "0", "1"]),
    ("decal-limit", ["100", "200", "300", "500"]),
    ("object-distance", ["0.60", "0.80", "1.00", "1.00"]),
    ("actor-distance", ["0.60", "0.80", "1.00", "1.00"]),
    ("item-distance", ["0.60", "0.80", "1.00", "1.00"]),
    ("grass-distance", ["0.60", "0.80", "1.00", "1.00"]),
    ("distant-lights", ["0", KEEP, KEEP, KEEP]),
];

/// What `look` sets on `pc`: each row's key and its value as the INI keeps it.
pub fn rows(look: Look, pc: &Pc) -> Vec<(&'static str, &'static str)> {
    let at = Look::ALL.iter().position(|l| *l == look).unwrap_or(0);
    let slow = pc.power == Power::Slow;
    let mut out: Vec<(&str, &str)> = TABLE
        .iter()
        .map(|(key, values)| {
            // A slow card's Quality and Cinematic leave the dearest rows (quality.rs) alone.
            let value = match *key {
                "shadow-resolution" if slow => "2048",
                "volumetric-clouds" | "full-detail" if slow => "Off",
                "volumetric-light" | "mesh-terrain-blend" if slow => "0",
                "full-detail" if look == Look::Cinematic && pc.power == Power::Fast => "9 x 9",
                "volumetric-clouds" if look == Look::Cinematic && pc.power == Power::Fast => "High",
                _ => values[at],
            };
            (*key, value)
        })
        .filter(|(_, value)| *value != KEEP)
        .collect();
    out.push(("rt-bounce-light", if look == Look::Cinematic && pc.traces() { "1" } else { "0" }));
    out.push(("upscaler", if pc.dlss { "DLSS" } else { "FSR 3.1" }));
    out.push(("upscaler-quality", MODES[pc.mode(look)]));
    if pc.rtx {
        out.push(("latency-reduction", "1"));
    }
    out
}

/// Whether taking a look turns vertical sync on: on a screen of 75 Hz or less (a TV or an office
/// screen, seldom one with variable refresh) whose Display sync is Off. A choice the player made
/// there (Strict, Newest frame, Variable refresh) stays, and the row is no part of [`current`].
fn wants_vsync(text: &str, pc: &Pc) -> bool {
    (1..=75).contains(&pc.hz) && ini_get(text, SETTINGS, "display-sync").is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "off" | "0"))
}

/// The look whose rows the INI `text` holds now; `None`: the player's own mix.
pub fn current(text: &str, pc: &Pc) -> Option<Look> {
    Look::ALL.into_iter().find(|look| rows(*look, pc).iter().all(|(key, value)| ini_get(text, SETTINGS, key).is_some_and(|v| v.trim().eq_ignore_ascii_case(value))))
}

/// Whether the player's own rows are kept, to be put back.
pub fn has_own(text: &str) -> bool {
    ini_get(text, LAUNCHER, OWN_KEY).is_some_and(|v| !v.trim().is_empty())
}

/// Every row a look can set, on any PC.
fn keys() -> impl Iterator<Item = &'static str> {
    TABLE.iter().map(|(key, _)| *key).chain(["rt-bounce-light", "upscaler", "upscaler-quality", "latency-reduction", "display-sync"])
}

/// `text` with the rows as they are now kept as the player's own.
pub fn keep_own(text: &str) -> String {
    let own: Vec<String> = keys().map(|key| ini_get(text, SETTINGS, key).map_or_else(|| key.to_string(), |v| format!("{key}={}", v.trim()))).collect();
    ini_set(text, LAUNCHER, OWN_KEY, &own.join("|"))
}

/// `text` with `look` taken. The player's own rows are kept first, unless they already are.
pub fn take(text: &str, look: Look, pc: &Pc) -> String {
    let text = if has_own(text) { text.to_string() } else { keep_own(text) };
    let text = if wants_vsync(&text, pc) { ini_set(&text, SETTINGS, "display-sync", "vsync") } else { text };
    rows(look, pc).iter().fold(text, |t, (key, value)| ini_set(&t, SETTINGS, key, value))
}

/// `text` with the player's own rows back, and no longer kept.
pub fn give_back(text: &str) -> String {
    let Some(own) = ini_get(text, LAUNCHER, OWN_KEY) else { return text.to_string() };
    let back = own.split('|').filter(|p| !p.is_empty()).fold(text.to_string(), |t, part| match part.split_once('=') {
        Some((key, value)) if keys().any(|k| k == key) => ini_set(&t, SETTINGS, key, value),
        None if keys().any(|k| k == part) => without(&t, SETTINGS, part),
        _ => t,
    });
    without(&back, LAUNCHER, OWN_KEY)
}

/// `text` without the lines of `key` in `[section]`, the rest as it was.
fn without(text: &str, section: &str, key: &str) -> String {
    let mut inside = false;
    text.split_inclusive('\n')
        .filter(|line| {
            let l = line.trim();
            if let Some(name) = l.strip_prefix('[').and_then(|r| r.split_once(']')) {
                inside = name.0.trim().eq_ignore_ascii_case(section);
                return true;
            }
            !(inside && l.split_once('=').is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case(key)))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const DESK: Pc = Pc { power: Power::Middle, rtx: true, dlss: true, size: (2560, 1440), hz: 165 };
    const TV: Pc = Pc { power: Power::Middle, rtx: true, dlss: true, size: (3840, 2160), hz: 60 };
    const SLOW: Pc = Pc { power: Power::Slow, rtx: false, dlss: false, size: (1920, 1080), hz: 60 };

    fn value(look: Look, pc: &Pc, key: &str) -> Option<&'static str> {
        rows(look, pc).into_iter().find(|(k, _)| *k == key).map(|(_, v)| v)
    }

    #[test]
    fn a_card_is_weighed_by_its_name() {
        for (name, is) in [
            ("NVIDIA GeForce RTX 4060 Ti", Power::Middle),
            ("NVIDIA GeForce RTX 2080 SUPER", Power::Middle),
            ("NVIDIA GeForce RTX 3080", Power::Fast),
            ("NVIDIA GeForce RTX 4070", Power::Fast),
            ("NVIDIA GeForce RTX 5090", Power::Fast),
            ("NVIDIA GeForce RTX 4070 Laptop GPU", Power::Middle),
            ("NVIDIA GeForce RTX 3050", Power::Slow),
            ("NVIDIA GeForce GTX 1050", Power::Slow),
            ("AMD Radeon RX 6800 XT", Power::Fast),
            ("AMD Radeon RX 7600", Power::Middle),
            ("AMD Radeon RX 9070 XT", Power::Fast),
            ("AMD Radeon RX 580", Power::Slow),
            ("AMD Radeon(TM) Graphics", Power::Slow),
            ("", Power::Slow),
        ] {
            assert_eq!(power(name), is, "{name}");
        }
    }

    #[test]
    fn the_looks_follow_the_card_and_the_screen() {
        let modes = |pc: &Pc| Look::ALL.map(|l| value(l, pc, "upscaler-quality").unwrap());
        assert_eq!(modes(&DESK), ["Balanced", "Quality", "Quality", "Balanced"]);
        assert_eq!(modes(&TV), ["Ultra Performance", "Performance", "Performance", "Performance"]);
        assert_eq!(modes(&SLOW), ["Balanced", "Quality", "Quality", "Balanced"]);
        // Ray tracing: only Cinematic, and not at 4K on a middle card.
        assert_eq!(Look::ALL.map(|l| value(l, &DESK, "rt-bounce-light").unwrap()), ["0", "0", "0", "1"]);
        assert_eq!(value(Look::Cinematic, &TV, "rt-bounce-light"), Some("0"));
        assert_eq!(value(Look::Cinematic, &SLOW, "volumetric-clouds"), Some("Off"));
        // The TV's 60 Hz gets vertical sync in place of Off; any other choice, and a fast screen's, stay.
        for (pc, was, is) in [(&TV, "off", "vsync"), (&TV, "strict", "strict"), (&TV, "variable", "variable"), (&DESK, "off", "off")] {
            let took = take(&format!("[Settings]\ndisplay-sync={was}\n"), Look::Balanced, pc);
            assert_eq!(ini_get(&took, SETTINGS, "display-sync").as_deref(), Some(is), "{was}");
            assert_eq!(current(&took, pc), Some(Look::Balanced));
        }
        assert_eq!((value(Look::Quality, &SLOW, "upscaler"), value(Look::Quality, &SLOW, "latency-reduction")), (Some("FSR 3.1"), None));
    }

    /// Every row a look sets is a Graphics row, or the one Display row named here.
    #[test]
    fn the_looks_touch_only_graphics_rows() {
        let display = ["display-sync"];
        for key in keys() {
            let tab = nvf_settings_layout::SECTIONS.iter().find(|s| s.keys.contains(&key)).map(|s| s.placement.tab);
            assert_eq!(tab, Some(if display.contains(&key) { "Display" } else { "Graphics" }), "{key}");
        }
        for pc in [DESK, TV, SLOW] {
            for look in Look::ALL {
                for (key, value) in rows(look, &pc) {
                    assert!(keys().any(|k| k == key), "{key} would not be put back");
                    if let Some(choices) = crate::display::named_choices(key) {
                        assert!(choices.iter().any(|c| c.stored == value), "{key}={value}");
                    } else if let Some(steps) = crate::display::steps(key) {
                        assert!(steps.iter().any(|s| s == value), "{key}={value}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_look_is_known_again_and_the_players_own_rows_come_back() {
        let ini = "[Settings]\nupscaler=DLSS\nupscaler-quality=Native AA\nhud-red=0.51\nobject-distance=0.95\n\n[Launcher]\ntheme=wood\n";
        assert_eq!(current(ini, &DESK), None);
        let fast = take(ini, Look::Performance, &DESK);
        assert_eq!(current(&fast, &DESK), Some(Look::Performance));
        assert!(has_own(&fast));
        // A second look, and a row changed by hand after it, keep the first settings.
        let best = ini_set(&take(&fast, Look::Cinematic, &DESK), SETTINGS, "bloom", "0");
        assert_eq!(current(&best, &DESK), None);
        assert_eq!(give_back(&take(&best, Look::Quality, &DESK)), ini);
        // Kept anew on the player's word.
        let kept = give_back(&take(&keep_own(&best), Look::Balanced, &DESK));
        assert_eq!(ini_get(&kept, SETTINGS, "bloom").as_deref(), Some("0"));
        assert_eq!(ini_get(&kept, SETTINGS, "volumetric-clouds").as_deref(), Some("Normal"));
        for look in Look::ALL {
            assert_eq!(current(&take(ini, look, &TV), &TV), Some(look));
            assert_eq!(ini_get(&take(ini, look, &TV), SETTINGS, "hud-red").as_deref(), Some("0.51"));
        }
        assert_eq!(give_back(ini), ini);
    }
}
