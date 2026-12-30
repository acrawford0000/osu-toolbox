//! Explicit desktop commands for the Toolbox-wide osu! API connection and updates.
//! These commands accept no paths, endpoints, storage identifiers or general requests.
use osu_api::{Error, OsuApi, State};
use std::sync::atomic::{AtomicBool, Ordering};

pub mod medal_progress;
pub mod medals;
pub mod observer;
pub mod performance;
pub mod referee;
pub mod updates;
pub mod username;

/// Register the shared connection and updates alongside a host's own typed commands.
/// The invoking desktop target depends on both `tauri` and `api-bridge`.
#[macro_export]
macro_rules! with_connection {
    ($($command:path),* $(,)?) => {
        tauri::generate_handler![
            api_bridge::performance::performance_preferences,
            api_bridge::performance::save_performance_preferences,
            api_bridge::performance::performance_sample,
            api_bridge::performance::monitor_refresh,
            api_bridge::username::default_username,
            api_bridge::username::save_default_username,
            api_bridge::osu_api_status,
            api_bridge::osu_api_restore,
            api_bridge::osu_api_connect,
            api_bridge::osu_api_disconnect,
            api_bridge::osu_api_forget,
            api_bridge::osu_api_register,
            api_bridge::updates::update_startup,
            api_bridge::updates::update_preferences,
            api_bridge::updates::save_update_preferences,
            api_bridge::updates::check_update,
            api_bridge::updates::download_update,
            api_bridge::updates::cancel_update_download,
            api_bridge::updates::discard_update,
            api_bridge::updates::schedule_update,
            api_bridge::updates::restart_and_update,
            api_bridge::updates::open_releases,
            $($command),*
        ]
    };
}

static BUSY: AtomicBool = AtomicBool::new(false);

struct Operation;

impl Drop for Operation {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::Release);
    }
}

async fn run<T: Send + 'static>(
    action: impl FnOnce(OsuApi) -> Result<T, Error> + Send + 'static,
) -> Result<T, String> {
    if BUSY.swap(true, Ordering::Acquire) {
        return Err("Another connection change is in progress.".into());
    }
    let operation = Operation;
    tauri::async_runtime::spawn_blocking(move || {
        let _operation = operation;
        let _work = toolbox_storage::work()?;
        action(OsuApi::default()).map_err(|e| e.to_string())
    })
    .await
    .map_err(|_| "The connection worker stopped. Try again.")?
}

pub use commands::{
    osu_api_connect, osu_api_disconnect, osu_api_forget, osu_api_register, osu_api_restore,
    osu_api_status, viewer_ranked_status,
};

mod commands {
    use super::*;

    /// Check saved and local connection state without making a network request.
    ///
    /// # Errors
    /// Returns a safe message on worker or secure storage failure.
    #[tauri::command]
    pub async fn osu_api_status() -> Result<State, String> {
        run(|api| api.status()).await
    }

    /// Verify a public-scope OAuth client before saving it for all Toolbox programs.
    ///
    /// # Errors
    /// Reports invalid credentials, unavailable storage, network or worker failures.
    #[tauri::command]
    pub async fn osu_api_connect(
        client_id: String,
        client_secret: String,
    ) -> Result<State, String> {
        if client_id.len() > 64 || client_secret.len() > 1024 {
            return Err(Error::InvalidDetails.to_string());
        }
        run(move |api| api.connect(&client_id, client_secret)).await
    }

    /// Reconnect only when automatic access is enabled.
    ///
    /// # Errors
    /// Returns a safe message on worker or secure storage failure.
    #[tauri::command]
    pub async fn osu_api_restore() -> Result<State, String> {
        run(|api| api.restore()).await
    }

    /// Disable automatic access for all programs and retain the saved credential.
    ///
    /// # Errors
    /// Returns a safe message if the shared change cannot be confirmed.
    #[tauri::command]
    pub async fn osu_api_disconnect() -> Result<State, String> {
        run(|api| api.disconnect()).await
    }

    /// Delete the shared entry from this OS account's secure storage.
    ///
    /// # Errors
    /// Returns a safe message if removal cannot be confirmed.
    #[tauri::command]
    pub async fn osu_api_forget() -> Result<State, String> {
        run(|api| api.forget()).await
    }

    /// Open the fixed osu! OAuth application registration destination.
    ///
    /// # Errors
    /// Returns a safe message if the browser or worker cannot start.
    #[tauri::command]
    pub async fn osu_api_register() -> Result<(), String> {
        run(|_| OsuApi::register()).await
    }

    /// User-requested lookup for the exact replay difficulty.
    ///
    /// # Errors
    /// Reports a failed connection, invalid checksum or failed lookup.
    #[tauri::command]
    pub async fn viewer_ranked_status(hash: String) -> Result<Option<String>, String> {
        run(move |api| api.ranked_status(&hash)).await
    }
}
