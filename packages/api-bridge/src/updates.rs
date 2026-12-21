//! Shared desktop updater adapted from Score Explorer's desktop updater (GPL-3.0-only).
//! Only the native host selects the app, feed, public key, package and install options.
mod release;
pub(crate) mod storage;
#[cfg(test)]
mod tests;

use release::{Product, RELEASES, fetch, trusted_key, unmetered};
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::{
        Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
};
use storage::{Instance, MANIFEST_LIMIT, SETUP_LIMIT, Stage};
use tauri::{AppHandle, Emitter, Manager, WindowEvent};
use tauri_plugin_updater::{Update, Updater};
use tokio::sync::{Semaphore, SemaphorePermit, watch};
use toolbox_storage::{ACTIVITY, shared_home, work};

type Reply<T> = Result<T, &'static str>;
const BUSY: &str = "Finish active imports, calculations, downloads or exports before updating.";
const INVALID: &str = "The update could not be verified. Download it again or use GitHub Releases.";
const PORTABLE: &str = "Get the portable archive from GitHub Releases.";
const CANCELLED: &str = "Download cancelled.";
const UNAVAILABLE: &str = "Updates are unavailable for this build. Check GitHub Releases.";

/// Per-user check and download policy for this type of installation.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Check and download on unrestricted connections after first-run consent.
    Automatic,
    /// Check in the background and prompt before downloading.
    Notify,
    /// Only check at the user's request.
    Manual,
}

/// Shared settings adjusted for the active app's installation type.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct Preferences {
    mode: Mode,
    always: bool,
    configured: bool,
}

/// Bounded, display-only information about the available release.
#[derive(Debug, Serialize)]
pub struct Release {
    version: String,
    notes: String,
    ready: bool,
}

/// Current app identity, settings and any previously staged installer.
#[derive(Debug, Serialize)]
pub struct Startup {
    installed: bool,
    enabled: bool,
    version: String,
    #[serde(flatten)]
    preferences: Preferences,
    release: Option<Release>,
    warning: Option<&'static str>,
}

struct Candidate {
    update: Update,
    ready: bool,
}

impl Candidate {
    fn summary(&self) -> Release {
        Release {
            version: self.update.version.clone(),
            notes: self
                .update
                .body
                .as_deref()
                .unwrap_or_default()
                .chars()
                .take(4000)
                .collect(),
            ready: self.ready,
        }
    }
}

#[derive(Clone, Copy, Default)]
enum Schedule {
    #[default]
    Off,
    Once,
    Remembered,
}

struct Updates {
    product: Option<Product>,
    shared: Reply<PathBuf>,
    instance: Reply<Option<Instance>>,
    candidate: Mutex<Option<Candidate>>,
    transfer: Semaphore,
    cancel: watch::Sender<()>,
    schedule: Mutex<Schedule>,
    installing: AtomicBool,
}

impl Updates {
    fn new(app: &AppHandle) -> Self {
        let product = Product::identify(app.config());
        let shared = app
            .path()
            .app_local_data_dir()
            .map(|path| shared_home(&path))
            .map_err(|_| "Could not find your app data folder.");
        let instance = product
            .filter(|p| trusted_key(app.config()) && p.registered())
            .map(|p| {
                let root = storage::directory(shared.as_ref().map_err(|err| *err)?)?;
                let folder = storage::directory(&root.join("updates-v1"))?;
                Instance::join(&folder.join(p.binary))
            })
            .transpose();
        Self {
            product,
            shared,
            instance,
            candidate: Mutex::default(),
            transfer: Semaphore::new(1),
            cancel: watch::Sender::new(()),
            schedule: Mutex::default(),
            installing: AtomicBool::new(false),
        }
    }

    fn product(&self) -> Reply<Product> {
        self.product.ok_or(UNAVAILABLE)
    }

    fn shared(&self) -> Reply<PathBuf> {
        storage::directory(self.shared.as_ref().map_err(|err| *err)?)
    }

