//! Operator-only tournament lookups and the numeric room deep link.
use osu_api::matches::{History, Player};

fn operator(window: &tauri::Window) -> Result<(), String> {
    if window.label() == "main" {
        Ok(())
    } else {
        Err("Open Tournament Client in the main window.".into())
    }
}

fn link(room_id: u32) -> Result<String, String> {
    if room_id == 0 {
        return Err("Enter a positive room ID.".into());
    }
    Ok(format!("osu://room/{room_id}"))
}

/// Ask the registered osu! handler to join the selected room.
///
/// # Errors
/// Fails outside the main window, for an invalid ID or if launching fails.
#[tauri::command]
pub async fn open_lazer_room(window: tauri::Window, room_id: u32) -> Result<(), String> {
    operator(&window)?;
    let url = link(room_id)?;
    tauri::async_runtime::spawn_blocking(move || {
        opener::open(url).map_err(|_| "Open the room in lazer manually.".to_owned())
    })
    .await
    .map_err(|_| "Room launcher stopped.")?
}

/// Read the last completed game's seats from stable history.
///
/// # Errors
/// Fails outside the main window or when the API cannot return the match.
#[tauri::command]
pub async fn stable_match(window: tauri::Window, room_id: u32) -> Result<History, String> {
    operator(&window)?;
    super::run(move |api| api.stable_match(room_id)).await
}

/// Resolve only public player names for the referee desk.
///
/// # Errors
/// Fails outside the main window or if the API cannot resolve the IDs.
#[tauri::command]
pub async fn tournament_players(
    window: tauri::Window,
    ids: Vec<u32>,
) -> Result<Vec<Player>, String> {
    operator(&window)?;
    super::run(move |api| api.tournament_players(&ids)).await
}

#[cfg(test)]
mod tests {
    #[test]
    fn launcher_only_opens_numeric_rooms() {
        assert!(super::link(0).is_err());
        assert_eq!(super::link(123).as_deref(), Ok("osu://room/123"));
    }
}
