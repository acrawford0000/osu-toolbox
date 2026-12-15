//! Synthetic loopback and wire-format tests.

use super::*;
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    thread,
};

fn reply(status: u16, body: &str) -> String {
    format!(
        "HTTP/1.1 {status} Fixture\r\nContent-Length: {}\r\nConnection: close\r\nRetry-After: 37\r\nLocation: /redirect\r\n\r\n{body}",
        body.len()
    )
}

fn host<const N: usize>(replies: [String; N]) -> (TrackClient, thread::JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("loopback port");
    let client = TrackClient::fixture(listener.local_addr().expect("loopback address").port());
    listener.set_nonblocking(true).expect("poll listener");
    let server = thread::spawn(move || {
        let mut requests = Vec::new();
        for response in replies {
            let deadline = Instant::now() + Duration::from_secs(5);
            let mut socket = loop {
                match listener.accept() {
                    Ok((socket, _)) => break socket,
                    Err(err) if err.kind() == io::ErrorKind::WouldBlock => {
                        assert!(Instant::now() < deadline, "expected a loopback request");
                        thread::sleep(Duration::from_millis(2));
                    }
                    Err(err) => panic!("loopback accept failed: {err}"),
                }
            };
            socket.set_nonblocking(false).expect("blocking socket");
            socket
                .set_read_timeout(Some(Duration::from_secs(3)))
                .expect("read timeout");
            let mut reader = BufReader::new(&socket);
            let mut request = String::new();
            while !request.ends_with("\r\n\r\n") {
                assert!(reader.read_line(&mut request).expect("request line") > 0);
            }
            requests.push(request);
            socket
                .write_all(response.as_bytes())
                .expect("fixture reply");
        }
        requests
    });
    (client, server)
}

#[test]
fn read_and_explicit_update_use_only_public_numeric_parameters() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<TrackClient>();
    let (client, server) = host([
        reply(200, "[]"),
        reply(200, r#"{"exists":true,"newhs":[]}"#),
    ]);
    assert_eq!(client.history(0, Ruleset::Osu), Err(Error::InvalidRequest));
    assert_eq!(client.update(0, Ruleset::Osu), Err(Error::InvalidRequest));
    assert_eq!(client.history(42, Ruleset::Mania), Ok(vec![]));
    assert_eq!(client.update(42, Ruleset::Mania), Ok(()));
    let requests = server.join().expect("fixture finished");
    assert!(requests[0].starts_with("GET /stats_history?user=42&mode=3 "));
    assert!(requests[1].starts_with("POST /update?user=42&mode=3 "));
    for request in requests {
        let request = request.to_lowercase();
        assert!(!request.contains("authorization"));
        assert!(!request.contains("cookie"));
        assert!(!request.contains("token"));
    }
}

#[test]
fn every_metric_survives_with_exact_scores_and_zero_counts() {
    let body = r#"[{
        "timestamp":"1970-01-01T01:00:00.123456789+01:00",
        "pp_raw":123.5,"pp_rank":456,"level":7.25,"accuracy":98.75,"playcount":12,
        "ranked_score":"9007199254740993","total_score":"18446744073709551615",
        "count_rank_ss":1,"count_rank_s":2,"count_rank_a":3,
        "count300":4,"count100":5,"count50":0,"future_metadata":{"valid":true}
    }]"#;
    let (client, server) = host([reply(200, body)]);
    assert_eq!(
        client.history(1, Ruleset::Taiko),
        Ok(vec![Snapshot {
            timestamp: 123,
            pp_raw: Some(123.5),
            pp_rank: Some(456),
            level: Some(7.25),
            accuracy: Some(98.75),
            playcount: Some(12),
            ranked_score: Some(9_007_199_254_740_993),
            total_score: Some(u64::MAX),
            count_rank_ss: Some(1),
            count_rank_s: Some(2),
            count_rank_a: Some(3),
            count300: Some(4),
            count100: Some(5),
            count50: Some(0),
        }])
    );
    server.join().expect("fixture finished");
}

