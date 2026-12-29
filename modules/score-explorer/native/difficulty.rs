//! Display only. Mirrors packages/score-queries/src/difficulty.ts.
use super::Play;
use serde::Deserialize;

#[derive(Deserialize)]
struct GameMod {
    acronym: String,
    #[serde(default)]
    settings: serde_json::Value,
}

pub(super) fn played(p: &Play) -> Option<[f64; 4]> {
    let map = p.map_stats.as_ref()?;
    let list = if p.mods_json.is_empty() {
        None
    } else {
        Some(serde_json::from_str::<Vec<GameMod>>(&p.mods_json).ok()?)
    };
    let mods = list.as_deref().unwrap_or_default();
    if mods
        .iter()
        .any(|m| matches!(m.acronym.as_str(), "WU" | "WD" | "AS"))
    {
        return None;
    }
    let has = |name: &str, bit: u32| {
        if list.is_some() {
            mods.iter().any(|m| m.acronym == name)
        } else {
            p.mods & bit != 0
        }
    };
    let speed = mods
        .iter()
        .find(|m| matches!(m.acronym.as_str(), "DT" | "NC" | "HT" | "DC"))
        .and_then(|m| m.settings.get("speed_change"));
    let rate = if let Some(speed) = speed {
        speed.as_f64()?
    } else if has("DT", 64) || has("NC", 512) {
        1.5
    } else if has("HT", 256) || has("DC", 0) {
        0.75
    } else {
        1.0
    };
    if !(0.1..=4.).contains(&rate) {
        return None;
    }
    let adjust = mods.iter().find(|m| m.acronym == "DA");
    let value = |name: &str, base: f32, hr: f64| {
        let base = f64::from(base);
        if let Some(v) = adjust
            .and_then(|m| m.settings.get(name))
            .and_then(|v| v.as_f64())
        {
            v
        } else if has("HR", 16) {
            (base * hr).min(10.)
        } else if has("EZ", 2) {
            base / 2.
        } else {
            base
        }
    };
    let cs = if p.mode == 3 {
        f64::from(map.cs)
    } else {
        value("circle_size", map.cs, 1.3)
    };
    let approach = value("approach_rate", map.ar, 1.4);
    let ms = (1200. + (5. - approach) * if approach > 5. { 150. } else { 120. }) / rate;
    let ar = 5. + (1200. - ms) / if ms < 1200. { 150. } else { 120. };
    let overall = value("overall_difficulty", map.od, 1.4);
    let od = match p.mode {
        0 => (80. - (80. - 6. * overall) / rate) / 6.,
        1 => (50. - (50. - 3. * overall) / rate) / 3.,
        3 => adjust
            .and_then(|m| m.settings.get("overall_difficulty"))
            .and_then(|v| v.as_f64())
            .unwrap_or(f64::from(map.od)),
        _ => overall,
    };
    Some([cs, ar, od, value("drain_rate", map.hp, 1.4)])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn display_values_follow_recorded_settings() -> Result<(), Box<dyn std::error::Error>> {
        let mut play: Play = serde_json::from_value(
            serde_json::from_str::<serde_json::Value>(include_str!("preview.json"))?[0].clone(),
        )?;
        play.mods = 16;
        assert_eq!(played(&play), Some([5.2, 10., 10., 7.]));
        play.mods_json=r#"[{"acronym":"DT","settings":{"speed_change":1.25}},{"acronym":"DA","settings":{"circle_size":6}}]"#.into();
        let stats = played(&play).ok_or("missing")?;
        assert_eq!(stats[0], 6.);
        assert!((stats[1] - 10.6).abs() < 0.001);
        play.mods_json = r#"[{"acronym":"WU"}]"#.into();
        assert!(played(&play).is_none());
        Ok(())
    }
}
