//! Offline, separate HTTP origins. Neither service can reach the real credential store.
#![allow(clippy::unwrap_used)]
use super::*;
use chart_data::{Snapshot, Value};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    sync::mpsc,
    thread,
    time::Duration,
};

type Reply = (&'static str, u16, &'static str);
const TOKEN: Reply = (
    "POST /oauth/token",
    200,
    r#"{"access_token":"local-only","expires_in":3600}"#,
);
const NORI: Reply = (
    "GET /api/v2/users/@Nori/osu",
    200,
    r#"{"id":41,"username":"Nori","country_code":"JP"}"#,
);
const HISTORY: Reply = (
    "GET /stats_history?user=41&mode=0",
    200,
    r#"[{"count_rank_ss":94,"timestamp":"2024-11-25T10:31:00Z","total_score":"9007199254740993"}]"#,
);
const CURSOR: i64 = 1_732_536_000_000; // 2024-11-25 12:00 UTC

fn server(
    replies: Vec<Reply>,
    official: bool,
    before: impl Fn(usize) + Send + 'static,
) -> (u16, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();
    let worker = thread::spawn(move || {
        for (idx, (expected, status, body)) in replies.into_iter().enumerate() {
            let start = Instant::now();
            let (mut stream, _) = loop {
                match listener.accept() {
                    Ok(client) => break client,
                    Err(e)
                        if e.kind() == std::io::ErrorKind::WouldBlock
                            && start.elapsed() < Duration::from_secs(15) =>
                    {
                        thread::sleep(Duration::from_millis(2))
                    }
                    Err(e) => panic!("fixture did not receive expected request {expected}: {e}"),
                }
            };
            stream.set_nonblocking(false).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut reader = BufReader::new(&stream);
            let mut head = String::new();
            while !head.ends_with("\r\n\r\n") {
                assert!(reader.read_line(&mut head).unwrap() > 0);
            }
            assert!(head.starts_with(&format!("{expected} ")));
            assert_eq!(
                head.to_ascii_lowercase().contains("authorization:"),
                official && expected.starts_with("GET")
            );
            let len = head
                .lines()
                .find_map(|line| {
                    line.to_ascii_lowercase()
                        .strip_prefix("content-length: ")?
                        .parse()
                        .ok()
                })
                .unwrap_or(0);
            let mut request = vec![0; len];
            reader.read_exact(&mut request).unwrap();
            if !official {
                assert!(request.is_empty());
            }
            before(idx);
            write!(stream,"HTTP/1.1 {status} Test\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",body.len()).unwrap();
        }
    });
    (port, worker)
}

fn session(profiles: Vec<Reply>, histories: Vec<Reply>) -> (Chart, [thread::JoinHandle<()>; 2]) {
    let (p, users) = server(profiles, true, |_| {});
    let (h, track) = server(histories, false, |_| {});
    let api = OsuApi::fixture(p);
    api.connect("1", "synthetic".into()).unwrap();
    (
        Chart::with_clients(api, TrackClient::fixture(h)),
        [users, track],
    )
}

fn add(chart: &Chart, name: &str, mode: Ruleset) -> PlayerKey {
    let work = chart.add(name, mode).unwrap();
    let key = work.key();
    work.execute().unwrap();
    key
}

