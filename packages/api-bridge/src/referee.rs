//! One private operator session per host. No referee authority in previews.
use osu_api::{
    Error, OsuApi,
    referee::{Action, Referee, Room},
};
use serde::Serialize;
use std::{
    sync::{
        Mutex,
        atomic::{AtomicU32, Ordering},
    },
    time::{Duration, Instant},
};
use tauri::WebviewWindow;

static DESK: Mutex<Option<Desk>> = Mutex::new(None);
static SEQUENCE: AtomicU32 = AtomicU32::new(1);
const STALE: &str = "This referee session has ended. Reconnect to the intended room.";

struct Desk {
    connection: Referee,
    session: u32,
    updated: Instant,
}

/// A session generation and allowlisted roster. The generation is not a credential.
#[derive(Serialize)]
pub struct Snapshot {
    session: u32,
    #[serde(flatten)]
    room: Room,
}

impl Desk {
    fn snapshot(&self) -> Snapshot {
        Snapshot {
            session: self.session,
            room: self.connection.room().clone(),
        }
    }

    fn matches(&self, room_id: u64, session: u32) -> bool {
        self.session == session && self.connection.room().room_id == room_id
    }
}

async fn worker<T: Send + 'static>(
    window: WebviewWindow,
    closing: bool,
    action: impl FnOnce(&mut Option<Desk>) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    authorize(window.label())?;
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = toolbox_storage::work()?;
        let mut desk = if closing {
            // A view can be destroyed while an outstanding poll still owns the desk.
            DESK.lock().map_err(|_| STALE)?
        } else {
            DESK.try_lock()
                .map_err(|_| "Another referee request is in progress.")?
        };
        action(&mut desk)
    })
    .await
    .map_err(|_| "The referee worker stopped. Check the room before reconnecting.")?
}

fn authorize(label: &str) -> Result<(), String> {
    if label == "main" {
        Ok(())
    } else {
        Err("Use the main operator window for referee controls.".into())
    }
}

fn refresh(
    desk: &mut Option<Desk>,
    room_id: u64,
    session: u32,
    action: Option<Action>,
) -> Result<Snapshot, String> {
    let active = desk
        .as_mut()
        .filter(|d| d.matches(room_id, session))
        .ok_or(STALE)?;
    if active.updated.elapsed() > Duration::from_secs(45) {
        *desk = None;
        return Err(STALE.into());
    }
    let result = match action {
        Some(command) => active.connection.control(command),
        None => active.connection.poll(),
    };
    match result {
        Ok(()) => {
            active.updated = Instant::now();
            Ok(active.snapshot())
        }
        Err(err @ (Error::RefereeAction | Error::RefereeInput)) if action.is_some() => {
            Err(err.to_string())
        }
        Err(error) => {
            *desk = None;
            Err(error.to_string())
        }
    }
}

/// Explicitly authorize the saved client owner as a referee for one room.
/// # Errors
/// Reports disabled access, failed authorization, duplicate sessions or join issues.
#[tauri::command]
pub async fn lazer_referee_connect(
    window: WebviewWindow,
    room_id: u64,
) -> Result<Snapshot, String> {
    worker(window, false, move |desk| {
        if desk
            .as_ref()
            .is_some_and(|d| d.updated.elapsed() <= Duration::from_secs(45))
        {
            return Err("Disconnect the current referee room first.".into());
        }
        *desk = None;
        let connection = OsuApi::default()
            .join_referee(room_id)
            .map_err(|e| e.to_string())?;
        let active = Desk {
            connection,
            session: SEQUENCE.fetch_add(1, Ordering::Relaxed),
            updated: Instant::now(),
        };
        let reply = active.snapshot();
        *desk = Some(active);
        Ok(reply)
    })
    .await
}

/// Refresh a private roster for the matching room and generation.
/// # Errors
/// Reports stale sessions and access or network failures.
#[tauri::command]
pub async fn lazer_referee_poll(
    window: WebviewWindow,
    room_id: u64,
    session: u32,
) -> Result<Snapshot, String> {
    worker(window, false, move |desk| {
        refresh(desk, room_id, session, None)
    })
    .await
}

/// Perform exactly one validated management operation.
/// # Errors
/// Reports stale sessions, lost access, rejected commands and unconfirmed outcomes.
#[tauri::command]
pub async fn lazer_referee_control(
    window: WebviewWindow,
    room_id: u64,
    session: u32,
    action: Action,
) -> Result<Snapshot, String> {
    worker(window, false, move |desk| {
        refresh(desk, room_id, session, Some(action))
    })
    .await
}

/// Release the matching in-memory connection, preserving the room.
/// # Errors
/// Reports worker or transport shutdown failures.
#[tauri::command]
pub async fn lazer_referee_disconnect(
    window: WebviewWindow,
    room_id: u64,
    session: u32,
) -> Result<(), String> {
    worker(window, true, move |desk| {
        if let Some(active) = desk.take_if(|d| d.matches(room_id, session)) {
            active.connection.disconnect().map_err(|e| e.to_string())?;
        }
        Ok(())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn referee_controls_reject_preview_windows_and_inactive_sessions() {
        assert!(authorize("main").is_ok());
        for label in ["preview-scoreboard", "main-preview", "obs", ""] {
            assert!(authorize(label).is_err());
        }
        let mut desk = None;
        assert_eq!(
            refresh(&mut desk, 55, 3, Some(Action::Abort))
                .err()
                .as_deref(),
            Some(STALE)
        );
        assert_eq!(
            refresh(&mut desk, 55, 3, None).err().as_deref(),
            Some(STALE)
        );
    }
}
