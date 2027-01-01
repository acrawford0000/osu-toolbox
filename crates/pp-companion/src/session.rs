mod locations;
use super::Result;
use serde::{Deserialize, Serialize};
use std::{
    env,
    fs::File,
    hash::{DefaultHasher, Hash, Hasher},
    io::Read,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};

/// Companions have fixed names. A webview never supplies a path or arguments.
#[derive(Debug, Copy, Clone, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Program {
    /// Independently installed tosu.
    Tosu,
    /// JKPS for Windows.
    Jkps,
}
impl Program {
    fn executable(self) -> &'static str {
        match self {
            Self::Tosu if cfg!(windows) => "tosu.exe",
            Self::Tosu => "tosu",
            Self::Jkps => "JKPS.exe",
        }
    }
    fn matches(self, name: &std::ffi::OsStr) -> bool {
        name.eq_ignore_ascii_case(self.executable())
    }
}
/// Native handles and grants expire with the Toolbox session.
#[derive(Default)]
pub struct Session {
    settings: Option<(PathBuf, locations::Locations)>,
    tosu: Slot,
    jkps: Slot,
    themes: Vec<(PathBuf, Theme)>,
    active_theme: Option<usize>,
}
#[derive(Default)]
struct Slot {
    selected: Option<PathBuf>,
    child: Option<Child>,
}
/// Installation and ownership flags. No file paths or process IDs cross IPC.
#[derive(Serialize)]
pub struct Report {
    installed: bool,
    owned: bool,
    external: bool,
    multiple: bool,
}
/// Non-sensitive style sample from a user-chosen JKPS.cfg.
#[derive(Serialize, Clone, Debug)]
pub struct Theme {
    // Session-only change indicator. Never grant access based on this value.
    #[serde(skip)]
    revision: u64,
    /// Sequential session label without local folder names.
    pub name: String,
    /// RGB button tint.
    pub color: String,
    /// RGB button text color.
    pub text: String,
}
fn color(input: &str) -> Option<String> {
    let mut channels = input.split(',').map(|part| part.trim().parse::<u8>().ok());
    let [r, g, b] = [channels.next()??, channels.next()??, channels.next()??];
    Some(format!("#{r:02x}{g:02x}{b:02x}"))
}
fn theme(path: &Path, index: usize) -> Result<Theme> {
    let folder = path.parent().ok_or(INVALID)?;
    if !path
        .file_name()
        .is_some_and(|v| v.eq_ignore_ascii_case("JKPS.cfg"))
        || !osu_media::pinned_directory(folder)
    {
        return Err(INVALID);
    }
    let file = osu_media::safe_file(folder, path).ok_or(INVALID)?;
    let data = osu_media::read_file(&file, 512 * 1024)
        .map_err(|_| "Cannot open JKPS.cfg (512 KiB maximum).")?;
    let mut section = "";
    let (mut tint, mut text) = (None, None);
    let source = String::from_utf8_lossy(&data);
    for line in source.lines().map(str::trim) {
        if line.starts_with('[') {
            section = line;
        }
        if let Some((label, value)) = line.split_once(':') {
            match (section, label.trim()) {
                ("[Button graphics]", "Texture color") => tint = color(value),
                ("[Buttons text]", "Text color") => text = color(value),
                _ => {}
            }
        }
    }
    if tint.is_none() && text.is_none() {
        return Err("No readable JKPS button colors. Pick a compatible JKPS.cfg.");
    }
    let mut revision = DefaultHasher::new();
    data.hash(&mut revision);
    Ok(Theme {
        revision: revision.finish(),
        name: format!("Local theme {index}"),
        color: tint.unwrap_or_else(|| "#1e1e1e".into()),
        text: text.unwrap_or_else(|| "#ffffff".into()),
    })
}
const INVALID: &str =
    "Select an original local file in a regular folder. Linked files are unsupported.";
