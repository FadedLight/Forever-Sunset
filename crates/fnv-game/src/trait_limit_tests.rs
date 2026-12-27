//! New Game's question about a raised trait limit (`crate::trait_limit`).

use crate::chargen::TraitSheet;
use crate::common::*;
use crate::game::{Game, GameConfig, PlayerState};
use crate::GameData;
use fnv_esm::{LoadOrder, Plugin, Schema};
use fnv_script::FunctionTable;
use fnv_sim::settings::Setting;
use fnv_sim::{FormStore, RefTable, SimConfig, World};
use serde_json::Value as Json;

fn with_limit(limit: i32, check: impl FnOnce(&mut Game)) {
    let bytes = tes4();
    let plugins = vec![Plugin::parse(&bytes, "Settings.esm".into()).unwrap()];
    let lo = LoadOrder::new(&plugins).unwrap();
    let schema = Schema::load_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../schemas/fnv")).unwrap();
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas/script/functions.json");
    let j: Json = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
    let table = FunctionTable::load(&p).unwrap();
    let mut forms = FormStore::build(&lo, &schema);
    forms.settings.insert("itraitmenumaxnumtraits".into(), Setting::Int(limit));
    let refs = RefTable::build(&lo, &schema);
    let data = GameData::build(&lo, &schema, table, &j, &refs);
    let mut g = Game::new(&data, World::new(&forms, &refs, SimConfig::default()), GameConfig { strict: true, modal_message_boxes: true, ..GameConfig::default() });
    check(&mut g);
}

fn answer(g: &mut Game, button: i32) {
    g.set_front_box_button(button).unwrap();
    g.close_menu();
}

#[test]
fn a_limit_no_mod_raised_is_not_asked_about() {
    for limit in [1, 2, 5] {
        with_limit(limit, |g| {
            assert!(g.trait_question_done());
            assert!(g.boxes.is_empty());
            assert_eq!(TraitSheet::of_player(g).max, limit as usize);
        });
    }
}

#[test]
fn the_low_limit_is_kept_with_the_character() {
    with_limit(99, |g| {
        assert!(!g.trait_question_done());
        assert!(!g.trait_question_done(), "still up");
        assert_eq!(g.boxes.len(), 1, "asked once");
        answer(g, 0);
        assert!(g.trait_question_done() && g.boxes.is_empty());
        assert_eq!(TraitSheet::of_player(g).max, 5);
        assert!(g.take_box_button("AnyScript").is_none(), "no script reads the answer as its own");
        let saved: PlayerState = serde_json::from_str(&serde_json::to_string(&g.player).unwrap()).unwrap();
        assert_eq!(saved.trait_limit, Some(5));
    });
}

#[test]
fn a_mod_that_offers_one_trait_for_a_moment_still_offers_one() {
    with_limit(99, |g| {
        g.trait_question_done();
        answer(g, 0);
        g.world.change_setting("iTraitMenuMaxNumTraits", Setting::Int(1)).unwrap();
        assert_eq!(TraitSheet::of_player(g).max, 1);
        g.world.change_setting("iTraitMenuMaxNumTraits", Setting::Int(99)).unwrap();
        assert_eq!(TraitSheet::of_player(g).max, 5);
    });
}

#[test]
fn allowing_the_mods_limit_changes_nothing() {
    with_limit(99, |g| {
        g.trait_question_done();
        answer(g, 1);
        assert!(g.trait_question_done());
        assert_eq!(g.player.trait_limit, None);
        assert_eq!(TraitSheet::of_player(g).max, 99);
    });
}

#[test]
fn a_box_closed_without_a_choice_keeps_the_low_limit() {
    with_limit(99, |g| {
        g.trait_question_done();
        g.close_menu();
        assert!(g.trait_question_done());
        assert_eq!(g.player.trait_limit, Some(5));
    });
}
