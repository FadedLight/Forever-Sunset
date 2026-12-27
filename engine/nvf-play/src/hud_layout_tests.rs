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
        head: false,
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
    pieces[1].look = Look::Text { string: "HP".into(), font: 1, wrap: None, alignment: crate::tiles::layout::Alignment::Left, scale: 1.0, fallback_halo: false };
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
    let a = PieceBox { key: "A".into(), rect: Rect { left: 0.0, top: 0.0, width: 10.0, height: 10.0 }, shown: true, adjust: Adjust::default() };
    let c = PieceBox { key: "C".into(), rect: Rect { left: 5.0, top: 5.0, width: 10.0, height: 10.0 }, shown: true, adjust: Adjust::default() };
    let d = PieceBox { key: "D".into(), rect: Rect { left: 12.0, top: 3.0, width: 5.0, height: 5.0 }, shown: true, adjust: Adjust::default() };
    assert_eq!(overlapping(&[a, c, d]), [vec!["C".to_string()], vec!["A".to_string(), "D".to_string()], vec!["C".to_string()]]);
}

#[test]
fn editing_steps_pick_move_size_and_reset() {
    let boxes: Vec<PieceBox> = ["A", "B"].iter().map(|k| PieceBox { key: k.to_string(), rect: Rect { left: 0.0, top: 0.0, width: 1.0, height: 1.0 }, shown: true, adjust: Adjust::default() }).collect();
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

/// The two mods' HUD as their files lay it out: MAPMO's rect without `locus` that gathers
/// parts, and Modern Minimap's window with one, whose arrow and radiation icon have one too.
fn clock_and_map(map_x: f64) -> (Ui, TileId) {
    let src = MemSource::default().with(
        "hud.xml",
        r#"<menu name="HUDMainMenu"><rect name="HitPoints"><x>10</x><y>800</y><image name="meter"><width>100</width><height>20</height></image></rect></menu>"#,
    );
    let mut ui = Ui::new();
    let menu = ui.load_menu(&src, "hud.xml").unwrap();
    let mapmo = r#"<rect name="MAPMO"><text name="Loose"/>
        <rect name="AchievementPopUp"><locus>1</locus><x>734</x><y>213</y><image name="Icon"><width>40</width><height>40</height></image></rect>
        <rect name="Clock"><locus>1</locus><x>1395</x><y>15</y><image name="Dial"><visible>0</visible><width>256</width><height>256</height></image><image name="Time"><x>16</x><width>214</width><height>42</height></image></rect></rect>"#;
    let map = format!(
        r#"<rect name="ModernMinimap"><locus>1</locus><x>{map_x}</x><y>32</y><width>256</width><height>256</height><clipwindow>1</clipwindow>
        <image name="MapRender"><x>-200</x><y>-200</y><width>700</width><height>700</height><clips>1</clips></image>
        <image name="Background"><x>-8</x><y>-8</y><width>272</width><height>272</height></image>
        <rect name="Player"><locus>1</locus><x>120</x><y>120</y><image name="Icon"><width>16</width><height>16</height></image></rect>
        <image name="WestText"><x>44</x><y>11</y><width>17</width><height>42</height></image></rect>"#
    );
    assert!(ui.inject_text(&MemSource::default(), "HUDMainMenu", mapmo));
    assert!(ui.inject_text(&MemSource::default(), "HUDMainMenu", &map));
    crate::tiles::modern_minimap::mark_window(&mut ui);
    ui.update();
    (ui, menu)
}

/// Every shown picture as a piece, where the layout puts it.
fn drawn(ui: &Ui, menu: TileId) -> Vec<Piece> {
    crate::tiles::layout::layout_visible(ui, menu, &|_, _, _| (0.0, 0.0), false)
        .into_iter()
        .filter(|i| i.rect.width > 0.0 && ui.tile(i.tile).kind == "image")
        .map(|i| Piece { clip: i.clip, ..piece(i.tile, i.rect.left, i.rect.top, i.rect.width, i.rect.height) })
        .collect()
}

fn rects(pieces: &[Piece], ui: &Ui) -> BTreeMap<String, Rect> {
    pieces.iter().map(|p| (ui.path_of(p.tile), p.rect)).collect()
}

#[test]
fn a_window_is_one_piece_and_a_gathering_rect_is_split() {
    let (ui, menu) = clock_and_map(1419.0);
    let keys = Keys::new(&ui, menu);
    for part in ["MapRender", "Background", "Player", "Player/Icon", "WestText"] {
        assert_eq!(keys.key(tile(&ui, &format!("ModernMinimap/{part}"))).as_deref(), Some("ModernMinimap"), "{part}");
    }
    assert_eq!(keys.key(tile(&ui, "MAPMO/AchievementPopUp/Icon")).as_deref(), Some("MAPMO/AchievementPopUp"));
    assert_eq!(keys.key(tile(&ui, "MAPMO/Clock/Time")).as_deref(), Some("MAPMO/Clock"));
    assert_eq!(keys.key(tile(&ui, "MAPMO/Loose")).as_deref(), Some("MAPMO"));
    // Moved as one, the window cropping its map with it.
    let before = drawn(&ui, menu);
    let mut after = before.clone();
    apply(&mut after, &ui, menu, &Layout::parse("ModernMinimap = -500 300 1\n"));
    for (b, a) in before.iter().zip(&after) {
        let by = if keys.key(b.tile).as_deref() == Some("ModernMinimap") { (-500.0, 300.0) } else { (0.0, 0.0) };
        assert_eq!((a.rect.left - b.rect.left, a.rect.top - b.rect.top), by, "{}", ui.path_of(b.tile));
        assert_eq!(a.clip.map(|c| c.left), b.clip.map(|c| c.left + by.0), "{}", ui.path_of(b.tile));
    }
    // The editor's box is the window as drawn, not the map's whole picture.
    let items = crate::tiles::layout::layout(&ui, menu, &|_, _, _| (0.0, 0.0), false);
    let b = boxes(&ui, menu, &items, &Layout::default());
    let map = b.iter().find(|b| b.key == "ModernMinimap").unwrap();
    assert_eq!(map.rect, Rect { left: 1411.0, top: 24.0, width: 272.0, height: 272.0 });
}

/// A HUD file a mod replaces whole: its own rects stay pieces, a rect from another file that
/// gathers parts is split all the same.
#[test]
fn a_replaced_hud_file_still_splits_what_other_files_bring() {
    struct Loose(MemSource);
    impl fnv_ui::Source for Loose {
        fn read(&self, path: &str) -> Option<Vec<u8>> {
            self.0.read(path)
        }
        fn is_loose(&self, _: &str) -> bool {
            true
        }
    }
    let src = Loose(
        MemSource::default()
            .with(
                r"menus\hud.xml",
                r#"<menu name="HUDMainMenu"><rect name="Info"><image name="A"/><rect name="B"/></rect><include src="mod.xml"/></menu>"#,
            )
            .with(r"menus\prefabs\mod.xml", r#"<rect name="MAPMO"><rect name="Clock"><locus>1</locus><image name="Time"/></rect><rect name="Pop"/></rect>"#),
    );
    let mut ui = Ui::new();
    let menu = ui.load_menu(&src, r"menus\hud.xml").unwrap();
    ui.update();
    assert_eq!(ui.mod_added_tiles(menu), [menu], "the whole file is a mod's");
    let keys = Keys::new(&ui, menu);
    assert_eq!(keys.key(tile(&ui, "MAPMO/Clock/Time")).as_deref(), Some("MAPMO/Clock"));
    assert_eq!(keys.key(tile(&ui, "Info/B")).as_deref(), Some("Info"));
}

#[test]
fn the_clock_stands_left_of_the_map_until_the_player_places_it() {
    let (ui, menu) = clock_and_map(1419.0);
    let before = drawn(&ui, menu);
    let was = rects(&before, &ui);
    let time = ui.path_of(tile(&ui, "MAPMO/Clock/Time"));
    assert_eq!(was[&time].left, 1411.0);
    let laid = |layout: &str, ui: &Ui| {
        let menu = ui.menu("HUDMainMenu").unwrap();
        let mut p = drawn(ui, menu);
        apply(&mut p, ui, menu, &Layout::parse(layout));
        rects(&p, ui)
    };
    // 15 units off the screen's top, so 15 left of the window at 1411; all else as before.
    let now = laid("", &ui);
    assert_eq!(now[&time], Rect { left: 1411.0 - 15.0 - 214.0, ..was[&time] });
    assert!(now.iter().all(|(k, r)| *k == time || *r == was[k]));
    // The player's place for the clock wins, the mod's own place too.
    assert_eq!(laid("MAPMO/Clock = 5 0 1\n", &ui)[&time].left, 1416.0);
    assert_eq!(laid("MAPMO/Clock = 0 0 1\n", &ui)[&time].left, 1411.0);
    assert!(Layout::parse(&Layout::parse("MAPMO/Clock = 0 0 1\n").write()).pieces.contains_key(CLOCK));
    // The map moved out of the way by the player, or standing elsewhere: no offset.
    assert_eq!(laid("ModernMinimap = 0 300 1\n", &ui)[&time].left, 1411.0);
    let (left, _) = clock_and_map(32.0);
    assert_eq!(laid("", &left)[&time].left, 1411.0);
    // No minimap shown: no offset.
    let (mut off, _) = clock_and_map(1419.0);
    let map = tile(&off, "ModernMinimap");
    off.set_trait(map, "visible", fnv_ui::Value::Num(0.0));
    off.update();
    assert_eq!(laid("", &off)[&time].left, 1411.0);
}

#[test]
fn the_editor_moves_the_clock_from_where_it_stands() {
    let (ui, menu) = clock_and_map(1419.0);
    let items = crate::tiles::layout::layout(&ui, menu, &|_, _, _| (0.0, 0.0), false);
    let mut layout = Layout::default();
    let b = boxes(&ui, menu, &items, &layout);
    let clock = b.iter().find(|b| b.key == CLOCK).unwrap().clone();
    assert_eq!((clock.rect.left, clock.rect.width), (1182.0, 214.0));
    let mut sel = Some(CLOCK.to_string());
    step(&mut layout, &b, &mut sel, Ask::default());
    assert!(layout.pieces.is_empty(), "looking writes nothing");
    step(&mut layout, &b, &mut sel, Ask { moved: Vec2::new(-1.0, 2.0), ..default() });
    assert_eq!(layout.get(CLOCK), Adjust { dx: clock.adjust.dx - 1.0, dy: 2.0, scale: 1.0 });
    let moved = boxes(&ui, menu, &items, &layout);
    assert_eq!(moved.iter().find(|b| b.key == CLOCK).unwrap().rect.left, 1181.0);
    step(&mut layout, &moved, &mut sel, Ask { reset: true, ..default() });
    assert!(layout.pieces.is_empty(), "reset gives NVForever's place back");
}