#[test]
fn missing_null_and_invalid_metrics_leave_independent_gaps() {
    let rows = history::decode(
        br#"[{
        "timestamp":"1970-01-01T00:00:00Z","accuracy":101,"pp_raw":1e999,"level":-2,
        "pp_rank":null,"ranked_score":"18446744073709551616","total_score":18446744073709551615,
        "count_rank_a":-1,"count_rank_s":"0","count50":false,"count300":{"invalid":4},"count100":0.5
    }]"#,
    )
    .expect("other metrics stay usable");
    assert_eq!(
        rows,
        [Snapshot {
            total_score: Some(u64::MAX),
            count_rank_s: Some(0),
            ..Snapshot::default()
        }]
    );
}

#[test]
fn escaped_offsets_and_decimal_score_strings_are_decoded() {
    let rows = history::decode(
        br#"[{"timestamp":"1970-01-01T01:00:00\u002b01:00","ranked_score":"\u00312"}]"#,
    )
    .expect("escaped characters");
    assert_eq!(
        rows,
        [Snapshot {
            ranked_score: Some(12),
            ..Snapshot::default()
        }]
    );
}

#[test]
fn utc_legacy_dates_and_offsets_sort_stably_to_milliseconds() {
    let rows = history::decode(
        br#"[
        {"timestamp":"1970-01-01 00:00:01.0339","playcount":5},
        {"timestamp":"1970-01-01T05:30:00+05:30","playcount":1},
        {"timestamp":"1969-12-31T19:59:59.999999-04:00","playcount":0},
        {"timestamp":"1970-01-01","playcount":2},
        {"timestamp":"1969-12-31T20:00:00.000999-04:00","playcount":3},
        {"timestamp":"1970-01-01 00:00:01","playcount":4},
        null, {}, {"timestamp":"2021-02-29"}, {"timestamp":"2024-02-01T00:00:00+24:00"},
        {"timestamp":true},{"timestamp":"1970-01-01!00:00:01Z"}
    ]"#,
    )
    .expect("some timestamps are valid");
    let pairs: Vec<_> = rows.iter().map(|s| (s.timestamp, s.playcount)).collect();
    assert_eq!(
        pairs,
        [
            (-1, Some(0)),
            (0, Some(1)),
            (0, Some(2)),
            (0, Some(3)),
            (1000, Some(4)),
            (1033, Some(5))
        ]
    );
}

#[test]
fn empty_history_is_distinct_from_corrupt_history() {
    assert_eq!(history::decode(b"null"), Ok(vec![]));
    assert_eq!(history::decode(b"[]"), Ok(vec![]));
    for input in [
        "",
        "[",
        "[] []",
        "null !",
        "{}",
        "[[]]",
        "[42]",
        "[null,{}]",
        r#"[{"timestamp":"2025-12-01T12:00:00"}]"#,
        r#"[{"timestamp":"2024-02-29"}"#,
        r#"[{"timestamp":"2024-02-29","timestamp":"2024-03-01"}]"#,
    ] {
        assert_eq!(
            history::decode(input.as_bytes()),
            Err(Error::Response),
            "{input}"
        );
    }
}

#[test]
fn raw_row_cap_includes_discarded_entries() {
    let mut raw = format!(
        r#"[{}{{"timestamp":"2021-01-01"}}]"#,
        "null,".repeat(99_999)
    );
    assert_eq!(history::decode(raw.as_bytes()).expect("at cap").len(), 1);
    raw.pop();
    raw.push_str(",null]");
    assert_eq!(history::decode(raw.as_bytes()), Err(Error::Response));
}

