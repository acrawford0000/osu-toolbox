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
    assert!((base.b.0 - 59.375 / 0.65).abs() < 0.001);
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

#[test]
fn viewer_taiko_matches_canvas_aspect_and_uses_combo_face_until_hit() {
    use crate::{Judgement, ViewerTiming};
    let map = chart(1, "256,192,1000,1,0");
    let mut data = Modes::new(&map);
    data.timings = vec![ViewerTiming {
        head: Some(Judgement {
            time: 980.,
            hit: true,
        }),
        tail: None,
    }];
    data.viewer_drum_combo = 150;
    let mut skin = Skin::default();
    for name in [
        "taikohitcircle",
        "taikohitcircleoverlay-0",
        "taikohitcircleoverlay-1",
    ] {
        insert(&mut skin, name, 128, 128, 1);
    }
    let art = ModeArt::new(&skin);
    for (h, unit) in [(540, 0.703125), (455, 0.703125)] {
        let render = |time| {
            let mut out = Vec::new();
            data.draw_skinned(
                &map,
                time,
                &[],
                (960, h),
                RenderOptions::default(),
                &art,
                |p| {
                    out.push(p);
                    Some(())
                },
            )
            .expect("viewer");
            out
        };
        let out = render(700.);
        let base = find(&skin, &out, "taikohitcircle");
        assert!((base.b.0 - 95. * unit).abs() < 0.001);
        assert!((base.a.1 - (h as f32 * 135. / 480. + 100. * unit)).abs() < 0.001);
        assert_eq!(base.a, find(&skin, &out, "taikohitcircleoverlay-1").a);
        assert!(render(980.).is_empty());
        assert_eq!(render(700.), out);
    }
    data.hidden = true;
    let mut faded = Vec::new();
    data.draw_skinned(
        &map,
        970.,
        &[],
        (960, 540),
        RenderOptions::default(),
        &art,
        |p| {
            faded.push(p);
            Some(())
        },
    )
    .expect("HD");
    assert_eq!(find(&skin, &faded, "taikohitcircle").alpha, 0);
}

#[test]
fn viewer_catch_contact_visibility_rotation_and_seek() {
    let map = chart(2, "256,192,1000,1,0");
    let mut renderer = crate::ReplayRenderer::new(map).expect("catch");
    let drops = vec![
        ViewerFruit::try_from([1000., 100., 0., 0., 0.2, 1., 1., 16711680.]).expect("pear"),
        ViewerFruit::try_from([1100., 110., 0., 1., 0.5, 0., 1., 255.]).expect("droplet"),
    ];
    assert!(ViewerFruit::try_from([0., 0., 0., 4., 0., 0., 0., 0.]).is_err());
    renderer
        .set_viewer_catch(drops, 32., 1000., 0x123456ff)
        .expect("valid");
    let mut skin = Skin::default();
    for name in ["fruit-pear", "fruit-drop", "fruit-drop-overlay"] {
        insert(&mut skin, name, 128, 128, 1);
    }
    let art = ModeArt::new(&skin);
    let render = |r: &crate::ReplayRenderer, time| {
        let mut out = Vec::new();
        r.modes
            .draw_skinned(
                &r.map,
                time,
                &[],
                (640, 480),
                RenderOptions::default(),
                &art,
                |p| {
                    out.push(p);
                    Some(())
                },
            )
            .expect("viewer");
        out
    };
    let early = render(&renderer, 900.);
    assert_eq!(early[0].tint, [0x12, 0x34, 0x56]);
    let pear = find(&skin, &early, "fruit-pear");
    assert_eq!(pear.rotation, 0.2);
    assert_eq!(pear.a.0, 164.);
    assert_eq!(pear.tint, [255, 0, 0]);
    let miss = render(&renderer, 1200.);
    assert_eq!(miss.len(), 3);
    assert!((miss[0].outer - 29.1).abs() < 0.001);
    assert_eq!(miss[0].alpha, 153);
    assert!(miss[1].rotation > 0.5);
    assert_eq!(miss[1].rotation, miss[2].rotation);
    assert_eq!(early, render(&renderer, 900.));
    renderer.set_viewer_hidden(true);
    assert!(render(&renderer, 900.).is_empty());
    assert!(!render(&renderer, 300.).is_empty());
}

