//! Difficulty interpretation follows Mapset Verifier 2.2, Beatmap and
//! BeatmapSet (Naxesss and contributors, revision 73662af6). The caller
//! applies explicit mapper overrides after interpreting the whole spread.
use crate::Map;
use regex::Regex;
use std::sync::LazyLock;

fn normalized(m: &Map) -> String {
    static OWNER: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^.*(?:['’]s|s['’])\s+").expect("valid owner grammar"));
    static COLLAB: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\bcollab\b").expect("valid collaboration grammar"));
    let lower = m.get("Version").to_lowercase();
    let name = OWNER.replace(&lower, "");
    let name = COLLAB.replace_all(&name, "");
    name.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn alias(mode: u8, text: &str) -> Option<u8> {
    match (mode, text) {
        (0, "beginner" | "easy" | "novice") => Some(1),
        (0, "basic" | "normal" | "medium" | "intermediate") => Some(2),
        (0, "advanced" | "hard") => Some(3),
        (0, "hyper" | "insane") => Some(4),
        (0, "expert" | "extra" | "extreme") => Some(5),
        (1, "kantan") => Some(1),
        (1, "futsuu") => Some(2),
        (1, "muzukashii") => Some(3),
        (1, "oni") => Some(4),
        (1, "inner oni" | "ura oni") => Some(5),
        (1, "hell oni") => Some(6),
        (2, "cup") => Some(1),
        (2, "salad") => Some(2),
        (2, "platter") => Some(3),
        (2, "rain") => Some(4),
        (2, "overdose" | "deluge") => Some(5),
        (3, "ez" | "beginner" | "beginning" | "basic" | "easy") => Some(1),
        (3, "nm" | "normal" | "novice") => Some(2),
        (3, "hd" | "hard" | "advanced" | "hyper") => Some(3),
        (3, "mx" | "sc" | "another" | "exhaust" | "insane" | "lunatic") => Some(4),
        (
            3,
            "shd" | "ex" | "black another" | "infinite" | "gravity" | "heavenly" | "maximum"
            | "extra" | "white another" | "vivid" | "exceed",
        ) => Some(5),
        _ => None,
    }
}

fn word_tier(mode: u8, name: &str) -> Option<u8> {
    let mut words = name.split_ascii_whitespace().peekable();
    let mut result = None;
    while let Some(word) = words.next() {
        // Consume two-word aliases first so their suffix isn't a second tier.
        let tier = match (mode, word, words.peek().copied()) {
            (1, "inner" | "ura" | "hell", Some("oni"))
            | (3, "black" | "white", Some("another")) => {
                words.next();
                if word == "hell" { 6 } else { 5 }
            }
            _ => match alias(mode, word) {
                Some(t) => t,
                None => continue,
            },
        };
        if result.is_some_and(|previous| previous != tier) {
            return None;
        }
        result = Some(tier);
    }
    result
}

fn star_tier(stars: f64) -> u8 {
    // The pinned comparisons promote single-precision threshold literals.
    const BOUNDS: [f32; 5] = [2., 2.7, 4., 5.3, 6.5];
    1 + BOUNDS.partition_point(|&bound| stars >= f64::from(bound)) as u8
}

pub(crate) fn classify(m: &Map, stars: Option<f64>) -> u8 {
    let name = normalized(m);
    let inferred = stars.filter(|v| v.is_finite() && *v >= 0.).map(star_tier);
    let named = alias(m.mode, &name).or_else(|| {
        let tier = inferred?;
        word_tier(m.mode, &name).filter(|&n| n.abs_diff(tier) <= 1)
    });
    match named {
        Some(4) if m.mode == 1 => inferred.unwrap_or(4).max(4),
        Some(tier) => tier,
        None => inferred.unwrap_or(0),
    }
}

/// A plain Oni remains below a named or higher-rated top taiko difficulty.
pub(crate) fn oni_in_spread<'a>(
    m: &Map,
    stars: Option<f64>,
    mut spread: impl Iterator<Item = (&'a Map, Option<f64>)>,
) -> bool {
    m.mode == 1
        && normalized(m) == "oni"
        && spread.any(|(other, rating)| {
            other.mode == 1
                && (stars.zip(rating).is_some_and(|(a, b)| b > a)
                    || alias(1, &normalized(other)).is_some_and(|tier| tier >= 5))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn map(mode: u8, name: &str) -> Map {
        let mut m = Map {
            mode,
            ..Map::default()
        };
        m.fields.insert("Version".into(), name.into());
        m
    }

    #[test]
    fn exact_aliases_respect_mode_and_strip_guest_credits() {
        for (mode, name, tier) in [
            (0, "Naxess' & Greaper’s [Collab] Insane", 4),
            (0, "Novice", 1),
            (3, "Novice", 2),
            (0, "Hyper", 4),
            (3, "Hyper", 3),
            (0, "Extra", 5),
            (2, "Deluge", 5),
            (1, "Ura-Oni", 5),
            (1, "Hell Oni", 6),
            (3, "White Another", 5),
            (3, "SHD", 5),
            (3, "Another", 4),
        ] {
            assert_eq!(classify(&map(mode, name), Some(0.6)), tier, "{name}");
        }
        assert_eq!(classify(&map(2, "Easy"), None), 0);
        assert_eq!(classify(&map(0, "Another"), None), 0);
    }

    #[test]
    fn weak_names_need_a_single_nearby_tier() {
        for (name, tier) in [
            ("Normal Dream", 2),
            ("An Abnormal Day", 1),
            ("Insane Dream", 1),
            ("Easy or Normal", 1),
        ] {
            assert_eq!(classify(&map(0, name), Some(1.4)), tier);
        }
        assert_eq!(classify(&map(1, "Guest Ura Oni Mix"), Some(4.5)), 5);
        assert_eq!(classify(&map(3, "4K Black Another"), Some(4.5)), 5);
        assert_eq!(classify(&map(0, "Normal Dream"), None), 0);
    }

    #[test]
    fn ambiguous_names_fall_back_to_stars_at_reference_boundaries() {
        let m = map(0, "Unnamed");
        for (stars, tier) in [(0., 1), (2., 2), (2.71, 3), (4., 4), (5.31, 5), (6.5, 6)] {
            assert_eq!(classify(&m, Some(stars)), tier);
        }
        assert_eq!(classify(&m, Some(f64::NAN)), 0);
    }

    #[test]
    fn only_a_top_oni_promotes_and_other_rulesets_cannot_change_it() {
        let oni = map(1, "Guest's Oni");
        let named = map(1, "Ura Oni");
        let custom = map(1, "Unnamed");
        let standard = map(0, "Expert");
        assert_eq!(classify(&oni, Some(5.8)), 5);
        assert_eq!(classify(&oni, Some(6.8)), 6);
        assert_eq!(classify(&oni, Some(1.)), 4);
        assert!(oni_in_spread(
            &oni,
            Some(5.8),
            [(&named, Some(3.))].into_iter()
        ));
        assert!(oni_in_spread(
            &oni,
            Some(5.8),
            [(&custom, Some(6.))].into_iter()
        ));
        assert!(!oni_in_spread(
            &oni,
            Some(5.8),
            [(&standard, Some(7.)), (&oni, Some(5.8))].into_iter()
        ));
    }
}
