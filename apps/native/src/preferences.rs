//! Isolated native settings and host-owned folder approvals.
use crate::{
    Toolbox,
    bindings::{Preferences, ThemeState},
};
use score_engine::{FolderRegistry, Installation};
use serde::{Deserialize, Serialize};
use slint::{ComponentHandle, Model, SharedString, Timer, TimerMode, VecModel};
use std::{
    fs::{File, TryLockError},
    io::{self, Write},
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

#[derive(Serialize, Deserialize, PartialEq)]
struct Options {
    theme: i32,
    layout: i32,
    favorites: String,
    shortcuts: Vec<String>,
    username: String,
    overlay: bool,
    #[serde(default = "default_volume")]
    volume: u8,
}

fn default_volume() -> u8 {
    50
}
fn snapshot(ui: &Toolbox) -> Options {
    let prefs = ui.global::<Preferences>();
    Options {
        theme: ui.global::<ThemeState>().get_choice(),
        layout: prefs.get_layout(),
        favorites: ui.get_favorites().into(),
        shortcuts: ui.get_shortcuts().iter().map(String::from).collect(),
        username: prefs.get_username().into(),
        overlay: prefs.get_overlay(),
        volume: (ui.global::<crate::bindings::MusicState>().get_volume() * 100.)
            .round()
            .clamp(0., 100.) as u8,
    }
}

const FILE_NAME: &str = "preferences-v1.json";
const MAX_BYTES: usize = 32 << 10;

fn read(root: &Path) -> io::Result<Option<Options>> {
    if !osu_media::pinned_directory(root) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let data = match osu_media::read_file(&root.join(FILE_NAME), MAX_BYTES) {
        Ok(data) => data,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let opts: Options = serde_json::from_slice(&data)?;
    if !(0..10).contains(&opts.theme)
        || !(0..4).contains(&opts.layout)
        || opts.volume > 100
        || opts.shortcuts.len() > 4
    {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(Some(opts))
}

// On Windows, create_new requests write access. An existing reader of the
// lock file can deny that request before Windows reports AlreadyExists.
pub(crate) fn open_lock(path: &Path) -> io::Result<File> {
    for _ in 0..20 {
        let opened = match osu_media::open_file(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => match File::create_new(path) {
                Ok(file) => {
                    drop(file);
                    continue;
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => Err(e),
            },
            result => result,
        };
        match opened {
            #[cfg(windows)]
            Err(e) if e.raw_os_error() == Some(32) => std::thread::sleep(Duration::from_millis(5)),
            other => return other,
        }
    }
    Err(io::ErrorKind::WouldBlock.into())
}

// Lock a stable file because atomic replacement changes the settings file's identity.
fn writer(root: &Path) -> io::Result<File> {
    if !osu_media::pinned_directory(root) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let path = root.join("preferences-v1.lock");
    let file = open_lock(&path)?;
    // Allow simultaneous exits to serialize, but never hang shutdown on a stalled writer.
    for _ in 0..100 {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(TryLockError::Error(e)) => return Err(e),
            Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(10)),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::WouldBlock,
        "settings are busy in another window",
    ))
}

fn merge<T: PartialEq>(initial: &T, local: T, disk: T) -> io::Result<T> {
    if &local == initial {
        Ok(disk)
    } else if &disk == initial || local == disk {
        Ok(local)
    } else {
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "another window changed the same setting; changes were not saved",
        ))
    }
}

fn save(root: &Path, initial: &Options, next: Options, existed: bool) -> io::Result<()> {
    if &next == initial {
        return Ok(());
    }
    let _guard = writer(root)?;
    let options = match read(root)? {
        Some(disk) => Options {
            theme: merge(&initial.theme, next.theme, disk.theme)?,
            layout: merge(&initial.layout, next.layout, disk.layout)?,
            favorites: merge(&initial.favorites, next.favorites, disk.favorites)?,
            shortcuts: merge(&initial.shortcuts, next.shortcuts, disk.shortcuts)?,
            username: merge(&initial.username, next.username, disk.username)?,
            overlay: merge(&initial.overlay, next.overlay, disk.overlay)?,
            volume: merge(&initial.volume, next.volume, disk.volume)?,
        },
        None if existed => {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "settings were removed while this window was open",
            ));
        }
        None => next,
    };
    let data = serde_json::to_vec(&options)?;
    if data.len() > MAX_BYTES {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    let mut tmp = tempfile::NamedTempFile::new_in(root)?;
    tmp.write_all(&data)?;
    tmp.as_file().sync_all()?;
    tmp.persist(root.join(FILE_NAME))?;
    Ok(())
}