#[test]
fn native_mania_feedback_uses_real_edges_per_player_and_resets_on_auto() {
    let map = chart(3, "64,192,1000,1,0\n64,192,1500,128,0,1800:0:0:0:0:");
    let frames = [
        (0., 0., 0., 0),
        (1025., 1., 0., 0),
        (1070., 0., 0., 0),
        (1500., 1., 0., 0),
        (1800., 0., 0., 0),
        (2100., 0., 0., 0),
    ];
    let mut skin = Skin::default();
    for key in [
        "mania-key1",
        "lightingn",
        "lightingl",
        "mania-hit300",
        "mania-hit300g",
    ] {
        insert(&mut skin, key, 96, 48, 1);
    }
    let art = ModeArt::new(&skin);
    let mut chart = crate::ReplayRenderer::new(map).expect("mania");
    chart.set_recorded_input(2, &frames, false, None);
    let draw = |chart: &crate::ReplayRenderer, time: f64, recording: usize| {
        let mut out = Vec::new();
        chart
            .modes
            .draw_skinned(
                &chart.map,
                time,
                &frames,
                (800, 480),
                RenderOptions {
                    recording,
                    ..Default::default()
                },
                &art,
                |p| {
                    out.push(p);
                    Some(())
                },
            )
            .expect("valid stage");
        out
    };
    let first = draw(&chart, 1050., 2);
    assert!(find(&skin, &first, "lightingn").additive);
    assert!(!find(&skin, &first, "mania-hit300").additive);
    let hold = draw(&chart, 1710., 2);
    assert!(find(&skin, &hold, "lightingl").additive);
    let release = draw(&chart, 1820., 2);
    assert!(!find(&skin, &release, "mania-hit300g").additive);
    assert_eq!(draw(&chart, 1050., 2), first);
    assert!(!draw(&chart, 1050., 0).iter().any(|p| p.additive));
    chart.set_recorded_input(2, &[], false, None);
    assert_eq!(draw(&chart, 1050., 2), draw(&chart, 1050., 0));
}

#[test]
fn taiko_strong_second_hand_is_spent_once() {
    let mut chart =
        crate::ReplayRenderer::new(chart(1, "256,192,1000,1,4\n256,192,1060,1,0")).expect("taiko");
    let mut second_hit = |lazer, dt, keys| {
        let frames = [
            (0., 0., 0., 0),
            (1000., 0., 0., 1),
            (1000. + dt, 0., 0., keys),
            (1300., 0., 0., 0),
        ];
        chart.set_recorded_input(0, &frames, lazer, None);
        chart.modes.recordings[0].timings[1]
            .head
            .expect("resolved")
            .hit
    };
    assert!(!second_hit(false, 15., 5));
    assert!(second_hit(false, 30., 5));
    assert!(!second_hit(true, 30., 5));
    assert!(second_hit(true, 15., 4));
}

