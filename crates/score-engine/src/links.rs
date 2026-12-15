//! System browser destinations are always generated from validated IDs.
fn open_browser(address: &str) -> Result<(), String> {
    opener::open_browser(address)
        .map_err(|_| "Could not open the osu! page in your browser.".into())
}
pub fn open_registration() -> Result<(), String> {
    open_browser("https://osu.ppy.sh/home/account/edit#new-oauth-application")
}
pub fn score_url(id: &str, mode: u8, legacy: bool) -> Result<String, String> {
    if !id.bytes().all(|b| b.is_ascii_digit())
        || !id
            .parse::<u64>()
            .is_ok_and(|n| n > 0 && n < i64::MAX as u64)
    {
        return Err("This score has no valid online score ID".into());
    }
    let modes = ["osu", "taiko", "fruits", "mania"];
    let mode = modes
        .get(usize::from(mode))
        .ok_or("Unknown score ruleset")?;
    Ok(if legacy {
        format!("https://osu.ppy.sh/scores/{mode}/{id}")
    } else {
        format!("https://osu.ppy.sh/scores/{id}")
    })
}
pub fn open_score(id: &str, mode: u8, legacy: bool) -> Result<(), String> {
    open_browser(&score_url(id, mode, legacy)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_use_the_correct_osu_score_namespace() {
        let unified = score_url("123", 3, false).unwrap();
        let legacy = score_url("456", 2, true).unwrap();
        assert_eq!(unified, "https://osu.ppy.sh/scores/123");
        assert_eq!(legacy, "https://osu.ppy.sh/scores/fruits/456");
    }

    #[test]
    fn invalid_score_fields_cannot_become_browser_arguments() {
        for id in [
            "",
            "0",
            "-1",
            "1/../account",
            "1?user=2",
            "9223372036854775807",
        ] {
            assert!(score_url(id, 0, false).is_err(), "{id}");
        }
        assert!(score_url("42", 4, true).is_err());
    }
}