enum Change {
    Load,
    Detect,
    Add(String),
    Remove(String),
}

fn add_installation(
    registry: &FolderRegistry,
    kind: &str,
    mut pick: impl FnMut(&str) -> Option<PathBuf>,
) -> Result<(), &'static str> {
    let title = match kind {
        "stable" | "stable-custom" => "Choose the osu!stable installation",
        "lazer" => "Choose the osu!lazer data folder containing client.realm",
        _ => return Err("Choose stable or lazer."),
    };
    let folder = pick(title).ok_or("Selection cancelled.")?;
    let songs = if kind == "stable-custom" {
        Some(pick("Choose the custom Songs folder").ok_or("Selection cancelled.")?)
    } else {
        None
    };
    let source = if kind == "lazer" {
        Installation::Lazer(&folder)
    } else {
        Installation::Stable(&folder, songs.as_deref())
    };
    // Only an explicit picker selection may update an existing Songs grant.
    registry.add(source, true).map_err(folder_error)
}

fn folder_error(error: score_engine::Error) -> &'static str {
    match error {
        score_engine::Error::Folder(issue) => issue.message(),
        score_engine::Error::Busy => "Folder settings are busy. Try again.",
        _ => "Could not access folder settings. Reopen Settings and try again.",
    }
}

type Entries = Vec<(String, String)>;
fn registry(base: &Path, change: Change) -> Result<Entries, &'static str> {
    if !osu_media::pinned_directory(base) {
        return Err("No local storage.");
    }
    let dir = toolbox_storage::shared_home(base);
    let registry = FolderRegistry::open(&dir).map_err(folder_error)?;
    let detect = matches!(change, Change::Detect);
    match change {
        Change::Load | Change::Detect => {}
        Change::Add(kind) => add_installation(&registry, &kind, |title| {
            rfd::FileDialog::new().set_title(title).pick_folder()
        })?,
        Change::Remove(id) => registry.remove_source(&id).map_err(folder_error)?,
    }
    let list = registry.sources().map_err(folder_error)?;
    Ok(list
        .into_iter()
        .enumerate()
        .map(|(i, source)| {
            // Never probe client files on open or follow discovery hints to another store.
            let status = if !detect {
                ""
            } else if source.is_readable() {
                " · Available"
            } else {
                " · Unavailable"
            };
            let mut label = format!("{} · osu!{}{status}\n{}", i + 1, source.kind, source.root);
            if let Some(songs) = &source.songs {
                label.push_str("\nSongs · ");
                label.push_str(songs);
            }
            (source.id(), label)
        })
        .collect())
}