    fn root(&self) -> Reply<PathBuf> {
        storage::directory(&self.shared()?.join("updates-v1"))
    }

    fn installed(&self) -> Reply<bool> {
        Ok(self.instance.as_ref().map_err(|err| *err)?.is_some())
    }

    fn instance(&self) -> Reply<&Instance> {
        let instance = self
            .instance
            .as_ref()
            .map_err(|err| *err)?
            .as_ref()
            .ok_or(PORTABLE)?;
        self.product()?
            .registered()
            .then_some(instance)
            .ok_or(PORTABLE)
    }

    fn preferences(&self) -> Reply<Preferences> {
        storage::preferences(&self.root()?, self.installed()?)
    }

    fn candidate(&self) -> Reply<MutexGuard<'_, Option<Candidate>>> {
        self.candidate.lock().map_err(|_| UNAVAILABLE)
    }

    fn transfer(&self) -> Reply<SemaphorePermit<'_>> {
        self.transfer
            .try_acquire()
            .map_err(|_| "Wait for the current update operation.")
    }

    fn schedule(&self) -> Reply<MutexGuard<'_, Schedule>> {
        self.schedule.lock().map_err(|_| UNAVAILABLE)
    }
}

fn restore(stage: &Stage<'_>, product: Product, updater: &Updater) -> Reply<Option<Candidate>> {
    if let Some(metadata) = stage.manifest()?
        && let Some(update) = product.parse(updater, &metadata)?
    {
        update.verify(&stage.payload()?).map_err(|_| INVALID)?;
        return Ok(Some(Candidate {
            update,
            ready: true,
        }));
    }
    stage.clear()?;
    Ok(None)
}

async fn blocking<T: Send + 'static>(
    app: AppHandle,
    action: impl FnOnce(&Updates, &AppHandle) -> Reply<T> + Send + 'static,
) -> Reply<T> {
    tauri::async_runtime::spawn_blocking(move || {
        let _work = work()?;
        let updates = app.try_state::<Updates>().ok_or(UNAVAILABLE)?;
        action(&updates, &app)
    })
    .await
    .map_err(|_| "The update worker stopped. Try again.")?
}

/// Install the updater's native state and intercept a scheduled main-window close.
///
/// # Examples
/// ```no_run
/// let builder = api_bridge::updates::configure(tauri::Builder::default());
/// ```
#[must_use]
pub fn configure(builder: tauri::Builder<tauri::Wry>) -> tauri::Builder<tauri::Wry> {
    builder
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            app.manage(Updates::new(app.handle()));
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main"
                && let WindowEvent::CloseRequested { api, .. } = event
                && let Some(state) = window.try_state::<Updates>()
                && (state.installing.load(Ordering::Acquire)
                    || state
                        .schedule()
                        .is_ok_and(|mode| !matches!(*mode, Schedule::Off)))
            {
                api.prevent_close();
                begin_install(window.app_handle(), &state, false);
            }
        })
}

/// Restore a verified pending update offline, before any network check.
///
/// # Errors
/// Reports worker failure, unavailable storage or another transfer in progress.
#[tauri::command]
pub async fn update_startup(app: AppHandle) -> Reply<Startup> {
    blocking(app, |state, app| {
        let _transfer = state.transfer()?;
        let installed = state.installed()?;
        let mut warning = None;
        let preferences = state.preferences().unwrap_or_else(|error| {
            warning = Some(error);
            Preferences {
                mode: Mode::Manual,
                always: false,
                configured: false,
            }
        });
        let mut release = None;
        if installed {
            let product = state.product()?;
            let stage = state.instance()?.staging()?;
            let candidate = match restore(&stage, product, &product.updater(app)?) {
                Ok(candidate) => candidate,
                Err(reason) => {
                    warning = Some(stage.clear().err().unwrap_or(reason));
                    None
                }
            };
            release = candidate.as_ref().map(Candidate::summary);
            *state.candidate()? = candidate;
        }
        Ok(Startup {
            installed,
            enabled: state.product.is_some(),
            version: app.package_info().version.to_string(),
            preferences,
            release,
            warning,
        })
    })
    .await
}

