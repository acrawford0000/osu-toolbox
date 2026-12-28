use super::tests::chart;
use super::*;
use crate::skin::Sprite;

fn insert(skin: &mut Skin, key: &str, w: u32, h: u32, density: u8) {
    skin.images.insert(
        key.to_owned(),
        Sprite {
            width: w,
            height: h,
            density,
            rgba: Vec::new(),
        },
    );
}

fn scene(
    skin: &Skin,
    map: &Beatmap,
    time: f64,
    frames: &[Frame],
    size: (u32, u32),
) -> Vec<Primitive> {
    let art = ModeArt::new(skin);
    let mut scene = Vec::new();
    Modes::new(map)
        .draw_skinned(
            map,
            time,
            frames,
            size,
            RenderOptions::default(),
            &art,
            |p| {
                if let Some(i) = p.sprite {
                    assert!(i < skin.images.len());
                    assert!(p.b.0 != 0. && p.b.1 != 0.);
                    assert!([p.a.0, p.a.1, p.b.0, p.b.1].into_iter().all(f32::is_finite));
                }
                scene.push(p);
                Some(())
            },
        )
        .expect("synthetic playfield");
    scene
}

fn find<'a>(skin: &Skin, scene: &'a [Primitive], name: &str) -> &'a Primitive {
    let index = skin
        .images
        .keys()
        .position(|key| key == name)
        .expect("fixture sprite");
    scene.iter().find(|p| p.sprite == Some(index)).expect(name)
}

#[test]
fn strong_rim_uses_regular_fallback_under_overlay_and_before_left_bar() {
    let map = chart(1, "256,192,1000,1,6");
    let mut skin = Skin::default();
    for key in [
        "approachcircle",
        "taiko-bar-left",
        "taikohitcircle",
        "taikobigcircleoverlay",
    ] {
        insert(&mut skin, key, 128, 128, 2);
    }
    let out = scene(&skin, &map, 900., &[], (640, 480));
    let base = find(&skin, &out, "taikohitcircle");
    let overlay = find(&skin, &out, "taikobigcircleoverlay");
    assert_eq!(base.tint, [67, 142, 172]);
    assert_eq!(base.a, overlay.a);
    assert_eq!(base.b, overlay.b);
    assert!((base.b.0 - 76. / 0.65).abs() < 0.001);
    assert_eq!(out.last(), Some(find(&skin, &out, "taiko-bar-left")));
    assert_eq!(find(&skin, &out, "approachcircle").alpha, 120);
    assert!(out.iter().any(|p| p.sprite.is_none() && p.tint == DARK));
}

#[test]
fn catch_preserves_plate_height_and_density_and_keeps_missing_fruit_visible() {
    let mut map = chart(2, "256,192,1000,1,0\n128,192,1200,1,0");
    map.ar = 5.;
    for (height, density) in [(480, 1), (480, 2), (720, 2)] {
        let mut skin = Skin {
            colors: vec![[0, 255, 0]],
            ..Skin::default()
        };
        let d = u32::from(density);
        insert(&mut skin, "fruit-pear", 64, 64, 1);
        insert(&mut skin, "fruit-ryuuta", 128 * d, 32 * d, density);
        let out = scene(&skin, &map, 400., &[], (640, height));
        let fruit = find(&skin, &out, "fruit-pear");
        let plate = find(&skin, &out, "fruit-ryuuta");
        assert_eq!(fruit.tint, [0, 255, 0]);
        assert!((plate.a.1 - height as f32 * 0.86).abs() < 0.01);
        assert!((plate.a.1 - fruit.a.1 - height as f32 * 220. / 480.).abs() < 0.01);
        assert!(
            out.iter()
                .any(|p| p.sprite.is_none() && p.tint == fruit.tint)
        );
    }
}