pub(crate) struct Session {
    timer: Timer,
    initial: Option<Options>,
    existed: bool,
    root: std::path::PathBuf,
}
impl Session {
    pub(crate) fn finish(self, ui: &Toolbox) -> std::io::Result<()> {
        self.timer.stop();
        if let Some(initial) = self.initial {
            save(&self.root, &initial, snapshot(ui), self.existed)?;
        }
        Ok(())
    }
}
pub(crate) fn connect(ui: &Toolbox) -> Result<Session, Box<dyn std::error::Error>> {
    let root = crate::data_root().ok_or("No local storage")?;
    let p = ui.global::<Preferences>();
    let loaded = read(&root);
    let writable = loaded.is_ok();
    let existed = matches!(loaded, Ok(Some(_)));
    if let Ok(Some(opts)) = loaded {
        ui.global::<ThemeState>().set_choice(opts.theme);
        p.set_layout(opts.layout);
        p.set_overlay(opts.overlay);
        ui.global::<crate::bindings::MusicState>()
            .set_volume(f32::from(opts.volume) / 100.);
        p.set_username(opts.username.into());
        ui.set_favorites(opts.favorites.into());
        ui.set_shortcuts(
            Rc::new(VecModel::from(
                opts.shortcuts
                    .into_iter()
                    .map(SharedString::from)
                    .collect::<Vec<_>>(),
            ))
            .into(),
        );
    }
    if !writable {
        p.set_status("Settings could not be read. Changes apply to this window only.".into());
    }
    let initial = writable.then(|| snapshot(ui));
    let weak = ui.as_weak();
    p.on_save_username(move |name| {
        let Some(ui) = weak.upgrade() else { return };
        let p = ui.global::<Preferences>();
        let value = name.trim();
        if value.chars().count() > 15 || value.chars().any(char::is_control) {
            p.set_status("Enter up to 15 characters.".into());
            return;
        }
        p.set_username(value.into());
        p.set_draft(value.into());
        p.set_original(value.into());
        p.set_status(
            if writable {
                "Default player updated."
            } else {
                "Default player applies to this window only."
            }
            .into(),
        );
    });
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    let weak = ui.as_weak();
    let ids = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let active = ids.clone();
    // Capture the host root here. Test roots are thread-local.
    let base = root.clone();
    std::thread::spawn(move || {
        for change in rx {
            let detect = matches!(change, Change::Detect);
            let result = registry(&base, change);
            let active = active.clone();
            if weak
                .upgrade_in_event_loop(move |ui| {
                    let p = ui.global::<Preferences>();
                    p.set_folders_busy(false);
                    match result {
                        Ok(rows) => {
                            let (keys, labels): (Vec<_>, Vec<SharedString>) =
                                rows.into_iter().map(|(k, v)| (k, v.into())).unzip();
                            if let Ok(mut ids) = active.lock() {
                                *ids = keys;
                            }
                            p.set_folder_status(if detect && labels.is_empty() {
                                "No registered folders to check. Use Add installation.".into()
                            } else {
                                Default::default()
                            });
                            p.set_folders(Rc::new(VecModel::from(labels)).into());
                        }
                        Err(e) => p.set_folder_status(e.into()),
                    }
                })
                .is_err()
            {
                break;
            }
        }
    });
    let weak = ui.as_weak();
    let submit = Rc::new(move |change| {
        let Some(ui) = weak.upgrade() else { return };
        let p = ui.global::<Preferences>();
        if p.get_folders_busy() {
            return;
        }
        if tx.try_send(change).is_ok() {
            p.set_folders_busy(true);
            p.set_folder_status(Default::default());
        } else {
            p.set_folder_status("Folder settings unavailable. Reopen Settings.".into());
        }
    });
    let detect = submit.clone();
    p.on_detect_folders(move || detect(Change::Detect));
    let add = submit.clone();
    p.on_add_folder(move |kind| {
        add(Change::Add(kind.into()));
    });
    let remove = submit.clone();
    p.on_remove_folder(move |i| {
        if let Ok(ids) = ids.lock()
            && let Some(id) = ids.get(i as usize)
        {
            remove(Change::Remove(id.clone()));
        }
    });
    let timer = Timer::default();
    let weak = ui.as_weak();
    let mut visible = false;
    timer.start(TimerMode::Repeated, Duration::from_millis(180), move || {
        let Some(ui) = weak.upgrade() else { return };
        if !visible && ui.get_settings_open() {
            submit(Change::Load);
        }
        visible = ui.get_settings_open();
    });
    Ok(Session {
        timer,
        initial,
        existed,
        root,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, sync::Barrier, thread};

    #[test]
    fn separate_songs_requires_both_choices_and_can_return_to_default()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let registry = FolderRegistry::open(&dir.path().join("settings"))?;
        let game = dir.path().join("stable");
        let songs = dir.path().join("separate");
        fs::create_dir(&game)?;
        fs::create_dir(&songs)?;
        fs::write(game.join("scores.db"), b"fixture")?;

        let mut cancelled = [game.clone()].into_iter();
        assert!(add_installation(&registry, "stable-custom", |_| cancelled.next()).is_err());
        assert!(registry.sources()?.is_empty());

        let mut choices = [game.clone(), songs.clone()].into_iter();
        add_installation(&registry, "stable-custom", |_| choices.next())?;
        let saved = registry.sources()?;
        assert_eq!(saved.len(), 1);
        assert_eq!(
            saved[0].songs.as_deref().map(Path::new),
            Some(osu_media::selected_directory(&songs)?.as_path())
        );
        add_installation(&registry, "stable", |_| Some(game.clone()))?;
        let updated = registry.sources()?;
        assert_eq!(updated.len(), 1);
        assert_eq!(updated[0].id(), saved[0].id());
        assert!(updated[0].songs.is_none());
        Ok(())
    }

    #[test]
    fn manual_detection_only_checks_registered_paths_and_retains_offline_grants()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let parent = osu_media::selected_directory(dir.path())?;
        let root = parent.join("dev.acrawford.osu-toolbox.slint");
        fs::create_dir(&root)?;
        let shared = toolbox_storage::shared_home(&parent.join(toolbox_storage::SCORE_HOSTS[0]));
        assert_eq!(toolbox_storage::shared_home(&root), shared);
        let folders = FolderRegistry::open(&shared)?;
        let game = root.join("lazer");
        fs::create_dir(&game)?;
        fs::write(game.join("client.realm"), b"fixture")?;
        fs::write(game.join("scores.db"), b"unregistered")?;
        assert!(registry(&root, Change::Detect)?.is_empty());
        add_installation(&folders, "lazer", |_| Some(game.clone()))?;
        let loaded = registry(&root, Change::Load)?;
        assert_eq!(loaded.len(), 1);
        assert!(!loaded[0].1.contains(" · Available"));
        let checked = registry(&root, Change::Detect)?;
        assert_eq!(checked.len(), 1);
        assert!(checked[0].1.contains(" · Available"));
        fs::rename(&game, root.join("offline"))?;
        let offline = registry(&root, Change::Detect)?;
        assert_eq!(offline[0].0, loaded[0].0);
        assert!(offline[0].1.contains(" · Unavailable"));
        assert_eq!(registry(&root, Change::Load)?, loaded);
        Ok(())
    }

    fn defaults() -> Options {
        Options {
            theme: 0,
            layout: 0,
            favorites: "|".into(),
            shortcuts: Vec::new(),
            username: String::new(),
            overlay: false,
            volume: default_volume(),
        }
    }

    #[test]
    fn unchanged_window_skips_storage_and_writer_excludes_other_handles() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = osu_media::selected_directory(dir.path())?;
        save(&root, &defaults(), defaults(), false)?;
        assert_eq!(fs::read_dir(&root)?.count(), 0);

        let guard = writer(&root)?;
        let second = osu_media::open_file(&root.join("preferences-v1.lock"))?;
        assert!(matches!(second.try_lock(), Err(TryLockError::WouldBlock)));
        drop(guard);
        second.try_lock()?;
        Ok(())
    }

    #[test]
    fn simultaneous_first_saves_keep_both_windows_edits() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = osu_media::selected_directory(dir.path())?;
        let ready = Barrier::new(2);
        thread::scope(|scope| {
            let first = scope.spawn(|| {
                ready.wait();
                save(
                    &root,
                    &defaults(),
                    Options {
                        theme: 2,
                        favorites: "|chart|".into(),
                        overlay: true,
                        volume: 37,
                        ..defaults()
                    },
                    false,
                )
            });
            ready.wait();
            let second = save(
                &root,
                &defaults(),
                Options {
                    layout: 3,
                    username: "Example".into(),
                    shortcuts: vec!["replay-viewer".into()],
                    ..defaults()
                },
                false,
            );
            first.join().expect("first writer panicked")?;
            second
        })?;
        let saved = read(&root)?.expect("missing merged settings");
        assert_eq!(saved.theme, 2);
        assert_eq!(saved.layout, 3);
        assert_eq!(saved.favorites, "|chart|");
        assert_eq!(saved.shortcuts, ["replay-viewer"]);
        assert_eq!(saved.username, "Example");
        assert!(saved.overlay);
        assert_eq!(saved.volume, 37);
        Ok(())
    }

    #[test]
    fn conflicting_edits_are_atomic_and_matching_edits_can_retry() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = osu_media::selected_directory(dir.path())?;
        let path = root.join(FILE_NAME);
        fs::write(&path, serde_json::to_vec(&defaults())?)?;
        save(
            &root,
            &defaults(),
            Options {
                layout: 1,
                ..defaults()
            },
            true,
        )?;
        let prior = fs::read(&path)?;
        let error = save(
            &root,
            &defaults(),
            Options {
                theme: 3,
                layout: 2,
                ..defaults()
            },
            true,
        )
        .expect_err("conflicting layout");
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&path)?, prior);
        save(
            &root,
            &defaults(),
            Options {
                theme: 3,
                layout: 1,
                ..defaults()
            },
            true,
        )?;
        let saved = read(&root)?.expect("missing settings");
        assert_eq!((saved.theme, saved.layout), (3, 1));
        Ok(())
    }

    #[test]
    fn missing_or_damaged_settings_are_never_replaced_by_a_stale_window() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = osu_media::selected_directory(dir.path())?;
        let path = root.join(FILE_NAME);
        let attempt = || {
            save(
                &root,
                &defaults(),
                Options {
                    overlay: true,
                    ..defaults()
                },
                true,
            )
        };
        assert!(attempt().is_err());
        assert!(!path.try_exists()?);
        for data in [
            b"{".to_vec(),
            vec![0; MAX_BYTES + 1],
            serde_json::to_vec(&Options {
                theme: 10,
                ..defaults()
            })?,
        ] {
            fs::write(&path, &data)?;
            assert!(attempt().is_err());
            assert_eq!(fs::read(&path)?, data);
        }
        Ok(())
    }
}
