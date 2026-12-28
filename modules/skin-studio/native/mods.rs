use super::{Files, Image, ModelRc, Pixels, State, decode_limited, model};

type Slot = (&'static str, &'static [&'static str]);
const COMMON: &[Slot] = &[
    ("q", &["easy"]),
    ("w", &["nofail"]),
    ("e", &["halftime"]),
    ("a", &["hardrock"]),
    ("s", &["suddendeath", "perfect"]),
    ("d", &["doubletime", "nightcore"]),
];
const KEYS: &[&str] = &[
    "key4", "key5", "key6", "key7", "key8", "key9", "key1", "key2", "key3",
];
const MANIA: &[Slot] = &[
    ("z", KEYS),
    ("coop", &["keycoop"]),
    ("mirror", &["mirror"]),
    ("x", &["random"]),
];
const STANDARD: &[Slot] = &[("z", &["relax"]), ("x", &["relax2"]), ("c", &["spunout"])];
const EXCLUSIVE: &[&[&str]] = &[
    &["easy", "hardrock"],
    &["halftime", "doubletime", "nightcore"],
    &["nofail", "perfect", "suddendeath", "relax", "relax2"],
    &["suddendeath", "perfect", "autoplay", "cinema"],
    &["spunout", "relax2", "autoplay", "cinema"],
    &["autoplay", "cinema", "relax", "relax2"],
    KEYS,
];

fn slots(mode: usize) -> Vec<Slot> {
    let mut row = COMMON.to_vec();
    row.push(if mode == 3 {
        ("f", &["fadein", "hidden"])
    } else {
        ("f", &["hidden"])
    });
    row.push(("g", &["flashlight"]));
    row.extend_from_slice(match mode {
        0 => STANDARD,
        3 => MANIA,
        _ => &STANDARD[..1],
    });
    row.push(("v", &["autoplay", "cinema"]));
    row.push(("b", &["scorev2"]));
    row
}

#[derive(Default)]
pub(super) struct Picker {
    modes: [Vec<&'static str>; 4],
}

impl Picker {
    fn toggle(&mut self, mode: usize, key: &str) -> bool {
        let Some(active) = self.modes.get_mut(mode) else {
            return false;
        };
        if key == "1" {
            active.clear();
            return true;
        }
        let direct = (mode == 3 && matches!(key.as_bytes(), [b'3'..=b'9']))
            .then(|| KEYS.iter().copied().find(|id| &id[3..] == key))
            .flatten();
        let id = if let Some(id) = direct {
            id
        } else if let Some((_, variants)) = slots(mode).into_iter().find(|(k, _)| *k == key) {
            match variants.iter().position(|id| active.contains(id)) {
                Some(i) => variants[(i + 1).min(variants.len() - 1)],
                None => variants[0],
            }
        } else {
            return false;
        };
        if let Some(i) = active.iter().position(|&v| v == id) {
            active.remove(i);
        } else {
            for group in EXCLUSIVE {
                if group.contains(&id) {
                    active.retain(|v| !group.contains(v));
                }
            }
            const VISIBILITY: &[&str] = &["fadein", "hidden", "flashlight"];
            if mode == 3 && VISIBILITY.contains(&id) {
                active.retain(|v| !VISIBILITY.contains(v));
            }
            active.push(id);
        }
        true
    }

    pub(super) fn update(&mut self, s: &State<'_>, mode: usize, key: &str) -> bool {
        if mode >= 4 || (!key.is_empty() && !self.toggle(mode, key)) {
            return false;
        }
        let active = &self.modes[mode];
        let art = assets();
        let mut labels = Vec::new();
        let mut badges = Vec::new();
        let mut indices = Vec::new();
        let mut selected = Vec::new();
        for (shortcut, variants) in slots(mode) {
            let id = variants
                .iter()
                .copied()
                .find(|v| active.contains(v))
                .unwrap_or(variants[0]);
            let prefix = if shortcut.len() == 1 {
                format!("{} ", shortcut.to_ascii_uppercase())
            } else {
                String::new()
            };
            let (title, short) = caption(id);
            labels.push(format!("{prefix}{title}"));
            badges.push(short);
            indices.push(art.iter().position(|&v| v == id).map_or(-1, |i| i as i32));
            selected.push(active.contains(&id));
        }
        s.set_mod_badges(model(badges.into_iter()));
        s.set_mod_labels(model(labels.into_iter()));
        s.set_mod_indices(ModelRc::from(indices.as_slice()));
        s.set_mod_selected(ModelRc::from(selected.as_slice()));
        s.set_multiplier(format!("Score Multiplier: {:.2}x", multiplier(mode, active)).into());
        true
    }
}

fn caption(id: &str) -> (String, String) {
    let (title, short) = match id {
        "easy" => ("Easy", "EZ"),
        "nofail" => ("No Fail", "NF"),
        "halftime" => ("Half Time", "HT"),
        "hardrock" => ("Hard Rock", "HR"),
        "suddendeath" => ("Sudden Death", "SD"),
        "perfect" => ("Perfect", "PF"),
        "doubletime" => ("Double Time", "DT"),
        "nightcore" => ("Nightcore", "NC"),
        "hidden" => ("Hidden", "HD"),
        "fadein" => ("Fade In", "FI"),
        "flashlight" => ("Flashlight", "FL"),
        "relax" => ("Relax", "RX"),
        "relax2" => ("Autopilot", "AP"),
        "spunout" => ("Spun Out", "SO"),
        "scorev2" => ("Score V2", "V2"),
        "keycoop" => ("Co-op", "CO"),
        "autoplay" => ("Auto", "AT"),
        "cinema" => ("Cinema", "CM"),
        "mirror" => ("Mirror", "MR"),
        "random" => ("Random", "RD"),
        _ => {
            let count = id.strip_prefix("key").unwrap_or(id);
            return (format!("{count} keys"), format!("{count}K"));
        }
    };
    (title.into(), short.into())
}

fn multiplier(mode: usize, active: &[&str]) -> f64 {
    active
        .iter()
        .map(|&id| match id {
            "relax" | "relax2" | "random" => 0.,
            "easy" | "nofail" => 0.5,
            "halftime" => {
                if mode == 3 {
                    0.5
                } else {
                    0.3
                }
            }
            _ if mode == 3 => 1.,
            "hardrock" => {
                if mode == 2 {
                    1.12
                } else {
                    1.06
                }
            }
            "doubletime" | "nightcore" => {
                if mode == 2 {
                    1.06
                } else {
                    1.12
                }
            }
            "hidden" => 1.06,
            "flashlight" => 1.12,
            "spunout" => 0.9,
            _ => 1.,
        })
        .product()
}

fn assets() -> Vec<&'static str> {
    let mut keys: Vec<_> = slots(0)
        .into_iter()
        .chain(slots(3))
        .flat_map(|(_, ids)| ids.iter().copied())
        .collect();
    keys.sort_unstable();
    keys.dedup();
    keys
}

// Decode only when opening the picker. Bound retained artwork even for oversized skins.
pub(super) fn artwork(files: &Files) -> Vec<Option<Pixels>> {
    let mut remaining = 4 * 1024 * 1024u32;
    assets()
        .into_iter()
        .map(|id| {
            for suffix in ["@2x.png", ".png"] {
                let name = format!("selection-mod-{id}{suffix}");
                let Some((_, bytes)) = files
                    .iter()
                    .find(|(path, _)| path.eq_ignore_ascii_case(&name))
                else {
                    continue;
                };
                if let Some(pixels) = decode_limited(bytes, remaining) {
                    remaining -= pixels.width() * pixels.height();
                    return Some(pixels);
                }
            }
            None
        })
        .collect()
}

pub(super) fn show_art(s: &State<'_>, art: Vec<Option<Pixels>>) {
    let images: Vec<_> = art
        .into_iter()
        .map(|p| p.map(Image::from_rgba8).unwrap_or_default())
        .collect();
    s.set_mod_art(ModelRc::from(images.as_slice()));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prefers_doubled_art_and_falls_back_for_unreadable_pngs() {
        fn png(width: u32) -> std::rc::Rc<[u8]> {
            let mut bytes = Vec::new();
            {
                let mut encoder = png::Encoder::new(&mut bytes, width, 1);
                encoder.set_color(png::ColorType::Grayscale);
                encoder.set_depth(png::BitDepth::Eight);
                let mut writer = encoder.write_header().expect("test PNG header");
                writer
                    .write_image_data(&vec![42; width as usize])
                    .expect("test PNG pixels");
            }
            bytes.into()
        }
        let mut files = Files::from([
            ("Selection-Mod-EASY.PNG".into(), png(1)),
            ("selection-mod-easy@2x.png".into(), png(2)),
        ]);
        let index = assets()
            .iter()
            .position(|id| *id == "easy")
            .expect("Easy mod index");
        assert_eq!(
            artwork(&files)[index]
                .as_ref()
                .expect("high density artwork")
                .width(),
            2
        );
        files.insert(
            "selection-mod-easy@2x.png".into(),
            std::rc::Rc::from(&b"broken"[..]),
        );
        assert_eq!(
            artwork(&files)[index]
                .as_ref()
                .expect("standard fallback artwork")
                .width(),
            1
        );
    }

    #[test]
    fn shortcuts_cycle_per_mode_and_enforce_conflicts() {
        let mut p = Picker::default();
        for (mode, key, variants) in [
            (0, "s", &["suddendeath", "perfect"][..]),
            (1, "d", &["doubletime", "nightcore"]),
            (2, "v", &["autoplay", "cinema"]),
            (3, "f", &["fadein", "hidden"]),
            (3, "z", KEYS),
        ] {
            for &id in variants {
                assert!(p.toggle(mode, key));
                assert_eq!(p.modes[mode], [id]);
            }
            assert!(p.toggle(mode, key));
            assert!(p.modes[mode].is_empty());
        }
        assert!(!p.toggle(1, "x"));
        assert!(!p.toggle(2, "7"));
        for key in ["7", "8", "f", "g", "x"] {
            assert!(p.toggle(3, key));
        }
        assert_eq!(p.modes[3], ["key8", "flashlight", "random"]);
        assert_eq!(multiplier(3, &p.modes[3]), 0.);
        for key in ["q", "a", "e", "d", "d", "w", "s", "v"] {
            assert!(p.toggle(0, key));
        }
        assert_eq!(p.modes[0], ["hardrock", "nightcore", "autoplay"]);
        assert_eq!(format!("{:.2}", multiplier(0, &p.modes[0])), "1.19");
        assert!(p.toggle(0, "1"));
        assert!(!p.modes[3].is_empty());
    }
}
