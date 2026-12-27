//! Synthetic reads from the real HTTP listener, without OBS or a window.
use super::*;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const FIRST: &str = "00000000-0000-4000-8000-000000000000";
const SECOND: &str = "00000000-0000-4000-8000-000000000001";
const SAMPLE: &[u8] = b"\xff\xd8\xfffixture\xff\xd9";

async fn fetch(host: &str, command: &str, headers: &str) -> Vec<u8> {
    let mut stream = tokio::net::TcpStream::connect(host)
        .await
        .expect("loopback");
    let fetch = format!("{command} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n{headers}\r\n");
    stream.write_all(fetch.as_bytes()).await.expect("send");
    let mut bytes = Vec::new();
    timeout(Duration::from_secs(2), stream.read_to_end(&mut bytes))
        .await
        .expect("deadline")
        .expect("read");
    bytes
}

#[tokio::test]
async fn only_the_session_receiver_can_read_the_latest_composite() {
    let source = Source::default();
    let url = source.start(FIRST.into()).await.expect("start");
    let (host, key) = url
        .strip_prefix("http://")
        .expect("http")
        .split_once("/#")
        .expect("key");
    assert!(host.starts_with("127.0.0.1:"));
    let auth = format!("X-Source-Key: {key}\r\n");
    let shell = fetch(host, "GET /", "").await;
    assert!(shell.starts_with(b"HTTP/1.1 200"));
    assert!(
        !shell
            .windows(key.len())
            .any(|slice| slice == key.as_bytes())
    );
    assert!(
        fetch(host, "GET /frame", &auth)
            .await
            .starts_with(b"HTTP/1.1 204")
    );

    source.publish(FIRST, 1, SAMPLE).expect("frame");
    for (command, headers) in [
        ("GET /frame", String::new()),
        ("GET /frame", "X-Source-Key: unrelated\r\n".into()),
        (
            "GET /frame",
            format!("{auth}Origin: https://example.org\r\n"),
        ),
        (
            "GET /frame",
            format!("{auth}Sec-Fetch-Site: cross-site\r\n"),
        ),
        ("GET /frame?test", auth.clone()),
        ("POST /frame", auth.clone()),
        ("OPTIONS /frame", auth.clone()),
        ("GET /stop", auth.clone()),
    ] {
        let response = fetch(host, command, &headers).await;
        assert!(response.starts_with(b"HTTP/1.1 404"));
        assert!(!response.ends_with(SAMPLE));
    }
    // A reconnect starts at the current frame, with no history or producer IPC.
    for _ in 0..2 {
        let response = fetch(host, "GET /frame", &auth).await;
        assert!(response.starts_with(b"HTTP/1.1 200"));
        assert!(response.ends_with(SAMPLE));
    }

    source.publish(FIRST, 3, &[]).expect("off air");
    source
        .publish(FIRST, 2, SAMPLE)
        .expect("older encode ignored");
    assert!(
        fetch(host, "GET /frame", &auth)
            .await
            .starts_with(b"HTTP/1.1 204")
    );
    source.stop(Some(FIRST));
    tokio::task::yield_now().await;
    assert!(tokio::net::TcpStream::connect(host).await.is_err());
}

#[tokio::test]
async fn replacement_rejects_late_publishers_and_malformed_images() {
    let source = Source::default();
    assert!(source.start("invalid".into()).await.is_err());
    let first = source.start(FIRST.into()).await.expect("first");
    let next = source.start(SECOND.into()).await.expect("replacement");
    assert_ne!(first.split('#').nth(1), next.split('#').nth(1));
    source.stop(Some(FIRST));
    assert!(source.publish(FIRST, 1, SAMPLE).is_err());
    assert!(source.publish(SECOND, 1, b"<html>").is_err());
    assert!(source.publish(SECOND, 1, &vec![0; MAX_FRAME + 1]).is_err());
    source.publish(SECOND, 1, SAMPLE).expect("valid owner");
    source.stop(None);
    assert!(source.publish(SECOND, 2, SAMPLE).is_err());
}
