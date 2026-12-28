//! Edit only explicit HUD lists. Preserve unknown fields, siblings and other rulesets.
use super::{Draft, Files, Rc, Result};
use serde_json::{Value, json};

const HUD: &str = "MainHUDComponents.json";
const INVALID: &str = "Check MainHUDComponents.json before editing layers.";
const LIMIT: &str = "HUD editing supports 1 MiB, 2,048 layers and 24 nested levels.";

pub(super) struct Row {
    pub label: String,
    path: String,
    index: usize,
    count: usize,
    depth: usize,
}

fn filename(files: &Files) -> String {
    files
        .keys()
        .find(|name| name.eq_ignore_ascii_case(HUD))
        .cloned()
        .unwrap_or_else(|| HUD.into())
}

fn read(files: &Files) -> Result<Value> {
    let Some(bytes) = files.get(&filename(files)) else {
        return Ok(json!({"Version":1,"DrawableInfo":{}}));
    };
    if bytes.len() > 1 << 20 {
        return Err(LIMIT);
    }
    let root: Value = serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes))
        .map_err(|_| INVALID)?;
    if root.is_array() || root["DrawableInfo"].is_object() {
        Ok(root)
    } else {
        Err(INVALID)
    }
}

fn collect(list: &Value, path: &str, scope: &str, depth: usize, rows: &mut Vec<Row>) -> Result<()> {
    let entries = list.as_array().ok_or(INVALID)?;
    for (index, node) in entries.iter().enumerate() {
        if rows.len() >= 2048 || depth > 24 {
            return Err(LIMIT);
        }
        let kind = node["Type"].as_str().ok_or(INVALID)?;
        let title = kind
            .split(',')
            .next()
            .unwrap_or(kind)
            .rsplit('.')
            .next()
            .unwrap_or(kind);
        rows.push(Row {
            label: format!(
                "{scope}  {}{}",
                "› ".repeat(depth),
                title.chars().take(80).collect::<String>()
            ),
            path: path.into(),
            index,
            count: entries.len(),
            depth,
        });
        if !node["Children"].is_null() {
            collect(
                &node["Children"],
                &format!("{path}/{index}/Children"),
                scope,
                depth + 1,
                rows,
            )?;
        }
    }
    Ok(())
}

fn rows(root: &Value) -> Result<Vec<Row>> {
    let mut result = Vec::new();
    if root.is_array() {
        collect(root, "", "global", 0, &mut result)?;
    } else {
        for scope in ["global", "osu", "taiko", "fruits", "mania"] {
            if let Some(list) = root["DrawableInfo"].get(scope) {
                collect(
                    list,
                    &format!("/DrawableInfo/{scope}"),
                    scope,
                    0,
                    &mut result,
                )?;
            }
        }
    }
    Ok(result)
}

const LOCKED: &str = "Unlock the related layer before changing this group.";
const NUMERIC: &str = "Enter a finite number within the displayed range.";

pub(super) fn hud_changed(old: &Files, new: &Files) -> bool {
    old.get(&filename(old)) != new.get(&filename(new))
}

pub(super) struct Info {
    pub labels: Vec<String>,
    pub properties: Vec<String>,
    pub locked: Vec<bool>,
    pub protected: Vec<bool>,
}

// A lock protects both the subtree and the groups containing it.
fn protection(rows: &[Row], locks: &[usize]) -> Vec<bool> {
    let mut locked = vec![false; rows.len()];
    for &i in locks {
        if let Some(slot) = locked.get_mut(i) {
            *slot = true;
        }
    }
    let mut protected = locked.clone();
    let mut parents: Vec<usize> = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        parents.truncate(row.depth);
        if locked[i] {
            for &parent in &parents {
                protected[parent] = true;
            }
        } else if parents.iter().any(|&parent| locked[parent]) {
            protected[i] = true;
        }
        parents.push(i);
    }
    protected
}

