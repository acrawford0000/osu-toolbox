use serde::{Deserialize, Deserializer};

const MAX: usize = 8192;

fn valid(text: &str) -> bool {
    text.len() <= MAX
        && !text.trim().is_empty()
        && !text.chars().any(|c| c.is_control() && c != '\n')
}

// Keep optional bad data isolated from the rest of a saved catalog.
pub(super) fn cached<'de, D: Deserializer<'de>>(input: D) -> Result<Option<String>, D::Error> {
    Ok(match serde_json::Value::deserialize(input)? {
        serde_json::Value::String(text) if valid(&text) => Some(text),
        _ => None,
    })
}

// Convert Inex's formatting to text. Never emit markup into an HTML sink.
// In particular "<65% accuracy" is a condition, not an opening tag.
pub(super) fn plain(source: &str, found: bool) -> Option<String> {
    if source.len() > MAX {
        return None;
    }
    let mut text = String::with_capacity(source.len());
    let mut skip = None;
    for (i, part) in source.split('<').enumerate() {
        if i == 0 {
            text.push_str(part);
            continue;
        }
        let Some((tag, rest)) = part.split_once('>').filter(|_| {
            part.starts_with(|c: char| c.is_ascii_alphabetic() || matches!(c, '/' | '!'))
        }) else {
            if skip.is_none() {
                text.push('<');
                text.push_str(part);
            }
            continue;
        };
        let name = tag
            .split_ascii_whitespace()
            .next()?
            .trim_end_matches('/')
            .to_ascii_lowercase();
        if let Some(end) = skip {
            if name != end {
                continue;
            }
            skip = None;
        } else {
            match name.as_str() {
                "style" => {
                    skip = Some("/style");
                    continue;
                }
                "script" => {
                    skip = Some("/script");
                    continue;
                }
                "br" | "p" | "tr" | "li" | "/solution-note" | "/stable-difference" => {
                    text.push('\n')
                }
                "solution-note" => text.push_str("\nNote: "),
                "stable-difference" => text.push_str("\nosu!stable: "),
                "/star-rating" => text.push('★'),
                "/td" | "/th" => text.push_str(" | "),
                _ => {}
            }
        }
        text.push_str(rest);
    }
    let mut result = text
        .lines()
        .map(|line| line.trim_end().trim_end_matches(" |").trim())
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&");
    if !valid(&result) {
        return None;
    }
    if !found {
        result.insert_str(0, "Unconfirmed by Osekai\n");
    }
    (result.len() <= MAX).then_some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_conditions_and_notes_without_remote_assets() {
        let input = "Pass <i>A &amp; B</i> at <65% accuracy.<br><star-rating>4+</star-rating><img src='remote'><style>hide</style>\r\n<stable-difference>Use HD</stable-difference><solution-note advice>Retry</solution-note>";
        assert_eq!(
            plain(input, true).as_deref(),
            Some("Pass A & B at <65% accuracy.\n4+★\nosu!stable: Use HD\nNote: Retry")
        );
        assert_eq!(
            plain("<tr><td>1st</td><td>255x</td></tr>", false).as_deref(),
            Some("Unconfirmed by Osekai\n1st | 255x")
        );
    }

    #[test]
    fn malformed_optional_data_does_not_hide_hints() -> Result<(), serde_json::Error> {
        for value in [
            "",
            "<img src='x'>",
            "<script>bad</script>",
            "bad\0data",
            &"★".repeat(3000),
        ] {
            assert!(plain(value, false).is_none());
        }
        let mut medal = serde_json::json!({"id":1,"name":"Test","category":"Skill","description":"Hint","mode":"Any"});
        for value in [
            serde_json::Value::Null,
            serde_json::json!(42),
            serde_json::json!("bad\0data"),
        ] {
            medal["solution"] = value;
            let row: crate::Medal = serde_json::from_value(medal.clone())?;
            assert!(row.solution.is_none());
        }
        Ok(())
    }
}
