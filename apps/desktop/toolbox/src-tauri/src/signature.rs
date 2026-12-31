//! Only open the signature generator's two HTTPS endpoints in the system browser.

fn signature_url(url: &str) -> bool {
    let Some(query) = url
        .strip_prefix("https://osu-sig.s23.moe/")
        .and_then(|path| {
            path.strip_prefix("card?user=")
                .or_else(|| path.strip_prefix("skills?user="))
        })
    else {
        return false;
    };
    url.len() <= 1024
        && !query.is_empty()
        && !query.starts_with('&')
        && query
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_.%&=,".contains(&c))
}

#[tauri::command]
pub(super) async fn open_stats_signature(url: String) -> Result<(), &'static str> {
    if !signature_url(&url) {
        return Err("Invalid signature link.");
    }
    tauri::async_runtime::spawn_blocking(move || opener::open_browser(url))
        .await
        .map_err(|_| "Browser task failed.")?
        .map_err(|_| "Could not open the browser.")
}

#[cfg(test)]
mod tests {
    use super::signature_url;

    #[test]
    fn restricts_external_navigation_to_generated_signatures() {
        for path in ["card", "skills"] {
            assert!(signature_url(&format!(
                "https://osu-sig.s23.moe/{path}?user=Test%20Player&mode=std&margin=1,2,3,4"
            )));
        }
        for invalid in [
            "http://osu-sig.s23.moe/card?user=x",
            "https://osu-sig.s23.moe.example/card?user=x",
            "https://osu-sig.s23.moe@host.test/card?user=x",
            "https://osu-sig.s23.moe/other?user=x",
            "https://osu-sig.s23.moe/card?user=",
            "https://osu-sig.s23.moe/card?user=&mode=std",
            "https://osu-sig.s23.moe/card?user=x\n",
            "https://osu-sig.s23.moe/card?user=x#fragment",
        ] {
            assert!(!signature_url(invalid));
        }
        assert!(!signature_url(&format!(
            "https://osu-sig.s23.moe/card?user={}",
            "x".repeat(1024)
        )));
    }
}
