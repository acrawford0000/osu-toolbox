//! Display the same played values used by recording search.
use super::Play;

pub(super) fn played(p: &Play) -> Option<[f64; 4]> {
    let stats = p
        .map_stats?
        .played(u8::try_from(p.mode).ok()?, p.mods, &p.mods_json)?;
    Some([stats.cs, stats.ar, stats.od, stats.hp])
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