#[test]
fn nesting_limit_applies_to_ignored_values_but_skips_brackets_inside_strings() {
    let brackets = "[".repeat(64);
    let nested = format!(
        r#"[{{"timestamp":"2020-01-01","extra":{brackets}0{}}}]"#,
        "]".repeat(64)
    );
    let text = format!(r#"[{{"timestamp":"2020-01-01","extra":"\"{brackets}"}}]"#);
    assert_eq!(history::decode(nested.as_bytes()), Err(Error::Response));
    assert_eq!(
        history::decode(text.as_bytes())
            .expect("escaped quote")
            .len(),
        1
    );
}

#[test]
fn full_history_at_the_row_limit_keeps_all_observations() {
    let mut body = String::from("[");
    let row = r#"{"timestamp":"2020-01-01T00:00:00Z","ranked_score":"9007199254740993"},"#;
    body.reserve_exact(100_000 * row.len());
    for _ in 0..100_000 {
        body.push_str(row);
    }
    body.pop();
    body.push(']');
    let history = history::decode(body.as_bytes()).expect("maximum history");
    assert_eq!(history.len(), 100_000);
    assert!(
        history
            .iter()
            .all(|s| s.ranked_score == Some(9_007_199_254_740_993))
    );
}

#[test]
fn rejects_oversized_stream_after_valid_prefix_and_declared_update_overflow() {
    let mut stream = String::from("HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n[]");
    stream.extend(std::iter::repeat_n(' ', (32 << 20) - 1));
    let (client, server) = host([
        stream,
        "HTTP/1.1 200 OK\r\nContent-Length: 1048577\r\nConnection: close\r\n\r\n".to_owned(),
    ]);
    assert_eq!(client.history(12, Ruleset::Catch), Err(Error::Response));
    assert_eq!(client.update(12, Ruleset::Catch), Err(Error::Response));
    server.join().expect("fixture finished");
}

#[test]
fn valid_prefix_with_truncated_response_is_not_an_empty_history() {
    let (client, server) =
        host(["HTTP/1.1 200 OK\r\nContent-Length: 3\r\nConnection: close\r\n\r\n[]".to_owned()]);
    assert_eq!(client.history(1, Ruleset::Taiko), Err(Error::Network));
    server.join().expect("fixture finished");
}

#[test]
fn redirects_are_not_followed_and_errors_expose_no_identifiers_or_response_data() {
    let (client, server) = host([
        reply(302, "private"),
        reply(503, "private"),
        reply(200, "private"),
    ]);
    let errors = [
        client.update(999999, Ruleset::Taiko).expect_err("redirect"),
        client
            .history(999999, Ruleset::Taiko)
            .expect_err("server error"),
        client
            .history(999999, Ruleset::Taiko)
            .expect_err("bad JSON"),
    ];
    assert_eq!(
        errors,
        [Error::Http(302), Error::Http(503), Error::Response]
    );
    for err in errors {
        let messages = format!("{err} {err:?}");
        for data in [
            "999999",
            "private",
            "127.0.0.1",
            "/stats_history",
            "/update",
        ] {
            assert!(!messages.contains(data));
        }
    }
    server.join().expect("fixture finished");
}

#[test]
fn update_handles_no_content_and_player_not_found() {
    let (client, server) = host([
        reply(204, ""),
        reply(200, r#"{"exists":false}"#),
        reply(200, "invalid"),
        reply(200, "[true]"),
        reply(404, ""),
    ]);
    assert_eq!(client.update(2, Ruleset::Osu), Ok(()));
    assert_eq!(client.update(2, Ruleset::Osu), Err(Error::NotFound));
    assert_eq!(client.update(2, Ruleset::Osu), Err(Error::Response));
    assert_eq!(client.update(2, Ruleset::Osu), Err(Error::Response));
    assert_eq!(client.update(2, Ruleset::Osu), Err(Error::NotFound));
    server.join().expect("fixture finished");
}

#[test]
fn clones_share_per_class_cooldowns_without_preventing_history_fallback() {
    let (client, server) = host([reply(429, "{}"), reply(200, "[]"), reply(429, "{}")]);
    assert_eq!(client.update(2, Ruleset::Osu), Err(Error::RateLimited(37)));
    assert!(matches!(
        client.clone().update(3, Ruleset::Taiko),
        Err(Error::RateLimited(1..=37))
    ));
    assert_eq!(client.history(2, Ruleset::Osu), Ok(vec![]));
    assert_eq!(
        client.history(2, Ruleset::Catch),
        Err(Error::RateLimited(37))
    );
    assert!(matches!(
        client.clone().history(7, Ruleset::Mania),
        Err(Error::RateLimited(1..=37))
    ));
    assert_eq!(server.join().expect("fixture finished").len(), 3);
}

#[test]
fn five_update_attempts_exhaust_one_budget_even_across_failures_and_clones() {
    let (client, server) = host(std::array::from_fn::<_, 5, _>(|_| reply(503, "{}")));
    for id in 1..=5 {
        assert_eq!(
            client.clone().update(id, Ruleset::Taiko),
            Err(Error::Http(503))
        );
    }
    assert!(matches!(
        client.update(6, Ruleset::Osu),
        Err(Error::RateLimited(1..=60))
    ));
    assert_eq!(server.join().expect("fixture finished").len(), 5);
}

#[test]
fn rolling_window_expires_per_request_and_honors_longer_server_backoff() {
    let start = Instant::now();
    let mut budget = Budget::new(2);
    assert_eq!(budget.reserve(start), Ok(()));
    assert_eq!(budget.reserve(start + Duration::from_secs(1)), Ok(()));
    assert_eq!(
        budget.backoff(start + Duration::from_secs(1), 1),
        Error::RateLimited(59)
    );
    assert_eq!(
        budget.reserve(start + Duration::from_millis(59_999)),
        Err(Error::RateLimited(1))
    );
    let next = start + Duration::from_secs(60);
    assert_eq!(budget.reserve(next), Ok(()));
    assert_eq!(budget.reserve(next), Err(Error::RateLimited(1)));
    assert_eq!(budget.backoff(next, 90), Error::RateLimited(90));
    assert_eq!(budget.backoff(next, 5), Error::RateLimited(90));
    assert_eq!(
        budget.reserve(next + Duration::from_secs(89)),
        Err(Error::RateLimited(1))
    );
    assert_eq!(budget.reserve(next + Duration::from_secs(90)), Ok(()));
}

#[test]
fn retry_after_accepts_dates_and_bounds_unsafe_or_missing_delays() {
    let now = SystemTime::UNIX_EPOCH + Duration::from_millis(250);
    assert_eq!(retry_seconds(Some("Thu, 01 Jan 1970 00:00:08 GMT"), now), 8);
    assert_eq!(retry_seconds(Some("0"), now), 1);
    assert_eq!(retry_seconds(Some("18446744073709551615"), now), 86_400);
    assert_eq!(retry_seconds(Some("invalid"), now), 60);
    assert_eq!(retry_seconds(None, now), 60);
}

#[test]
fn stalled_requests_get_a_distinct_timeout_error() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("loopback port");
    let origin = format!(
        "http://{}",
        listener.local_addr().expect("loopback address")
    );
    let client = TrackClient::build(origin, Duration::from_millis(100)).expect("client");
    // An open listener with no reply stalls until the request timeout.
    assert_eq!(client.history(1, Ruleset::Osu), Err(Error::Timeout));
}

#[test]
fn decimal_strings_distinguish_zero_from_missing_or_malformed_metrics() {
    let rows = history::decode(
        br#"[{"timestamp":"2024-11-23","pp_raw":"0","level":"67.25","accuracy":"99.90"},
        {"timestamp":"2024-11-25","pp_raw":"","level":"1.","accuracy":"100.01"}]"#,
    )
    .expect("dated rows");
    assert_eq!(
        (rows[0].pp_raw, rows[0].level, rows[0].accuracy),
        (Some(0.0), Some(67.25), Some(99.9))
    );
    assert_eq!(
        (rows[1].pp_raw, rows[1].level, rows[1].accuracy),
        (None, None, None)
    );
}