#[test]
fn compare_the_three_players_in_the_proposals() {
    let (chart, workers) = session(
        vec![
            TOKEN,
            NORI,
            (
                "GET /api/v2/users/@Kiri/taiko",
                200,
                r#"{"id":42,"username":"Kiri"}"#,
            ),
            (
                "GET /api/v2/users/@Sumi/mania",
                200,
                r#"{"id":43,"username":"Sumi"}"#,
            ),
        ],
        vec![
            HISTORY,
            (
                "GET /stats_history?user=42&mode=1",
                200,
                r#"[{"count_rank_ss":73,"timestamp":"2024-11-27T12:00:00Z"},{"count_rank_ss":72,"timestamp":"2024-11-23T12:00:00Z"}]"#,
            ),
            (
                "GET /stats_history?user=43&mode=3",
                200,
                r#"[{"count_rank_ss":47,"timestamp":"2024-11-26T10:15:00+01:00"}]"#,
            ),
        ],
    );
    let n = add(&chart, "Nori", Ruleset::Osu);
    let k = add(&chart, "Kiri", Ruleset::Taiko);
    let s = add(&chart, "Sumi", Ruleset::Mania);
    for worker in workers {
        worker.join().unwrap();
    }
    let data = chart.comparison(Metric::default()).unwrap();
    let results: Vec<_> = data
        .nearest(CURSOR)
        .map(|r| {
            let point = r.point.unwrap();
            (r.key, point.value, (point.timestamp - CURSOR) / 60_000)
        })
        .collect();
    assert_eq!(
        results,
        [
            (n, Value::Integer(94), -89),
            (k, Value::Integer(72), -2880),
            (s, Value::Integer(47), 1275)
        ]
    );
    chart.set_visible(k, false).unwrap();
    let score = chart.comparison(Metric::TotalScore).unwrap();
    let rows: Vec<_> = score.nearest(CURSOR).collect();
    assert_eq!(rows.len(), 2);
    assert_eq!(
        serde_json::to_value(rows[0]).unwrap()["point"]["value"],
        "9007199254740993"
    );
    assert!(rows[1].point.is_none());
    chart.remove(s).unwrap();
    assert_eq!(chart.comparison(Metric::default()).unwrap().lines.len(), 1);
}

