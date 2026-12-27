//! Stable tournament files are prepared only in the caller's disposable export.
//! Starting the separately installed game is a distinct, native-only decision.
use crate::managed::{LOCAL_ONLY, Reply, archive, blocking, skins};
use std::{
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
};
use tauri::Window;
use tauri_plugin_dialog::DialogExt;

const WRITE: &str = "Could not create the host files in the new export folder.";
const SKIN: &str = "Choose a local .osk containing skin images, sounds or skin.ini.";
const GUIDE: &str = "Host setup.txt";
const SETUP: &str = "osu!tourney setup for Windows\r\n\r\n\
1. Use an account with active osu!supporter. Copy the official stable osu!.exe into an empty folder separate from your usual game. Run it there to set up a fresh installation.\r\n\
2. Sign in inside osu! and enable Remember Username and Remember Password. Never share the signed-in folder.\r\n";

fn create(path: &Path, bytes: &[u8]) -> Reply<()> {
    let parent = path.parent().ok_or(WRITE)?;
    if !osu_media::pinned_directory(parent) {
        return Err(WRITE);
    }
    let mut file = File::create_new(path).map_err(|_| WRITE)?;
    file.write_all(bytes).map_err(|_| WRITE)
}

/// Called only on a new, unpublished staging directory. The caller discards
/// the entire export on failure, including any partially expanded assets.
pub(super) fn prepare(
    root: &Path,
    acronym: &str,
    team_size: u8,
    ipc: bool,
    skin: Option<&Path>,
) -> Result<usize, String> {
    let acronym = acronym.trim_matches(' ');
    if !(1..=8).contains(&team_size)
        || acronym.is_empty()
        || acronym.len() > 32
        || acronym.contains('=')
        || acronym.chars().any(char::is_control)
    {
        return Err("Use 1–8 players per team and a short, single-line tournament acronym.".into());
    }
    let config = format!("TeamSize = {team_size}\r\nacronym = {acronym}\r\n");
    create(&root.join("tournament.cfg"), config.as_bytes())?;
    let mut guide = String::from(SETUP);
    if ipc {
        create(&root.join("ipc.txt"), &[])?;
        guide.push_str(
            "For the optional lazer overlay, select Cutting Edge (Experimental) in stable.\r\n",
        );
    }
    let count = skin.map_or(Ok(0), |path| unpack(root, path))?;
    if count > 0 {
        guide.push_str("Copy Skins/Tournament into this separate installation's Skins folder, select Tournament in osu! and check the artwork.\r\n");
    }
    guide.push_str("3. Close osu! completely. Move any newly created collection.db in the separate installation to a backup first. Copy Songs, collection.db, tournament.cfg and Host setup.txt into that separate folder. Cancel if asked to replace existing data.\r\n");
    if ipc {
        guide.push_str("Copy the empty ipc.txt alongside tournament.cfg. Launch lazer separately with --tournament and select this folder as its IPC source.\r\n");
    }
    guide.push_str("4. Start the separate osu!.exe again. Check the pool, teams and lobby in osu!tourney before broadcasting.\r\n\r\nhttps://osu.ppy.sh/wiki/en/osu!_tournament_client/osu!tourney/Setup\r\n");
    create(&root.join(GUIDE), guide.as_bytes())?;
    Ok(count)
}

/// The caller holds the shared dialog lock. Paths never leave this worker.
pub(super) fn pick_skin(window: &Window) -> Result<Option<PathBuf>, String> {
    let selected = window
        .dialog()
        .file()
        .set_parent(window)
        .set_title("Choose a tournament skin")
        .add_filter("osu! skin", &["osk"])
        .blocking_pick_file();
    selected
        .map(|file| file.into_path().map_err(|_| LOCAL_ONLY.to_owned()))
        .transpose()
}

// Import only flat legacy assets. A wrapper directory may supply the whole
// skin, but a member's directory is never used as an output path.
fn unpack(root: &Path, path: &Path) -> Reply<usize> {
    if !path.is_absolute()
        || !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("osk"))
    {
        return Err(SKIN);
    }
    const LIMIT: u64 = 144 << 20;
    let mut zip = archive::open_skin(path, LIMIT, 4096)?;
    let output = root.join("Skins").join("Tournament");
    fs::create_dir(root.join("Skins")).map_err(|_| WRITE)?;
    fs::create_dir(&output).map_err(|_| WRITE)?;
    let mut budget = 128 << 20;
    let mut work = 0_u64;
    let mut count = 0;
    let mut folder = None;
    let mut names = std::collections::BTreeSet::new();
    for index in 0..zip.len() {
        let entry = zip.by_index_raw(index).map_err(|_| SKIN)?;
        let raw = archive::skin_name(&entry)?;
        if raw.ends_with(['/', '\\']) {
            continue;
        }
        let name = skins::asset_name(&raw)?;
        let (prefix, leaf) = name.rsplit_once('/').unwrap_or(("", &name));
        let key = leaf.to_lowercase();
        let limit = match key.rsplit_once('.') {
            Some(("skin", "ini")) => 256 << 10,
            Some((stem, "png" | "jpg" | "jpeg" | "wav" | "ogg" | "mp3")) if !stem.is_empty() => {
                16 << 20
            }
            _ => continue,
        };
        if !names.insert(key) || folder.get_or_insert_with(|| prefix.to_owned()) != prefix {
            return Err("Choose a single skin with unique asset filenames in one folder.");
        }
        work = work
            .checked_add(entry.compressed_size())
            .filter(|n| *n <= LIMIT)
            .ok_or(SKIN)?;
        drop(entry);
        let bytes = archive::read_skin(&mut zip, index, limit.min(budget))?;
        budget -= bytes.len();
        if bytes.starts_with(b"MZ") || bytes.starts_with(b"\x7fELF") {
            return Err("The selected skin contains a program disguised as an asset.");
        }
        create(&output.join(leaf), &bytes)?;
        count += 1;
    }
    if count == 0 {
        return Err(SKIN);
    }
    Ok(count)
}

fn operator(window: &Window) -> Reply<()> {
    (window.label() == "main")
        .then_some(())
        .ok_or("Use the main Tournament Client window.")
}

/// Request the fixed official stable installer in the default browser.
///
/// # Errors
/// Rejects secondary windows and browser launch failures.
#[tauri::command]
pub async fn tournament_stable_download(window: Window) -> Result<(), String> {
    operator(&window)?;
    blocking(window, |_, _| {
        opener::open("https://m1.ppy.sh/r/osu!install.exe")
            .map_err(|_| "Open the stable download at osu.ppy.sh/home/download.")
    })
    .await
    .map_err(String::from)
}

/// Ask the operator to select and approve a dedicated stable executable.
///
/// # Errors
/// Rejects secondary windows, unsuitable local selections and launch failures.
#[tauri::command]
pub async fn tournament_stable_launch(window: Window) -> Result<bool, String> {
    operator(&window)?;
    #[cfg(windows)]
    return launch::choose(window).await.map_err(String::from);
    #[cfg(not(windows))]
    Err("Launch osu!stable on the Windows broadcast computer.".into())
}

#[cfg(any(windows, test))]
mod launch;
#[cfg(test)]
mod tests;
