//! Confirmed periods only. A failed write must leave the previous file and draft intact.
use super::analysis::Period;
use std::{
    fs::{self, File},
    io::{ErrorKind, Read, Write},
    path::Path,
};

const FILE: &str = "playstyle-areas-v1.json";
const LIMIT: usize = 512 * 1024;
const INVALID: &str = "Tablet history is invalid or too large. Existing data was left untouched.";
const READ: &str = "Cannot read tablet history. Check access to the native data folder.";
const WRITE: &str = "Could not save tablet history. Check disk space and permissions, then retry.";
const CONFLICT: &str = "Tablet history changed in another window. Reload history before editing.";

pub(super) fn valid_date(v: &str) -> bool {
    chrono::NaiveDate::parse_from_str(v, "%Y-%m-%d").is_ok_and(|d| {
        d.to_string() == v && v > "1970-01-01" && d <= chrono::Utc::now().date_naive()
    })
}

fn validate(rows: &[Period]) -> Result<(), &'static str> {
    if rows.len() > 1000 {
        return Err(INVALID);
    }
    for (i, p) in rows.iter().enumerate() {
        if p.player.trim().is_empty()
            || p.player.len() > 512
            || p.setup.trim().is_empty()
            || p.setup.len() > 80
            || !p.area[..2].iter().all(|v| (1.0..=2000.).contains(v))
            || !p.area[2..4].iter().all(|v| v.abs() <= 2000.)
            || !(0.0..=360.).contains(&p.area[4].abs())
            || !valid_date(&p.start)
            || (!p.end.is_empty() && (!valid_date(&p.end) || p.end <= p.start))
            || (p.observed
                && (!p.sample || p.start != "2026-05-10" || p.area != [100., 56.25, 50., 30., 0.]))
        {
            return Err(INVALID);
        }
        let previous = rows[..i]
            .iter()
            .filter(|a| a.sample == p.sample && a.player == p.player);
        if previous.clone().count() >= 100
            || previous.into_iter().any(|a| {
                a.client == p.client
                    && (a.end.is_empty() || p.start < a.end)
                    && (p.end.is_empty() || a.start < p.end)
            })
        {
            return Err(INVALID);
        }
    }
    Ok(())
}

fn read(root: &Path) -> Result<Vec<Period>, &'static str> {
    let path = root.join(FILE);
    match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Ok(m) if m.is_file() && m.len() <= LIMIT as u64 => {}
        Ok(_) => return Err(INVALID),
        Err(_) => return Err(READ),
    }
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(|_| READ)?
        .take(LIMIT as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| READ)?;
    if bytes.len() > LIMIT {
        return Err(INVALID);
    }
    let rows: Vec<Period> = serde_json::from_slice(&bytes).map_err(|_| INVALID)?;
    validate(&rows)?;
    Ok(rows)
}

pub(super) fn load() -> Result<Vec<Period>, &'static str> {
    read(&crate::data_root().ok_or(READ)?)
}

pub(super) fn save(previous: &[Period], next: &[Period]) -> Result<(), &'static str> {
    persist(&crate::data_root().ok_or(WRITE)?, previous, next)
}

fn persist(root: &Path, previous: &[Period], next: &[Period]) -> Result<(), &'static str> {
    validate(next)?;
    let bytes = serde_json::to_vec(next).map_err(|_| WRITE)?;
    if bytes.len() > LIMIT {
        return Err(INVALID);
    }
    fs::create_dir_all(root).map_err(|_| WRITE)?;
    let lock_path = root.join("playstyle-areas-v1.lock");
    if fs::symlink_metadata(&lock_path).is_ok_and(|m| !m.is_file()) {
        return Err(WRITE);
    }
    let lock = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(lock_path)
        .map_err(|_| WRITE)?;
    lock.try_lock()
        .map_err(|_| "Another window is saving tablet history. Retry in a moment.")?;
    if read(root)? != previous {
        return Err(CONFLICT);
    }
    let mut file = tempfile::NamedTempFile::new_in(root).map_err(|_| WRITE)?;
    file.write_all(&bytes).map_err(|_| WRITE)?;
    file.as_file().sync_all().map_err(|_| WRITE)?;
    file.persist(root.join(FILE)).map_err(|_| WRITE)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_overlaps_stale_writes_and_malformed_history()
    -> Result<(), Box<dyn std::error::Error>> {
        let root = tempfile::tempdir()?;
        let area = Period {
            player: "Nova".into(),
            setup: "Display".into(),
            sample: true,
            client: false,
            observed: false,
            area: [100., 50., 0., 0., 0.],
            start: "2024-01-01".into(),
            end: String::new(),
        };
        let saved = [area.clone()];
        persist(root.path(), &[], &saved)?;
        assert_eq!(persist(root.path(), &[], &[]), Err(CONFLICT));
        assert_eq!(
            persist(root.path(), &saved, &[area.clone(), area]),
            Err(INVALID)
        );
        assert_eq!(read(root.path())?, saved);
        fs::write(root.path().join(FILE), b"broken")?;
        assert_eq!(persist(root.path(), &saved, &[]), Err(INVALID));
        assert_eq!(fs::read(root.path().join(FILE))?, b"broken");
        Ok(())
    }
}
