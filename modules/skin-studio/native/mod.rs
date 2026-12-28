//! Native Skin Studio session, shared by the two desktop hosts.
mod files;
mod inspect;
mod layers;
mod mods;
mod storage;
use crate::{SkinStudioState as State, Toolbox};
use files::{Files, Result};
use slint::{ComponentHandle, Image, ModelRc, Rgba8Pixel, SharedPixelBuffer, SharedString};
use std::{
    path::{Path, PathBuf},
    rc::Rc,
    sync::mpsc,
};

#[derive(Default)]
struct Draft {
    record: storage::Record,
    name: String,
    files: Files,
    selected: String,
    locks: Vec<usize>,
    undo: Vec<Revision>,
    redo: Vec<Revision>,
    favorite: bool,
    lazer: bool,
}

struct Revision {
    files: Files,
    locks: Vec<usize>,
}

impl Draft {
    fn replace_revision(&mut self, next: Revision) -> Revision {
        self.record.dirty = true;
        Revision {
            files: std::mem::replace(&mut self.files, next.files),
            locks: std::mem::replace(&mut self.locks, next.locks),
        }
    }
    fn edit(&mut self, next: Files) -> Result<()> {
        if !self.locks.is_empty() && layers::hud_changed(&self.files, &next) {
            return Err("Unlock HUD layers before replacing the layout.");
        }
        self.edit_with_locks(next, self.locks.clone())
    }

    fn edit_with_locks(&mut self, next: Files, locks: Vec<usize>) -> Result<()> {
        files::check(&next)?;
        if next != self.files {
            let previous = self.replace_revision(Revision { files: next, locks });
            self.undo.push(previous);
            self.redo.clear();
            if self.undo.len() > 30 {
                self.undo.remove(0);
            }
        }
        Ok(())
    }
    fn label(&self) -> String {
        format!(
            "{} · osu!{}",
            self.name,
            if self.lazer { "lazer" } else { "stable" }
        )
    }
    fn display(&mut self, out: &mut Snapshot) {
        out.assets = self.files.keys().cloned().collect();
        if !self.files.contains_key(&self.selected) {
            self.selected = self
                .files
                .keys()
                .find(|key| key.eq_ignore_ascii_case("skin.ini"))
                .or_else(|| self.files.keys().next())
                .cloned()
                .unwrap_or_default();
        }
        out.selected = self.selected.clone();
        let Some(data) = self.files.get(&self.selected) else {
            return;
        };
        let ext = extension(Path::new(&self.selected));
        let info = match ext.as_str() {
            "png" => match decode(data) {
                Some(image) => {
                    let size = format!("{} × {} px", image.width(), image.height());
                    out.preview = Some(image);
                    size
                }
                None => "Preview unavailable for this PNG".into(),
            },
            "ini" | "json" | "txt" if data.len() <= 1 << 20 => match std::str::from_utf8(data) {
                Ok(text) if !text.contains('\0') => {
                    out.content = Some(text.to_owned());
                    "UTF-8 · Apply to update this working copy".into()
                }
                _ => "Cannot edit this encoding".into(),
            },
            _ => "No inline preview · Original bytes retained".into(),
        };
        out.detail = format!("{} bytes · {info}", data.len());
    }
}

fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}
fn model(items: impl Iterator<Item = String>) -> ModelRc<SharedString> {
    ModelRc::from(items.map(SharedString::from).collect::<Vec<_>>().as_slice())
}
fn decode(bytes: &[u8]) -> Option<Pixels> {
    decode_limited(bytes, 8 << 20)
}
fn decode_limited(bytes: &[u8], max_pixels: u32) -> Option<Pixels> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let size = reader.output_buffer_size()?;
    if size > 32 << 20 || reader.info().width.checked_mul(reader.info().height)? > max_pixels {
        return None;
    }
    let mut raw = vec![0; size];
    let info = reader.next_frame(&mut raw).ok()?;
    let mut output = SharedPixelBuffer::<Rgba8Pixel>::new(info.width, info.height);
    for (src, dst) in raw[..info.buffer_size()]
        .chunks_exact(info.color_type.samples())
        .zip(output.make_mut_bytes().as_chunks_mut::<4>().0)
    {
        match *src {
            [g] => dst.copy_from_slice(&[g, g, g, 255]),
            [g, a] => dst.copy_from_slice(&[g, g, g, a]),
            [r, g, b] => dst.copy_from_slice(&[r, g, b, 255]),
            [_, _, _, _] => dst.copy_from_slice(src),
            _ => return None,
        }
    }
    Some(output)
}