/// Re-read choices changed in another app.
///
/// # Errors
/// Reports unavailable storage or malformed preferences.
#[tauri::command]
pub async fn update_preferences(app: AppHandle) -> Reply<Preferences> {
    blocking(app, |state, _| state.preferences()).await
}

/// Save a shared policy for this user's desktop apps.
///
/// # Errors
/// Reports unsupported portable settings or storage failure.
#[tauri::command]
pub async fn save_update_preferences(app: AppHandle, mode: Mode, always: bool) -> Reply<()> {
    blocking(app, move |state, _| {
        storage::save(&state.root()?, state.installed()?, mode, always)?;
        if mode != Mode::Automatic {
            state.cancel.send_replace(());
        }
        Ok(())
    })
    .await
}

/// Check this host's stable feed while preserving a pending verified choice.
///
/// # Errors
/// Reports a disabled background check, busy operation or network/manifest failure.
#[tauri::command]
pub async fn check_update(app: AppHandle, background: Option<bool>) -> Reply<Option<Release>> {
    let state = app.try_state::<Updates>().ok_or(UNAVAILABLE)?;
    let _transfer = state.transfer()?;
    let product = state.product()?;
    if let Some(release) = state.candidate()?.as_ref().filter(|c| c.ready) {
        return Ok(Some(release.summary()));
    }
    if background.unwrap_or(false) {
        let settings = update_preferences(app.clone()).await?;
        if !settings.configured || settings.mode == Mode::Manual {
            return Err("Background update checks are disabled.");
        }
    }
    let bytes = fetch(&product.feed(), MANIFEST_LIMIT).await?;
    let candidate = product
        .parse(&product.updater(&app)?, &bytes)?
        .map(|update| Candidate {
            update,
            ready: false,
        });
    let summary = candidate.as_ref().map(Candidate::summary);
    *state.candidate()? = candidate;
    Ok(summary)
}

/// Download and verify the last offer. A restricted connection defers automatic transfers.
///
/// # Errors
/// Rejects portable copies, missing offers, concurrent transfers, cancellation and invalid packages.
#[tauri::command]
pub async fn download_update(app: AppHandle, automatic: bool) -> Reply<Option<Release>> {
    let state = app.try_state::<Updates>().ok_or(UNAVAILABLE)?;
    let _transfer = state.transfer()?;
    let mut cancel = state.cancel.subscribe();
    let update = state
        .candidate()?
        .as_ref()
        .filter(|c| !c.ready)
        .ok_or("Check for updates first.")?
        .update
        .clone();
    let allowed = blocking(app.clone(), move |state, _| {
        state.instance()?;
        if automatic {
            let preferences = state.preferences()?;
            if !preferences.configured || preferences.mode != Mode::Automatic {
                return Err("Automatic downloads are disabled.");
            }
            return Ok(unmetered());
        }
        Ok(true)
    })
    .await?;
    if !allowed {
        return Ok(None);
    }
    let bytes = tokio::select! {
        biased;
        _ = cancel.changed() => return Err(CANCELLED),
        data = fetch(update.download_url.as_str(), SETUP_LIMIT) => data?,
    };
    blocking(app.clone(), move |state, _| {
        update.verify(&bytes).map_err(|_| INVALID)?;
        if cancel.has_changed().unwrap_or(true) {
            return Err(CANCELLED);
        }
        let stage = state.instance()?.staging()?;
        stage.save(
            &serde_json::to_vec(&update.raw_json).map_err(|_| INVALID)?,
            &bytes,
        )?;
        if cancel.has_changed().unwrap_or(true) {
            stage.clear()?;
            return Err(CANCELLED);
        }
        let candidate = Candidate {
            update,
            ready: true,
        };
        let summary = candidate.summary();
        *state.candidate()? = Some(candidate);
        Ok(Some(summary))
    })
    .await
}

