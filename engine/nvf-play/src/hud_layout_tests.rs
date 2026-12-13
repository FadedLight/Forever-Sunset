use super::*;
use crate::tiles::draw::Look;
use fnv_ui::MemSource;

/// A HUD with two vanilla pieces and MAPMO's injected rect holding two pop-ups.
fn hud() -> (Ui, TileId) {
    let src = MemSource::default().with(
        "hud.xml",
        r#"<menu name="HUDMainMenu">
             <rect name="HitPoints"><x>10</x><y>800</y><image name="meter"><width>100</width><height>20</height></image><text name="label"/></rect>
             <rect name="ActionPoints"><x>1300</x><y>800</y><image name="meter"><width>200</width><height>20</height></image></rect>
           </menu>"#,
    );
    let mut ui = Ui::new();
    let menu = ui.load_menu(&src, "hud.xml").unwrap();
    assert!(ui.inject_text(
        &MemSource::default(),
        "HUDMainMenu",
        r#"<rect name="MAPMO"><rect name="AchievementPopUp"><x>700</x><y>200</y><image name="Icon"><width>40</width><height>40</height></image></rect><rect name="Clock"><x>20</x><y>20</y></rect></rect>"#,
    ));
    ui.update();
    (ui, menu)
}

fn piece(tile: TileId, left: f64, top: f64, width: f64, height: f64) -> Piece {
    Piece {
        tile,
        look: Look::Box,
        rect: Rect { left, top, width, height },
        clip: None,
        colour: [1.0; 4],
        depth: 0.0,
        tex: None,
        turn: None,
        crop: None,
    }
}

fn tile(ui: &Ui, path: &str) -> TileId {
    ui.find_tile(&format!("HUDMainMenu/{path}")).unwrap_or_else(|| panic!("{path}"))
}

#[test]
fn keys_name_top_pieces_and_split_a_mods_rect_into_its_pop_ups() {
    let (ui, menu) = hud();
    let keys = Keys::new(&ui, menu);
    assert_eq!(keys.key(tile(&ui, "HitPoints/meter")).as_deref(), Some("HitPoints"));
    assert_eq!(keys.key(tile(&ui, "ActionPoints")).as_deref(), Some("ActionPoints"));
    assert_eq!(keys.key(tile(&ui, "MAPMO/AchievementPopUp/Icon")).as_deref(), Some("MAPMO/AchievementPopUp"));
    assert_eq!(keys.key(tile(&ui, "MAPMO/Clock")).as_deref(), Some("MAPMO/Clock"));
    assert_eq!(keys.key(menu), None);
}

#[test]
fn the_file_reads_back_what_it_wrote_and_skips_what_it_cannot_read() {
    let mut layout = Layout::default();
    layout.set("HitPoints", Adjust { dx: 12.0, dy: -4.0, scale: 1.1 });
    layout.set("MAPMO/AchievementPopUp", Adjust { dx: -300.0, dy: 40.0, scale: 0.75 });
    layout.set("ActionPoints", Adjust::default());
    assert_eq!(Layout::parse(&layout.write()), layout);
    assert!(!layout.pieces.contains_key("ActionPoints"), "an unmoved piece is not kept");
    let odd = Layout::parse("[HUD Layout]\nA = 1 2\nB = x 1 1\nC = 0 0 1\nD = 5 5 9 ; too big\n\n=1 1 1\n");
    assert_eq!(odd.pieces.keys().collect::<Vec<_>>(), ["D"]);
    assert_eq!(odd.get("D").scale, MAX_SCALE);
    assert!(Layout::parse("").pieces.is_empty());
}

#[test]
fn an_empty_layout_changes_nothing() {
    let (ui, menu) = hud();
    let mut pieces = vec![piece(tile(&ui, "HitPoints/meter"), 10.0, 800.0, 100.0, 20.0), piece(tile(&ui, "MAPMO/AchievementPopUp/Icon"), 700.0, 200.0, 40.0, 40.0)];
    let before: Vec<Rect> = pieces.iter().map(|p| p.rect).collect();
    apply(&mut pieces, &ui, menu, &Layout::default());
    apply(&mut pieces, &ui, menu, &Layout::parse(""));
    assert_eq!(pieces.iter().map(|p| p.rect).collect::<Vec<_>>(), before);
}