#[derive(Default)]
struct Studio {
    root: Option<PathBuf>,
    drafts: Vec<Draft>,
    active: usize,
    donor: Option<Draft>,
    proposing: bool,
    sources: Vec<PathBuf>,
    layout: Option<Rc<[u8]>>,
}
impl Studio {
    fn hydrate(&mut self, i: usize) -> Result<()> {
        let d = self.drafts.get_mut(i).ok_or("Copy unavailable.")?;
        if d.files.is_empty() {
            storage::hydrate(self.root.as_deref().ok_or("Local storage unavailable.")?, d)?;
        }
        Ok(())
    }
    fn unrecovered(&self) -> bool {
        self.drafts.iter().any(|d| d.record.dirty)
    }

    fn labels(&self) -> Vec<String> {
        self.drafts
            .iter()
            .map(|d| {
                format!(
                    "{}{}{}",
                    d.label(),
                    if d.favorite { " ★" } else { "" },
                    if d.record.damaged {
                        " · Recovery warning"
                    } else if d.record.dirty {
                        " · Unsaved"
                    } else if d.record.saved > 0 {
                        " · Saved edits"
                    } else {
                        ""
                    }
                )
            })
            .collect()
    }
    fn run(&mut self, request: Request) -> Result<Option<Snapshot>> {
        let action = request.action.as_str();
        let arg = request.argument.as_str();
        let mut filter = request.filter;
        if self.proposing && !matches!(action, "Apply replacement" | "Show working copy" | "select")
        {
            return Err("Apply the replacement or show the working copy first.");
        }
        if self
            .drafts
            .get(self.active)
            .is_some_and(|d| d.record.damaged)
            && !matches!(
                action,
                "Open"
                    | "New skin"
                    | "Import .osk"
                    | "Open folder"
                    | "Duplicate"
                    | "select"
                    | "View saved edits"
                    | "View recovery"
                    | "Close Skin 2"
                    | "Export skin"
                    | "Export .osk"
                    | "Cancel"
            )
        {
            return Err("This copy is read-only. Choose Duplicate before editing.");
        }
        let mut review = None;
        let mut layer_selection = None;
        let mut message = "Working copy saved for recovery.";
        match action {
            "Recover" => {
                let root = self
                    .root
                    .as_deref()
                    .ok_or("Local storage unavailable. Export before closing.")?;
                if !self.drafts.is_empty() {
                    return Err("Working copies are already open.");
                }
                let (drafts, skipped) = storage::catalog(root)?;
                self.drafts = drafts;
                return Ok(Some(Snapshot {
                    library: true,
                    drafts: self.labels(),
                    message: if skipped {
                        "Some local copies could not be read. Their files were left untouched."
                    } else if self.drafts.is_empty() {
                        "Open a local skin or start a new working copy."
                    } else {
                        "Open a recovered working copy to resume editing."
                    },
                    ..Snapshot::default()
                }));
            }
            "New skin" | "Import .osk" | "Open folder" | "Duplicate" => {
                let mut d = Draft {
                    lazer: request.lazer,
                    ..Draft::default()
                };
                if action == "Duplicate" {
                    let current = self.drafts.get(self.active).ok_or("Select a skin.")?;
                    d.files = current.files.clone();
                    d.name = format!("{} copy", current.name);
                    d.lazer = current.lazer;
                } else if action == "New skin" {
                    d.name = format!("New skin {}", self.drafts.len() + 1);
                    d.files.insert(
                        "skin.ini".into(),
                        format!(
                            "[General]\r\nName: {}\r\nAuthor: \r\nVersion: latest\r\n",
                            d.name
                        )
                        .into_bytes()
                        .into(),
                    );
                } else {
                    let folder = action == "Open folder";
                    let dialog = rfd::FileDialog::new();
                    let Some(path) = (if folder {
                        dialog.pick_folder()
                    } else {
                        dialog.add_filter("osu! skin", &["osk"]).pick_file()
                    }) else {
                        return Ok(None);
                    };
                    d.files = files::load(&path, folder)?;
                    if folder {
                        self.sources.push(
                            osu_media::selected_directory(&path)
                                .map_err(|_| "Folder unavailable.")?,
                        );
                    }
                    d.name = path
                        .file_stem()
                        .and_then(|n| n.to_str())
                        .unwrap_or("Skin")
                        .to_owned();
                }
                self.donor = None;
                d.record.dirty = true;
                self.active = self.drafts.len();
                self.drafts.push(d);
                filter.clear();
            }
            "Skin 2" => {
                let i = arg.parse::<usize>().map_err(|_| "Choose another skin.")?;
                self.hydrate(i)?;
                self.hydrate(self.active)?;
                if self.drafts[self.active].record.damaged {
                    return Err("Open and duplicate the damaged working copy first.");
                }
                let source = arg
                    .parse::<usize>()
                    .ok()
                    .filter(|i| *i != self.active)
                    .and_then(|i| self.drafts.get(i))
                    .ok_or("Choose another skin.")?;
                self.donor = Some(Draft {
                    files: source.files.clone(),
                    name: source.name.clone(),
                    lazer: source.lazer,
                    selected: source.selected.clone(),
                    ..Draft::default()
                });
                filter.clear();
                message = "Compare PNGs · Working copy on the left, Skin 2 on the right. A blank side has no preview.";
            }
            "Close Skin 2" | "Show working copy" => {
                self.proposing = false;
                self.donor = None;
                filter.clear();
            }
            "select" if self.donor.is_some() => {
                if let Some(source) = self.donor.as_mut() {
                    source.selected = arg.to_owned();
                }
                message = "Working copy on the left, Skin 2 on the right. Text shows Skin 2 only.";
            }
            "Copy file" | "Copy filtered…" | "Apply replacement" => {
                let source = self.donor.as_ref().ok_or("Choose Skin 2 first.")?;
                let dest = self
                    .drafts
                    .get_mut(self.active)
                    .ok_or("Select a working copy.")?;
                let query = filter.to_lowercase();
                let mut next = dest.files.clone();
                let mut count = 0;
                let mut replaced = 0;
                let mut first = None;
                for (key, value) in &source.files {
                    let selected = if action == "Copy filtered…" {
                        key.to_lowercase().contains(&query)
                    } else {
                        key == &source.selected
                    };
                    if !selected {
                        continue;
                    }
                    if next.get(key) == Some(value) {
                        continue;
                    }
                    first.get_or_insert_with(|| key.clone());
                    replaced += usize::from(next.insert(key.clone(), value.clone()).is_some());
                    count += 1;
                }
                let Some(selected) = first else {
                    return Err("No different files in this selection.");
                };
                files::check(&next)?;
                if !self.proposing && (count > 1 || replaced > 0) {
                    let prompt = format!(
                        "Copy {count} files to {} and replace {replaced} existing files? You can undo this as one edit.",
                        dest.name
                    );
                    let answer = rfd::MessageDialog::new()
                        .set_title("Copy from Skin 2?")
                        .set_description(prompt)
                        .set_buttons(rfd::MessageButtons::YesNo)
                        .show();
                    if answer != rfd::MessageDialogResult::Yes {
                        return Ok(None);
                    }
                }
                dest.edit(next)?;
                self.proposing = false;
                dest.selected = selected;
                self.donor = None;
                filter.clear();
                message = "Updated the working copy. Undo restores the previous files.";
            }
            "Open" => {
                self.hydrate(arg.parse::<usize>().map_err(|_| "Copy unavailable.")?)?;
                self.donor = None;
                self.active = arg
                    .parse::<usize>()
                    .ok()
                    .filter(|i| *i < self.drafts.len())
                    .ok_or("Copy unavailable.")?;
                filter.clear();
            }
            _ => {
                let d = self.drafts.get_mut(self.active).ok_or("Select a skin.")?;
                match action {
                    "View saved edits" | "View recovery" if d.record.damaged => {
                        let saved = action == "View saved edits";
                        d.files = storage::restore(
                            self.root.as_deref().ok_or("Local storage unavailable.")?,
                            &d.record,
                            false,
                            saved,
                        )?;
                        d.record.viewing_saved = saved;
                        filter.clear();
                    }
                    "Copy layout" | "Paste layout" | "Add score" | "Move up" | "Move down"
                    | "Duplicate layer" | "Remove layer" | "Center layer" | "Align left"
                    | "Align right" | "Align top" | "Align bottom" | "Toggle lock"
                    | "Set property" => {
                        if self.donor.is_some() {
                            return Err("Close Skin 2 first.");
                        }
                        let index = layers::edit(d, action, arg, &mut self.layout)?;
                        if action == "Toggle lock" {
                            layer_selection = Some(index as i32);
                            message = "Layer locks apply to this session only.";
                        } else if action == "Copy layout" {
                            message = "Gameplay HUD copied for this session. Paste layout replaces the destination HUD only.";
                        } else {
                            layer_selection = Some(index as i32);
                            message = "Gameplay HUD updated. Undo restores the previous layout.";
                            filter.clear();
                        }
                    }
                    "select" => d.selected = arg.to_owned(),
                    "Favorite" | "Unfavorite" => {
                        d.favorite = !d.favorite;
                        d.record.dirty = true;
                    }
                    "Save edits" | "Restore saved edits" | "Restore previous revision" => {
                        let root = self.root.as_deref().ok_or("Local storage unavailable.")?;
                        let save = action == "Save edits";
                        let (title, body) = if save && d.record.saved > 0 {
                            (
                                "Confirm overwrite",
                                format!(
                                    "Overwrite saved edits for {} from {}?",
                                    d.name, d.record.stamp
                                ),
                            )
                        } else if save {
                            (
                                "Save in Studio",
                                format!("Save edits to {} separately from recovery?", d.name),
                            )
                        } else {
                            (
                                action,
                                format!(
                                    "Replace the working copy of {}? Undo can reverse this change.",
                                    d.name
                                ),
                            )
                        };
                        if rfd::MessageDialog::new()
                            .set_title(title)
                            .set_description(body)
                            .set_buttons(rfd::MessageButtons::YesNo)
                            .show()
                            != rfd::MessageDialogResult::Yes
                        {
                            return Ok(None);
                        }
                        if save {
                            if d.record.dirty {
                                storage::store(root, d, false)?;
                            }
                            storage::store(root, d, true)?;
                            message = "Saved edits in Studio. Recovery remains separate.";
                        } else {
                            let saved = action == "Restore saved edits";
                            let restored = storage::restore(root, &d.record, !saved, saved)?;
                            d.edit(restored)?;
                            filter.clear();
                            message = "Restored the working copy. Saved edits are unchanged.";
                        }
                    }
                    "Retry recovery" => {
                        d.record.dirty = true;
                    }
                    "Apply" => {
                        let text = request.text;
                        if text.len() > 1 << 20 {
                            return Err("Text editing is limited to 1 MiB.");
                        }
                        if extension(Path::new(&d.selected)) == "json" {
                            serde_json::from_str::<serde_json::Value>(
                                text.trim_start_matches('\u{feff}'),
                            )
                            .map_err(|_| "Correct the JSON before applying.")?;
                        }
                        let mut next = d.files.clone();
                        next.insert(d.selected.clone(), Rc::from(text.as_bytes()));
                        d.edit(next)?;
                    }
                    "Mods" if !d.lazer => {
                        message = "Preview only. Press a shortcut again to cycle variants or turn a mod off.";
                    }
                    "Cancel" => {}
                    "Undo" => {
                        if let Some(prev) = d.undo.pop() {
                            let current = d.replace_revision(prev);
                            d.redo.push(current);
                        }
                    }
                    "Redo" => {
                        if let Some(next) = d.redo.pop() {
                            let current = d.replace_revision(next);
                            d.undo.push(current);
                        }
                    }
                    "Remove" => {
                        let mut next = d.files.clone();
                        next.remove(&d.selected);
                        d.edit(next)?;
                    }
                    "Replace" | "Add file" => {
                        let Some(path) = rfd::FileDialog::new()
                            .add_filter(
                                "Skin assets",
                                &[
                                    "png", "jpg", "jpeg", "webp", "wav", "ogg", "mp3", "ini",
                                    "json", "txt",
                                ],
                            )
                            .pick_file()
                        else {
                            return Ok(None);
                        };
                        let name = if action == "Replace" {
                            if extension(&path) != extension(Path::new(&d.selected)) {
                                return Err("Choose the same file type.");
                            }
                            d.selected.clone()
                        } else {
                            let name = path
                                .file_name()
                                .and_then(|s| s.to_str())
                                .ok_or("Invalid filename.")?;
                            if d.files.contains_key(name) {
                                return Err("Select the existing file and use Replace.");
                            }
                            name.to_owned()
                        };
                        files::valid(&name)?;
                        let data: Rc<[u8]> = files::selected_asset(&path)?.into();
                        let mut next = d.files.clone();
                        next.insert(name.clone(), data.clone());
                        files::check(&next)?;
                        if action == "Replace" {
                            if d.files.get(&name) == Some(&data) {
                                return Err("The selected file is already identical.");
                            }
                            self.donor = Some(Draft {
                                files: Files::from([(name.clone(), data)]),
                                selected: name,
                                name: "Replacement".into(),
                                lazer: d.lazer,
                                ..Draft::default()
                            });
                            self.proposing = true;
                            message =
                                "Preview only · Apply replacement to change your working copy.";
                        } else {
                            d.edit(next)?;
                            d.selected = name;
                        }
                        filter.clear();
                    }
                    "Export skin" => {
                        files::check(&d.files)?;
                        review = Some(inspect::warnings(&d.files));
                        message = "Review the working copy before choosing a new .osk file.";
                    }
                    "Export .osk" => {
                        let Some(path) = rfd::FileDialog::new()
                            .add_filter("osu! skin", &["osk"])
                            .set_file_name("Skin.osk")
                            .save_file()
                        else {
                            return Ok(None);
                        };
                        files::export(&path, &d.files, &self.sources)?;
                        message = "Exported a new .osk. The working copy is still open.";
                    }
                    _ => return Err("Unknown skin operation."),
                }
            }
        }
        let target = &mut self.drafts[self.active];
        if target.record.damaged {
            message = if target.record.viewing_saved {
                "Saved edits · Damaged history. Duplicate to edit."
            } else {
                "Readable recovery revision · Damaged history. Duplicate to edit."
            };
        } else if target.record.dirty {
            if let Some(root) = self.root.as_deref() {
                if let Err(reason) = storage::store(root, target, false) {
                    message = reason;
                }
            } else {
                message = "Recovery unavailable. Export this copy before closing.";
            }
        }
        let mut out = Snapshot {
            active_lazer: target.lazer,
            layer_selection,
            layout_ready: self.layout.is_some(),
            damaged: target.record.damaged,
            viewing_saved: target.record.viewing_saved,
            can_compare: target.record.damaged
                && target.record.saved > 0
                && target.record.revision > 0,
            retry: target.record.dirty && !target.record.damaged,
            saved: target.record.saved > 0,
            previous: target.record.revision > 1 && !target.record.damaged,
            proposing: self.proposing,
            review,
            active: self.active as i32,
            title: target.label(),
            favorite: target.favorite,
            undoable: !target.undo.is_empty(),
            redoable: !target.redo.is_empty(),
            filter,
            message,
            ..Snapshot::default()
        };
        if let Some(source) = self.donor.as_mut() {
            source.display(&mut out);
            out.donor = source.label();
            if out.preview.is_some() {
                out.comparison = target
                    .files
                    .get(&source.selected)
                    .and_then(|bytes| decode(bytes));
            }
            if out.content.is_some() {
                out.detail = "Read-only preview".into();
            }
        } else {
            target.display(&mut out);
            if action == "Mods" {
                out.mod_art = Some(mods::artwork(&target.files));
            }
            if target.lazer {
                match layers::describe(target) {
                    Ok(info) => {
                        out.layers = info.labels;
                        out.properties = info.properties;
                        out.locked = info.locked;
                        out.protected = info.protected;
                    }
                    Err(reason) => out.layer_error = reason,
                }
            }
        }
        out.drafts = self.labels();
        Ok(Some(out))
    }
}

