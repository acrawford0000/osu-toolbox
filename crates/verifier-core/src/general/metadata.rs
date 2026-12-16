use super::{Level, Map, Output, label};
use regex::Regex;
use std::{collections::BTreeSet, sync::LazyLock};

const META: &str = "CheckInconsistentMetadata";
const GENRE: &str = "CheckGenreLanguage";
const PERMISSIONS: &str = "CheckContentUsagePermissions";
const MARKERS: &str = "CheckTitleMarkers";
const RULES: [&str; 8] = [
    META,
    GENRE,
    PERMISSIONS,
    MARKERS,
    "CheckGuestTags",
    "CheckUnicode",
    "CheckMarkerFormat",
    "CheckMarkerSpacing",
];
const FIELDS: [&str; 6] = [
    "Artist",
    "ArtistUnicode",
    "Title",
    "TitleUnicode",
    "Creator",
    "Source",
];

pub(super) fn check(maps: &[Map], first: &Map, out: &mut Output) {
    if maps.iter().any(|m| {
        FIELDS
            .into_iter()
            .chain(["Version", "Tags"])
            .any(|f| m.get(f).len() > 4096)
    }) {
        for id in RULES {
            out.skip(
                id,
                None,
                "A metadata field exceeds the 4 KiB analysis limit.",
            );
        }
        return;
    }
    for id in RULES {
        out.ran(id, None);
    }
    let tags = first.get("Tags").to_lowercase();
    let languages = "english chinese french german italian japanese korean spanish swedish russian polish instrumental conlang hindi arabic portuguese turkish vietnamese persian indonesian ukrainian romanian dutch thai greek somali malay hungarian czech norwegian finnish danish latvia lithuanian estonian punjabi bengali";
    if !languages.split_whitespace().any(|s| tags.contains(s)) {
        out.issue(
            GENRE,
            None,
            Level::Warning,
            None,
            "Add a language tag, or use instrumental if appropriate.",
        );
    }
    if ![
        "anime",
        "rock",
        "pop",
        "novelty",
        "electronic",
        "metal",
        "classical",
        "folk",
        "jazz",
        "hip hop",
        "video game",
    ]
    .iter()
    .any(|genre| genre.split(' ').all(|s| tags.contains(s)))
    {
        out.issue(
            GENRE,
            None,
            Level::Warning,
            None,
            "Add a genre tag for the song.",
        );
    }
    if ["mpg", "mappers guild", "mappers' guild", "mappersguild"]
        .iter()
        .any(|s| tags.contains(s))
    {
        out.issue(
            "CheckMappersGuildBackground",
            None,
            Level::Info,
            None,
            "For a Mappers' Guild project, confirm that you can use the background under its licence or with the artist's permission.",
        );
    }
    out.ran("CheckMappersGuildBackground", None);
    permissions(first, &tags, out);
    markers(first, out);
    title_markers(first, &tags, out);
    let reference: BTreeSet<_> = first.get("Tags").split_whitespace().collect();
    for map in maps {
        guest_tags(map, out);
        for field in ["Version", "Title", "Artist", "Creator"] {
            let value = map.get(field);
            if !value.is_ascii() {
                let chars: String = value.chars().filter(|c| !c.is_ascii()).collect();
                let level = if field == "Version" {
                    Level::Warning
                } else {
                    Level::Problem
                };
                out.issue(
                    "CheckUnicode",
                    None,
                    level,
                    None,
                    format!(
                        "{} uses non-ASCII characters in {field} ({chars}).",
                        label(map)
                    ),
                );
            }
        }
        if map.index == first.index {
            continue;
        }
        for field in FIELDS {
            if map.get(field) != first.get(field) {
                out.issue(
                    META,
                    None,
                    Level::Problem,
                    None,
                    format!(
                        "{} and {} disagree on {field} (“{}” and “{}”).",
                        label(map),
                        label(first),
                        map.get(field),
                        first.get(field)
                    ),
                );
            }
        }
        let other: BTreeSet<_> = map.get("Tags").split_whitespace().collect();
        if reference != other {
            let diff = reference
                .symmetric_difference(&other)
                .copied()
                .collect::<Vec<_>>()
                .join(" ");
            out.issue(
                META,
                None,
                Level::Problem,
                None,
                format!(
                    "Tags differ between {} and {} ({diff}).",
                    label(map),
                    label(first)
                ),
            );
        }
    }
}

