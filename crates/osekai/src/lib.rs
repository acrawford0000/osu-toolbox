//! Anonymous catalog reads and validated public medal art. No player credentials.
mod artwork;
mod solution;
pub use artwork::Picture;

use reqwest::{Client, redirect::Policy};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const URL: &str = "https://inex.osekai.net/api/medals/get_all";

/// Maximum bytes for both a download and a saved catalog.
pub const LIMIT: usize = 2 * 1024 * 1024;
const INVALID: &str = "The medal catalog is incomplete or invalid. Try downloading it again.";
const NETWORK: &str = "Could not reach Osekai Inex. Check your connection and retry.";

type Reply<T> = Result<T, &'static str>;

#[derive(Deserialize)]
struct Response {
    success: bool,
    content: Vec<Entry>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Entry {
    #[serde(rename = "Medal_ID")]
    id: u32,
    name: String,
    grouping: String,
    description: String,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    gamemode: Option<String>,
    #[serde(default)]
    solution: serde_json::Value,
    #[serde(default, rename = "Is_Solution_Found")]
    found: serde_json::Value,
    // A bad optional picture must not discard the public hint.
    #[serde(default)]
    link: serde_json::Value,
}

#[derive(Serialize, Deserialize)]
struct Medal {
    id: u32,
    name: String,
    category: String,
    description: String,
    mode: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    picture: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "solution::cached"
    )]
    solution: Option<String>,
}

/// Validated public fields, shared between hosts for the current OS user.
#[derive(Serialize, Deserialize)]
pub struct Catalog {
    updated: u64,
    medals: Vec<Medal>,
}

fn validate(catalog: &Catalog) -> Reply<HashSet<u32>> {
    // The verified December 2026 feed contained 353 entries. Fail closed on truncation.
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| INVALID)?
        .as_secs();
    if catalog.updated == 0
        || catalog.updated > now.saturating_add(300)
        || !(353..=4096).contains(&catalog.medals.len())
    {
        return Err(INVALID);
    }
    let mut ids = HashSet::new();
    for medal in &catalog.medals {
        if medal.id == 0
            || !ids.insert(medal.id)
            || !matches!(
                medal.mode.as_str(),
                "osu!" | "osu!mania" | "osu!taiko" | "osu!catch" | "Any"
            )
            || [
                (&medal.name, 256),
                (&medal.description, 2048),
                (&medal.category, 128),
            ]
            .into_iter()
            .any(|(text, max)| {
                text.trim().is_empty() || text.len() > max || text.chars().any(char::is_control)
            })
        {
            return Err(INVALID);
        }
    }
    Ok(ids)
}

impl Catalog {
    /// Read and validate a local snapshot.
    ///
    /// # Errors
    /// Rejects malformed, oversized or incomplete catalogs.
    pub fn decode(bytes: &[u8]) -> Reply<Self> {
        if bytes.len() > LIMIT {
            return Err(INVALID);
        }
        let mut catalog: Self = serde_json::from_slice(bytes).map_err(|_| INVALID)?;
        for medal in &mut catalog.medals {
            medal.picture = medal.picture.take().filter(|name| artwork::valid(name));
        }
        validate(&catalog)?;
        Ok(catalog)
    }