#[test]
fn mania_uses_per_column_paths_hold_geometry_and_pressed_keys() {
    let map = chart(3, "64,192,1000,1,0\n192,192,1000,128,0,1200:0:0:0:0:");
    let mut skin = Skin::default();
    skin.mania.insert(
        4,
        [
            ("columnwidth", "60,40,40,60"),
            ("columnspacing", "2,5,2"),
            ("columnstart", "160"),
            ("hitposition", "420"),
            ("judgementline", "0"),
            ("colour1", "17,34,51"),
            ("noteimage0", r#""Art\Arrow@2x.PNG""#),
            ("keyimage0d", r"Art\Down"),
            ("noteimage1h", "Art/Head"),
            ("noteimage1l", "Art/Body"),
            ("noteimage1t", "Art/Tail"),
            ("stageleft", "Art/Border"),
            ("stagehint", "Art/Hint"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect(),
    );
    for key in [
        "art/arrow-0",
        "art/arrow-1",
        "art/body",
        "art/head",
        "art/tail",
        "art/hint",
    ] {
        insert(&mut skin, key, 64, 64, 1);
    }
    insert(&mut skin, "art/down", 128, 160, 2);
    insert(&mut skin, "art/border", 32, 768, 1);
    let frames = [(0., 1., 0., 0)];
    let out = scene(&skin, &map, 900., &frames, (640, 480));
    let arrow = find(&skin, &out, "art/arrow-1");
    assert_eq!(arrow.a.0, 190.);
    assert_eq!(arrow.b, (60., 40.));
    assert_eq!(find(&skin, &out, "art/down").a, (190., 455.));
    assert_eq!(find(&skin, &out, "art/border").a, (150., 240.));
    assert_eq!(find(&skin, &out, "art/hint").a, (264.5, 420.));
    let body = find(&skin, &out, "art/body");
    let head = find(&skin, &out, "art/head");
    let tail = find(&skin, &out, "art/tail");
    assert_eq!(body.a.0, 242.);
    assert!((body.a.1 - body.b.1 / 2. - tail.a.1).abs() < 0.01);
    assert!((body.a.1 + body.b.1 / 2. - head.a.1).abs() < 0.01);
    assert!(out.iter().any(|p| p.tint == [17, 34, 51]));
    assert_eq!(out, scene(&skin, &map, 900., &frames, (640, 480)));
}

#[test]
fn seven_keys_fit_narrow_pane_with_reversed_scroll_and_invalid_values() {
    let mut map = chart(3, "16,192,1000,1,0");
    map.cs = 7.;
    let mut skin = Skin::default();
    skin.mania.insert(
        7,
        [
            ("columnwidth", "50"),
            ("columnstart", "NaN"),
            ("widthfornoteheightscale", "42"),
            ("upsidedown", "1"),
            ("hitposition", "420"),
        ]
        .into_iter()
        .map(|(k, v)| (k.into(), v.into()))
        .collect(),
    );
    insert(&mut skin, "mania-note1", 32, 32, 1);
    let out = scene(&skin, &map, 1000., &[], (200, 480));
    let face = find(&skin, &out, "mania-note1");
    assert!((face.b.0 - 200. / 7.).abs() < 0.001);
    assert!((face.b.1 + 24.).abs() < 0.001);
    assert!((face.a.1 - 72.).abs() < 0.001);
    skin.mania
        .get_mut(&7)
        .expect("seven keys")
        .insert("noteflipwhenupsidedown0".into(), "0".into());
    let upright = scene(&skin, &map, 1000., &[], (200, 480));
    let corrected = find(&skin, &upright, "mania-note1");
    assert_eq!(corrected.a, face.a);
    assert_eq!(corrected.b.1, -face.b.1);
}

#[test]
fn animation_seeks_by_chart_time_and_sprite_sink_can_cancel() {
    let map = chart(1, "256,192,1000,1,0");
    let mut skin = Skin::default();
    for key in [
        "taiko-bar-right-10",
        "taiko-bar-right-2",
        "taiko-bar-right-0",
    ] {
        insert(&mut skin, key, 16, 16, 1);
    }
    let art = ModeArt::new(&skin);
    let data = Modes::new(&map);
    for (time, key) in [
        (800., "taiko-bar-right-10"),
        (400., "taiko-bar-right-2"),
        (100., "taiko-bar-right-0"),
    ] {
        let mut calls = 0;
        let result = data.draw_skinned(
            &map,
            time,
            &[],
            (640, 480),
            RenderOptions::default(),
            &art,
            |p| {
                calls += 1;
                assert_eq!(p.sprite, skin.images.keys().position(|k| k == key));
                None
            },
        );
        assert_eq!(calls, 1);
        assert!(result.is_none());
    }
}

#[test]
fn drum_halves_face_the_center_for_all_four_strikes() {
    let map = chart(1, "256,192,1000,1,6");
    let mut skin = Skin::default();
    for name in ["taiko-bar-left", "taiko-drum-inner", "taiko-drum-outer"] {
        insert(&mut skin, name, 90, 200, 1);
    }
    for (key, name, sign) in [
        (1, "taiko-drum-inner", 1.),
        (2, "taiko-drum-outer", -1.),
        (4, "taiko-drum-inner", -1.),
        (8, "taiko-drum-outer", 1.),
    ] {
        let out = scene(&skin, &map, 980., &[(920., 0., 0., key)], (960, 540));
        assert_eq!(find(&skin, &out, name).b.0.signum(), sign);
    }
}