// Factual alias/status index from osu! wiki contributors, CC BY-NC 4.0.
// https://github.com/ppy/osu-wiki/blob/d70f1fe4fa2443a114d7e17be144d8900247fca4/wiki/Rules/Content_usage_permissions/en.md
// The data is pinned to the reference release. Never infer current clearance from an absence.
fn permissions(map: &Map, tags: &str, out: &mut Output) {
    const RESTRICTED: [&str; 10] = [
        "40mP",
        "a_hisa",
        "DJMax",
        "Draw the Emotional",
        "Enter Shikari",
        "EZFG",
        "Hatsuki Yura",
        "kamome sano",
        "kozato",
        "NOMA",
    ];
    const EXCEPTIONS: [&str; 16] = [
        "ak+q",
        "Akira Complex",
        "Frums",
        "gxxberlol",
        "HoneyComeBear",
        "Igorrr",
        "Jun Kuroda",
        "Lusumi",
        "MEGAREX",
        "Mlumìn",
        "Morimori Atsushi",
        "Reku Mochizuki",
        "Silentroom",
        "Synthion",
        "Yuyoyuppe",
        "Zekk",
    ];
    let normalize = |s: &str| s.to_lowercase().replace("ì", "i").replace('\u{300}', "");
    let fields = ["Artist", "ArtistUnicode", "Source"].map(|f| normalize(map.get(f)));
    let tags = normalize(tags);
    for artist in RESTRICTED.into_iter().chain(EXCEPTIONS) {
        let alias = match artist {
            "Mlumìn" => Some("soundwarper"),
            "Yuyoyuppe" => Some("dj'tekina//something"),
            _ => None,
        };
        let primary = normalize(artist);
        let matches = |field: &str| {
            std::iter::once(primary.as_str()).chain(alias).any(|name| {
                field.match_indices(name).any(|(i, _)| {
                    !field[..i]
                        .chars()
                        .next_back()
                        .is_some_and(char::is_alphanumeric)
                        && !field[i + name.len()..]
                            .chars()
                            .next()
                            .is_some_and(char::is_alphanumeric)
                })
            })
        };
        let (level, reason) = if fields.iter().any(|f| matches(f)) {
            if RESTRICTED.contains(&artist) {
                (Level::Problem, "marked as requiring explicit permission")
            } else {
                let condition = match artist {
                    "Frums" => {
                        "listed with separate terms for music outside the Featured Artist catalogue"
                    }
                    "gxxberlol" => {
                        "listed with exclusions for KICKICKICKICKICKICKIKI and newb artist rave"
                    }
                    "Igorrr" => {
                        "listed only for collaborations in Ruby My Dear’s Featured Artist catalogue"
                    }
                    "Lusumi" => "listed with an exclusion for execution_program",
                    "Mlumìn" => "listed with an exception for Spinner (DnB Remix)",
                    "Yuyoyuppe" => "listed with restrictions on Touhou music and themes",
                    _ => "listed with permission limited to Featured Artist tracks",
                };
                (Level::Warning, condition)
            }
        } else if matches(&tags) {
            (
                Level::Minor,
                "mentioned in the tags and listed with restrictions",
            )
        } else {
            continue;
        };
        out.issue(PERMISSIONS,None,level,None,format!("{artist} is {reason} in the bundled wiki snapshot. Verify current permissions before uploading."));
    }
}

fn pattern(expr: &str) -> Regex {
    Regex::new(expr).expect("fixed metadata regular expression")
}

fn guest_tags(map: &Map, out: &mut Output) {
    static KEYS: LazyLock<Regex> = LazyLock::new(|| {
        pattern(
            r"(?i)[\s-]*[\[(]?\b\d{1,2}(?:k(?:\+1)?|\+1k?)\b(?:\s*\(\d{1,2}\+1\))?[\])]?\s*[-|]?\s*",
        )
    });
    static OWNER: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)^(.+)(?:'s|s')"));
    let tags = map.get("Tags").to_lowercase();
    let name = map.get("Version");
    let short = if map.mode == 3 {
        KEYS.replace(name, " ")
    } else {
        name.into()
    };
    for part in short.split([',', '&', '|', '/']).map(str::trim) {
        let Some(found) = OWNER.captures(part) else {
            continue;
        };
        let mut owner = found[0].trim_end_matches('\'');
        if !found[0].ends_with('\'') {
            owner = &found[1];
        }
        let mut owner = owner.trim();
        for (open, close) in [('(', ')'), ('[', ']'), ('{', '}')] {
            if part.matches(open).count() == part.matches(close).count() {
                owner = owner.trim_start_matches(open);
            }
        }
        if owner.is_empty() || owner.eq_ignore_ascii_case(map.get("Creator")) {
            continue;
        }
        let mut tag = owner.to_lowercase();
        if tag.split(' ').any(|part| part.chars().count() == 1) {
            tag = tag.replace(' ', "_");
        }
        if !tag.split(' ').all(|word| tags.contains(word)) {
            out.issue(
                "CheckGuestTags",
                None,
                Level::Warning,
                None,
                format!("If {owner} mapped {name}, add “{tag}” to the tags."),
            );
        }
    }
}

