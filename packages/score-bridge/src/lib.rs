//! Shared desktop IPC. File selection happens in native code, never via a webview path.
/// Profile commands for either desktop entry point.
pub mod managed;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

#[derive(Default)]
struct Reader(Mutex<Option<Arc<AtomicBool>>>);

struct Session<'a> {
    reader: &'a Reader,
    cancelled: Arc<AtomicBool>,
}

impl Reader {
    fn start(&self) -> Result<Session<'_>, &'static str> {
        let mut current = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if current.is_some() {
            return Err("A library is already opening.");
        }
        let flag = Arc::new(AtomicBool::new(false));
        *current = Some(Arc::clone(&flag));
        Ok(Session {
            reader: self,
            cancelled: flag,
        })
    }

    fn cancel(&self) {
        if let Some(flag) = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
        {
            flag.store(true, Ordering::Relaxed);
        }
    }
}

impl Drop for Session<'_> {
    fn drop(&mut self) {
        self.reader
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
    }
}

static READER: Reader = Reader(Mutex::new(None));

// Encode once on the worker. Each bounded record can exceed the response threshold
// by at most one record before we reject it. Never return a partial array.
fn encode<T: serde::Serialize>(
    records: Vec<T>,
    cancel: &AtomicBool,
    limit: usize,
) -> Result<String, String> {
    let mut json = Vec::with_capacity(records.len().saturating_mul(512).min(limit));
    json.push(b'[');
    for record in records {
        if cancel.load(Ordering::Relaxed) {
            return Ok("null".into());
        }
        if json.len() > 1 {
            json.push(b',');
        }
        serde_json::to_writer(&mut json, &record)
            .map_err(|_| "Could not encode this score library.")?;
        if json.len() >= limit {
            return Err("The score data exceeds 64 MiB. Choose a smaller library.".into());
        }
    }
    json.push(b']');
    String::from_utf8(json).map_err(|_| "Invalid text in this score library.".into())
}

/// Register these commands in each host that embeds the feature.
pub mod commands {
    use super::{Arc, Ordering, READER};
    use tauri::ipc::Response;
    use tauri_plugin_dialog::DialogExt;

    /// Signal the current read to stop. This never touches the source file.
    #[tauri::command]
    pub fn cancel_scores() {
        READER.cancel();
    }

    /// Pick a closed Score Explorer library. Cancelling leaves the current view alone.
    ///
    /// # Errors
    /// Reports a path-free message for a busy reader, unsupported input or worker failure.
    #[tauri::command]
    pub async fn choose_scores(window: tauri::Window) -> Result<Response, String> {
        let session = READER.start()?;
        tauri::async_runtime::spawn_blocking(move || {
            let Some(file) = window
                .dialog()
                .file()
                .set_parent(&window)
                .set_title("Open a Score Explorer library")
                .add_filter("Score Explorer library", &["sqlite"])
                .blocking_pick_file()
            else {
                return Ok(Response::new(String::from("null")));
            };
            let path = file
                .into_path()
                .map_err(|_| "Choose a local library.sqlite file.")?;
            let result = score_cache::read_interruptible(&path, Arc::clone(&session.cancelled));
            if session.cancelled.load(Ordering::Relaxed) {
                return Ok(Response::new(String::from("null")));
            }
            let scores = result.map_err(|e| e.to_string())?;
            super::encode(scores, &session.cancelled, 64 * 1024 * 1024).map(Response::new)
        })
        .await
        .map_err(|_| "The library reader stopped. Try opening the library again.")?
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_json_matches_the_typed_response() {
        let cancel = AtomicBool::new(false);
        let records = vec!["星の波", "line\nbreak"];
        let expected = serde_json::to_string(&records).expect("string array");
        assert_eq!(
            encode(records.clone(), &cancel, expected.len()).expect("fits"),
            expected
        );
        assert!(encode(records.clone(), &cancel, expected.len() - 1).is_err());
        cancel.store(true, Ordering::Relaxed);
        assert_eq!(encode(records, &cancel, 1024).expect("cancelled"), "null");
    }
    #[test]
    fn no_overlapping_imports_or_stale_cancellation() {
        let reader = Reader::default();
        let first = reader.start().expect("idle");
        assert!(reader.start().is_err());
        reader.cancel();
        assert!(first.cancelled.load(Ordering::Relaxed));
        drop(first);
        reader.cancel();
        let next = reader.start().expect("released");
        assert!(!next.cancelled.load(Ordering::Relaxed));
    }
}
