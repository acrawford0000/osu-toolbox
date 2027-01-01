//! Optional offline title suggestions. Never use a reading as a map identifier.
use kakasi::{IsJapanese, is_japanese};

/// Estimate a romaji search alias from the original title. Kanji alone do
/// not establish language, and artists sometimes choose unusual readings.
/// Skip long, incomplete and non-Japanese inputs rather than truncating.
///
/// # Examples
///
/// ```
/// assert_eq!(osu_scores::title_reading("カメラ").as_deref(), Some("kamera"));
/// assert_eq!(osu_scores::title_reading("Camera"), None);
/// ```
pub fn title_reading(title: &str) -> Option<String> {
    if title.is_ascii() || title.len() > 384 || title.chars().any(char::is_control) {
        return None;
    }
    // kakasi normalizes half-width kana during conversion, after its script probe.
    if is_japanese(title) == IsJapanese::False
        && !title
            .chars()
            .any(|c| ('\u{ff66}'..='\u{ff9d}').contains(&c))
    {
        return None;
    }
    let reading = kakasi::convert(title).romaji;
    let reading = reading.trim();
    (reading.len() <= 512
        && reading.bytes().any(|b| b.is_ascii_alphabetic())
        && is_japanese(reading) == IsJapanese::False
        // A residual letter outside ASCII and common Latin blocks may be a rare
        // ideograph or a title in another language. Keep the original in that case.
        && reading.chars().all(|c| !c.is_alphabetic() || c.is_ascii() ||
            matches!(c, '\u{00c0}'..='\u{024f}' | '\u{1e00}'..='\u{1eff}')))
    .then(|| reading.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_readings_preserve_unknowns_and_bound_untrusted_metadata() {
        assert_eq!(title_reading("千本桜").as_deref(), Some("senbonzakura"));
        assert_eq!(
            title_reading("残酷な天使のテーゼ").as_deref(),
            Some("zankoku na tenshi no teeze")
        );
        assert_eq!(
            title_reading("青い空 Remix").as_deref(),
            Some("aoi sora Remix")
        );
        assert_eq!(title_reading("星の波").as_deref(), Some("hoshi no nami"));
        assert_eq!(title_reading("🤍"), None);
        assert_eq!(title_reading("カメラ").as_deref(), Some("kamera"));
        assert_eq!(title_reading("ｶﾒﾗ").as_deref(), Some("kamera"));
        assert_eq!(title_reading("𠮷の歌"), None);
        assert_eq!(title_reading("夜 한국어"), None);
        assert_eq!(title_reading("東京 Москва"), None);
        assert!(title_reading("カメラ Été").is_some());
        assert_eq!(title_reading(""), None);
        assert_eq!(title_reading("Mix"), None);
        assert_eq!(title_reading("夜\0歌"), None);
        assert_eq!(title_reading(&"あ".repeat(129)), None);
    }
}