fn executable(program: Program, path: &Path) -> Result<File> {
    let folder = path.parent().ok_or(INVALID)?;
    #[cfg(windows)]
    if !matches!(path.components().next(),Some(std::path::Component::Prefix(p)) if matches!(p.kind(),std::path::Prefix::Disk(_)))
    {
        return Err(INVALID);
    }
    if program == Program::Jkps && !cfg!(windows) {
        return Err("JKPS requires Windows.");
    }
    if !path.file_name().is_some_and(|n| program.matches(n))
        || !osu_media::pinned_directory(folder)
        || osu_media::safe_file(folder, path).is_none()
    {
        return Err(INVALID);
    }
    let mut file = osu_media::open_file(path).map_err(|_| INVALID)?;
    let mut header = [0; 4];
    file.read_exact(&mut header).map_err(|_| INVALID)?;
    if (cfg!(windows) && !header.starts_with(b"MZ"))
        || (cfg!(target_os = "linux") && header != *b"\x7fELF")
    {
        return Err(INVALID);
    }
    Ok(file)
}
// Keep the approved file open across the native dialog. A path can point to
// a different executable by the time the user confirms.
fn launch_identity(
    program: Program,
    path: &Path,
) -> Result<(same_file::Handle, u64, std::time::SystemTime)> {
    let file = executable(program, path)?;
    let metadata = file.metadata().map_err(|_| INVALID)?;
    Ok((
        same_file::Handle::from_file(file).map_err(|_| INVALID)?,
        metadata.len(),
        metadata.modified().map_err(|_| INVALID)?,
    ))
}