#[test]
fn native_taiko_flight_follows_the_strike_and_expires_after_800_ms() {
    let mut chart = crate::ReplayRenderer::new(chart(1, "256,192,1000,1,0")).expect("taiko");
    let frames = [
        (0., 0., 0., 0),
        (980., 0., 0., 1),
        (990., 0., 0., 0),
        (2000., 0., 0., 0),
    ];
    chart.set_recorded_input(0, &frames, false, None);
    let mut skin = Skin::default();
    insert(&mut skin, "taikohitcircle", 128, 128, 1);
    let art = ModeArt::new(&skin);
    let draw = |time, flying_notes| {
        let mut out = Vec::new();
        chart
            .modes
            .draw_skinned(
                &chart.map,
                time,
                &frames,
                (800, 480),
                RenderOptions {
                    flying_notes,
                    ..RenderOptions::default()
                },
                &art,
                |p| {
                    out.push(p);
                    Some(())
                },
            )
            .expect("valid lane");
        out
    };
    let start = draw(980., true);
    let apex = draw(1280., true);
    let a = find(&skin, &start, "taikohitcircle");
    let b = find(&skin, &apex, "taikohitcircle");
    assert!(b.a.1 < a.a.1 && b.alpha < a.alpha && b.b.0 < a.b.0);
    assert!(!draw(1780., true).iter().any(|p| p.sprite == a.sprite));
    assert_eq!(draw(980., true), start);
    assert!(!draw(1280., false).iter().any(|p| p.sprite == a.sprite));
    assert_eq!(draw(979., false), draw(979., true));
}

#[test]
fn standard_grade_uses_recorded_time_and_clamps_the_last_frame() {
    let map = chart(0, "100,128,1000,2,4,L|200:128,1,100");
    let o = &map.objects[0];
    let mut skin = Skin {
        frame_rate: 60.,
        ..Skin::default()
    };
    for name in ["hit100", "hit100-0", "hit100-1", "hit100-3"] {
        insert(&mut skin, name, 128, 48, 2);
    }
    let art = ModeArt::new(&skin);
    let field = crate::Field {
        dx: 0.,
        dy: 0.,
        radius: 32.,
        scale: 1.,
    };
    let result = crate::live_hud::HitResult {
        time: 1500.,
        grade: 2,
        tail: true,
    };
    let draw = |now| art.popup(o, result, now, &field);
    assert!(draw(1499.).is_none());
    let early = draw(1500.).expect("grade");
    assert_eq!(early.image, Some(1));
    assert_eq!(early.center, field.screen(*o.path.last().expect("tail")));
    let late = draw(1920.).expect("fade");
    assert_eq!(late.image, Some(2));
    assert!(late.scale < early.scale && late.opacity < early.opacity);
    assert!(draw(2000.).is_none());
    assert_eq!(draw(1500.).expect("return seek").image, early.image);
    let mut partial = art.clone();
    partial.uploaded_results(|i| i != 2);
    assert_eq!(
        partial
            .popup(o, result, 1920., &field)
            .expect("partial upload")
            .image,
        Some(1)
    );
    let fallback = ModeArt::default()
        .popup(o, result, 1500., &field)
        .expect("default 100");
    assert!(fallback.image.is_none());
    let mut strokes = Vec::new();
    fallback
        .fallback(|p| {
            strokes.push(p);
            Some(())
        })
        .expect("100");
    assert_eq!(strokes.len(), 10);
    assert_eq!(strokes[0].tint, [156, 220, 130]);
    assert!(result_sprite("hit0-0") && result_sprite("hit300"));
    assert!(!result_sprite("hit-0") && !result_sprite("hit100-xyz"));
}

#[test]
fn stable_hold_prefix_separates_body_ticks_release_and_timed_edges() {
    let map = chart(3, "64,192,1000,128,0,1500:0:0:0:0:\n64,192,2000,1,0");
    let mut view = crate::ReplayRenderer::new(map).expect("valid chart");
    let frames = [
        (0., 0., 0., 0),
        (1000., 1., 0., 0),
        (1100., 1., 0., 0),
        (1300., 1., 0., 0),
        (1510., 0., 0., 0),
        (2210., 0., 0., 0),
    ];
    view.set_recorded_input(0, &frames, false, None);
    let hud = view.mode_hud(0).expect("hold");
    assert_eq!(hud.frame(999.).accuracy, "100.00%");
    assert_eq!(hud.frame(1000.).combo, "0×");
    assert_eq!(hud.frame(1300.).combo, "2×");
    assert_eq!(hud.frame(1509.).ur, "—");
    assert_eq!(hud.frame(1510.).combo, "3×");
    assert_eq!(hud.frame(1510.).ur, "50.0");
    assert_eq!(hud.frame(1510.).marks().len(), 2);
    assert_eq!(hud.frame(2210.).accuracy, "50.00%");
    assert_eq!(hud.frame(2210.).combo, "0×");
    assert_eq!(hud.frame(1100.).combo, "1×");
    assert!(view.mode_hud(1).is_none());
}