type Pixels = SharedPixelBuffer<Rgba8Pixel>;

struct Request {
    action: String,
    argument: String,
    filter: String,
    text: String,
    lazer: bool,
}

#[derive(Default)]
struct Snapshot {
    mod_art: Option<Vec<Option<Pixels>>>,
    active_lazer: bool,
    layer_selection: Option<i32>,
    layers: Vec<String>,
    properties: Vec<String>,
    locked: Vec<bool>,
    protected: Vec<bool>,
    layer_error: &'static str,
    layout_ready: bool,
    damaged: bool,
    viewing_saved: bool,
    can_compare: bool,
    library: bool,
    saved: bool,
    previous: bool,
    retry: bool,
    proposing: bool,
    review: Option<Vec<String>>,
    active: i32,
    favorite: bool,
    undoable: bool,
    redoable: bool,
    title: String,
    donor: String,
    drafts: Vec<String>,
    assets: Vec<String>,
    selected: String,
    filter: String,
    content: Option<String>,
    detail: String,
    preview: Option<Pixels>,
    comparison: Option<Pixels>,
    message: &'static str,
}

fn filter_assets(s: &State<'_>) {
    use slint::Model;
    let query = s.get_filter().to_lowercase();
    let all = s.get_all_assets();
    s.set_assets(if query.is_empty() {
        all
    } else {
        model(
            all.iter()
                .filter(|n| n.to_lowercase().contains(&query))
                .map(|n| n.to_string()),
        )
    });
}