#[test]
fn a_saved_move_lands_on_its_piece_only() {
    let (ui, menu) = hud();
    let mut pieces = vec![
        piece(tile(&ui, "HitPoints/meter"), 10.0, 800.0, 100.0, 20.0),
        piece(tile(&ui, "HitPoints/label"), 10.0, 780.0, 30.0, 16.0),
        piece(tile(&ui, "ActionPoints/meter"), 1300.0, 800.0, 200.0, 20.0),
        piece(tile(&ui, "MAPMO/AchievementPopUp/Icon"), 700.0, 200.0, 40.0, 40.0),
        piece(tile(&ui, "MAPMO/Clock"), 20.0, 20.0, 50.0, 10.0),
    ];
    pieces[1].look = Look::Text { string: "HP".into(), font: 1, wrap: None, alignment: crate::tiles::layout::Alignment::Left, scale: 1.0 };
    let layout = Layout::parse("HitPoints = 5 -10 1\nMAPMO/AchievementPopUp = -100 50 2\n");
    apply(&mut pieces, &ui, menu, &layout);
    // HitPoints' two parts move together.
    assert_eq!((pieces[0].rect.left, pieces[0].rect.top), (15.0, 790.0));
    assert_eq!((pieces[1].rect.left, pieces[1].rect.top), (15.0, 770.0));
    // The pop-up doubles about its centre (720, 220) and moves.
    assert_eq!(pieces[3].rect, Rect { left: 700.0 - 20.0 - 100.0, top: 200.0 - 20.0 + 50.0, width: 80.0, height: 80.0 });
    // The rest of the HUD, MAPMO's other part included, stays where the mods put it.
    assert_eq!((pieces[2].rect.left, pieces[2].rect.top, pieces[2].rect.width), (1300.0, 800.0, 200.0));
    assert_eq!((pieces[4].rect.left, pieces[4].rect.top), (20.0, 20.0));
    // Sizing scales text with its piece.
    let sized = Layout::parse("HitPoints = 0 0 1.5\n");
    let mut text = vec![pieces[1].clone()];
    apply(&mut text, &ui, menu, &sized);
    assert!(matches!(text[0].look, Look::Text { scale, .. } if scale == 1.5));
}

#[test]
fn boxes_cover_hidden_pop_ups_and_flag_overlaps() {
    let (mut ui, menu) = hud();
    let pop_tile = tile(&ui, "MAPMO/AchievementPopUp");
    ui.set_trait(pop_tile, "visible", fnv_ui::Value::Num(0.0));
    ui.update();
    let items = crate::tiles::layout::layout(&ui, menu, &|_, _, _| (0.0, 0.0), false);
    let b = boxes(&ui, menu, &items, &Layout::default());
    let pop = b.iter().find(|b| b.key == "MAPMO/AchievementPopUp").expect("a hidden pop-up still has its box");
    assert!(!pop.shown);
    assert_eq!((pop.rect.width, pop.rect.height), (40.0, 40.0));
    let moved = boxes(&ui, menu, &items, &Layout::parse("MAPMO/AchievementPopUp = 10 0 1\n"));
    let pop2 = moved.iter().find(|b| b.key == "MAPMO/AchievementPopUp").unwrap();
    assert_eq!(pop2.rect.left, pop.rect.left + 10.0);
    let a = PieceBox { key: "A".into(), rect: Rect { left: 0.0, top: 0.0, width: 10.0, height: 10.0 }, shown: true };
    let c = PieceBox { key: "C".into(), rect: Rect { left: 5.0, top: 5.0, width: 10.0, height: 10.0 }, shown: true };
    let d = PieceBox { key: "D".into(), rect: Rect { left: 12.0, top: 3.0, width: 5.0, height: 5.0 }, shown: true };
    assert_eq!(overlapping(&[a, c, d]), [vec!["C".to_string()], vec!["A".to_string(), "D".to_string()], vec!["C".to_string()]]);
}

#[test]
fn editing_steps_pick_move_size_and_reset() {
    let boxes: Vec<PieceBox> = ["A", "B"].iter().map(|k| PieceBox { key: k.to_string(), rect: Rect { left: 0.0, top: 0.0, width: 1.0, height: 1.0 }, shown: true }).collect();
    let mut layout = Layout::default();
    let mut sel = None;
    step(&mut layout, &boxes, &mut sel, Ask { pick: 1, ..default() });
    assert_eq!(sel.as_deref(), Some("A"));
    step(&mut layout, &boxes, &mut sel, Ask { pick: -1, ..default() });
    assert_eq!(sel.as_deref(), Some("B"));
    step(&mut layout, &boxes, &mut sel, Ask { moved: Vec2::new(10.0, -3.0), size: 0.05, ..default() });
    assert_eq!(layout.get("B"), Adjust { dx: 10.0, dy: -3.0, scale: 1.05 });
    step(&mut layout, &boxes, &mut sel, Ask { size: -9.0, ..default() });
    assert_eq!(layout.get("B").scale, MIN_SCALE);
    step(&mut layout, &boxes, &mut sel, Ask { reset: true, ..default() });
    assert!(layout.pieces.is_empty());
    step(&mut layout, &boxes, &mut sel, Ask { moved: Vec2::X, ..default() });
    step(&mut layout, &boxes, &mut sel, Ask { reset_all: true, ..default() });
    assert!(layout.pieces.is_empty());
}

#[test]
fn saving_an_empty_layout_removes_the_file() {
    let dir = std::env::temp_dir().join(format!("nvf-hud-layout-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = path_for(&dir.join("NVForever.ini"));
    assert_eq!(path.file_name().unwrap(), FILE);
    let layout = Layout::parse("HitPoints = 1 2 1\n");
    save(&path, &layout).unwrap();
    assert_eq!(load(&path), layout);
    save(&path, &Layout::default()).unwrap();
    assert!(!path.exists());
    assert_eq!(load(&path), Layout::default());
    let _ = std::fs::remove_dir_all(&dir);
}