fn markers(map: &Map, out: &mut Output) {
    static FORMS: LazyLock<[(Regex, &str); 3]> = LazyLock::new(|| {
        [
            (pattern(r"(?i) vs[^a-z0-9]"), "vs."),
            (pattern(r"(?i)[ (（]cv[^a-z0-9]"), "CV:"),
            (pattern(r"(?i)[ (（]f(?:ea)?t[^a-z0-9]"), "feat."),
        ]
    });
    for field in ["Artist", "ArtistUnicode", "Title", "TitleUnicode"] {
        let text = map.get(field);
        for (re, form) in FORMS.iter() {
            if re.is_match(text)
                && !text.contains(form)
                && !(*form == "CV:" && text.contains("CV："))
            {
                out.issue(
                    "CheckMarkerFormat",
                    None,
                    Level::Problem,
                    None,
                    format!("Use “{form}” in {field}."),
                );
            }
        }
        if !field.starts_with("Artist") {
            continue;
        }
        let mut found = BTreeSet::new();
        for marker in ["CV:", "feat.", "vs.", "&", ","] {
            for (idx, _) in text.match_indices(marker) {
                let left = text[..idx].chars().next_back();
                let right = text[idx + marker.len()..].chars().next();
                let mut issue = |level, action: &str| {
                    if found.insert((marker, action.to_owned())) {
                        out.issue(
                            "CheckMarkerSpacing",
                            None,
                            level,
                            None,
                            format!("In {field}, {action} “{marker}”."),
                        );
                    }
                };
                let adjacent = |c: Option<char>| {
                    !matches!(
                        c,
                        Some(' ' | '一'..='龠' | 'ぁ'..='ゔ' | 'ァ'..='ヴ' | 'ー')
                    )
                };
                if marker == "CV:" {
                    if !matches!(left, Some('(' | '（')) {
                        issue(Level::Problem, "insert an opening parenthesis before");
                    } else if text[..idx]
                        .strip_suffix('(')
                        .and_then(|s| s.chars().next_back())
                        .is_some_and(|c| c.is_ascii_alphanumeric())
                    {
                        issue(
                            Level::Problem,
                            "add a space before the parenthesis preceding",
                        );
                    }
                } else if marker != ","
                    && adjacent(left)
                    && !(marker == "feat." && matches!(left, Some('(' | '（')))
                {
                    issue(
                        if marker != "&" && left.is_some_and(|c| c.is_ascii_alphanumeric()) {
                            Level::Problem
                        } else {
                            Level::Warning
                        },
                        "add a space before",
                    );
                }
                if adjacent(right) {
                    issue(
                        if marker != "&" && right.is_some_and(|c| c.is_ascii_alphanumeric()) {
                            Level::Problem
                        } else {
                            Level::Warning
                        },
                        "add a space after",
                    );
                    if marker == "CV:" && right.is_some_and(|c| c.is_ascii_alphanumeric()) {
                        issue(Level::Warning, "consider a full-width colon when styling");
                    }
                    if marker == "," && right.is_some_and(|c| c.is_ascii_alphanumeric()) {
                        issue(Level::Warning, "consider a Japanese comma in place of");
                    }
                }
            }
        }
    }
}

fn accepted(title: &str, canonical: &str) -> bool {
    title.contains(canonical)
        || (title
            .to_ascii_lowercase()
            .contains(&canonical.to_ascii_lowercase())
            && (title
                .chars()
                .all(|c| !c.is_alphabetic() || c.is_lowercase())
                || title
                    .chars()
                    .all(|c| !c.is_alphabetic() || c.is_uppercase())))
}

