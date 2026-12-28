use super::*;

fn draw(renderer: &mut ReplayRenderer, time: f64, strategy: Strategy, width: u32) -> Vec<u8> {
    let mut rgba = vec![0; (width * 180 * 4) as usize];
    assert!(renderer.render_into(time, &[], strategy, width, 180, &mut rgba));
    assert!(rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
    rgba
}

#[test]
fn seek_and_resize_reproduce_direct_pixels() {
    let mut r = ReplayRenderer::demo().expect("valid demo replay");
    assert_eq!(r.duration_ms(), 8100.);
    for (time, width) in [
        (2050., 320),
        (3650., 320),
        (5100., 320),
        (7200., 320),
        (2050., 320),
        (2050., 240),
    ] {
        let direct = draw(&mut r, time, Strategy::Direct, width);
        let cached = draw(&mut r, time, Strategy::Cached, width);
        assert!(direct == cached);
        assert!(direct.as_chunks::<4>().0.iter().any(|p| p[0] != 13));
        if time == 3650. {
            assert_eq!(r.cache.tracks.len(), 1);
        }
    }
    let old = draw(&mut r, 2050., Strategy::Cached, 320);
    assert!(r.stats().track_hits > 0);
    assert_eq!(old, draw(&mut r, 2050., Strategy::Direct, 320));
    assert!(r.cache.pixels <= MAX_PIXELS);
}

#[test]
fn slider_reverses_on_chart_clock() {
    let mut r = ReplayRenderer::demo().expect("valid demo replay");
    let slider = &r.map.objects[2];
    for (time, x) in [
        (1800., 256.),
        (2050., 326.),
        (2300., 396.),
        (2550., 326.),
        (2800., 256.),
    ] {
        assert!((position(slider, time).0 - x).abs() < 0.001);
    }
    assert!(
        draw(&mut r, 2050., Strategy::Cached, 320) != draw(&mut r, 2300., Strategy::Cached, 320)
    );
}

#[test]
fn overlapping_layers_reproduce_direct_edges_and_reuse_geometry() {
    let mut renderer = ReplayRenderer::demo().expect("valid demo replay");
    let mut slider = renderer.map.objects[2].clone();
    let mut circle = renderer.map.objects[0].clone();
    slider.time = 1000.;
    slider.end = 2000.;
    circle.time = 1100.;
    circle.end = 1100.;
    circle.x = 257.75;
    circle.y = 191.25;
    renderer.map.objects = vec![slider.clone(), slider, circle];
    let mut renderer = ReplayRenderer::new(renderer.map).expect("valid overlapping objects");
    for (time, width) in [(900., 321), (907., 321), (1001., 321), (907., 315)] {
        let direct = draw(&mut renderer, time, Strategy::Direct, width);
        let cached = draw(&mut renderer, time, Strategy::Cached, width);
        assert!(cached == direct);
        let stats = renderer.stats();
        assert_eq!(stats.tracks, 2);
        assert!(stats.track_hits >= 1);
        assert!(stats.track_pixels > 0);
        if time == 907. && width == 321 {
            assert_eq!(stats.head_hits, 3);
            assert_eq!(stats.track_hits, 2);
        }
    }
}

#[test]
fn oversized_visible_set_keeps_a_reusable_subset() {
    let mut cache = Cache::default();
    for index in 0..MAX_TRACKS * 2 {
        cache.insert(
            Track {
                style: TrackStyle::default(),
                index,
                x: 0,
                y: 0,
                pixels: Pixmap::new(1, 1).expect("single pixel"),
            },
            0..MAX_TRACKS * 2,
        );
    }
    assert_eq!(cache.tracks.len(), MAX_TRACKS);
    assert_eq!(cache.tracks.front().map(|track| track.index), Some(0));
    assert_eq!(cache.pixels, MAX_TRACKS);
}

#[test]
fn replay_cursor_follows_last_frame_at_ties() {
    let frames = [
        (100., 10., 10., 0),
        (100., 20., 30., 1),
        (200., 100., 110., 0),
    ];
    assert_eq!(recorded(&frames, 99.), None);
    assert_eq!(recorded(&frames, 100.), Some((20., 30.)));
    assert_eq!(recorded(&frames, 150.), Some((60., 70.)));
    assert_eq!(recorded(&frames, 300.), Some((100., 110.)));
    let mut r = ReplayRenderer::demo().expect("valid demo replay");
    let mut pixels = vec![0; 640 * 480 * 4];
    assert!(r.render_into(150., &frames, Strategy::Direct, 640, 480, &mut pixels));
    let cursor = ((70 + 48) * 640 + 60 + 64) * 4;
    assert_eq!(&pixels[cursor..cursor + 4], &[255, 255, 240, 255]);
}

#[test]
fn cache_limits_are_independent() {
    for (size, limit) in [(1, MAX_TRACKS), (1000, 5)] {
        let mut cache = Cache::default();
        for index in 0..limit + 1 {
            cache.insert(
                Track {
                    style: TrackStyle::default(),
                    index,
                    x: 0,
                    y: 0,
                    pixels: Pixmap::new(size, size).expect("valid test dimensions"),
                },
                0..0,
            );
        }
        assert_eq!(cache.tracks.len(), limit);
        assert_eq!(cache.tracks.front().map(|track| track.index), Some(1));
        assert!(cache.pixels <= MAX_PIXELS);
    }
}

#[test]
fn invalid_input_does_not_draw() {
    let mut r = ReplayRenderer::demo().expect("valid demo replay");
    let mut pixels = [42; 4];
    for (time, w, h) in [(f64::NAN, 1, 1), (1., u32::MAX, 8), (1., 2, 1)] {
        assert!(!r.render_into(time, &[], Strategy::Direct, w, h, &mut pixels));
        assert_eq!(pixels, [42; 4]);
    }
    r.map.mode = 4;
    assert!(ReplayRenderer::new(r.map).is_none());
}

#[test]
fn circle_survives_a_skipped_hit_instant() {
    let map = osu_replay::beatmap(b"osu file format v14\n[HitObjects]\n256,192,1000,1,0")
        .expect("parse synthetic circle");
    let mut r = ReplayRenderer::new(map).expect("valid single-circle map");
    // Auto now holds the last cursor position. Use a recording whose first
    // input comes later so only the lifetime of the hit ring affects pixels.
    let mut without_cursor = |time| {
        let mut rgba = vec![0; 320 * 180 * 4];
        assert!(r.render_into(
            time,
            &[(1500., 256., 192., 0)],
            Strategy::Direct,
            320,
            180,
            &mut rgba
        ));
        rgba
    };
    let after_hit = without_cursor(1016.);
    let expired = without_cursor(1091.);
    assert!(after_hit.as_chunks::<4>().0.iter().any(|p| p[0] != 13));
    assert!(after_hit != expired);
    assert!(expired.as_chunks::<4>().0.iter().all(|p| p[0] == 13));
}

#[test]
fn combo_lookup_matches_prefix_scan_for_reverse_seeks_and_palette_changes() {
    let mut map = ReplayRenderer::demo().expect("demo").map;
    for (i, object) in map.objects.iter_mut().enumerate() {
        object.combo = i % 3 != 1;
    }
    let renderer = ReplayRenderer::new(map).expect("valid map");
    for (i, &combo) in renderer.combo_index.iter().enumerate().rev() {
        let prior = renderer.map.objects[..=i]
            .iter()
            .skip(1)
            .filter(|o| o.combo)
            .count();
        assert_eq!(combo as usize, prior);
        let start = renderer.map.objects[..=i]
            .iter()
            .rposition(|o| o.combo)
            .unwrap_or(0);
        assert_eq!(renderer.combo_number[i] as usize, i - start + 1);
        for colors in [1, 2, 3, 4, 5, 8] {
            assert_eq!(combo as usize % colors, prior % colors);
        }
    }
}
