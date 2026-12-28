//! Read-only export checks. Preserve unknown files and leave the source untouched.
use super::Files;
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Cursor,
};

type Names = BTreeSet<String>;

fn image_exists(names: &Names, reference: &str) -> bool {
    let path = reference.to_lowercase().replace('\\', "/");
    let stem = [".png", ".jpg", ".jpeg"]
        .iter()
        .find_map(|suffix| path.strip_suffix(suffix))
        .unwrap_or(&path);
    [
        "",
        ".png",
        ".jpg",
        ".jpeg",
        "@2x.png",
        "@2x.jpg",
        "@2x.jpeg",
        "-0.png",
        "-0@2x.png",
    ]
    .iter()
    .any(|suffix| names.contains(&format!("{stem}{suffix}")))
}

fn configuration(text: &str, names: &Names, warnings: &mut Vec<String>) {
    let mut section = String::new();
    for line in text.lines() {
        if warnings.len() >= 250 {
            break;
        }
        let line = line.trim();
        if line.starts_with('[') && line.ends_with(']') {
            section = line.to_lowercase();
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let value = value
            .split("//")
            .next()
            .unwrap_or_default()
            .trim()
            .trim_matches('"');
        if value.is_empty() {
            continue;
        }
        let lower = key.trim().to_lowercase();
        let missing = match section.as_str() {
            "[mania]" if lower.starts_with("keyimage") || lower.starts_with("noteimage") => {
                !image_exists(names, value)
            }
            "[fonts]"
                if matches!(
                    lower.as_str(),
                    "hitcircleprefix" | "scoreprefix" | "comboprefix"
                ) =>
            {
                !matches!(value.to_lowercase().as_str(), "default" | "score" | "combo")
                    && !image_exists(names, &format!("{value}-0"))
            }
            _ => false,
        };
        if missing {
            warnings.push(format!(
                "skin.ini · Missing image for {:.50} ({:.120})",
                key, value
            ));
        }
    }
}

fn layout(file: &str, text: &str, names: &Names, warnings: &mut Vec<String>) {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
        warnings.push(format!("{file} · Invalid JSON"));
        return;
    };
    let mut pending = vec![&value];
    for _ in 0..30_000 {
        let Some(item) = pending.pop() else { return };
        if warnings.len() >= 250 {
            return;
        }
        if let Some(object) = item.as_object() {
            if let Some(reference) = item
                .pointer("/Settings/sprite_name")
                .and_then(|v| v.as_str())
                && !reference.trim().is_empty()
                && !image_exists(names, reference.trim())
            {
                warnings.push(format!("{file} · Missing image {:.120}", reference));
            }
            pending.extend(object.values().filter(|v| v.is_object() || v.is_array()));
        } else if let Some(items) = item.as_array() {
            pending.extend(items.iter().filter(|v| v.is_object() || v.is_array()));
        }
    }
    if !pending.is_empty() {
        warnings.push(format!(
            "{file} · Too many layers to inspect all references"
        ));
    }
}

pub(super) fn warnings(files: &Files) -> Vec<String> {
    let mut issues = Vec::new();
    let names: Names = files.keys().map(|s| s.to_lowercase()).collect();
    let mut sounds = BTreeSet::new();
    let mut sizes = BTreeMap::new();
    for (name, bytes) in files {
        let lower = name.to_lowercase();
        if let Some(stem) = lower.strip_suffix(".png") {
            let mut decoder = png::Decoder::new(Cursor::new(bytes.as_ref()));
            if let Ok(info) = decoder.read_header_info() {
                sizes.insert(stem.to_owned(), (info.width, info.height));
            } else {
                issues.push(format!("{name} · Unreadable PNG header"));
            }
        } else if let Some((stem, "ogg" | "wav" | "mp3")) = lower.rsplit_once('.') {
            if !sounds.insert(stem.to_owned()) {
                issues.push(format!(
                    "{name} · Multiple audio formats for the same sample"
                ));
            }
        } else if matches!(
            lower.as_str(),
            "skin.ini"
                | "mainhudcomponents.json"
                | "playfield.json"
                | "songselect.json"
                | "results.json"
        ) {
            if let Ok(text) = std::str::from_utf8(bytes)
                && bytes.len() <= 1 << 20
            {
                let text = text.trim_start_matches('\u{feff}');
                if lower == "skin.ini" {
                    configuration(text, &names, &mut issues);
                } else {
                    layout(name, text, &names, &mut issues);
                }
            } else {
                issues.push(format!(
                    "{name} · Only UTF-8 configuration up to 1 MiB can be checked"
                ));
            }
        }
    }
    for (stem, &(w, h)) in &sizes {
        if let Some(base) = stem.strip_suffix("@2x")
            && let Some(&(x, y)) = sizes.get(base)
            && (x.checked_mul(2) != Some(w) || y.checked_mul(2) != Some(h))
        {
            issues.push(format!(
                "{stem}.png · Expected twice the dimensions of {base}.png"
            ));
        }
    }
    if issues.len() >= 250 {
        issues.truncate(250);
        issues.push("Inspection limit reached. More issues may exist.".into());
    }
    issues
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_and_conflicting_files() {
        let mut files = Files::new();
        files.insert(
            "skin.ini".into(),
            b"[Mania]\nKeyImage0: key\n[Fonts]\nScorePrefix: score"
                .as_slice()
                .into(),
        );
        files.insert(
            "playfield.json".into(),
            br#"[{"Settings":{"sprite_name":"nested"}}]"#.as_slice().into(),
        );
        files.insert("hit.wav".into(), b"".as_slice().into());
        files.insert("Hit.ogg".into(), b"".as_slice().into());
        assert_eq!(warnings(&files).len(), 3);
        files.insert("key@2x.jpg".into(), b"".as_slice().into());
        files.insert("nested.jpg".into(), b"".as_slice().into());
        files.remove("hit.wav");
        assert!(warnings(&files).is_empty());
    }
}