    /// Validate a complete replacement against the last known IDs.
    ///
    /// # Errors
    /// Rejects invalid hints, duplicate IDs, removals and malformed responses.
    pub fn replacement(bytes: &[u8], updated: u64, previous: Option<&Self>) -> Reply<Self> {
        if bytes.len() > LIMIT {
            return Err(INVALID);
        }
        let response: Response = serde_json::from_slice(bytes).map_err(|_| INVALID)?;
        if !response.success || !(353..=4096).contains(&response.content.len()) {
            return Err(INVALID);
        }
        let medals = response
            .content
            .into_iter()
            .map(|entry| {
                let mode = match entry.gamemode.as_deref() {
                    None => "Any",
                    Some("osu") => "osu!",
                    Some("taiko") => "osu!taiko",
                    Some("catch") => "osu!catch",
                    Some("mania") => "osu!mania",
                    Some(_) => return Err(INVALID),
                };
                Ok(Medal {
                    id: entry.id,
                    name: entry.name,
                    description: entry.description,
                    category: entry.grouping,
                    solution: entry
                        .solution
                        .as_str()
                        .and_then(|text| solution::plain(text, entry.found.as_u64() == Some(1))),
                    mode: mode.into(),
                    picture: entry
                        .link
                        .as_str()
                        .filter(|name| artwork::valid(name))
                        .map(str::to_owned),
                })
            })
            .collect::<Reply<Vec<_>>>()?;
        let mut catalog = Catalog { updated, medals };
        if let Some(old) = previous {
            let saved: std::collections::HashMap<_, _> =
                old.medals.iter().map(|m| (m.id, m)).collect();
            for entry in &mut catalog.medals {
                if let Some(prior) = saved.get(&entry.id) {
                    if entry.picture.is_none() {
                        entry.picture.clone_from(&prior.picture);
                    }
                    if entry.solution.is_none() {
                        entry.solution.clone_from(&prior.solution);
                    }
                }
            }
        }
        let ids = validate(&catalog)?;

        if previous.is_some_and(|old| old.medals.iter().any(|m| !ids.contains(&m.id))) {
            return Err(INVALID);
        }
        Ok(catalog)
    }
}

/// Fetch public medal metadata without player or credential inputs.
///
/// # Errors
/// Returns a safe error on timeout, redirect, unexpected status or oversized response.
pub async fn download() -> Reply<Vec<u8>> {
    let mut response = Client::builder()
        .https_only(true)
        .redirect(Policy::none())
        .timeout(Duration::from_secs(20))
        .user_agent("osu-toolbox-medal-browser/0.1")
        .build()
        .map_err(|_| NETWORK)?
        .post(URL)
        .send()
        .await
        .map_err(|_| NETWORK)?;
    if response.status() == 429 {
        return Err("Osekai is rate limiting requests. Try again later.");
    }
    if response.status() != 200 {
        return Err(NETWORK);
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| NETWORK)? {
        if chunk.len() > LIMIT - bytes.len() {
            return Err(INVALID);
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

#[test]
fn refresh_merges_optional_fields_by_id_and_admits_new_medals()
-> Result<(), Box<dyn std::error::Error>> {
    use serde_json::json;
    let feed = |count: u32| {
        (1..=count)
            .map(|id| {
                json!({
                    "Medal_ID": id, "Name": format!("Medal {id}"), "Grouping": "Skill",
                    "Description": "Hint", "Gamemode": "osu", "Link": format!("art-{id}.png"),
                    "Solution": format!("Solve {id}"), "Is_Solution_Found": 1
                })
            })
            .collect::<Vec<_>>()
    };
    let encode = |content| serde_json::to_vec(&json!({"success":true, "content":content}));
    let old = Catalog::replacement(&encode(feed(353))?, 1, None)?;
    let mut rows = feed(354);
    rows[0]["Link"] = json!("replacement.png");
    rows[0]["Solution"] = json!(false);
    rows[1]["Link"] = json!(null);
    rows[1]["Solution"] = json!("Updated");
    rows.reverse();
    let updated = Catalog::replacement(&encode(rows)?, 2, Some(&old))?;
    let saved = Catalog::decode(&serde_json::to_vec(&updated)?)?;
    for (id, picture, solution) in [
        (1, "replacement.png", "Solve 1"),
        (2, "art-2.png", "Updated"),
        (354, "art-354.png", "Solve 354"),
    ] {
        let medal = saved.medals.iter().find(|m| m.id == id).ok_or("missing")?;
        assert_eq!(medal.picture.as_deref(), Some(picture));
        assert_eq!(medal.solution.as_deref(), Some(solution));
    }
    Ok(())
}