#[test]
fn modern_mania_and_taiko_use_different_grade_weights() {
    let mut piano = crate::ReplayRenderer::new(chart(3, "64,192,1000,1,0")).expect("chart");
    piano.set_recorded_input(0, &[(0., 0., 0., 0), (1035., 1., 0., 0)], true, None);
    assert_eq!(
        piano.mode_hud(0).expect("mania").frame(1035.).accuracy,
        "98.36%"
    );
    let mut drum = crate::ReplayRenderer::new(chart(1, "64,192,1000,1,0")).expect("chart");
    drum.set_recorded_input(0, &[(0., 0., 0., 0), (1060., 0., 0., 1)], false, None);
    assert_eq!(
        drum.mode_hud(0).expect("taiko").frame(1060.).accuracy,
        "50.00%"
    );
}

#[test]
fn lazer_mania_uses_subframe_offsets_only_for_grading() {
    let mut map = chart(3, "64,192,1000,128,0,2000:0:0:0:0:");
    map.od = 7.;
    let mut view = crate::ReplayRenderer::new(map).expect("chart");
    // At OD7 a Great release ends at 1.5 * 43.5 ms.
    let frames = [(0., 0., 0., 0), (1000., 1., 0., 0), (2065., 0., 0., 0)];
    view.set_timed_input(0, &frames, true, None, &[0, 0, 400], false);
    view.set_timed_input(1, &frames, true, None, &[0, 0, 500], false);
    view.set_timed_input(2, &frames, true, None, &[0, 400], false);
    let hud = view.mode_hud(0).expect("judgements");
    assert_eq!(hud.frame(2064.).accuracy, "100.00%");
    assert_eq!(hud.frame(2065.).accuracy, "82.79%");
    assert_eq!(hud.frame(2065.).combo, "2×");
    for slot in 1..=2 {
        assert_eq!(
            view.mode_hud(slot).expect("raw").frame(2065.).accuracy,
            "99.18%"
        );
    }
    assert_eq!(hud.frame(1000.).combo, "1×");
}

#[test]
fn catch_prefix_rewinds_with_plate_contacts_and_input_directions() {
    let mut map = chart(2, "100,192,1000,1,0\n480,192,1100,1,0\n80,192,1300,1,0");
    map.cs = 5.;
    let mut view = crate::ReplayRenderer::new(map).expect("chart");
    assert!(view.modes.drops[0].dash);
    assert_ne!(view.modes.drops[0].angle, 0.);
    let frames = [
        (900., 50., 0., 0),
        (1000., 100., 0., 1),
        (1100., 100., 0., 1),
        (1300., 80., 0., 0),
    ];
    view.set_recorded_input(0, &frames, true, None);
    let hud = view.mode_hud(0).expect("catch");
    assert_eq!(hud.frame(1300.).accuracy, "66.67%");
    assert_eq!(hud.frame(1300.).combo, "1×");
    assert_eq!(
        hud.catch_grades(1300.).collect::<Vec<_>>(),
        [true, false, true]
    );
    assert_eq!(hud.frame(1100.).keys, [1, 1, 1, 0]);
    assert_eq!(hud.frame(1100.).active, [true, true, false, false]);
    assert_eq!(hud.frame(1100.).accuracy, "50.00%");
    assert_eq!(hud.frame(1000.).combo, "1×");
    assert_eq!(hud.frame(900.).keys, [0, 0, 1, 0]);
    view.set_recorded_input(0, &[], false, None);
    assert!(view.mode_hud(0).is_none());
}