#[test]
fn opt_in_updates_only_the_new_player_before_the_first_read() {
    let (chart, workers) = session(
        vec![
            TOKEN,
            NORI,
            ("GET /api/v2/users/@former/taiko", 200, NORI.2),
            (
                "GET /api/v2/users/@Kiri/taiko",
                200,
                r#"{"id":42,"username":"Kiri"}"#,
            ),
        ],
        vec![
            ("POST /update?user=41&mode=0", 200, r#"{"exists":true}"#),
            HISTORY,
            HISTORY,
            ("GET /stats_history?user=41&mode=2", 200, "[]"),
            ("GET /stats_history?user=42&mode=1", 200, "[]"),
        ],
    );
    let first = chart.add_with_update("Nori", Ruleset::Osu).unwrap();
    let key = first.key();
    first.execute().unwrap();
    let player = chart.players().unwrap().remove(0);
    assert_eq!((player.snapshots, player.message), (1, None));

    // A duplicate account must be rejected before a public update, even
    // when discovered by resolving a different name.
    assert!(matches!(
        chart
            .add_with_update("former", Ruleset::Taiko)
            .unwrap()
            .execute(),
        Err(Error::Duplicate)
    ));
    chart.retry(key).unwrap().execute().unwrap();
    chart
        .select_mode(key, Ruleset::Catch)
        .unwrap()
        .execute()
        .unwrap();
    add(&chart, "Kiri", Ruleset::Taiko);
    for worker in workers {
        worker.join().unwrap();
    }
    assert_eq!(chart.players().unwrap().len(), 2);
}

#[test]
fn throttled_update_on_add_still_reads_saved_history_with_a_safe_warning() {
    let (chart, workers) = session(
        vec![TOKEN, NORI],
        vec![
            ("POST /update?user=41&mode=0", 429, "private response"),
            HISTORY,
        ],
    );
    chart
        .add_with_update("Nori", Ruleset::Osu)
        .unwrap()
        .execute()
        .unwrap();
    for worker in workers {
        worker.join().unwrap();
    }
    let player = chart.players().unwrap().remove(0);
    assert_eq!((player.status, player.snapshots), (Status::Ready, 1));
    let warning = player.message.unwrap();
    assert!(warning.contains("rate limit"));
    assert!(!warning.contains("private"));
}

#[test]
fn mode_cache_explicit_update_fallback_and_failed_retry_keep_good_data() {
    let (chart, workers) = session(
        vec![TOKEN, NORI],
        vec![
            HISTORY,
            ("GET /stats_history?user=41&mode=2", 200, "[]"),
            (
                "POST /update?user=41&mode=0",
                429,
                r#"{"private":"not for display"}"#,
            ),
            HISTORY,
            ("GET /stats_history?user=41&mode=0", 503, "offline"),
        ],
    );
    let key = add(&chart, "Nori", Ruleset::Osu);
    assert!(matches!(
        chart.add(" nori ", Ruleset::Catch),
        Err(Error::Duplicate)
    ));
    chart
        .select_mode(key, Ruleset::Catch)
        .unwrap()
        .execute()
        .unwrap();
    assert_eq!(chart.players().unwrap()[0].status, Status::Empty);
    chart
        .select_mode(key, Ruleset::Osu)
        .unwrap()
        .execute()
        .unwrap();
    assert_eq!(chart.players().unwrap()[0].snapshots, 1);
    let request = chart.update(key).unwrap();
    assert!(matches!(chart.update(key), Err(Error::Busy)));
    request.execute().unwrap();
    let player = chart.players().unwrap().remove(0);
    assert_eq!(player.status, Status::Ready);
    let message = player.message.unwrap();
    assert!(message.contains("Update failed"));
    assert!(!message.contains("private"));
    assert!(matches!(
        chart.retry(key).unwrap().execute(),
        Err(Error::History(_))
    ));
    for worker in workers {
        worker.join().unwrap();
    }
    let player = chart.players().unwrap().remove(0);
    assert_eq!((player.status, player.snapshots), (Status::Failed, 1));
    assert_eq!(
        chart
            .comparison(Metric::default())
            .unwrap()
            .nearest(CURSOR)
            .next()
            .unwrap()
            .point
            .unwrap()
            .value,
        Value::Integer(94)
    );
}

#[test]
fn delayed_http_completion_cannot_resurrect_a_removed_player() {
    delayed_after_removal(HISTORY);
}

#[test]
fn delayed_http_failure_is_superseded_after_removal() {
    delayed_after_removal((HISTORY.0, 503, "offline"));
}

fn delayed_after_removal(reply: Reply) {
    let (tx, rx) = mpsc::channel();
    let (go, wait) = mpsc::channel();
    let (p, users) = server(vec![TOKEN, NORI], true, |_| {});
    let (h, track) = server(vec![reply], false, move |_| {
        tx.send(()).unwrap();
        wait.recv_timeout(Duration::from_secs(5)).unwrap();
    });
    let api = OsuApi::fixture(p);
    api.connect("1", "synthetic".into()).unwrap();
    let chart = Chart::with_clients(api, TrackClient::fixture(h));
    let first = chart.add("Nori", Ruleset::Osu).unwrap();
    let key = first.key();
    let worker = thread::spawn(move || first.execute());
    rx.recv_timeout(Duration::from_secs(10)).unwrap();
    chart.remove(key).unwrap();
    let new = chart.add("Nori", Ruleset::Osu).unwrap();
    assert_ne!(key, new.key());
    go.send(()).unwrap();
    assert!(matches!(worker.join().unwrap(), Err(Error::Superseded)));
    assert_eq!(chart.players().unwrap()[0].snapshots, 0);
    chart.clear().unwrap();
    assert!(matches!(new.execute(), Err(Error::Superseded)));
    assert!(chart.players().unwrap().is_empty());
    users.join().unwrap();
    track.join().unwrap();
}

#[test]
fn older_jobs_do_not_cancel_a_new_mode_and_failed_loads_are_retryable() {
    let (chart, workers) = session(
        vec![TOKEN, ("GET /api/v2/users/@Nori/taiko", 404, "{}"), NORI],
        vec![HISTORY],
    );
    let first = chart.add("Nori", Ruleset::Mania).unwrap();
    let key = first.key();
    let changed = chart.select_mode(key, Ruleset::Taiko).unwrap();
    assert!(matches!(first.execute(), Err(Error::Superseded)));
    assert_eq!(chart.players().unwrap()[0].status, Status::Loading);
    assert!(matches!(
        changed.execute(),
        Err(Error::Profile(osu_api::Error::Http(404)))
    ));
    assert_eq!(chart.players().unwrap()[0].status, Status::Failed);
    drop(chart.retry(key).unwrap());
    assert_eq!(chart.players().unwrap()[0].status, Status::Cancelled);
    chart
        .select_mode(key, Ruleset::Osu)
        .unwrap()
        .execute()
        .unwrap();
    assert_eq!(chart.players().unwrap()[0].status, Status::Ready);
    for worker in workers {
        worker.join().unwrap();
    }
}

#[test]
fn cache_expires_at_five_minutes_without_sleeping() {
    let mut state = Roster::default();
    let first = state.add("one", Ruleset::Osu, Intent::Read).unwrap();
    let start = Instant::now();
    state
        .complete(first, vec![Snapshot::default()], None, start)
        .unwrap();
    let hit = state.queue(first.key, None, Intent::Read).unwrap();
    assert!(
        state
            .start(hit, start + Duration::from_secs(299))
            .unwrap()
            .is_none()
    );
    let miss = state.queue(first.key, None, Intent::Read).unwrap();
    assert!(
        state
            .start(miss, start + Duration::from_secs(300))
            .unwrap()
            .is_some()
    );
    let forced = state
        .queue(first.key, Some(Ruleset::Mania), Intent::Read)
        .unwrap();
    assert!(state.start(forced, start).unwrap().is_some());
    assert!(matches!(
        state.complete(miss, vec![], None, start),
        Err(Error::Superseded)
    ));
    assert_eq!(state.players()[0].snapshots, 0);
}

#[test]
fn aliases_cannot_create_a_second_series_or_fetch_duplicate_history() {
    let (chart, workers) = session(
        vec![
            TOKEN,
            NORI,
            ("GET /api/v2/users/@former/taiko", 200, NORI.2),
        ],
        vec![HISTORY],
    );
    let key = add(&chart, "Nori", Ruleset::Osu);
    assert!(matches!(
        chart.add("former", Ruleset::Taiko).unwrap().execute(),
        Err(Error::Duplicate)
    ));
    let players = chart.players().unwrap();
    assert_eq!(players.len(), 1);
    assert_eq!(players[0].key, key);
    for w in workers {
        w.join().unwrap();
    }
}

#[test]
fn queued_work_rechecks_the_roster_after_waiting_for_a_slot() {
    let (chart, workers) = session(vec![TOKEN], vec![]);
    let first = chart.workers.enter().unwrap();
    let second = chart.workers.enter().unwrap();
    let request = chart.add_with_update("new", Ruleset::Osu).unwrap();
    let (tx, rx) = mpsc::channel();
    let worker = thread::spawn(move || tx.send(request.execute()).unwrap());
    assert!(rx.recv_timeout(Duration::from_millis(40)).is_err());
    chart.clear().unwrap();
    drop(first);
    assert!(matches!(
        rx.recv_timeout(Duration::from_secs(3)),
        Ok(Err(Error::Superseded))
    ));
    drop(second);
    worker.join().unwrap();
    for w in workers {
        w.join().unwrap();
    }
}

#[test]
fn cache_evicts_inactive_modes_before_rejecting_an_oversize_refresh() {
    let mut state = Roster::default();
    let now = Instant::now();
    let mut keys = Vec::new();
    let full = || {
        vec![
            Snapshot {
                count_rank_ss: Some(7),
                ..Snapshot::default()
            };
            100_000
        ]
    };
    for name in ["first", "second", "third", "fourth"] {
        let t = state.add(name, Ruleset::Osu, Intent::Read).unwrap();
        state.complete(t, full(), None, now).unwrap();
        keys.push(t.key);
    }
    let other = state
        .queue(keys[0], Some(Ruleset::Mania), Intent::Read)
        .unwrap();
    state.complete(other, full(), None, now).unwrap();
    // At capacity the first player's former mode was evicted, even though fresh.
    let again = state
        .queue(keys[0], Some(Ruleset::Osu), Intent::Read)
        .unwrap();
    assert!(state.start(again, now).unwrap().is_some());
    state.complete(again, full(), None, now).unwrap();
    let extra = state.add("fifth", Ruleset::Taiko, Intent::Read).unwrap();
    state.complete(extra, vec![], None, now).unwrap();
    let retry = state.queue(extra.key, None, Intent::Retry).unwrap();
    assert!(matches!(
        state.complete(retry, vec![Snapshot::default()], None, now),
        Err(Error::Full)
    ));
    let rows = state.visible();
    assert_eq!(rows.iter().map(|(_, v)| v.len()).sum::<usize>(), 400_000);
    for (_, history) in &rows[..4] {
        assert_eq!(history[0].count_rank_ss, Some(7));
    }
    assert_eq!(rows[4].1.len(), 0);
}
