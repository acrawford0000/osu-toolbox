//! Optional aliases for existing indexes. Never change a source field or song key.
use crate::{Error, collections::sql};
use rusqlite::{Connection, functions::FunctionFlags};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

// Cache only pure title conversions. Cap both the key count and payload bytes.
// No paths, player identities or database handles. Convert outside the lock.
#[derive(Default)]
struct Cache {
    entries: HashMap<String, Option<String>>,
    bytes: usize,
}

static CACHE: LazyLock<Mutex<Cache>> = LazyLock::new(Mutex::default);

pub(crate) fn reading(title: &str) -> Option<String> {
    if title.len() > 384 || title.is_ascii() {
        return None;
    }
    if let Ok(cache) = CACHE.lock()
        && let Some(result) = cache.entries.get(title)
    {
        return result.clone();
    }
    let result = osu_scores::title_reading(title);
    if let Ok(mut cache) = CACHE.lock()
        && !cache.entries.contains_key(title)
    {
        let bytes = title.len() + result.as_ref().map_or(0, String::len);
        // Keep a stable working set. Evicting everything mid-scan would make
        // count and page queries on large catalogs continually displace each other.
        if cache.entries.len() < 65_536 && cache.bytes + bytes <= 4 << 20 {
            cache.bytes += bytes;
            cache.entries.insert(title.to_owned(), result.clone());
        }
    }
    result
}

pub(crate) fn compact(title: &str) -> Option<String> {
    let mut text = reading(title)?;
    text.retain(|c| !c.is_whitespace());
    Some(text.to_lowercase())
}

/// Only query the dictionary when the existing text index misses a term.
pub(crate) fn register(db: &Connection) -> Result<(), Error> {
    db.create_scalar_function(
        "title_alias",
        1,
        FunctionFlags::SQLITE_UTF8
            | FunctionFlags::SQLITE_DETERMINISTIC
            | FunctionFlags::SQLITE_DIRECTONLY,
        |ctx| {
            Ok(compact(
                ctx.get_raw(0).as_str_or_null()?.unwrap_or_default(),
            ))
        },
    )
    .map_err(sql)
}
