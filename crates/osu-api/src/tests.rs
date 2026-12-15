use super::*;
use crate::vault::MockVault;
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    sync::atomic::Ordering,
    thread,
    time::{Duration, Instant},
};

const GRANT: &str = r#"{"access_token":"fixture-bearer","expires_in":3600}"#;
const MAP: &str = "0123456789abcdef0123456789abcdef";

type Reply = (u16, &'static str);
type Worker = thread::JoinHandle<Vec<String>>;

// Every host gets independent token and rate-limit state, but the same
// synthetic OS entry. No credential test can name the native provider.
fn hosts(replies: Vec<Reply>) -> (OsuApi, OsuApi, Arc<MockVault>, Worker) {
    hosts_with(replies, |_, _| {})
}

fn hosts_with(
    replies: Vec<Reply>,
    mut before_reply: impl FnMut(&MockVault, usize) + Send + 'static,
) -> (OsuApi, OsuApi, Arc<MockVault>, Worker) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let store = Arc::new(MockVault::default());
    let server_vault = Arc::clone(&store);
    let worker = thread::spawn(move || {
        let mut requests = Vec::new();
        for (status, body) in replies {
            let until = Instant::now() + Duration::from_secs(8);
            let mut socket = loop {
                if let Ok((socket, _)) = listener.accept() {
                    break socket;
                }
                assert!(Instant::now() < until, "missing synthetic API request");
                thread::sleep(Duration::from_millis(3));
            };
            socket.set_nonblocking(false).unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut reader = BufReader::new(&socket);
            let mut request = String::new();
            while !request.ends_with("\r\n\r\n") {
                assert!(reader.read_line(&mut request).unwrap() > 0);
            }
            let size = request
                .lines()
                .find_map(|line| {
                    line.to_ascii_lowercase()
                        .strip_prefix("content-length:")?
                        .trim()
                        .parse::<usize>()
                        .ok()
                })
                .unwrap_or(0);
            let mut payload = vec![0; size];
            reader.read_exact(&mut payload).unwrap();
            request.push_str(std::str::from_utf8(&payload).unwrap());
            requests.push(request);
            before_reply(&server_vault, requests.len());
            write!(socket, "HTTP/1.1 {status} Test\r\nContent-Length: {}\r\nConnection: close\r\nRetry-After: 37\r\n\r\n{body}", body.len()).unwrap();
        }
        requests
    });
    (
        OsuApi::new(store.clone(), origin.clone()),
        OsuApi::new(store.clone(), origin),
        store,
        worker,
    )
}

#[test]
fn two_hosts_share_manual_disconnect_rotation_and_forget_without_secret_readback() {
    let (toolbox, standalone, _, worker) = hosts(vec![
        (200, GRANT),
        (200, GRANT),
        (200, GRANT),
        (200, GRANT),
        (200, GRANT),
        (
            200,
            r#"{"access_token":"rotated-bearer","expires_in":3600}"#,
        ),
        (
            200,
            r#"{"id":1,"beatmapset_id":5,"checksum":"0123456789abcdef0123456789abcdef"}"#,
        ),
    ]);
    assert!(!standalone.restore().unwrap().saved);
    let state = toolbox.connect(" 123 ", " fixture-secret ".into()).unwrap();
    assert_eq!(
        serde_json::to_value(&state).unwrap(),
        serde_json::json!({
            "connected": true, "enabled": true, "saved": true, "clientId": "123", "message": ""
        })
    );
    let state = standalone.status().unwrap();
    assert!(state.enabled && state.saved && !state.connected);
    assert!(standalone.restore().unwrap().connected);
    assert!(standalone.status().unwrap().connected);
    assert!(!toolbox.disconnect().unwrap().enabled);
    assert!(matches!(
        standalone.score("scores/73"),
        Err(Error::Disconnected)
    ));
    let disabled = standalone.restore().unwrap();
    assert!(disabled.saved && !disabled.connected && !disabled.enabled);
    assert_eq!(
        standalone.connect("456", String::new()).unwrap_err(),
        Error::MissingSecret
    );
    standalone.connect("123", String::new()).unwrap();
    assert!(toolbox.restore().unwrap().connected);
    standalone.connect("123", "rotated-secret".into()).unwrap();
    // Request directly, without an intervening restore or status refresh.
    assert_eq!(
        toolbox.beatmap(MAP, || false).unwrap(),
        Some(Beatmap { id: 1, set_id: 5 })
    );
    assert!(!standalone.forget().unwrap().saved);
    assert!(matches!(
        toolbox.replay("scores/73"),
        Err(Error::Disconnected)
    ));
    assert!(!toolbox.status().unwrap().saved);
    assert!(!toolbox.forget().unwrap().saved);
    let log = worker.join().unwrap();
    for request in &log[..6] {
        assert!(request.starts_with("POST /oauth/token "));
        assert!(request.contains("grant_type=client_credentials"));
        assert!(request.contains("scope=public"));
        assert!(!request.to_lowercase().contains("authorization:"));
    }
    assert!(
        log[..4]
            .iter()
            .all(|request| request.contains("client_secret=fixture-secret"))
    );
    assert!(
        log[4..6]
            .iter()
            .all(|request| request.contains("client_secret=rotated-secret"))
    );
    assert!(
        log[6]
            .to_lowercase()
            .contains("authorization: bearer rotated-bearer")
    );
    assert!(!log[6].contains("secret"));
}