fn discover(program: Program) -> Option<PathBuf> {
    let dir = match program {
        Program::Tosu => "tosu",
        Program::Jkps => "JKPS",
    };
    let mut candidates = Vec::new();
    for key in [
        "LOCALAPPDATA",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "USERPROFILE",
        "HOME",
    ] {
        if let Some(value) = env::var_os(key) {
            let root = PathBuf::from(value);
            if !root.is_absolute() {
                continue;
            }
            for sub in ["", "Programs", "Downloads", "Desktop"] {
                candidates.push(root.join(sub).join(dir).join(program.executable()));
            }
        }
    }
    #[cfg(target_os = "linux")]
    candidates.extend([
        PathBuf::from("/usr/bin/tosu"),
        PathBuf::from("/usr/local/bin/tosu"),
    ]);
    candidates
        .into_iter()
        .find(|path| path.is_file() && executable(program, path).is_ok())
}
fn instances() -> Result<Vec<(Program, u32)>> {
    let mut system = System::new().map_err(|_| "Process status unavailable.")?;
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().without_tasks(),
    );
    if system.processes().is_empty() {
        return Err("Cannot verify companion status.");
    }
    Ok(system
        .processes()
        .iter()
        .filter_map(|(pid, process)| {
            [Program::Tosu, Program::Jkps]
                .into_iter()
                .find(|app| app.matches(process.name()))
                .map(|app| (app, pid.as_u32()))
        })
        .collect())
}
impl Slot {
    fn reap(&mut self) -> Result<()> {
        if let Some(child) = self.child.as_mut()
            && child
                .try_wait()
                .map_err(|_| "Cannot check companion status.")?
                .is_some()
        {
            self.child = None;
        }
        Ok(())
    }
    fn report(&mut self, program: Program, found: &[(Program, u32)]) -> Result<Report> {
        self.reap()?;
        let external = found
            .iter()
            .filter(|(app, id)| {
                *app == program && self.child.as_ref().is_none_or(|c| c.id() != *id)
            })
            .count();
        if self.selected.is_none() {
            self.selected = discover(program);
        }
        let owned = self.child.is_some();
        Ok(Report {
            installed: self
                .selected
                .as_ref()
                .is_some_and(|p| executable(program, p).is_ok()),
            owned,
            external: external > 0,
            multiple: external + usize::from(owned) > 1,
        })
    }
}
pub(super) fn port_available(addr: std::net::SocketAddr) -> bool {
    std::net::TcpListener::bind(addr).is_ok()
}
impl Session {
    fn slot(&mut self, app: Program) -> &mut Slot {
        match app {
            Program::Tosu => &mut self.tosu,
            Program::Jkps => &mut self.jkps,
        }
    }
    /// Take one process snapshot and reap only children we started.
    /// # Errors
    /// Returns an error if the operating system cannot provide a snapshot.
    pub fn status(&mut self) -> Result<(Report, Report, Option<usize>)> {
        let found = instances()?;
        let tosu = self.tosu.report(Program::Tosu, &found)?;
        let jkps = self.jkps.report(Program::Jkps, &found)?;
        if !jkps.owned {
            self.active_theme = None;
        }
        Ok((tosu, jkps, self.active_theme))
    }
    /// Select a trusted executable through the native picker without launching it.
    /// # Errors
    /// Rejects mismatched names, links and unsupported platforms.
    pub fn locate(&mut self, program: Program, path: PathBuf) -> Result<()> {
        executable(program, &path)?;
        self.slot(program).selected = Some(path);
        Ok(())
    }
    /// Preview the button colors of a local theme without executing it.
    /// # Errors
    /// Rejects unknown or oversized configurations and limits retained grants.
    pub fn select_theme(&mut self, path: PathBuf) -> Result<usize> {
        let index = self
            .themes
            .iter()
            .enumerate()
            .position(|(i, (p, _))| p == &path && self.active_theme != Some(i + 1))
            .unwrap_or(self.themes.len());
        if index >= 16 {
            return Err("Up to 16 themes can be selected per session.");
        }
        let details = theme(&path, index + 1)?;
        if index == self.themes.len() {
            self.themes.push((path, details));
        } else {
            self.themes[index] = (path, details);
        }
        Ok(index + 1)
    }
    /// Get color previews in the same order as the numeric grants.
    pub fn themes(&self) -> Vec<Theme> {
        self.themes.iter().map(|(_, t)| t.clone()).collect()
    }
    fn checked_theme(&self, choice: usize) -> Result<&Path> {
        let (file, preview) = self
            .themes
            .get(choice.checked_sub(1).ok_or(INVALID)?)
            .ok_or(INVALID)?;
        if theme(file, choice)?.revision != preview.revision {
            return Err("JKPS.cfg changed. Select it again to refresh the preview.");
        }
        file.parent().ok_or(INVALID)
    }
    /// Confirm the executable and working directory natively. No shell or user arguments.
    /// # Errors
    /// Refuses duplicates, changed destinations and invalid grants.
    pub fn launch(
        &mut self,
        program: Program,
        choice: usize,
        confirm: impl FnOnce(&Path, &Path) -> Result<bool>,
    ) -> Result<bool> {
        let path = self
            .slot(program)
            .selected
            .clone()
            .ok_or("Locate the companion first.")?;
        let folder = if program == Program::Jkps && choice != 0 {
            self.checked_theme(choice)?
        } else {
            path.parent().ok_or(INVALID)?
        };
        let approved = launch_identity(program, &path)?;
        if !confirm(&path, folder)? {
            return Ok(false);
        }
        if launch_identity(program, &path)? != approved {
            return Err("The companion changed during confirmation. Locate it again.");
        }
        let found = instances()?;
        if program == Program::Jkps && choice != 0 {
            self.checked_theme(choice)?;
        }
        if !osu_media::pinned_directory(folder) {
            return Err(INVALID);
        }
        if program == Program::Jkps {
            for name in ["JKPS.cfg", "tmpJKPS.cfg", "JKPS_errlog.txt"] {
                let file = folder.join(name);
                match file.symlink_metadata() {
                    Ok(_) if osu_media::safe_file(folder, &file).is_some() => {}
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                    _ => return Err(INVALID),
                }
            }
        }
        if program == Program::Tosu && !port_available(([127, 0, 0, 1], 24050).into()) {
            return Err("Cannot confirm that port 24050 is available.");
        }
        #[cfg(target_os = "linux")]
        let mut command = {
            use std::os::{fd::AsRawFd, unix::process::CommandExt};
            // Execute the verified descriptor even if a rename races the final spawn.
            let fd = approved.0.as_file().as_raw_fd();
            let mut command = Command::new(format!("/proc/self/fd/{fd}"));
            command.arg0(&path);
            command
        };
        #[cfg(not(target_os = "linux"))]
        let mut command = Command::new(&path);
        command
            .current_dir(folder)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
        let slot = match program {
            Program::Tosu => &mut self.tosu,
            Program::Jkps => &mut self.jkps,
        };
        slot.reap()?;
        if slot.child.is_some() || found.iter().any(|(app, _)| *app == program) {
            return Err("Already running. Refresh the status instead of launching a duplicate.");
        }
        slot.child = Some(
            command
                .spawn()
                .map_err(|_| "Launch failed. Check the installation and permissions.")?,
        );
        if program == Program::Jkps {
            self.active_theme = Some(choice);
        }
        Ok(true)
    }
    /// Request a normal Windows window close, never a forced kill. Keep the
    /// owned Child handle alive while addressing the process to prevent PID reuse.
    /// # Errors
    /// An external process, denied close or timeout leaves the companion alone.
    pub fn close_jkps(&mut self) -> Result<()> {
        self.jkps.reap()?;
        #[cfg(windows)]
        {
            use std::{os::windows::process::CommandExt, time::Duration};
            let child = self
                .jkps
                .child
                .as_mut()
                .ok_or("Only the JKPS instance launched here can be closed.")?;
            let utility = PathBuf::from(env::var_os("SystemRoot").ok_or(INVALID)?)
                .join("System32/taskkill.exe");
            if !utility.is_absolute() {
                return Err(INVALID);
            }
            let mut request = Command::new(utility)
                .args(["/PID", &child.id().to_string()])
                .creation_flags(0x0800_0000)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|_| "Close JKPS from its window.")?;
            for _ in 0..50 {
                if request.try_wait().map_err(|_| INVALID)?.is_some()
                    && child.try_wait().map_err(|_| INVALID)?.is_some()
                {
                    self.jkps.child = None;
                    self.active_theme = None;
                    return Ok(());
                }
                std::thread::sleep(Duration::from_millis(80));
            }
            if request.try_wait().is_ok_and(|s| s.is_none()) {
                let _ = request.kill();
                let _ = request.wait();
            }
        }
        Err("JKPS did not exit. Close it in its own window.")
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    #[test]
    fn replacement_during_confirmation_invalidates_the_launch() -> std::io::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join(Program::Tosu.executable());
        let replacement = dir.path().join("replacement");
        std::fs::write(&path, b"\x7fELF")?;
        std::fs::write(&replacement, b"\x7fELF")?;
        let mut state = Session::default();
        assert_eq!(state.locate(Program::Tosu, path.clone()), Ok(()));
        let result = state.launch(Program::Tosu, 0, |selected, _| {
            std::fs::rename(&replacement, selected).map_err(|_| INVALID)?;
            Ok(true)
        });
        assert_eq!(
            result,
            Err("The companion changed during confirmation. Locate it again.")
        );
        Ok(())
    }

    #[test]
    fn a_silent_listener_is_a_conflict() -> std::io::Result<()> {
        let socket = std::net::TcpListener::bind(("127.0.0.1", 0))?;
        let address = socket.local_addr()?;
        assert!(!port_available(address));
        drop(socket);
        assert!(port_available(address));
        Ok(())
    }
    #[test]
    fn edits_do_not_change_the_running_preview_or_reuse_a_stale_grant() -> std::io::Result<()> {
        let dir = tempfile::tempdir()?;
        let config = dir.path().join("JKPS.cfg");
        let mut state = Session::default();
        std::fs::write(&config, "[Buttons text]\nText color: 255,42,12")?;
        assert_eq!(state.select_theme(config.clone()), Ok(1));
        state.active_theme = Some(1);
        std::fs::write(&config, "[Buttons text]\nText color: 0,2,0")?;
        assert!(state.checked_theme(1).is_err());
        assert_eq!(state.select_theme(config.clone()), Ok(2));
        assert_eq!(state.themes()[0].text, "#ff2a0c");
        assert_eq!(state.themes()[1].text, "#000200");
        assert_eq!(state.checked_theme(2), Ok(dir.path()));
        std::fs::remove_file(config)?;
        assert!(state.checked_theme(2).is_err());
        Ok(())
    }
    #[test]
    fn samples_are_bounded_and_only_colors_leave_the_adapter() -> std::io::Result<()> {
        let dir = tempfile::tempdir()?;
        let config = dir.path().join("JKPS.cfg");
        let mut state = Session::default();
        std::fs::write(
            &config,
            "[Buttons text]\nText color: 255,42,12,255\n[Button graphics]\nTexture color: 0,66,89,255\n",
        )?;
        assert_eq!(state.select_theme(config.clone()), Ok(1));
        assert_eq!(state.themes()[0].color, "#004259");
        assert_eq!(state.themes()[0].text, "#ff2a0c");
        std::fs::write(&config, "[Buttons text]\nText color: 300,1,0")?;
        assert!(state.select_theme(config.clone()).is_err());
        std::fs::write(&config, vec![0; 512 * 1024 + 1])?;
        assert!(state.select_theme(config).is_err());
        assert_eq!(state.themes().len(), 1);
        assert!(state.close_jkps().is_err());
        Ok(())
    }
}
