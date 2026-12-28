use std::cmp::Ordering;

#[derive(Clone, Default, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct Game {
    pub title: String,
    pub totals: [String; 2],
}

impl Game {
    pub fn winner(&self) -> Result<Option<usize>, &'static str> {
        if self.title.chars().count() > 128 {
            return Err("Use up to 128 characters for the beatmap.");
        }
        let parse = |s: &str| {
            if !(1..=12).contains(&s.len()) || !s.bytes().all(|b| b.is_ascii_digit()) {
                return Err("Enter 1–12 digits for each total.");
            }
            s.parse::<u64>().map_err(|_| "Invalid score.")
        };
        Ok(
            match parse(&self.totals[0])?.cmp(&parse(&self.totals[1])?) {
                Ordering::Greater => Some(0),
                Ordering::Less => Some(1),
                Ordering::Equal => None,
            },
        )
    }
}

pub(super) fn names_ok(names: &[String; 2]) -> bool {
    names
        .iter()
        .all(|s| !s.trim().is_empty() && s.chars().count() <= 40)
        && names[0].trim().to_lowercase() != names[1].trim().to_lowercase()
}

#[derive(Default)]
pub(super) struct Score {
    pub points: [i32; 2],
    pub champion: Option<usize>,
    pub map: i32,
    pub rows: Vec<(i32, Option<usize>)>,
}

pub(super) fn calculate(games: &[Game], target: i32) -> Result<Score, &'static str> {
    if !(1..=8).contains(&target) {
        return Err("Invalid series format.");
    }
    let mut score = Score {
        map: 1,
        ..Score::default()
    };
    for game in games {
        if score.champion.is_some() {
            return Err("A later result follows the deciding map. Undo later results first.");
        }
        let winner = game.winner()?;
        score.rows.push((score.map, winner));
        if let Some(side) = winner {
            score.points[side] += 1;
            if score.points[side] == target {
                score.champion = winner;
            } else {
                score.map += 1;
            }
        }
    }
    Ok(score)
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct Slot {
    pub label: String,
    pub id: u32,
    pub title: String,
    pub status: String,
}

pub(super) fn edit_slot(
    slots: &mut [Slot],
    index: usize,
    label: &str,
    link: &str,
    title: &str,
) -> Result<(), &'static str> {
    let label = label.trim().to_uppercase();
    if label.is_empty()
        || label.len() > 16
        || label.contains(char::is_whitespace)
        || slots
            .iter()
            .enumerate()
            .any(|(i, slot)| i != index && slot.label == label)
    {
        return Err("Use a unique slot without spaces, up to 16 characters.");
    }
    let id = difficulty(link.trim()).ok_or("Enter one difficulty ID or link.")?;
    if title.chars().count() > 128 {
        return Err("Title too long. Use up to 128 characters.");
    }
    let slot = slots.get_mut(index).ok_or("Missing slot.")?;
    if slot.id != id {
        slot.status.clear();
    }
    slot.id = id;
    slot.label = label;
    slot.title = title.trim().to_owned();
    Ok(())
}

fn difficulty(link: &str) -> Option<u32> {
    let raw = if let Some(path) = link.strip_prefix("https://osu.ppy.sh/") {
        if let Some(set) = path.strip_prefix("beatmapsets/") {
            let (id, fragment) = set.split_once('#')?;
            id.parse::<u32>().ok().filter(|&n| n > 0)?;
            let (mode, map) = fragment.split_once('/')?;
            if !matches!(mode, "osu" | "mania" | "fruits" | "taiko") {
                return None;
            }
            map
        } else {
            path.strip_prefix("beatmaps/")
                .or_else(|| path.strip_prefix("b/"))?
        }
    } else {
        link
    };
    raw.parse::<u32>().ok().filter(|&n| n > 0)
}

pub(super) fn parse_slots(existing: &[Slot], text: &str) -> Result<Vec<Slot>, String> {
    let mut slots = existing.to_vec();
    for (i, line) in text.lines().enumerate() {
        let mut parts = line.split_whitespace();
        let Some(label) = parts.next() else { continue };
        let label = label.to_uppercase();
        if slots.len() >= 32 {
            return Err("Use up to 32 slots per round.".into());
        }
        if label.len() > 16 || slots.iter().any(|s| s.label == label) {
            return Err(format!(
                "Line {} · Use a unique slot up to 16 characters.",
                i + 1
            ));
        }
        let id = parts
            .next()
            .and_then(difficulty)
            .ok_or_else(|| format!("Line {} · Enter a slot and a difficulty ID or link.", i + 1))?;
        let title = parts.collect::<Vec<_>>().join(" ");
        if title.chars().count() > 128 {
            return Err(format!("Line {} · Title too long.", i + 1));
        }
        slots.push(Slot {
            label,
            id,
            title,
            status: String::new(),
        });
    }
    if slots.len() == existing.len() {
        return Err("Paste at least one slot.".into());
    }
    Ok(slots)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn game(a: &str, b: &str) -> Game {
        Game {
            totals: [a.into(), b.into()],
            ..Game::default()
        }
    }
    #[test]
    fn slot_changes_are_atomic() {
        let mut pool = parse_slots(&[], "NM1 12\nHD1 12").expect("valid slots");
        pool[0].status = "Picked".into();
        assert!(edit_slot(&mut pool, 0, "hd1", "20", "A").is_err());
        assert_eq!(pool[0].id, 12);
        edit_slot(&mut pool, 0, "NM1", "12", "A").expect("retitle");
        assert_eq!(pool[0].status, "Picked");
        edit_slot(&mut pool, 0, "NM1", "20", "B").expect("replace");
        assert!(pool[0].status.is_empty());
    }
    #[test]
    fn scores_and_names() {
        assert!(!names_ok(&[" Red ".into(), "red".into()]));
        assert!(names_ok(&["Red".into(), "Blue".into()]));
        for s in ["", "0.0", "-1", "1234567890123"] {
            assert!(game(s, "0").winner().is_err());
        }
        assert_eq!(game("999999999999", "0").winner(), Ok(Some(0)));
    }
    #[test]
    fn replay_and_correction() {
        let mut games = [game("00", "0"), game("2", "1"), game("2", "1")];
        let s = calculate(&games, 2).expect("series");
        assert_eq!((s.map, s.points, s.champion), (2, [2, 0], Some(0)));
        games[0] = game("1", "0");
        assert!(calculate(&games, 2).is_err());
        games[1] = game("0", "2");
        assert_eq!(calculate(&games, 2).expect("corrected").map, 3);
        assert_eq!(calculate(&games[..2], 2).expect("undo").champion, None);
    }
    #[test]
    fn repeated_maps_distinct_slots() {
        let pool = parse_slots(
            &[],
            "NM1 12 Map\nHD1 https://osu.ppy.sh/beatmapsets/42#mania/12",
        )
        .expect("slots");
        assert_eq!(pool[0].id, pool[1].id);
        assert!(parse_slots(&pool, "nm1 22").is_err());
        assert!(
            parse_slots(&pool, "NM2 22\nNM3 https://osu.ppy.sh/beatmapsets/42")
                .expect_err("ambiguous")
                .contains("Line 2")
        );
    }
}