#[test]
fn catch_motion_estimate_can_move_contact_across_the_plate_edge() {
    let mut map = chart(2, "100,192,1000,1,0");
    map.cs = 5.;
    let mut view = crate::ReplayRenderer::new(map).expect("chart");
    let frames = [(999., 140., 0., 0), (1001., 144., 0., 0)];
    view.set_timed_input(0, &frames, true, None, &[0, 0], false);
    view.set_timed_input(1, &frames, true, None, &[-400, -400], false);
    assert_eq!(
        view.mode_hud(0).expect("raw").frame(1000.).accuracy,
        "0.00%"
    );
    assert_eq!(
        view.mode_hud(1).expect("adjusted").frame(1000.).accuracy,
        "0.00%"
    );
    view.set_timed_input(2, &frames, true, None, &[400, 400], false);
    assert_eq!(
        view.mode_hud(2).expect("adjusted").frame(1000.).accuracy,
        "100.00%"
    );
}

#[test]
fn historical_lazer_fractional_window_keeps_43ms_boundary() {
    let mut map = chart(3, "64,192,1000,1,0");
    map.od = 7.;
    let mut view = crate::ReplayRenderer::new(map).expect("chart");
    let frames = [(0., 0., 0., 0), (1043., 1., 0., 0)];
    view.set_timed_input(0, &frames, true, None, &[0, 400], true);
    view.set_timed_input(1, &frames, true, None, &[0, 400], false);
    assert_eq!(
        view.mode_hud(0).expect("old").frame(1043.).accuracy,
        "65.57%"
    );
    assert_eq!(
        view.mode_hud(1).expect("new").frame(1043.).accuracy,
        "98.36%"
    );
}

#[test]
fn taiko_comparison_uses_separate_combos_for_recordings_auto_and_seeks() {
    use std::fmt::Write;
    let mut source = String::new();
    let mut frames = vec![(0., 0., 0., 0)];
    for i in 1..=51 {
        let t = i * 100;
        writeln!(source, "256,192,{t},1,0").expect("object");
        frames.extend([(f64::from(t), 0., 0., 1), (f64::from(t + 20), 0., 0., 0)]);
    }
    let mut miss = frames.clone();
    miss[99].3 = 2;
    let mut chart = crate::ReplayRenderer::new(chart(1, &source)).expect("chart");
    chart.set_recorded_input(0, &frames, false, None);
    chart.set_recorded_input(1, &miss, false, None);
    chart.set_recorded_input(2, &[], false, None);
    let mut skin = Skin::default();
    for key in [
        "taikohitcircleoverlay-0",
        "taikohitcircleoverlay-1",
        "taiko-hit300",
    ] {
        insert(&mut skin, key, 64, 64, 1);
    }
    let art = ModeArt::new(&skin);
    let draw = |recording, time, input: &[Frame]| {
        let mut out = Vec::new();
        chart
            .modes
            .draw_skinned(
                &chart.map,
                time,
                input,
                (960, 540),
                RenderOptions {
                    recording,
                    flying_notes: false,
                    ..RenderOptions::default()
                },
                &art,
                |p| {
                    out.push(p);
                    Some(())
                },
            )
            .expect("scene");
        out
    };
    let hit = draw(0, 5010., &frames);
    let face = find(&skin, &hit, "taikohitcircleoverlay-1").sprite;
    assert!(!draw(1, 5010., &miss).iter().any(|p| p.sprite == face));
    let auto = draw(2, 5010., &[]);
    assert!(auto.iter().any(|p| p.sprite == face));
    find(&skin, &auto, "taiko-hit300");
    assert!(!draw(3, 5010., &frames).iter().any(|p| p.sprite == face));
    assert!(!draw(0, 4999., &frames).iter().any(|p| p.sprite == face));
    assert_eq!(draw(0, 5010., &frames), hit);
}
