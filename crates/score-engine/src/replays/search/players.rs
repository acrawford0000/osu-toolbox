//! Player names come from the same pinned snapshots as the recording picker.
use super::{Connection, Error, HISTORY_CLIENT, Profile, loose, sql};
use std::collections::BTreeSet;

const MAX_CHOICES: usize = 8192;

pub(super) fn selectable(name: &str) -> bool {
    name.len() <= 256 && !name.trim().is_empty() && !name.contains(char::is_control)
}

// Cache separately from the sorted results. Typing or paging should never
// require another scan of the history just to populate the same menu.
pub(crate) struct PlayerCache {
    revision: i64,
    exports: u32,
    kind: Option<String>,
    origin: Option<String>,
    names: Vec<String>,
}

impl Profile {
    pub(super) fn player_choices(
        &self,
        db: &Connection,
        revision: Option<i64>,
        exports: &loose::ExportSnapshot,
        kind: Option<&str>,
        origin: Option<&str>,
    ) -> Result<Vec<String>, Error> {
        if let Some(cache) = self
            .replay_players
            .lock()
            .map_err(|_| Error::Busy)?
            .as_ref()
            && Some(cache.revision) == revision
            && cache.exports == exports.revision
            && cache.kind.as_deref() == kind
            && cache.origin.as_deref() == origin
        {
            return Ok(cache.names.clone());
        }

        let mut names = BTreeSet::new();
        if origin != Some("exports") {
            let mut scores = db
                .prepare(&format!(
                    "SELECT DISTINCT json_extract(s.data,'$.player') AS name
                     FROM scores s WHERE {HISTORY_CLIENT} ORDER BY name"
                ))
                .map_err(sql)?;
            let mut rows = scores.query([kind]).map_err(sql)?;
            while let Some(row) = rows.next().map_err(sql)? {
                if let Ok(name) = row.get_ref(0).map_err(sql)?.as_str()
                    && selectable(name)
                {
                    names.insert(name.to_owned());
                    if names.len() == MAX_CHOICES {
                        break;
                    }
                }
            }
        }
        for export in &*exports.rows {
            if names.len() == MAX_CHOICES {
                break;
            }
            let play = &export.attempt;
            if kind.is_none_or(|client| client == play.source)
                && !names.contains(&play.player)
                && selectable(&play.player)
            {
                names.insert(play.player.clone());
            }
        }
        let names: Vec<_> = names.into_iter().collect();
        if let Some(revision) = revision {
            *self.replay_players.lock().map_err(|_| Error::Busy)? = Some(PlayerCache {
                revision,
                exports: exports.revision,
                kind: kind.map(str::to_owned),
                origin: origin.map(str::to_owned),
                names: names.clone(),
            });
        }
        Ok(names)
    }
}