const FIELDS: [(&str, &str, &str, f64); 5] = [
    ("Position", "X", "x", 4096.),
    ("Position", "Y", "y", 4096.),
    ("Scale", "X", "x", 100.),
    ("Scale", "Y", "y", 100.),
    ("Rotation", "", "", 360.),
];

pub(super) fn describe(d: &Draft) -> Result<Info> {
    let root = read(&d.files)?;
    let all = rows(&root)?;
    let mut info = Info {
        labels: Vec::new(),
        properties: Vec::new(),
        locked: Vec::new(),
        protected: protection(&all, &d.locks),
    };
    for (i, row) in all.into_iter().enumerate() {
        let node = &root.pointer(&row.path).ok_or(INVALID)?[row.index];
        for (field, upper, lower, _) in FIELDS {
            let v = &node[field];
            let value = if upper.is_empty() {
                Some(v)
            } else {
                v.get(upper).or_else(|| v.get(lower))
            };
            info.properties.push(
                value
                    .and_then(Value::as_f64)
                    .unwrap_or(if field == "Scale" { 1. } else { 0. })
                    .to_string(),
            );
        }
        let locked = d.locks.contains(&i);
        info.locked.push(locked);
        info.labels.push(if locked {
            format!("{} · Locked", row.label)
        } else {
            row.label
        });
    }
    Ok(info)
}

fn set_property(node: &mut Value, index: usize, value: f64) -> Result<()> {
    let &(field, upper, lower, limit) = FIELDS.get(index).ok_or(INVALID)?;
    if !value.is_finite() || value.abs() > limit {
        return Err(NUMERIC);
    }
    if upper.is_empty() {
        node[field] = json!(value);
    } else {
        let vector = &mut node[field];
        if !vector.is_object() && !vector.is_null() {
            return Err(INVALID);
        }
        let key = if vector.get(lower).is_some() && vector.get(upper).is_none() {
            lower
        } else {
            upper
        };
        vector[key] = json!(value);
    }
    Ok(())
}

