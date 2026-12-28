//! One cancellable cache-first pass, independent of filtering and progress.
use super::{Browser, Catalog, DISK, MedalBrowserState, Reply, Toolbox, directory, read, save};
use osekai::Picture;
use slint::{ComponentHandle, Image, Model, ModelRc, SharedPixelBuffer, VecModel};
use std::{
    fs::{self, File},
    io::ErrorKind,
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

const MAX_ID: usize = 4096;
const QUOTA: u64 = 32 * 1024 * 1024;

fn lease(folder: &Path, name: &str) -> Reply<File> {
    if !osu_media::pinned_directory(folder) {
        return Err(DISK);
    }
    let path = folder.join(name);
    if let Err(e) = File::create_new(&path)
        && e.kind() != ErrorKind::AlreadyExists
    {
        return Err(DISK);
    }
    let file = osu_media::open_file(&path).map_err(|_| DISK)?;
    if file.metadata().map_err(|_| DISK)?.len() != 0 {
        return Err(DISK);
    }
    file.try_lock().map_err(|_| DISK)?;
    Ok(file)
}

fn cached(folder: &Path, id: u32, name: &str) -> Reply<Option<Vec<u8>>> {
    if !osu_media::pinned_directory(folder) {
        return Err(DISK);
    }
    match osu_media::read_file(&folder.join(format!("{id}.bin")), Picture::LIMIT + 101) {
        Ok(bytes) => Ok(bytes
            .strip_prefix(name.as_bytes())
            .and_then(|rest| rest.strip_prefix(b"\n"))
            .and_then(|png| Picture::sanitize(png).ok())),
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::FileTooLarge) => Ok(None),
        Err(_) => Err(DISK),
    }
}

fn store(folder: &Path, id: u32, name: &str, png: &[u8]) -> Reply<()> {
    let _guard = lease(folder, "write.lock")?;
    let path = folder.join(format!("{id}.bin"));
    let bytes = [name.as_bytes(), b"\n", png].concat();
    let mut size = bytes.len() as u64;
    for entry in fs::read_dir(folder).map_err(|_| DISK)? {
        let entry = entry.map_err(|_| DISK)?;
        if entry.path() != path && entry.path().extension().is_some_and(|ext| ext == "bin") {
            size = size.saturating_add(entry.metadata().map_err(|_| DISK)?.len());
            if size > QUOTA {
                return Err(DISK);
            }
        }
    }
    save(folder, &path, &bytes)
}

fn current(root: &Path, id: u32, name: &str) -> bool {
    osu_media::pinned_directory(root)
        && read(&root.join("medals-catalog-v1.json"))
            .ok()
            .flatten()
            .and_then(|bytes| Catalog::decode(&bytes).ok())
            .is_some_and(|catalog| catalog.picture(id).is_some_and(|p| p.name() == name))
}

fn repair(
    root: &Path,
    folder: &Path,
    id: u32,
    picture: &Picture<'_>,
    fetch: impl FnOnce() -> Reply<Option<Vec<u8>>>,
) -> Reply<Option<(Vec<u8>, bool)>> {
    let _guard = lease(folder, &format!("{id}.lock"))?;
    if let Some(bytes) = cached(folder, id, picture.name())? {
        return Ok(Some((bytes, true)));
    }
    let Some(bytes) = fetch()? else {
        return Ok(None);
    };
    if !current(root, id, picture.name()) {
        return Ok(None);
    }
    let saved = store(folder, id, picture.name(), &bytes).is_ok();
    Ok(Some((bytes, saved)))
}

#[derive(Default)]
struct Report {
    legacy: usize,
    missing: usize,
    temporary: usize,
}

fn pass(
    catalog: &Catalog,
    ids: &[u32],
    cancelled: impl Fn() -> bool,
    publish: impl Fn(u32, &[u8]),
) -> Reply<Report> {
    let _work = toolbox_storage::work()?;
    pass_at(&directory()?, catalog, ids, cancelled, publish, |picture| {
        picture.download()
    })
}

