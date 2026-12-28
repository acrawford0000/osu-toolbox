use std::collections::VecDeque;

#[derive(Debug)]
enum Undo {
    Remove(usize),
    Insert(usize, String),
    Move(usize, usize),
    Replace(usize, String),
}

#[derive(Default)]
pub(super) struct Draft {
    pub name: String,
    pub entries: Vec<String>,
    pub selected: Option<usize>,
    undo: VecDeque<Undo>,
    edits: usize,
}

impl Draft {
    pub fn new(name: String, entries: Vec<String>) -> Self {
        Self {
            name,
            entries,
            ..Self::default()
        }
    }

    pub fn edits(&self) -> usize {
        self.edits
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn recent_changes(&self) -> Vec<String> {
        self.undo
            .iter()
            .rev()
            .take(20)
            .map(|edit| match edit {
                Undo::Remove(i) => format!("+   Added at position {}", i + 1),
                Undo::Insert(i, hash) => format!(
                    "−   Removed #{} · {}…",
                    i + 1,
                    hash.chars().take(8).collect::<String>()
                ),
                Undo::Move(from, to) => format!("↕   Moved entry {} → {}", from + 1, to + 1),
                Undo::Replace(i, hash) => format!(
                    "↻   Replaced #{} · {}…",
                    i + 1,
                    hash.chars().take(8).collect::<String>()
                ),
            })
            .collect()
    }

    pub fn edit(&mut self, command: &str, input: &str) -> Result<(), &'static str> {
        let index = self
            .selected
            .filter(|&i| i < self.entries.len())
            .ok_or("Select an entry first.");
        let hash = || {
            let h = input.trim();
            if h.len() != 32 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err("Enter a 32-digit hexadecimal MD5.");
            }
            Ok(h.to_ascii_lowercase())
        };
        let inverse = match command {
            "add" => {
                if self.entries.len() >= 100_000 {
                    return Err("A copy can hold 100,000 entries.");
                }
                let i = self.entries.len();
                self.entries.push(hash()?);
                self.selected = Some(i);
                Undo::Remove(i)
            }
            "remove" => {
                let i = index?;
                self.selected = None;
                Undo::Insert(i, self.entries.remove(i))
            }
            "replace" => {
                let i = index?;
                let value = hash()?;
                if self.entries[i] == value {
                    return Err("Choose a different revision.");
                }
                Undo::Replace(i, std::mem::replace(&mut self.entries[i], value))
            }
            "up" | "down" | "move" => {
                let i = index?;
                let j = if command == "move" {
                    input
                        .trim()
                        .parse::<usize>()
                        .ok()
                        .and_then(|n| n.checked_sub(1))
                } else {
                    i.checked_add_signed(if command == "up" { -1 } else { 1 })
                }
                .filter(|&n| n < self.entries.len() && n != i)
                .ok_or("Choose another position within this collection.")?;
                let entry = self.entries.remove(i);
                self.entries.insert(j, entry);
                self.selected = Some(j);
                Undo::Move(i, j)
            }
            "undo" => {
                self.selected = match self.undo.pop_back().ok_or("No edits to undo.")? {
                    Undo::Remove(i) => {
                        self.entries.remove(i);
                        None
                    }
                    Undo::Insert(i, h) => {
                        self.entries.insert(i, h);
                        Some(i)
                    }
                    Undo::Move(i, j) => {
                        let entry = self.entries.remove(j);
                        self.entries.insert(i, entry);
                        Some(i)
                    }
                    Undo::Replace(i, h) => {
                        self.entries[i] = h;
                        Some(i)
                    }
                };
                self.edits -= 1;
                return Ok(());
            }
            _ => return Err("Unknown edit."),
        };
        if self.undo.len() == 1000 {
            self.undo.pop_front();
        }
        self.undo.push_back(inverse);
        self.edits += 1;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_target_one_occurrence() -> Result<(), &'static str> {
        let a = "a".repeat(32);
        let b = "b".repeat(32);
        let mut d = Draft::new("Test".into(), vec![a.clone(), a.clone()]);
        d.selected = Some(1);
        d.edit("replace", &b)?;
        assert_eq!(d.entries, [a.clone(), b.clone()]);
        d.edit("up", "")?;
        assert_eq!(d.entries, [b.clone(), a.clone()]);
        d.edit("remove", "")?;
        d.edit("add", &b)?;
        assert_eq!(d.entries, [a.clone(), b]);
        for _ in 0..4 {
            d.edit("undo", "")?;
        }
        assert_eq!(d.entries, [a.clone(), a]);
        assert_eq!(d.edits(), 0);
        assert!(d.recent_changes().is_empty());
        assert!(!d.can_undo());
        Ok(())
    }

    #[test]
    fn move_preserves_intervening_order_and_undo() -> Result<(), &'static str> {
        let original: Vec<_> = ["a", "b", "a", "d"].iter().map(|s| s.repeat(32)).collect();
        let mut draft = Draft::new("Test".into(), original.clone());
        draft.selected = Some(0);
        assert!(draft.edit("move", "5").is_err());
        draft.edit("move", "4")?;
        assert_eq!(
            draft.entries,
            [
                "b".repeat(32),
                "a".repeat(32),
                "d".repeat(32),
                "a".repeat(32)
            ]
        );
        draft.edit("undo", "")?;
        assert_eq!(draft.entries, original);
        assert_eq!(draft.selected, Some(0));
        Ok(())
    }

    #[test]
    fn bounded_undo_retains_dirty_state() -> Result<(), &'static str> {
        let mut d = Draft::default();
        let hash = "B".repeat(32);
        for _ in 0..1001 {
            d.edit("add", &hash)?;
        }
        assert_eq!(d.recent_changes().len(), 20);
        while d.can_undo() {
            d.edit("undo", "")?;
        }
        assert_eq!(d.entries, ["b".repeat(32)]);
        assert_eq!(d.edits(), 1);
        Ok(())
    }

    #[test]
    fn invalid_edits_leave_draft_untouched() {
        let mut d = Draft::new("Offline".into(), vec!["a".repeat(32)]);
        d.selected = Some(0);
        for cmd in ["up", "down", "replace", "add", "undo"] {
            assert!(d.edit(cmd, "oops").is_err());
        }
        assert_eq!(d.name, "Offline");
        assert_eq!(d.entries, ["a".repeat(32)]);
        assert_eq!(d.edits(), 0);
    }
}