pub(super) fn edit(
    d: &mut Draft,
    action: &str,
    arg: &str,
    clipboard: &mut Option<Rc<[u8]>>,
) -> Result<usize> {
    if !d.lazer {
        return Err("Choose a lazer working copy.");
    }
    let key = filename(&d.files);
    let mut root = read(&d.files)?;
    let mut selection = 0;
    let mut next = d.files.clone();
    let mut locks = d.locks.clone();
    match action {
        "Copy layout" => {
            rows(&root)?;
            *clipboard = Some(d.files.get(&key).ok_or("Add a layer first.")?.clone());
            return Ok(0);
        }
        "Paste layout" if !locks.is_empty() => return Err(LOCKED),
        "Paste layout" => {
            next.insert(
                key.clone(),
                clipboard.clone().ok_or("Copy a layout first.")?,
            );
            rows(&read(&next)?)?;
        }
        _ => {
            let all = rows(&root)?;
            let address = if action == "Add score" {
                let path = if root.is_array() {
                    ""
                } else {
                    if root["DrawableInfo"].get("global").is_none() {
                        root["DrawableInfo"]["global"] = json!([]);
                    }
                    "/DrawableInfo/global"
                };
                let list = root
                    .pointer_mut(path)
                    .and_then(Value::as_array_mut)
                    .ok_or(INVALID)?;
                list.push(
                    json!({"Type":"osu.Game.Screens.Play.HUD.DefaultScoreCounter, osu.Game",
                    "Position":{"X":0,"Y":30},"Anchor":17,"Origin":17,"Scale":{"X":1,"Y":1},
                    "Rotation":0,"UsesFixedAnchor":true,"Settings":{},"Children":[]}),
                );
                (path.to_owned(), list.len() - 1)
            } else {
                let mut args = arg.splitn(3, ',');
                let index = args
                    .next()
                    .and_then(|v| v.parse::<usize>().ok())
                    .ok_or(INVALID)?;
                let row = all.get(index).ok_or("Select a layer.")?;
                let protected = protection(&all, &locks);
                if action == "Toggle lock" {
                    if let Some(pos) = d.locks.iter().position(|&i| i == index) {
                        d.locks.remove(pos);
                    } else if protected[index] {
                        return Err(LOCKED);
                    } else {
                        d.locks.push(index);
                    }
                    return Ok(index);
                }
                if protected[index] {
                    return Err(LOCKED);
                }
                if matches!(action, "Move up" | "Move down") {
                    let neighbor = if action == "Move up" {
                        row.index.checked_sub(1)
                    } else {
                        Some(row.index + 1)
                    };
                    if all.iter().enumerate().any(|(j, r)| {
                        r.path == row.path && Some(r.index) == neighbor && protected[j]
                    }) {
                        return Err(LOCKED);
                    }
                }
                let list = root
                    .pointer_mut(&row.path)
                    .and_then(Value::as_array_mut)
                    .ok_or(INVALID)?;
                let i = row.index;
                let to = match action {
                    "Move up" if i > 0 => {
                        list.swap(i, i - 1);
                        i - 1
                    }
                    "Move down" if i + 1 < row.count => {
                        list.swap(i, i + 1);
                        i + 1
                    }
                    "Duplicate layer" => {
                        list.insert(i + 1, list[i].clone());
                        i + 1
                    }
                    "Remove layer" => {
                        list.remove(i);
                        i.min(list.len().saturating_sub(1))
                    }
                    "Set property" => {
                        let field = args.next().and_then(|n| n.parse().ok()).ok_or(INVALID)?;
                        let value = args
                            .next()
                            .and_then(|n| n.trim().parse().ok())
                            .ok_or(NUMERIC)?;
                        set_property(&mut list[i], field, value)?;
                        i
                    }
                    "Center layer" | "Align left" | "Align right" | "Align top"
                    | "Align bottom" => {
                        let anchor = match action {
                            "Align left" => 10,
                            "Align right" => 34,
                            "Align top" => 17,
                            "Align bottom" => 20,
                            _ => 18,
                        };
                        list[i]["Anchor"] = json!(anchor);
                        list[i]["Origin"] = json!(anchor);
                        set_property(&mut list[i], 0, 0.)?;
                        set_property(&mut list[i], 1, 0.)?;
                        i
                    }
                    _ => return Err("Cannot move past the end of this layer list."),
                };
                (row.path.clone(), to)
            };
            let after = rows(&root)?;
            selection = after
                .iter()
                .position(|r| r.path == address.0 && r.index == address.1)
                .unwrap_or_default();
            // An inserted or deleted subtree shifts later rows, including other rulesets.
            if after.len() != all.len() {
                let start = if after.len() > all.len() {
                    selection
                } else {
                    arg.parse::<usize>().map_err(|_| INVALID)?
                };
                for lock in &mut locks {
                    if *lock >= start {
                        *lock = (*lock + after.len())
                            .checked_sub(all.len())
                            .ok_or(INVALID)?;
                    }
                }
            }
            let bytes = serde_json::to_vec_pretty(&root).map_err(|_| INVALID)?;
            if bytes.len() > 1 << 20 {
                return Err(LIMIT);
            }
            next.insert(key.clone(), bytes.into());
        }
    }
    d.edit_with_locks(next, locks)?;
    d.selected = key;
    Ok(selection)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Draft {
        let mut d = Draft {
            lazer: true,
            ..Draft::default()
        };
        d.files.insert(HUD.into(), Rc::from(br#"{"Version":1,"DrawableInfo":{"global":[{"Type":"Group","Children":[{"Type":"A"},{"Type":"B","Extra":7}]}],"mania":[{"Type":"C"}]}}"#.as_slice()));
        d
    }

    #[test]
    fn nested_moves_stay_in_parent_and_preserve_unknown_fields() -> Result<()> {
        let mut d = sample();
        assert!(edit(&mut d, "Move up", "1", &mut None).is_err());
        assert!(d.undo.is_empty());
        assert_eq!(edit(&mut d, "Move down", "1", &mut None)?, 2);
        let value = read(&d.files)?;
        assert_eq!(
            value["DrawableInfo"]["global"][0]["Children"][0]["Extra"],
            7
        );
        assert_eq!(value["DrawableInfo"]["mania"][0]["Type"], "C");
        assert_eq!(edit(&mut d, "Duplicate layer", "0", &mut None)?, 3);
        assert_eq!(describe(&d)?.labels.len(), 7);
        edit(&mut d, "Remove layer", "0", &mut None)?;
        assert_eq!(describe(&d)?.labels.len(), 4);
        Ok(())
    }

    #[test]
    fn locks_follow_nested_edits_and_protect_groups_and_neighbors() -> Result<()> {
        let mut d = sample();
        edit(&mut d, "Toggle lock", "2", &mut None)?;
        assert_eq!(describe(&d)?.protected, [true, false, true, false]);
        for (action, index) in [
            ("Move down", "1"),
            ("Remove layer", "0"),
            ("Center layer", "2"),
            ("Duplicate layer", "0"),
            ("Toggle lock", "0"),
        ] {
            assert_eq!(edit(&mut d, action, index, &mut None), Err(LOCKED));
        }
        assert!(d.undo.is_empty());
        assert_eq!(
            d.edit(Files::new()),
            Err("Unlock HUD layers before replacing the layout.")
        );
        edit(&mut d, "Duplicate layer", "1", &mut None)?;
        assert_eq!(d.locks, [3]);
        let previous = d.undo.pop().expect("undo revision");
        let redo = d.replace_revision(previous);
        assert_eq!(d.locks, [2]);
        d.replace_revision(redo);
        edit(&mut d, "Remove layer", "1", &mut None)?;
        assert_eq!(d.locks, [2]);
        edit(&mut d, "Toggle lock", "2", &mut None)?;
        edit(&mut d, "Toggle lock", "0", &mut None)?;
        assert_eq!(describe(&d)?.protected, [true, true, true, false]);
        Ok(())
    }

    #[test]
    fn alignment_preserves_vector_casing_and_property_edits_validate_before_commit() -> Result<()> {
        let mut d = sample();
        d.files.insert(
            HUD.into(),
            Rc::from(br#"[{"Type":"Counter","Position":{"x":42,"y":2,"Extra":7}}]"#.as_slice()),
        );
        for (action, anchor) in [
            ("Align left", 10),
            ("Align right", 34),
            ("Align top", 17),
            ("Align bottom", 20),
            ("Center layer", 18),
        ] {
            edit(&mut d, action, "0", &mut None)?;
            let root = read(&d.files)?;
            assert_eq!(root[0]["Anchor"], anchor);
            assert_eq!(root[0]["Origin"], anchor);
            assert_eq!(root[0]["Position"], json!({"x":0.0,"y":0.0,"Extra":7}));
        }
        edit(&mut d, "Set property", "0,0,-2.5", &mut None)?;
        assert_eq!(describe(&d)?.properties, ["-2.5", "0", "1", "1", "0"]);
        let before = d.undo.len();
        for value in ["0,0,4097", "0,2,101", "0,4,361", "0,1,NaN", "0,3,inf"] {
            assert_eq!(edit(&mut d, "Set property", value, &mut None), Err(NUMERIC));
        }
        assert_eq!(d.undo.len(), before);
        Ok(())
    }

    #[test]
    fn paste_is_one_undoable_edit_and_keeps_destination_assets() -> Result<()> {
        let mut slot = None;
        edit(&mut sample(), "Copy layout", "", &mut slot)?;
        let mut d = Draft {
            lazer: true,
            ..Draft::default()
        };
        d.files
            .insert("skin.ini".into(), Rc::from(b"[General]".as_slice()));
        edit(&mut d, "Paste layout", "", &mut slot)?;
        assert_eq!(describe(&d)?.labels.len(), 4);
        assert_eq!(d.undo.len(), 1);
        assert!(d.files.contains_key("skin.ini"));
        Ok(())
    }
}
