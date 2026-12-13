//! MAPMO's settings, put on the HUD for it.
//!
//! Main And Pause Menus Overhaul keeps its settings in `Data\config\Main And Pause Menus
//! Overhaul.ini` and gets them to its menus with a compiled script of its ESM that reads
//! each key and writes `_MAPMO<key without its type letter>` on the menu's root (the tiles
//! read them as `io` traits: `iHUDAchievementsPopUpXPos` is `_MAPMOHUDAchievementsPopUpXPos`)
//! [observed: its menus' tiles, `achievement_pop_up.xml`; the script's statements are
//! extender expressions the decoder cannot read, so it does not run]. Without them every
//! such trait is 0: the achievement pop-up stood at 0, 0 at no size, over the other HUD
//! pieces [observed: owner's play test, 2026-12-13].
//!
//! When the plugin is loaded, the keys of the INI the mod manager's winning copy holds are
//! written on the HUD's root as the script would, for those traits the tree does not hold
//! already. 85 of the 103 `_MAPMO` traits the mod's menus read follow this rule; the others
//! stay 0.
//!
//! The INI seeding fallback was removed because MAPMO's script now runs headless and sets
//! the traits itself [observed: mapmo-startmenu2.out.json shows trait.xpos=734, inichecked=1].

use fnv_ui::{TileId, Ui, Value};

/// The plugin whose settings these are.
#[allow(dead_code)]
pub(crate) const PLUGIN: &str = "Main And Pause Menus Overhaul.esm";
/// Its INI, from the game's folder.
#[allow(dead_code)]
pub(crate) const INI: &str = "Data\\config\\Main And Pause Menus Overhaul.ini";

/// The numeric settings of the INI as trait names and values: `iX=5 ;note` is
/// `("_MAPMOX", 5.0)`. Keys must start with a type letter (`i`, `b`, `f`); text values
/// and a repeated key's later lines are left out (the first holds).
#[allow(dead_code)]
pub(crate) fn traits(text: &str) -> Vec<(String, f64)> {
    let mut out: Vec<(String, f64)> = Vec::new();
    for line in text.lines() {
        let line = line.trim().trim_start_matches('\u{feff}');
        if line.starts_with(';') || line.starts_with('[') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        let key = key.trim();
        let mut chars = key.chars();
        let (Some(letter), rest) = (chars.next(), chars.as_str()) else { continue };
        if !matches!(letter, 'i' | 'b' | 'f') || rest.is_empty() || !rest.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        let value = value.split(';').next().unwrap_or("").trim();
        let Ok(value) = value.parse::<f64>() else { continue };
        let name = format!("_MAPMO{rest}");
        if !out.iter().any(|(n, _)| *n == name) {
            out.push((name, value));
        }
    }
    out
}

/// Write the INI's settings on the HUD's root `root` where it holds no such trait; how
/// many were written.
#[allow(dead_code)]
pub(crate) fn seed(ui: &mut Ui, root: TileId, text: &str) -> usize {
    let mut n = 0;
    for (name, value) in traits(text) {
        if ui.tile(root).get(&name).is_none() {
            ui.set_trait(root, &name, Value::Num(value));
            n += 1;
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    const INI_TEXT: &str = "\u{feff}[SETTINGS]\nMAPMOVER=621\n;HUD ACHIEVEMENT POP-UP\nbShowHUDAchievementsPopUp=1 ;Adds a pop-up.\niHUDAchievementsPopUpXPos=734 ;X axis position.\niHUDAchievementsPopUpYPos=213\niHUDAchievementsPopUpScale=75 ;Scale. Max: 100%.\nfSomething=0.5\nsName=text\niHUDAchievementsPopUpXPos=1\n";

    #[test]
    fn keys_become_the_traits_the_tiles_read() {
        let t = traits(INI_TEXT);
        let get = |n: &str| t.iter().find(|(k, _)| k == n).map(|(_, v)| *v);
        assert_eq!(get("_MAPMOShowHUDAchievementsPopUp"), Some(1.0));
        assert_eq!(get("_MAPMOHUDAchievementsPopUpXPos"), Some(734.0), "the first line of a key holds");
        assert_eq!(get("_MAPMOHUDAchievementsPopUpYPos"), Some(213.0));
        assert_eq!(get("_MAPMOHUDAchievementsPopUpScale"), Some(75.0));
        assert_eq!(get("_MAPMOSomething"), Some(0.5));
        assert_eq!(get("_MAPMOName"), None, "text is not a number");
        assert_eq!(get("_MAPMOVER"), None, "no type letter");
    }

    #[test]
    fn the_achievement_pop_up_lands_where_the_ini_says() {
        let src = fnv_ui::MemSource::default().with(
            "hud.xml",
            r#"<menu name="HUDMainMenu">
              <rect name="AchievementPopUp">
                <x><copy src="io" trait="_MAPMOHUDAchievementsPopUpXPos"/></x>
                <y><copy src="io" trait="_MAPMOHUDAchievementsPopUpYPos"/></y>
                <zoom><copy src="io" trait="_MAPMOHUDAchievementsPopUpScale"/></zoom>
              </rect>
            </menu>"#,
        );
        let mut ui = Ui::new();
        let root = ui.load_menu(&src, "hud.xml").unwrap();
        ui.update();
        let num = |ui: &Ui, p: &str| match ui.get(p) {
            Some(Value::Num(n)) => *n,
            _ => f64::NAN,
        };
        assert_eq!(num(&ui, "HUDMainMenu/AchievementPopUp/x"), 0.0, "without the settings the pop-up is at 0, 0");
        assert!(seed(&mut ui, root, INI_TEXT) >= 4);
        ui.update();
        assert_eq!(num(&ui, "HUDMainMenu/AchievementPopUp/x"), 734.0);
        assert_eq!(num(&ui, "HUDMainMenu/AchievementPopUp/y"), 213.0);
        assert_eq!(num(&ui, "HUDMainMenu/AchievementPopUp/zoom"), 75.0);
        // A trait a script set is not overwritten.
        ui.set_trait(root, "_MAPMOHUDAchievementsPopUpXPos", Value::Num(5.0));
        assert_eq!(seed(&mut ui, root, INI_TEXT), 0);
    }
}