impl Snapshot {
    fn show(self, s: &State<'_>) {
        if let Some(art) = self.mod_art {
            mods::show_art(s, art);
        }
        s.set_active_lazer(self.active_lazer);
        s.set_layout_ready(self.layout_ready);
        s.set_layer_error(self.layer_error.into());
        let index = self
            .layer_selection
            .unwrap_or_else(|| s.get_layer_index())
            .clamp(0, (self.layers.len() as i32 - 1).max(0));
        s.set_layer_properties(model(self.properties.into_iter()));
        s.set_locked(ModelRc::from(self.locked.as_slice()));
        s.set_protected_layers(ModelRc::from(self.protected.as_slice()));
        s.set_property_open(false);
        s.set_layers(model(self.layers.into_iter()));
        s.set_layer_index(index);
        s.set_proposing(self.proposing);
        s.set_reviewing(self.review.is_some());
        s.set_findings(model(self.review.unwrap_or_default().into_iter()));
        s.set_active(self.active);
        s.set_title(self.title.into());
        s.set_favorite(self.favorite);
        s.set_undoable(self.undoable);
        s.set_redoable(self.redoable);
        s.set_donor(self.donor.into());
        s.set_drafts(model(self.drafts.into_iter()));
        s.set_filter(self.filter.into());
        s.set_all_assets(model(self.assets.into_iter()));
        filter_assets(s);
        s.set_selected(self.selected.into());
        s.set_detail(self.detail.into());
        s.set_editable(self.content.is_some());
        s.set_content(self.content.unwrap_or_default().into());
        s.set_modified(false);
        s.set_preview(self.preview.map(Image::from_rgba8).unwrap_or_default());
        s.set_comparison(self.comparison.map(Image::from_rgba8).unwrap_or_default());
        s.set_message(self.message.into());
        s.set_library(self.library);
        s.set_saved(self.saved);
        s.set_previous(self.previous);
        s.set_retry(self.retry);
        s.set_damaged(self.damaged);
        s.set_viewing_saved(self.viewing_saved);
        s.set_can_compare(self.can_compare);
    }
}

