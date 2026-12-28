//! Read a single explicitly selected osu!track history, without a network client.
use chart_data::Snapshot;
use std::{fs::File, io::Read, path::Path};

// The adapter exposes only HTTP operations. Reuse its exact wire decoder,
// including checked score parsing, without constructing a TrackClient.
#[path = "../../../crates/osu-track/src/history.rs"]
mod wire;

enum Error {
    Response,
}

fn check_depth(bytes: &[u8]) -> Result<(), Error> {
    let mut depth = 0usize;
    let mut quoted = false;
    let mut iter = bytes.iter();
    while let Some(&byte) = iter.next() {
        match byte {
            b'"' => quoted = !quoted,
            b'\\' if quoted => {
                iter.next();
            }
            b'[' | b'{' if !quoted => {
                depth += 1;
                if depth > 64 {
                    return Err(Error::Response);
                }
            }
            b']' | b'}' if !quoted => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    Ok(())
}

const MAX_BYTES: u64 = 4 * 1024 * 1024;
pub(super) fn load(path: &Path) -> Result<Vec<Snapshot>, &'static str> {
    let failure = "Cannot read this file. Choose a local JSON file.";
    let meta = path.symlink_metadata().map_err(|_| failure)?;
    if !meta.is_file()
        || !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("json"))
    {
        return Err(failure);
    }
    let file = File::open(path).map_err(|_| failure)?;
    if !file.metadata().map_err(|_| failure)?.is_file() {
        return Err(failure);
    }
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| failure)?;
    decode(&bytes)
}

fn decode(bytes: &[u8]) -> Result<Vec<Snapshot>, &'static str> {
    if bytes.len() as u64 > MAX_BYTES {
        return Err("Choose a JSON file up to 4 MiB.");
    }
    let rows = wire::decode(bytes.strip_prefix(&[239, 187, 191]).unwrap_or(bytes))
        .map_err(|_| "Expected an osu!track JSON array with dated observations.")?;
    if rows.is_empty() {
        return Err("No saved history in this file.");
    }
    if rows.len() > 10000 {
        return Err("Choose up to 10,000 observations per history.");
    }
    for row in &rows {
        if [row.level, row.pp_raw]
            .into_iter()
            .flatten()
            .any(|n| n > 1e20)
        {
            return Err("A metric is outside the supported range.");
        }
    }
    if rows.iter().all(|r| {
        *r == Snapshot {
            timestamp: r.timestamp,
            ..Snapshot::default()
        }
    }) {
        return Err("No usable metric values in this history.");
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_history() {
        let data=br#"[{"timestamp":"2026-01-11","total_score":"9007199254740993"},{"timestamp":"2020-02-29","count_rank_ss":0}]"#;
        let rows = decode(data).expect("valid history");
        assert_eq!(rows[0].count_rank_ss, Some(0));
        assert_eq!(rows[1].total_score, Some(9007199254740993));
        for bytes in [
            "[]",
            "null",
            "[{",
            "[{}]",
            r#"[{"timestamp":"2024-04-01"}]"#,
        ] {
            assert!(decode(bytes.as_bytes()).is_err());
        }
        assert!(decode(&vec![0; MAX_BYTES as usize + 1]).is_err());
    }
}