#[test]
fn failed_validation_or_storage_never_replaces_a_working_entry_or_leaks_details() {
    let (api, other, store, worker) = hosts(vec![
        (200, GRANT),
        (401, "invalid-replacement"),
        (200, "secret response"),
        (200, GRANT),
        (503, "fixture-secret"),
    ]);
    api.connect("1", "fixture-secret".into()).unwrap();
    let before = store.read().unwrap();
    assert_eq!(
        api.connect("2", "invalid-replacement".into()).unwrap_err(),
        Error::Rejected
    );
    assert_eq!(
        api.connect("2", "invalid-replacement".into()).unwrap_err(),
        Error::Response
    );
    store.read_only.store(true, Ordering::Relaxed);
    assert_eq!(
        api.connect("2", "unsaved".into()).unwrap_err(),
        Error::Storage
    );
    assert!(api.status().unwrap().connected);
    assert_eq!(store.read().unwrap(), before);
    let failed = other.restore().unwrap();
    assert!(failed.enabled && failed.saved && !failed.connected);
    assert!(!failed.message.contains("fixture-secret"));
    assert!(failed.message.contains("503"));
    worker.join().unwrap();
}

#[test]
fn locked_vault_fails_closed_and_unlock_allows_retry() {
    let (api, other, store, worker) = hosts(vec![(200, GRANT)]);
    api.connect("1", "fixture-secret".into()).unwrap();
    store.locked.store(true, Ordering::Relaxed);
    assert!(matches!(api.score("scores/3"), Err(Error::Storage)));
    assert_eq!(api.forget().unwrap_err(), Error::Storage);
    assert_eq!(other.status().unwrap_err(), Error::Storage);
    store.locked.store(false, Ordering::Relaxed);
    assert!(!api.restore().unwrap().connected);
    assert!(other.status().unwrap().saved);
    api.forget().unwrap();
    assert!(!other.status().unwrap().saved);
    worker.join().unwrap();
}

#[test]
fn invalid_inputs_and_corrupt_vault_entries_do_not_contact_the_server() {
    let (api, _, store, worker) = hosts(Vec::new());
    for id in ["", "0", "-1", "+2", "a", "12345678912345678912345"] {
        assert_eq!(
            api.connect(id, "synthetic".into()).unwrap_err(),
            Error::InvalidDetails
        );
    }
    for secret in ["bad\nvalue".into(), "x".repeat(513)] {
        assert_eq!(api.connect("1", secret).unwrap_err(), Error::InvalidDetails);
    }
    for key in [
        "scores/0",
        "scores/../me",
        "https://example.com",
        "scores/1?query",
        "scores/+2",
        "scores/taiko/1/download",
    ] {
        assert!(matches!(api.score(key), Err(Error::InvalidRequest)));
    }
    assert_eq!(api.beatmap("a", || false), Err(Error::InvalidRequest));
    for bytes in [vec![], b"{\"id\":\"someone".to_vec(), vec![0; 2049]] {
        *store.entry.lock().unwrap() = Some(bytes);
        assert_eq!(api.restore().unwrap_err(), Error::InvalidEntry);
        api.forget().unwrap();
        assert!(!api.status().unwrap().saved);
    }
    assert!(worker.join().unwrap().is_empty());
}

#[test]
fn oauth_rate_limits_apply_to_every_consumer_and_never_commit_a_failed_key() {
    let (api, _, _, worker) = hosts(vec![(429, "secret body")]);
    let error = api.connect("1", "fixture-secret".into()).unwrap_err();
    assert!(matches!(error, Error::RateLimited(1..=37)));
    assert!(api.retry_after().is_some());
    assert!(matches!(
        api.connect("2", "other-secret".into()),
        Err(Error::RateLimited(_))
    ));
    assert!(!api.status().unwrap().saved);
    assert_eq!(worker.join().unwrap().len(), 1);
}

#[test]
fn bearer_is_invalidated_by_401_and_a_mismatched_map_is_never_accepted() {
    let (api, _, _, worker) = hosts(vec![
        (200, GRANT),
        (401, "secret body"),
        (200, GRANT),
        (
            200,
            r#"{"id":1,"beatmapset_id":5,"checksum":"FFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF"}"#,
        ),
    ]);
    api.connect("1", "fixture-secret".into()).unwrap();
    assert_eq!(api.beatmap(MAP, || true), Err(Error::Paused));
    let response = api.score("scores/1").unwrap();
    assert_eq!(response.status, 401);
    assert!(response.body.is_empty());
    assert!(!api.status().unwrap().connected);
    assert_eq!(api.beatmap(MAP, || false).unwrap(), None);
    assert_eq!(worker.join().unwrap().len(), 4);
}

#[test]
fn an_explicit_connection_check_verifies_even_an_unexpired_client() {
    let (api, _, _, worker) = hosts(vec![(200, GRANT), (401, "invalid")]);
    api.connect("123", "fixture-secret".into()).unwrap();
    assert!(api.status().unwrap().connected);
    let state = api.restore().unwrap();
    assert!(!state.connected && state.saved && state.enabled);
    assert_eq!(state.message, Error::Rejected.to_string());
    assert_eq!(worker.join().unwrap().len(), 2);
}

#[test]
fn a_slow_reconnect_cannot_resurrect_a_key_forgotten_during_oauth() {
    let (api, other, _, worker) = hosts_with(vec![(200, GRANT), (200, GRANT)], |vault, count| {
        if count == 2 {
            vault.remove().unwrap();
        }
    });
    api.connect("1", "fixture-secret".into()).unwrap();
    assert_eq!(
        other.connect("1", String::new()).unwrap_err(),
        Error::Changed
    );
    assert!(!api.status().unwrap().saved);
    assert!(!other.status().unwrap().connected);
    worker.join().unwrap();
}