// The worker is the sole owner of all file bytes and undo history. Only the
// presentation snapshot crosses back to Slint, never paths or the Studio itself.
fn start(weak: slint::Weak<Toolbox>) -> std::io::Result<mpsc::SyncSender<Request>> {
    let (send, recv) = mpsc::sync_channel(1);
    let root = crate::data_root();
    std::thread::Builder::new()
        .name("skin-studio".into())
        .spawn(move || {
            let mut studio = Studio {
                root,
                ..Studio::default()
            };
            for request in recv {
                let result = studio.run(request);
                let unrecovered = studio.unrecovered();
                if weak
                    .upgrade_in_event_loop(move |ui| {
                        let s = ui.global::<State>();
                        s.set_unrecovered(unrecovered);
                        match result {
                            Ok(Some(snapshot)) => snapshot.show(&s),
                            Ok(None) => {}
                            Err(reason) => s.set_message(reason.into()),
                        }
                        s.set_pending_write(false);
                        s.set_busy(false);
                    })
                    .is_err()
                {
                    break;
                }
            }
        })?;
    Ok(send)
}

pub(crate) fn connect(ui: &Toolbox) {
    let weak = ui.as_weak();
    let picker = std::cell::RefCell::new(mods::Picker::default());
    let picker_ui = weak.clone();
    ui.global::<State>().on_mod_key(move |mode, key| {
        picker_ui.upgrade().is_some_and(|ui| {
            picker
                .borrow_mut()
                .update(&ui.global::<State>(), mode as usize, key.as_str())
        })
    });
    let worker = std::cell::OnceCell::new();
    ui.global::<State>().on_run(move |action, arg| {
        let Some(ui) = weak.upgrade() else { return };
        let s = ui.global::<State>();
        if s.get_busy() {
            return;
        }
        if action.as_str() == "filter" {
            filter_assets(&s);
            return;
        }
        if s.get_modified() && !matches!(action.as_str(), "Apply" | "Cancel") {
            s.set_message("Apply or cancel your text changes first.".into());
            return;
        }
        let request = Request {
            text: if action.as_str() == "Apply" {
                s.get_content().to_string()
            } else {
                String::new()
            },
            action: action.to_string(),
            argument: arg.to_string(),
            filter: s.get_filter().to_string(),
            lazer: s.get_lazer(),
        };
        let thread = worker.get_or_init(|| start(weak.clone()));
        if thread.as_ref().is_ok_and(|tx| tx.try_send(request).is_ok()) {
            s.set_pending_write(matches!(
                action.as_str(),
                "New skin"
                    | "Import .osk"
                    | "Open folder"
                    | "Duplicate"
                    | "Add score"
                    | "Paste layout"
                    | "Move up"
                    | "Move down"
                    | "Duplicate layer"
                    | "Remove layer"
                    | "Center layer"
                    | "Align left"
                    | "Align right"
                    | "Align top"
                    | "Align bottom"
                    | "Set property"
                    | "Apply"
                    | "Undo"
                    | "Redo"
                    | "Favorite"
                    | "Unfavorite"
                    | "Add file"
                    | "Remove"
                    | "Replace"
                    | "Copy file"
                    | "Copy filtered…"
                    | "Apply replacement"
                    | "Restore saved edits"
                    | "Restore previous revision"
                    | "Save edits"
            ));
            s.set_busy(true);
        } else {
            s.set_message("Skin Studio could not start the requested operation.".into());
        }
    });
    ui.global::<State>().invoke_run("Recover".into(), "".into());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dispatch(studio: &mut Studio, action: &str) -> Snapshot {
        studio
            .run(Request {
                action: action.into(),
                argument: String::new(),
                text: String::new(),
                filter: String::new(),
                lazer: false,
            })
            .expect("valid action")
            .expect("updated snapshot")
    }

    #[test]
    fn stable_preview_does_not_change_the_files_or_history() {
        let mut studio = Studio::default();
        dispatch(&mut studio, "New skin");
        let before = studio.drafts[0].files.clone();
        let preview = dispatch(&mut studio, "Mods");
        assert!(preview.mod_art.is_some());
        assert!(!preview.undoable);
        assert_eq!(studio.drafts[0].files, before);
    }

    #[test]
    fn hud_changes_share_working_copy_history_and_leave_stable_alone() {
        let mut studio = Studio::default();
        dispatch(&mut studio, "New skin");
        assert!(layers::edit(&mut studio.drafts[0], "Add score", "", &mut None).is_err());
        studio.drafts[0].lazer = true;
        let added = dispatch(&mut studio, "Add score");
        assert_eq!(added.layers, ["global  DefaultScoreCounter"]);
        assert!(added.undoable);
        assert!(dispatch(&mut studio, "Copy layout").layout_ready);
        let undone = dispatch(&mut studio, "Undo");
        assert!(undone.layers.is_empty());
        assert!(undone.redoable);
        assert_eq!(dispatch(&mut studio, "Redo").layers, added.layers);
    }

    #[test]
    fn replacement_preview_cancel_apply_and_undo() {
        let mut studio = Studio::default();
        let original = dispatch(&mut studio, "New skin").content.expect("skin.ini");
        let proposal = || Draft {
            files: Files::from([(
                "skin.ini".into(),
                Rc::<[u8]>::from(b"[General]\nName: Changed".as_slice()),
            )]),
            selected: "skin.ini".into(),
            ..Draft::default()
        };
        studio.donor = Some(proposal());
        studio.proposing = true;
        let preview = dispatch(&mut studio, "select");
        assert!(preview.proposing);
        assert_ne!(preview.content.as_ref(), Some(&original));
        let reverted = dispatch(&mut studio, "Show working copy");
        assert_eq!(reverted.content.as_ref(), Some(&original));
        assert!(!reverted.undoable);
        studio.donor = Some(proposal());
        studio.proposing = true;
        let applied = dispatch(&mut studio, "Apply replacement");
        assert_eq!(applied.content, preview.content);
        assert!(applied.undoable);
        assert_eq!(dispatch(&mut studio, "Undo").content, Some(original));
        assert_eq!(dispatch(&mut studio, "Redo").content, preview.content);
        assert!(dispatch(&mut studio, "Export skin").review.is_some());
    }
}
