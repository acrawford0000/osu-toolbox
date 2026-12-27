//! Opt-in, read-only OBS browser source. The main webview is the only producer.
//! Each session owns a new loopback listener and an independent viewer key.
use super::{Managed, Reply};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use http_body_util::Full;
use hyper::{
    Method, Request, Response, StatusCode,
    body::Bytes,
    header::{HOST, ORIGIN},
    server::conn::http1,
    service::service_fn,
};
use hyper_util::rt::TokioIo;
use std::{
    convert::Infallible,
    net::Ipv4Addr,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tauri::{
    Manager, State, Window, WindowEvent,
    ipc::{InvokeBody, Request as Ipc},
};
use tokio::{
    net::TcpListener,
    sync::watch,
    task::{JoinHandle, JoinSet},
    time::timeout,
};

const FAILED: &str = "Could not start the local browser source. Try again.";
const CLOSED: &str = "The browser source has stopped.";
const MAX_FRAME: usize = 4 * 1024 * 1024;
const FRESH: Duration = Duration::from_secs(1);
const LEASE: Duration = Duration::from_secs(15);

#[derive(Default)]
pub(super) struct Source(Mutex<Option<Session>>);

struct Session {
    owner: String,
    frames: watch::Sender<Frame>,
    server: JoinHandle<()>,
}

impl Drop for Session {
    fn drop(&mut self) {
        // Also drops the JoinSet, including stalled reads and pending frame requests.
        self.server.abort();
    }
}

struct Frame {
    sequence: u64,
    image: Bytes,
    at: Instant,
}

struct Receiver {
    host: String,
    key: String,
    frames: watch::Receiver<Frame>,
}

type Page = Response<Full<Bytes>>;

fn page(status: StatusCode, mime: &'static str, body: impl Into<Bytes>) -> Page {
    Response::builder()
        .status(status)
        .header("content-type", mime)
        .header("cache-control", "no-store")
        .header("referrer-policy", "no-referrer")
        .header("x-content-type-options", "nosniff")
        .header("cross-origin-resource-policy", "same-origin")
        .header("content-security-policy", "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'")
        .body(Full::new(body.into()))
        .expect("static source headers are valid")
}

impl Receiver {
    async fn reply(&self, request: Request<hyper::body::Incoming>) -> Result<Page, Infallible> {
        let headers = request.headers();
        let denied = || page(StatusCode::NOT_FOUND, "text/plain", "");
        if request.method() != Method::GET
            || request.uri().authority().is_some()
            || headers
                .get(HOST)
                .is_none_or(|host| host != self.host.as_str())
            || headers
                .get(ORIGIN)
                .is_some_and(|origin| origin != format!("http://{}", self.host).as_str())
            || headers.contains_key("transfer-encoding")
            || headers.get("content-length").is_some_and(|len| len != "0")
        {
            return Ok(denied());
        }
        match request.uri().to_string().as_str() {
            "/" => Ok(page(
                StatusCode::OK,
                "text/html; charset=utf-8",
                include_str!("../../../ui/src/broadcast/obs.html"),
            )),
            "/source.js" => Ok(page(
                StatusCode::OK,
                "text/javascript",
                include_str!("../../../ui/src/broadcast/obs.js"),
            )),
            "/source.css" => Ok(page(
                StatusCode::OK,
                "text/css",
                include_str!("../../../ui/src/broadcast/obs.css"),
            )),
            "/frame"
                if headers
                    .get("x-source-key")
                    .is_some_and(|key| key == self.key.as_str())
                    && headers
                        .get("sec-fetch-site")
                        .is_none_or(|site| site == "same-origin") =>
            {
                let last = headers
                    .get("x-last-frame")
                    .and_then(|value| value.to_str().ok())
                    .and_then(|value| value.parse::<u64>().ok());
                let mut frames = self.frames.clone();
                let _ = timeout(
                    Duration::from_millis(250),
                    frames.wait_for(|frame| last != Some(frame.sequence)),
                )
                .await;
                let frame = frames.borrow();
                if frame.image.is_empty() || frame.at.elapsed() > FRESH {
                    return Ok(page(StatusCode::NO_CONTENT, "text/plain", ""));
                }
                if last == Some(frame.sequence) {
                    return Ok(page(StatusCode::NOT_MODIFIED, "text/plain", ""));
                }
                let mut response = page(StatusCode::OK, "image/jpeg", frame.image.clone());
                response
                    .headers_mut()
                    .insert("x-frame", frame.sequence.into());
                Ok(response)
            }
            _ => Ok(denied()),
        }
    }

    async fn listen(self, listener: TcpListener) {
        let shared = Arc::new(self);
        let mut connections = JoinSet::new();
        let mut clock = tokio::time::interval(Duration::from_secs(1));
        loop {
            tokio::select! {
                _ = clock.tick() => {
                    if shared.frames.borrow().at.elapsed() > LEASE {
                        return;
                    }
                }
                Some(_) = connections.join_next() => {}
                accepted = listener.accept(), if connections.len() < 8 => {
                    let Ok((socket, peer)) = accepted else { return };
                    if !peer.ip().is_loopback() { continue; }
                    let source = Arc::clone(&shared);
                    connections.spawn(async move {
                        let handler = service_fn(|request| source.reply(request));
                        let connection = http1::Builder::new()
                            .keep_alive(false)
                            .max_headers(48)
                            .max_buf_size(16 * 1024)
                            .serve_connection(TokioIo::new(socket), handler);
                        let _ = timeout(Duration::from_secs(5), connection).await;
                    });
                }
            }
        }
    }
}

impl Source {
    async fn start(&self, owner: String) -> Reply<String> {
        if owner.len() != 36
            || !owner
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit() || byte == b'-')
        {
            return Err(FAILED);
        }
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .map_err(|_| FAILED)?;
        let host = listener.local_addr().map_err(|_| FAILED)?.to_string();
        let mut random = [0; 24];
        getrandom::fill(&mut random).map_err(|_| FAILED)?;
        let key = URL_SAFE_NO_PAD.encode(random);
        // Keep the viewer key out of the navigation request, logs and Referer.
        let url = format!("http://{host}/#{key}");
        let (frames, rx) = watch::channel(Frame {
            sequence: 0,
            image: Bytes::new(),
            at: Instant::now(),
        });
        let receiver = Receiver {
            host,
            key,
            frames: rx,
        };
        let server = tokio::spawn(receiver.listen(listener));
        *self.0.lock().map_err(|_| FAILED)? = Some(Session {
            owner,
            frames,
            server,
        });
        Ok(url)
    }

    fn publish(&self, owner: &str, sequence: u64, bytes: &[u8]) -> Reply<()> {
        let guard = self.0.lock().map_err(|_| CLOSED)?;
        let current = guard
            .as_ref()
            .filter(|s| s.owner == owner && !s.server.is_finished())
            .ok_or(CLOSED)?;
        // A delayed encode must never replace a hide, clear or newer take.
        if sequence <= current.frames.borrow().sequence {
            return Ok(());
        }
        if !bytes.is_empty()
            && (bytes.len() > MAX_FRAME
                || !bytes.starts_with(&[255, 216, 255])
                || !bytes.ends_with(&[255, 217]))
        {
            return Err("Could not send this image. Try a lower resolution.");
        }
        current.frames.send_replace(Frame {
            sequence,
            image: Bytes::copy_from_slice(bytes),
            at: Instant::now(),
        });
        Ok(())
    }

    fn stop(&self, owner: Option<&str>) {
        if let Ok(mut guard) = self.0.lock()
            && guard
                .as_ref()
                .is_some_and(|session| owner.is_none_or(|id| session.owner == id))
        {
            *guard = None;
        }
    }
}

