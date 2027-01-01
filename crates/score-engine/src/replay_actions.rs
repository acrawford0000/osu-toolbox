//! Open and reveal files previously exported and verified by Explorer.

use std::{
    collections::VecDeque,
    fs,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    time::SystemTime,
};

use rusqlite::{Connection, OptionalExtension};
use rusqlite::{TransactionBehavior, params};
use serde::{Deserialize, Serialize};

const SETTINGS_KEY: &str = "replay_launchers_v1";
const RECENT_EXPORTS: usize = 128;

use osu_scores::Client;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
/// Application selected to open a verified replay.
pub enum Destination {
    /// The system association for .osr files.
    #[default]
    Default,
    /// Configured stable executable.
    Stable,
    /// Configured lazer executable.
    Lazer,
}

impl Destination {
    fn client(self) -> Option<Client> {
        match self {
            Self::Default => None,
            Self::Stable => Some(Client::Stable),
            Self::Lazer => Some(Client::Lazer),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Launchers {
    stable: Option<PathBuf>,
    lazer: Option<PathBuf>,
    preferred: Destination,
}

impl Launchers {
    pub fn preferred(&self) -> Destination {
        self.preferred
    }

    pub fn launcher(&self, client: Client) -> Option<&Path> {
        match client {
            Client::Stable => self.stable.as_deref(),
            Client::Lazer => self.lazer.as_deref(),
        }
    }

    pub fn set_launcher(&mut self, client: Client, path: Option<PathBuf>) {
        if path.is_none() && self.preferred.client() == Some(client) {
            self.preferred = Destination::Default;
        }
        match client {
            Client::Stable => self.stable = path,
            Client::Lazer => self.lazer = path,
        }
    }

    pub fn prefer(&mut self, destination: Destination) -> Result<(), String> {
        if let Some(client) = destination.client()
            && self.launcher(client).is_none()
        {
            return Err(format!("Choose the {} launcher first.", client.label()));
        }
        self.preferred = destination;
        Ok(())
    }
}

pub fn read_settings(db: &Connection) -> Result<Launchers, String> {
    let saved: Option<String> = db
        .query_row(
            "SELECT data FROM metadata WHERE key=?1",
            [SETTINGS_KEY],
            |r| r.get(0),
        )
        .optional()
        .map_err(|err| format!("Could not read replay settings: {err}"))?;
    saved.map_or_else(
        || Ok(Launchers::default()),
        |data| {
            serde_json::from_str(&data)
                .map_err(|err| format!("Could not read replay launchers: {err}"))
        },
    )
}

pub(crate) fn edit_settings(
    db: &mut Connection,
    edit: impl FnOnce(&mut Launchers) -> Result<(), String>,
) -> Result<Launchers, String> {
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|err| format!("Could not start saving replay settings: {err}"))?;
    let mut settings = read_settings(&tx)?;
    edit(&mut settings)?;
    let json = serde_json::to_string(&settings)
        .map_err(|err| format!("Could not encode replay settings: {err}"))?;
    tx.execute(
        "INSERT OR REPLACE INTO metadata(key,data) VALUES(?1,?2)",
        params![SETTINGS_KEY, json],
    )
    .map_err(|err| format!("Could not save replay settings: {err}"))?;
    tx.commit()
        .map_err(|err| format!("Could not finish saving replay settings: {err}"))?;
    Ok(settings)
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ExportedFile {
    canonical_path: PathBuf,
    bytes: u64,
    modified: SystemTime,
}

impl ExportedFile {
    fn read(path: &Path) -> Result<Self, String> {
        let canonical_path = path
            .canonicalize()
            .map_err(|err| format!("Could not locate the exported replay: {err}"))?;
        let metadata = fs::metadata(&canonical_path)
            .map_err(|err| format!("Could not verify the exported replay: {err}"))?;
        if !has_extension(&canonical_path, "osr") || !metadata.is_file() {
            return Err("The exported replay must be an .osr file.".into());
        }
        Ok(Self {
            canonical_path,
            bytes: metadata.len(),
            modified: metadata
                .modified()
                .map_err(|err| format!("Could not verify the replay's write time: {err}"))?,
        })
    }
}

#[derive(Clone, Default)]
pub struct ReplayActions {
    exports: Arc<Mutex<VecDeque<(PathBuf, ExportedFile)>>>,
}

impl ReplayActions {
    /// Register a replay only after the verified export was written successfully.
    pub fn record_export(&self, path: &Path) {
        let Ok(export) = ExportedFile::read(path) else {
            return;
        };
        if let Ok(mut entries) = self.exports.lock() {
            entries.retain(|(key, _)| key != path);
            if entries.len() >= RECENT_EXPORTS {
                entries.pop_front();
            }
            entries.push_back((path.to_path_buf(), export));
        }
    }

    /// Revalidate a file recorded after export and return a shell-compatible path.
    pub fn exported_path(&self, path: &Path) -> Result<PathBuf, String> {
        self.verified_export(path).map(shell_path)
    }

    /// Resolve an explicit game's launcher after revalidating the exported replay.
    /// Returns false if the caller should use the system file association.
    pub fn open_with(
        &self,
        settings: &Launchers,
        destination: Destination,
        path: &Path,
    ) -> Result<bool, String> {
        let Some(client) = destination.client() else {
            return Ok(false);
        };
        let launch = launch_explicit(settings, client, &self.exported_path(path)?)?;
        // Direct exports retain the immediate Launch Services error. Imports
        // instead monitor /usr/bin/open during their normal confirmation wait.
        #[cfg(target_os = "macos")]
        if settings
            .launcher(client)
            .is_some_and(|path| has_extension(path, "app"))
        {
            let mut launch = launch;
            if let Some(child) = launch.0.as_mut() {
                let status = child
                    .wait()
                    .map_err(|err| format!("Could not open {}: {err}", client.label()))?;
                launch.0 = None;
                if !status.success() {
                    return Err(format!(
                        "macOS could not open this replay with {} ({status}).",
                        client.label()
                    ));
                }
            }
            return Ok(true);
        }
        drop(launch);
        Ok(true)
    }

    fn verified_export(&self, path: &Path) -> Result<PathBuf, String> {
        // Reject paths outside the export registry before performing filesystem lookup.
        let saved = self
            .exports
            .lock()
            .map_err(|_| "Could not read recent replay exports.".to_owned())?
            .iter()
            .find(|(key, _)| key == path)
            .map(|(_, export)| export.clone())
            .ok_or("Export this replay again to open it from Explorer.")?;
        let current = ExportedFile::read(path)?;
        if current != saved {
            return Err("The replay file changed after export. Export it again to open it.".into());
        }
        Ok(saved.canonical_path)
    }
}

fn has_extension(path: &Path, extension: &str) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case(extension))
}

pub fn verified_launcher(path: &Path) -> Result<PathBuf, String> {
    // Keep the absolute path chosen by the native dialog. Unix launcher symlinks
    // are common, and using their path preserves the app's invocation name.
    if !path.is_absolute() {
        return Err("Choose the full path to an installed osu! launcher.".into());
    }
    let metadata =
        fs::metadata(path).map_err(|err| format!("Could not find the selected launcher: {err}"))?;
    #[cfg(windows)]
    if metadata.is_file()
        && has_extension(path, "exe")
        && has_extension(&path.canonicalize().map_err(|err| err.to_string())?, "exe")
    {
        return Ok(path.to_path_buf());
    }
    #[cfg(target_os = "macos")]
    if metadata.is_dir() && has_extension(path, "app") {
        return Ok(path.to_path_buf());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.is_file() && metadata.permissions().mode() & 0o111 != 0 {
            return Ok(path.to_path_buf());
        }
    }
    Err("Choose an executable osu! launcher or a supported application bundle.".into())
}

fn launch_command(launcher: &Path, replay: &Path) -> Command {
    #[cfg(target_os = "macos")]
    if has_extension(launcher, "app") {
        let mut command = Command::new("/usr/bin/open");
        command.arg("-a").arg(launcher).arg(replay);
        return command;
    }
    let mut command = Command::new(launcher);
    command.arg(replay);
    #[cfg(windows)]
    if let Some(install) = launcher.parent() {
        // Stable installations can use their working directory for game data.
        command.current_dir(install);
    }
    command
}

pub(super) fn shell_path(path: PathBuf) -> PathBuf {
    #[cfg(windows)]
    if let Some(text) = path.to_str() {
        // Canonical paths from the export are extended Win32 paths. Windows
        // file associations and older game clients expect conventional DOS/UNC.
        if let Some(unc) = text.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{unc}"));
        }
        if let Some(dos) = text.strip_prefix(r"\\?\")
            && dos.as_bytes().get(1) == Some(&b':')
        {
            return PathBuf::from(dos);
        }
    }
    path
}

// Importers observe the launcher only while waiting for a game confirmation.
// A successful exit can mean the launcher handed off to an existing client.
pub(super) struct Launch(Option<Child>);

impl Launch {
    pub(super) fn check(&mut self) -> Result<(), String> {
        let Some(child) = &mut self.0 else {
            return Ok(());
        };
        if let Some(status) = child
            .try_wait()
            .map_err(|_| "Could not check the launcher. Check the game before retrying.")?
        {
            self.0 = None;
            if !status.success() {
                return Err("The launcher exited with an error. Check the game and retry.".into());
            }
        }
        Ok(())
    }
}

// Windows releases the process handle on drop. Reap a live child on Unix
// without making the caller wait for the player to close the game.
#[cfg(unix)]
impl Drop for Launch {
    fn drop(&mut self) {
        if let Some(mut child) = self.0.take() {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
    }
}

pub(super) fn launch_explicit(
    settings: &Launchers,
    client: Client,
    replay: &Path,
) -> Result<Launch, String> {
    let launcher = settings.launcher(client).ok_or_else(|| {
        format!(
            "Choose an {} launcher in Library & settings first.",
            client.label()
        )
    })?;
    let launcher = verified_launcher(launcher).map_err(|err| {
        format!(
            "{err} Choose the {} launcher again in Library & settings.",
            client.label()
        )
    })?;
    let mut command = launch_command(&launcher, replay);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let child = command
        .spawn()
        .map_err(|err| format!("Could not open {}: {err}", client.label()))?;
    Ok(Launch(Some(child)))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempFolder(PathBuf);

    impl TempFolder {
        fn new() -> Self {
            let stamp = SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path =
                std::env::temp_dir().join(format!("sx-replay-{}-{stamp}", std::process::id()));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempFolder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn only_unchanged_session_exports_can_be_opened() {
        let dir = TempFolder::new();
        let replay = dir.0.join("Space & ü - replay.osr");
        let other = dir.0.join("Other.osr");
        fs::write(&replay, b"valid export fixture").unwrap();
        fs::write(&other, b"separate osr file").unwrap();
        let actions = ReplayActions::default();
        actions.record_export(&replay);
        assert_eq!(
            actions.verified_export(&replay).unwrap(),
            replay.canonicalize().unwrap()
        );
        assert!(
            actions
                .verified_export(&other)
                .unwrap_err()
                .contains("Export this replay again")
        );
        fs::write(&replay, b"replacement with a different length").unwrap();
        assert!(
            actions
                .verified_export(&replay)
                .unwrap_err()
                .contains("changed after export")
        );
        fs::remove_file(&replay).unwrap();
        assert!(
            actions
                .verified_export(&replay)
                .unwrap_err()
                .contains("Could not locate")
        );
    }

    #[test]
    fn detects_asynchronous_launcher_failure_without_opening_a_game() {
        // Use the native test runner as a disposable launcher. Neither argument
        // executes tests, and both cases succeed at the OS spawn boundary.
        let mut settings = Launchers::default();
        settings.set_launcher(Client::Lazer, Some(std::env::current_exe().unwrap()));
        for (argument, success) in [("--invalid-launcher-fixture", false), ("--help", true)] {
            let mut process =
                launch_explicit(&settings, Client::Lazer, Path::new(argument)).unwrap();
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            let status = loop {
                let state = process.check();
                if state.is_err() || process.0.is_none() {
                    break state;
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "launcher did not exit"
                );
                std::thread::sleep(std::time::Duration::from_millis(10));
            };
            assert_eq!(status.is_ok(), success);
            if let Err(message) = status {
                assert!(message.contains("retry"));
                assert!(!message.contains(argument));
            }
        }
    }

    #[test]
    fn explicit_launch_passes_the_replay_as_one_plain_argument() {
        let program = PathBuf::from(if cfg!(windows) {
            "C:\\Game install\\osu!.exe"
        } else {
            "/Games/Game install/osu!.AppImage"
        });
        let replay = PathBuf::from(if cfg!(windows) {
            "C:\\Replays & games\\ø, & safe.osr"
        } else {
            "/Replays & games/ø, & safe.osr"
        });
        let command = launch_command(&program, &replay);
        assert_eq!(command.get_program(), program.as_os_str());
        assert_eq!(command.get_args().collect::<Vec<_>>(), [replay.as_os_str()]);
    }

    #[cfg(windows)]
    #[test]
    fn game_associations_receive_standard_dos_and_unc_paths() {
        assert_eq!(
            shell_path(PathBuf::from(r"\\?\C:\Replays\test.osr")),
            PathBuf::from(r"C:\Replays\test.osr")
        );
        assert_eq!(
            shell_path(PathBuf::from(r"\\?\UNC\server\share\test.osr")),
            PathBuf::from(r"\\server\share\test.osr")
        );
    }

    #[test]
    fn clearing_the_preferred_client_preserves_the_other_launcher() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE metadata(key TEXT PRIMARY KEY,data TEXT NOT NULL)")
            .unwrap();
        let stable = PathBuf::from("selected-stable.exe");
        let lazer = PathBuf::from("selected-lazer.exe");
        assert_eq!(read_settings(&db).unwrap().preferred, Destination::Default);
        assert!(edit_settings(&mut db, |value| value.prefer(Destination::Stable)).is_err());
        edit_settings(&mut db, |value| {
            value.set_launcher(Client::Stable, Some(stable));
            value.set_launcher(Client::Lazer, Some(lazer.clone()));
            value.prefer(Destination::Stable)
        })
        .unwrap();
        assert_eq!(read_settings(&db).unwrap().preferred, Destination::Stable);
        edit_settings(&mut db, |value| {
            value.set_launcher(Client::Stable, None);
            Ok(())
        })
        .unwrap();
        let settings = read_settings(&db).unwrap();
        assert_eq!(settings.preferred, Destination::Default);
        assert!(settings.launcher(Client::Stable).is_none());
        assert_eq!(settings.launcher(Client::Lazer), Some(lazer.as_path()));
    }
}