fn pass_at(
    root: &Path,
    catalog: &Catalog,
    ids: &[u32],
    cancelled: impl Fn() -> bool,
    mut publish: impl FnMut(u32, &[u8]),
    mut fetch: impl FnMut(&Picture<'_>) -> Reply<Option<Vec<u8>>>,
) -> Reply<Report> {
    let path = root.join("medal-pictures-v1");
    fs::create_dir_all(&path).map_err(|_| DISK)?;
    let folder = osu_media::directory(&path).ok_or(DISK)?;
    let mut report = Report::default();
    let mut queue = Vec::new();
    for &id in ids {
        if cancelled() {
            return Ok(report);
        }
        let Some(picture) = catalog.picture(id).filter(|_| id as usize <= MAX_ID) else {
            report.legacy += 1;
            continue;
        };
        if let Some(bytes) = cached(&folder, id, picture.name())? {
            publish(id, &bytes);
        } else {
            queue.push((id, picture));
        }
    }
    report.missing = queue.len();
    let mut failures = 0;
    for (id, picture) in queue.into_iter().take(400) {
        if cancelled() || failures >= 3 {
            break;
        }
        match repair(root, &folder, id, &picture, || fetch(&picture)) {
            Ok(result) => {
                failures = 0;
                if let Some((bytes, saved)) = result {
                    publish(id, &bytes);
                    report.missing -= 1;
                    report.temporary += usize::from(!saved);
                }
            }
            Err(_) => failures += 1,
        }
    }
    Ok(report)
}

pub(super) fn reset(ui: &Toolbox) {
    let s = ui.global::<MedalBrowserState>();
    s.set_pictures(ModelRc::new(VecModel::from(vec![
        Image::default();
        MAX_ID + 1
    ])));
    s.set_picture_status("".into());
    s.set_retryable(false);
}

pub(super) fn connect(ui: &Toolbox, data: Arc<Mutex<Browser>>) {
    let weak = ui.as_weak();
    let generation = Arc::new(AtomicU64::new(0));
    ui.global::<MedalBrowserState>()
        .on_picture_pass(move |active| {
            let Some(ui) = weak.upgrade() else { return };
            let state = ui.global::<MedalBrowserState>();
            let ticket = generation.fetch_add(1, Ordering::Relaxed) + 1;
            if !active || state.get_loading_pictures() {
                return;
            }
            let browser = data.lock().unwrap_or_else(|e| e.into_inner());
            let Some(catalog) = browser.catalog.clone() else {
                return;
            };
            let pictures = state.get_pictures();
            let ids: Vec<_> = browser
                .medals
                .iter()
                .map(|m| m.id)
                .filter(|id| {
                    pictures
                        .row_data(*id as usize)
                        .is_none_or(|image| image.size().width == 0)
                })
                .collect();
            drop(browser);
            if ids.is_empty() {
                return;
            }
            state.set_loading_pictures(true);
            state.set_retryable(false);
            state.set_picture_status("Loading medal pictures…".into());
            let generation = generation.clone();
            let weak = ui.as_weak();
            std::thread::spawn(move || {
                let report = pass(
                    &catalog,
                    &ids,
                    || generation.load(Ordering::Relaxed) != ticket,
                    |id, bytes| {
                        let Ok(image) =
                            image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
                        else {
                            return;
                        };
                        let pixels = image.thumbnail(64, 64).to_rgba8();
                        let generation = generation.clone();
                        let _ = weak.upgrade_in_event_loop(move |ui| {
                            if generation.load(Ordering::Relaxed) == ticket {
                                let buffer =
                                    SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
                                        pixels.as_raw(),
                                        pixels.width(),
                                        pixels.height(),
                                    );
                                ui.global::<MedalBrowserState>()
                                    .get_pictures()
                                    .set_row_data(id as usize, Image::from_rgba8(buffer));
                            }
                        });
                    },
                );
                let _ = weak.upgrade_in_event_loop(move |ui| {
                    let s = ui.global::<MedalBrowserState>();
                    s.set_loading_pictures(false);
                    s.set_picture_status("".into());
                    if generation.load(Ordering::Relaxed) != ticket {
                        if ui.get_route() == "medal-browser" && !ui.get_settings_open() {
                            s.invoke_picture_pass(true);
                        }
                        return;
                    }
                    let (status, retry) = match report {
                        Err(_) => ("Could not open the picture cache.".into(), true),
                        Ok(r) if r.missing == 1 => ("1 medal picture unavailable.".into(), true),
                        Ok(r) if r.missing > 0 => {
                            (format!("{} medal pictures unavailable.", r.missing), true)
                        }
                        Ok(r) if r.temporary > 0 => (
                            "Some pictures are available for this session only.".into(),
                            false,
                        ),
                        Ok(r) if r.legacy > 0 => (
                            "Refresh the catalog to get missing picture names.".into(),
                            false,
                        ),
                        Ok(_) => (String::new(), false),
                    };
                    s.set_picture_status(status.into());
                    s.set_retryable(retry);
                });
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    type Check = Result<(), Box<dyn std::error::Error>>;

    fn fixture(root: &Path) -> Reply<Catalog> {
        let medals = (1..=353).map(|id| serde_json::json!({
            "id":id, "name":"Fixture", "category":"Skill", "description":"Hint", "mode":"Any",
            "picture":format!("badge-{id}.png")
        })).collect::<Vec<_>>();
        let bytes = serde_json::to_vec(&serde_json::json!({"updated":1700000000,"medals":medals}))
            .map_err(|_| DISK)?;
        save(root, &root.join("medals-catalog-v1.json"), &bytes)?;
        Catalog::decode(&bytes)
    }

    #[test]
    fn retry_repairs_only_gaps_and_reopens_without_network() -> Check {
        let dir = tempfile::tempdir()?;
        let root = dir.path().canonicalize()?;
        let catalog = fixture(&root)?;
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::new(16, 16).write_to(&mut png, image::ImageFormat::Png)?;
        let bytes = Picture::sanitize(png.get_ref())?;
        let ids = [2, 1];
        let mut shown = Vec::new();
        let result = pass_at(
            &root,
            &catalog,
            &ids,
            || false,
            |id, _| shown.push(id),
            |p| {
                if p.name() == "badge-2.png" {
                    Err("offline")
                } else {
                    Ok(Some(bytes.clone()))
                }
            },
        )?;
        assert_eq!(result.missing, 1);
        assert_eq!(shown, [1]);
        let folder = root.join("medal-pictures-v1");
        fs::write(folder.join("2.bin"), b"badge-2.png\nbroken")?;
        shown.clear();
        let result = pass_at(
            &root,
            &catalog,
            &ids,
            || false,
            |id, _| shown.push(id),
            |p| {
                assert_eq!(p.name(), "badge-2.png");
                Ok(Some(bytes.clone()))
            },
        )?;
        assert_eq!(result.missing, 0);
        assert_eq!(shown, [1, 2]);
        assert!(cached(&folder, 2, "renamed.png")?.is_none());
        let result = pass_at(
            &root,
            &catalog,
            &ids,
            || false,
            |_, _| {},
            |_| panic!("unexpected fetch"),
        )?;
        assert_eq!(result.missing, 0);
        Ok(())
    }

    #[test]
    fn stops_after_three_transport_errors_and_discards_stale_downloads() -> Check {
        let dir = tempfile::tempdir()?;
        let root = dir.path().canonicalize()?;
        let catalog = fixture(&root)?;
        let mut attempts = 0;
        let result = pass_at(
            &root,
            &catalog,
            &[1, 2, 3, 4],
            || false,
            |_, _| panic!(),
            |_| {
                attempts += 1;
                Err("offline")
            },
        )?;
        assert_eq!(attempts, 3);
        assert_eq!(result.missing, 4);
        pass_at(
            &root,
            &catalog,
            &[1],
            || true,
            |_, _| panic!(),
            |_| panic!(),
        )?;
        fs::remove_file(root.join("medals-catalog-v1.json"))?;
        let result = pass_at(
            &root,
            &catalog,
            &[1],
            || false,
            |_, _| panic!(),
            |_| Ok(Some(vec![0])),
        )?;
        assert_eq!(result.missing, 1);
        assert!(!root.join("medal-pictures-v1/1.bin").exists());
        Ok(())
    }
}