fn operator<'a>(window: &Window, state: &'a Managed) -> Reply<&'a Source> {
    if window.label() != "main" {
        return Err(CLOSED);
    }
    Ok(&state.obs)
}

/// Stop sharing when the operator closes the host and leaves a preview open.
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    if window.label() == "main" && matches!(event, WindowEvent::Destroyed) {
        window.state::<Managed>().obs.stop(None);
    }
}

/// Start a fresh local browser source for the operator.
///
/// # Errors
/// Rejects non-operator windows, invalid sessions and unavailable sockets or randomness.
#[tauri::command]
pub async fn obs_start(
    window: Window,
    state: State<'_, Managed>,
    session: String,
) -> Reply<String> {
    operator(&window, &state)?.start(session).await
}

/// Replace the latest on-air JPEG from the operator's public canvas.
///
/// # Errors
/// Rejects other windows, expired sessions and invalid or oversized frames.
#[tauri::command]
pub async fn obs_frame(window: Window, state: State<'_, Managed>, request: Ipc<'_>) -> Reply<()> {
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err(CLOSED);
    };
    let header = |name: &str| {
        request
            .headers()
            .get(name)
            .and_then(|v| v.to_str().ok())
            .ok_or(CLOSED)
    };
    let sequence = header("x-obs-frame")?.parse().map_err(|_| CLOSED)?;
    operator(&window, &state)?.publish(header("x-obs-session")?, sequence, bytes)
}

/// Clear the source and keep the operator's off-air session available.
///
/// # Errors
/// Rejects non-operator windows and expired sessions.
#[tauri::command]
pub fn obs_clear(
    window: Window,
    state: State<'_, Managed>,
    session: String,
    sequence: u64,
) -> Reply<()> {
    operator(&window, &state)?.publish(&session, sequence, &[])
}

/// Revoke this browser source while preserving any newer session.
///
/// # Errors
/// Rejects requests from non-operator windows.
#[tauri::command]
pub fn obs_stop(window: Window, state: State<'_, Managed>, session: String) -> Reply<()> {
    operator(&window, &state)?.stop(Some(&session));
    Ok(())
}

#[cfg(test)]
mod tests;