/// Cancel the current transfer without interrupting subsequent requests.
#[tauri::command]
pub fn cancel_update_download(app: AppHandle) {
    if let Some(state) = app.try_state::<Updates>() {
        state.cancel.send_replace(());
    }
}

/// Remove the staged installer and forget the one-time install choice.
///
/// # Errors
/// Reports simultaneous activity or inaccessible staging files.
#[tauri::command]
pub async fn discard_update(app: AppHandle) -> Reply<()> {
    blocking(app, |state, _| {
        let _transfer = state.transfer()?;
        *state.schedule()? = Schedule::Off;
        let mut current = state.candidate()?;
        if let Some(candidate) = current.as_ref().filter(|c| c.ready) {
            state
                .instance()?
                .staging()?
                .discard(&candidate.update.raw_json)?;
        }
        *current = None;
        Ok(())
    })
    .await
}

/// Set or clear the install choice for this app's current session.
///
/// # Errors
/// Rejects a request to schedule an unverified or missing installer.
#[tauri::command]
pub async fn schedule_update(
    app: AppHandle,
    scheduled: bool,
    automatic: Option<bool>,
) -> Reply<()> {
    blocking(app, move |state, _| {
        let _transfer = state.transfer()?;
        let choice = if scheduled {
            state.instance()?;
            if !state.candidate()?.as_ref().is_some_and(|c| c.ready) {
                return Err("Download an update before scheduling it.");
            }
            if automatic.unwrap_or(false) {
                Schedule::Remembered
            } else {
                Schedule::Once
            }
        } else {
            Schedule::Off
        };
        *state.schedule()? = choice;
        Ok(())
    })
    .await
}

/// Launch the verified installer and reopen the app, reporting failures by event.
///
/// # Errors
/// Reports a missing native updater.
#[tauri::command]
pub fn restart_and_update(app: AppHandle) -> Reply<()> {
    let state = app.try_state::<Updates>().ok_or(UNAVAILABLE)?;
    begin_install(&app, &state, true);
    Ok(())
}

/// Open the fixed GitHub Releases page in the system browser.
///
/// # Errors
/// Reports failure to launch the browser.
#[tauri::command]
pub async fn open_releases() -> Reply<()> {
    tauri::async_runtime::spawn_blocking(|| opener::open_browser(format!("{RELEASES}/latest")))
        .await
        .map_err(|_| UNAVAILABLE)?
        .map_err(|_| "Could not open GitHub Releases.")
}

fn install(state: &Updates, restart: bool) -> Reply<()> {
    let _transfer = state.transfer()?;
    let _exclusive = ACTIVITY.try_write().map_err(|_| BUSY)?;
    if !restart {
        match *state.schedule()? {
            Schedule::Off => return Err("The scheduled installation was cancelled."),
            Schedule::Remembered if !state.preferences()?.always => {
                return Err("Update on close was disabled in another app.");
            }
            _ => (),
        }
    }
    let instance = state.instance()?;
    let stage = instance.staging()?;
    let update = state
        .candidate()?
        .as_ref()
        .filter(|c| c.ready)
        .ok_or("Download an update first.")?
        .update
        .clone();
    let _library = storage::idle_library(&state.shared()?)?;
    instance.alone(|| {
        // Tauri verifies the exact in-memory bytes and signed version again,
        // then exits the Windows process after successfully launching NSIS.
        update
            .restart_after_install(restart)
            .install(stage.payload()?)
            .map_err(
                |_| "Could not verify or start the installer. Try again or use GitHub Releases.",
            )
    })
}

fn begin_install(app: &AppHandle, state: &Updates, restart: bool) {
    if state.installing.swap(true, Ordering::AcqRel) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Updates>();
        if let Err(error) = install(&state, restart) {
            if let Ok(mut schedule) = state.schedule() {
                *schedule = Schedule::Off;
            }
            state.installing.store(false, Ordering::Release);
            // The only recipient may have closed. Never retry an install implicitly.
            let _ = app.emit("update-blocked", error);
        }
    });
}