fn title_markers(map: &Map, tags: &str, out: &mut Output) {
    static FORMS: LazyLock<[(Regex, &str); 10]> = LazyLock::new(|| {
        [
            (
                pattern(r"(?i)spe(?:e)?d\s*up(?:\s+ver\.?)?\s*&\s*cut"),
                "(Sped Up & Cut Ver.)",
            ),
            (
                pattern(r"(?i)night\s*core(?:\s+(?:ver\.?|mix))?\s*&\s*cut"),
                "(Nightcore & Cut Ver.)",
            ),
            (pattern(r"(?i)\btv\s+(?:size|ver(?:sion)?)\b"), "(TV Size)"),
            (pattern(r"(?i)\bextended\s+edit\b"), "(Extended Edit)"),
            (
                pattern(r"(?i)\bmovie\s+(?:size|ver(?:sion)?|edit|cut)\b"),
                "(Movie Ver.)",
            ),
            (
                pattern(r"(?i)\bgame\s+(?:size|ver(?:sion)?|op\s+edit)\b"),
                "(Game Ver.)",
            ),
            (pattern(r"(?i)\bshort\b"), "(Short Ver.)"),
            (
                pattern(r"(?i)\bcut\s+(?:size|ver(?:sion)?)\b"),
                "(Cut Ver.)",
            ),
            (pattern(r"(?i)\bspe(?:e)?d\s*up\b"), "(Sped Up Ver.)"),
            (
                pattern(r"(?i)\bnight\s*core\s+(?:ver|mix)\b"),
                "(Nightcore Mix)",
            ),
        ]
    });
    static LIVE: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)\([^)]*\blive\b[^)]*\)"));
    static GENERIC: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"(?i)\(([^()]+)\s+ver(?:sion|\.)?\)|\s([^\s(]+)\s+ver\.?\s*$"));
    let roman = map.get("Title");
    let unicode = map.get("TitleUnicode");
    for (field, text) in [("Title", roman), ("TitleUnicode", unicode)] {
        if text.is_empty() || (field == "TitleUnicode" && text == roman) {
            continue;
        }
        let title = LIVE.replace_all(text, "");
        let lower = title.to_lowercase();
        let combined = FORMS[..2].iter().any(|(_, c)| accepted(&title, c));
        let mut issue = |level, reason: String| {
            out.issue(MARKERS, None, level, None, format!("{field} {reason}"))
        };
        for (idx, (expression, canonical)) in FORMS.iter().enumerate() {
            if !expression.is_match(&title) || (idx >= 7 && combined) {
                continue;
            }
            let capital = canonical.to_ascii_uppercase();
            if !accepted(&title, canonical) {
                if roman.contains(&capital) && (unicode.is_empty() || unicode.contains(&capital)) {
                    if field == "Title" {
                        issue(
                            Level::Warning,
                            format!("uses {capital}. Check whether {canonical} would fit."),
                        );
                    }
                } else {
                    issue(
                        Level::Problem,
                        format!("should use the marker {canonical}."),
                    );
                }
            } else if !roman.is_empty()
                && !unicode.is_empty()
                && !accepted(if field == "Title" { unicode } else { roman }, canonical)
            {
                issue(
                    Level::Problem,
                    format!("has {canonical}. Use the same marker in both titles."),
                );
            }
            if *canonical == "(TV Size)"
                && !title.rsplit_once('(').is_some_and(|(_, last)| {
                    last.starts_with("TV Size)")
                        || (accepted(&title, canonical)
                            && last.to_lowercase().starts_with("tv size)"))
                })
            {
                issue(Level::Warning, "should end with (TV Size).".into());
            }
            if tags.contains("nightcore")
                && canonical.starts_with("(Sped Up")
                && lower.contains(&canonical.to_lowercase())
            {
                issue(
                    Level::Warning,
                    "uses a speed marker alongside a nightcore tag. Check which edit was used."
                        .into(),
                );
            }
        }
        if lower.contains("op version") && tags.contains("game") && !title.contains("(Game Ver.)") {
            issue(
                Level::Warning,
                "may need (Game Ver.) for a game opening.".into(),
            );
        }
        if lower.contains("(long)") && !lower.contains("(long ver.)") {
            issue(Level::Warning, "could use (Long Ver.).".into());
        }
        for cap in GENERIC.captures_iter(&title) {
            let Some(desc) = cap.get(1).or_else(|| cap.get(2)).map(|v| v.as_str().trim()) else {
                continue;
            };
            if desc.chars().count() > 40
                || FORMS.iter().any(|(re, _)| re.is_match(&cap[0]))
                || (desc.contains(['"', '\'', '“', '”']) && cap[0].contains(" Ver."))
            {
                continue;
            }
            let words = desc
                .split_whitespace()
                .map(|s| {
                    if s.chars().any(|c| c.is_ascii_digit()) {
                        return s.to_owned();
                    }
                    let mut chars = s.chars();
                    chars.next().map_or_else(String::new, |c| {
                        format!("{}{}", c.to_uppercase(), chars.as_str().to_lowercase())
                    })
                })
                .collect::<Vec<_>>()
                .join(" ");
            let suggested = format!("({words} Ver.)");
            if !accepted(&title, &suggested) {
                issue(Level::Warning, format!("could use {suggested}."));
            }
        }
    }
}
