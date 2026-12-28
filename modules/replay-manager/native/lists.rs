//! Lists contain only content identities. They never grant file access.
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Lists {
    #[serde(default)]
    pub favorites: BTreeSet<String>,
    #[serde(skip)]
    pub undo: Option<String>,
    #[serde(skip)]
    pub section: usize,
    pub entries: Vec<List>,
    #[serde(skip)]
    pub active: usize, // 0 is the catalog
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct List {
    pub name: String,
    pub keys: BTreeSet<String>,
}

type Outcome = Result<(), &'static str>;

impl Lists {
    pub fn current(&self) -> Option<&List> {
        self.entries.get(self.active.checked_sub(1)?)
    }

    pub fn toggle_favorite(&mut self, key: String) -> Outcome {
        if !self.favorites.remove(&key) {
            if self.total() >= 50_000 {
                return Err("Limit reached. Remove an entry first.");
            }
            self.favorites.insert(key.clone());
        }
        self.undo = Some(key);
        Ok(())
    }

    fn total(&self) -> usize {
        self.favorites.len() + self.entries.iter().map(|l| l.keys.len()).sum::<usize>()
    }

    fn validate(&self) -> Outcome {
        let mut names = BTreeSet::new();
        if self.entries.len() > 256 || self.total() > 50_000 {
            return Err("Limit reached. Use at most 256 lists and 50,000 entries.");
        }
        for list in &self.entries {
            let name = &list.name;
            if name.trim() != name
                || name.is_empty()
                || name.chars().count() > 64
                || name.chars().any(char::is_control)
            {
                return Err("Enter a list name with 1–64 characters.");
            }
            if !names.insert(name.to_lowercase()) {
                return Err("That list name is already in use.");
            }
        }
        if self
            .favorites
            .iter()
            .chain(self.entries.iter().flat_map(|l| &l.keys))
            .any(|key| {
                key.len() != 64
                    || !key
                        .bytes()
                        .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            })
        {
            return Err("Invalid recording identity in list.");
        }
        Ok(())
    }

    pub fn merge(&mut self, other: Self) -> Outcome {
        let mut updated = self.clone();
        updated.entries.extend(other.entries);
        updated.favorites.extend(other.favorites);
        updated.undo = None;
        updated.validate()?;
        *self = updated;
        Ok(())
    }

    pub fn edit(
        &mut self,
        action: &str,
        name: &str,
        destination: usize,
        keys: BTreeSet<String>,
    ) -> Outcome {
        let mut updated = self.clone();
        let name = name.trim().to_owned();
        match action {
            "create" => {
                updated.entries.push(List { name, keys });
                updated.active = updated.entries.len();
                updated.section = 0;
            }
            "add" if !keys.is_empty() => {
                updated
                    .entries
                    .get_mut(destination)
                    .ok_or("Choose a destination list.")?
                    .keys
                    .extend(keys);
            }
            _ => {
                let index = updated
                    .active
                    .checked_sub(1)
                    .ok_or("Choose a list first.")?;
                let list = updated
                    .entries
                    .get_mut(index)
                    .ok_or("List no longer available.")?;
                match action {
                    "rename" => list.name = name,
                    "remove" if !keys.is_empty() => list.keys.retain(|key| !keys.contains(key)),
                    "delete" => {
                        updated.entries.remove(index);
                        updated.active = 0;
                    }
                    _ => return Err("Select recordings first."),
                }
            }
        }
        updated.validate()?;
        *self = updated;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn favorites_round_trip_and_old_files_still_load() -> Result<(), Box<dyn std::error::Error>> {
        let mut lists: Lists = serde_json::from_str(r#"{"entries":[]}"#)?;
        let key = "a".repeat(64);
        lists.toggle_favorite(key.clone())?;
        let mut restored: Lists = serde_json::from_slice(&serde_json::to_vec(&lists)?)?;
        assert!(restored.favorites.contains(&key));
        assert!(restored.undo.is_none());
        restored.toggle_favorite(key)?;
        assert!(restored.favorites.is_empty());
        Ok(())
    }
    #[test]
    fn edits_are_atomic_and_members_are_unique() -> Outcome {
        let keys = BTreeSet::from(["a".repeat(64)]);
        let mut lists = Lists::default();
        lists.edit("create", " First ", 0, keys.clone())?;
        lists.edit("add", "", 0, keys.clone())?;
        assert_eq!(lists.entries[0].keys.len(), 1);
        lists.edit("create", "Second", 0, keys.clone())?;
        assert!(lists.edit("rename", "FIRST", 0, BTreeSet::new()).is_err());
        assert_eq!(lists.entries[1].name, "Second");
        lists.edit("rename", "Third", 0, BTreeSet::new())?;
        lists.edit("remove", "", 0, keys)?;
        assert!(lists.entries[1].keys.is_empty());
        lists.edit("delete", "", 0, BTreeSet::new())?;
        assert_eq!(lists.entries[0].keys.len(), 1);
        assert_eq!(lists.active, 0);
        Ok(())
    }

    #[test]
    fn imports_reject_paths_and_conflicts() -> Outcome {
        let mut lists = Lists::default();
        lists.edit("create", "Local", 0, BTreeSet::new())?;
        let mut other = lists.clone();
        assert!(lists.merge(other.clone()).is_err());
        other.entries[0].name = "Imported".into();
        other.entries[0].keys.insert("file.osr".into());
        assert!(lists.merge(other).is_err());
        assert_eq!(lists.entries.len(), 1);
        Ok(())
    }
}
