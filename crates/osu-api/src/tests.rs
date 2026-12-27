use super::*;
mod referee;
use crate::vault::MockVault;
use osu_scores::Ruleset;
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    sync::atomic::Ordering,
    thread,
    time::{Duration, Instant},
};

const GRANT: &str = r#"{"access_token":"fixture-bearer","expires_in":3600}"#;
const MAP: &str = "0123456789abcdef0123456789abcdef";

type Reply<'a> = (u16, &'a str);
type Worker = thread::JoinHandle<Vec<String>>;

#[test]
fn player_lists_keep_numeric_names_modes_and_server_order_and_cap_best() {
    let profile = (200, r#"{"id":12,"username":"1234"}"#);
    let score = serde_json::json!({
        "id": 9007199254740993_u64, "user_id": 12, "ruleset_id": 2,
        "beatmap": {"id": 1, "version":"Hard", "difficulty_rating":3.2, "checksum": MAP},
        "beatmapset":{"id":2, "artist":"Artist", "title":"Song"},
        "mods":[{"acronym":"HD"}],"accuracy":0.98,"pp":null,"rank":"A","max_combo":21,
        "statistics":{"miss":1},"total_score":440,"ended_at":"2026-01-01T00:00:00Z","has_replay":false
    });
    let mut plays = vec![score; 100];
    for (index, play) in plays.iter_mut().enumerate() {
        play["id"] = serde_json::json!(9007199254740993_u64 - index as u64);
    }
    let body = serde_json::to_string(&plays).unwrap();
    let list = (200, body.as_str());
    let (api, _, _, worker) = hosts(vec![
        (200, GRANT),
        profile,
        list,
        profile,
        list,
        profile,
        list,
        profile,
        (200, "[]"),
    ]);
    let fetch = |category, offset| api.user_scores("1234", 2, category, offset, || false);
    assert!(matches!(
        fetch(ScoreCategory::Best, 200),
        Err(Error::InvalidRequest)
    ));
    assert!(matches!(
        fetch(ScoreCategory::Firsts, 1),
        Err(Error::InvalidRequest)
    ));
    api.connect("1", "fixture-secret".into()).unwrap();
    let page = fetch(ScoreCategory::Best, 0).unwrap();
    assert_eq!(page.scores[0].id, "9007199254740993");
    assert_eq!(page.scores[99].id, "9007199254740894");
    assert_eq!(page.scores[0].mods, ["HD"]);
    assert_eq!(
        page.scores[0].rating_mods.as_deref(),
        Some(r#"[{"acronym":"HD"}]"#)
    );
    assert!(
        serde_json::to_value(&page.scores[0])
            .unwrap()
            .get("ratingMods")
            .is_none()
    );
    assert!(!page.scores[0].has_replay);
    assert_eq!(page.next_offset, Some(100));
    assert_eq!(fetch(ScoreCategory::Best, 100).unwrap().next_offset, None);
    assert_eq!(
        fetch(ScoreCategory::Pinned, 100).unwrap().next_offset,
        Some(200)
    );
    assert!(fetch(ScoreCategory::Firsts, 200).unwrap().scores.is_empty());
    let requests = worker.join().unwrap();
    assert!(requests[1].starts_with("GET /api/v2/users/@1234/fruits "));
    for (index, category, offset) in [
        (2, "best", 0),
        (4, "best", 100),
        (6, "pinned", 100),
        (8, "firsts", 200),
    ] {
        assert!(requests[index].starts_with(&format!(
            "GET /api/v2/users/12/scores/{category}?mode=fruits&limit=100&offset={offset} "
        )));
    }
}

#[test]
fn score_pages_reject_cross_account_data_and_share_the_native_cooldown() {
    let profile = (200, r#"{"id":12,"username":"Example"}"#);
    let (api, _, _, worker) = hosts(vec![
        (200, GRANT),
        profile,
        (200, "[{}]"),
        profile,
        (429, "ignored"),
    ]);
    let fetch = || api.user_scores("Example", 3, ScoreCategory::Pinned, 0, || false);
    assert!(matches!(fetch(), Err(Error::Disconnected)));
    api.connect("1", "fixture-secret".into()).unwrap();
    assert!(matches!(fetch(), Err(Error::Response)));
    assert!(matches!(fetch(), Err(Error::RateLimited(1..=37))));
    assert!(matches!(
        api.replay("scores/123"),
        Err(Error::RateLimited(_))
    ));
    assert_eq!(worker.join().unwrap().len(), 5);
}

#[test]
fn ranked_status_only_accepts_known_values_for_the_requested_checksum() {
    let (api, _, _, worker) = hosts(vec![
        (200, GRANT),
        (
            200,
            r#"{"id":1,"beatmapset_id":2,"checksum":"0123456789abcdef0123456789abcdef","status":"ranked"}"#,
        ),
        (
            200,
            r#"{"id":1,"beatmapset_id":2,"checksum":"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA","status":"ranked"}"#,
        ),
        (
            200,
            r#"{"id":1,"beatmapset_id":2,"checksum":"0123456789abcdef0123456789abcdef","status":"internal detail"}"#,
        ),
        (404, "ignored"),
    ]);
    api.connect("1", "fixture-secret".into()).unwrap();
    assert_eq!(api.ranked_status(MAP).unwrap().as_deref(), Some("ranked"));
    for _ in 0..3 {
        assert_eq!(api.ranked_status(MAP), Ok(None));
    }
    assert_eq!(worker.join().unwrap().len(), 5);
}

// Every host gets independent token and rate-limit state, but the same
// synthetic OS entry. No credential test can name the native provider.
fn hosts(replies: Vec<Reply>) -> (OsuApi, OsuApi, Arc<MockVault>, Worker) {
    hosts_with(replies, |_, _, _| {})
}

fn hosts_with(
    replies: Vec<Reply>,
    mut before_reply: impl FnMut(&MockVault, usize, &mut usize) + Send + 'static,
) -> (OsuApi, OsuApi, Arc<MockVault>, Worker) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let store = Arc::new(MockVault::default());
    let server_vault = Arc::clone(&store);
    let replies: Vec<_> = replies
        .into_iter()
        .map(|(code, body)| (code, body.to_owned()))
        .collect();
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
            let mut length = body.len();
            before_reply(&server_vault, requests.len(), &mut length);
            write!(socket, "HTTP/1.1 {status} Test\r\nContent-Length: {length}\r\nConnection: close\r\nRetry-After: 37\r\n\r\n{body}").unwrap();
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
    assert_eq!(
        standalone.user("example", Ruleset::Osu),
        Err(Error::Disconnected)
    );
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
    assert!(log[6].starts_with(&format!("GET /api/v2/beatmaps/lookup?checksum={MAP} ")));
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
    assert_eq!(api.user("example", Ruleset::Mania), Err(Error::Storage));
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
    for name in ["", " ", " @ ", "a\nb", &"x".repeat(65)] {
        assert_eq!(api.user(name, Ruleset::Taiko), Err(Error::InvalidRequest));
    }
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
    let (api, other, _, worker) =
        hosts_with(vec![(200, GRANT), (200, GRANT)], |vault, count, _| {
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

#[test]
fn profile_lookup_escapes_one_username_segment_and_projects_only_display_fields() {
    let profile = r#"{
        "id":42, "username":"Current Name", "country_code":"GB",
        "country":{"code":"GB","name":"United Kingdom"},
        "avatar_url":"https://a.ppy.sh/42?12.png",
        "cover":{"url":"https://assets.ppy.sh/user-profile-covers/42/a.jpeg"},
        "cover_url":"https://assets.ppy.sh/legacy.jpeg",
        "discord":"ignored", "page":{"html":"ignored"}
    }"#;
    let cases = [
        (" 007 ", Ruleset::Osu, "@007/osu"),
        ("@space name", Ruleset::Taiko, "@space%20name/taiko"),
        ("a/b?x#y%+", Ruleset::Catch, "@a%2Fb%3Fx%23y%25+/fruits"),
        ("星", Ruleset::Mania, "@%E6%98%9F/mania"),
    ];
    let mut replies = vec![(200, GRANT)];
    replies.extend([(200, profile); 4]);
    let (api, _, _, worker) = hosts(replies);
    api.connect("1", "fixture-secret".into()).unwrap();
    for (name, mode, _) in cases {
        let user = api.user(name, mode).unwrap();
        assert_eq!(
            serde_json::to_value(user).unwrap(),
            serde_json::json!({
                "id":42, "username":"Current Name", "countryCode":"GB", "country":"United Kingdom",
                "avatarUrl":"https://a.ppy.sh/42?12.png",
                "coverUrl":"https://assets.ppy.sh/user-profile-covers/42/a.jpeg",
            })
        );
    }
    let log = worker.join().unwrap();
    for (request, (_, _, path)) in log[1..].iter().zip(cases) {
        assert!(request.starts_with(&format!("GET /api/v2/users/{path} ")));
        assert!(
            request
                .to_lowercase()
                .contains("authorization: bearer fixture-bearer")
        );
        assert!(!request.contains("fixture-secret"));
    }
}

#[test]
fn profile_omits_untrusted_artwork_and_accepts_legacy_or_missing_details() {
    let (api, _, _, worker) = hosts(vec![
        (200, GRANT),
        (
            200,
            r#"{"id":1,"username":"demo","country":null,"cover_url":"https://assets.ppy.sh/old.jpg"}"#,
        ),
        (
            200,
            r#"{"id":1,"username":"demo","avatar_url":"https://a.ppy.sh.example.org/1","cover":{"url":"https://other@assets.ppy.sh/cover"}}"#,
        ),
        (
            200,
            r#"{"id":1,"username":"demo","avatar_url":"http://a.ppy.sh/1","cover_url":"https://assets.ppy.sh:123/cover"}"#,
        ),
    ]);
    api.connect("1", "fixture-secret".into()).unwrap();
    let legacy = api.user("demo", Ruleset::Osu).unwrap();
    assert!(legacy.country_code.is_empty() && legacy.country.is_empty());
    assert_eq!(legacy.avatar_url, None);
    assert_eq!(
        legacy.cover_url.as_deref(),
        Some("https://assets.ppy.sh/old.jpg")
    );
    for _ in 0..2 {
        let user = api.user("demo", Ruleset::Osu).unwrap();
        assert_eq!(user.avatar_url, None);
        assert_eq!(user.cover_url, None);
    }
    worker.join().unwrap();
}

#[test]
fn invalid_or_excessive_profile_responses_fail_without_returning_server_text() {
    let invalid = [
        "",
        r#"{"id":1,"username":"cut off"#,
        r#"{"id":0,"username":"demo"}"#,
        r#"[1,"demo",null,null,null,null,null]"#,
        r#"{"id":4294967296,"username":"demo"}"#,
        r#"{"id":1,"username":"\n"}"#,
        r#"{"id":1,"username":"demo","country_code":"USA"}"#,
        r#"{"id":1,"username":"demo","country_code":"GB","country":{"code":"US","name":"Example"}}"#,
    ];
    let mut replies = vec![(200, GRANT)];
    replies.extend(invalid.map(|body| (200, body)));
    replies.push((200, r#"{"id":1,"username":"demo"}"#));
    let oversized = replies.len();
    let (api, _, _, worker) = hosts_with(replies, move |_, count, length| {
        if count == oversized {
            *length = 2 * 1024 * 1024 + 1;
        }
    });
    api.connect("1", "fixture-secret".into()).unwrap();
    for _ in 0..=invalid.len() {
        assert_eq!(api.user("demo", Ruleset::Osu), Err(Error::Response));
    }
    worker.join().unwrap();
}

#[test]
fn profile_errors_share_cooldown_with_scores_and_replays() {
    let (api, _, _, worker) = hosts(vec![
        (200, GRANT),
        (200, "{}"),
        (200, "bytes"),
        (404, "ignored"),
        (429, "ignored"),
    ]);
    api.connect("1", "fixture-secret".into()).unwrap();
    api.score("scores/123").unwrap();
    api.replay("scores/mania/123").unwrap();
    assert_eq!(api.user("demo", Ruleset::Osu), Err(Error::Http(404)));
    assert!(matches!(
        api.user("demo", Ruleset::Osu),
        Err(Error::RateLimited(1..=37))
    ));
    assert!(matches!(
        api.score("scores/123"),
        Err(Error::RateLimited(_))
    ));
    assert!(matches!(
        api.replay("scores/123"),
        Err(Error::RateLimited(_))
    ));
    let log = worker.join().unwrap();
    assert!(log[1].starts_with("GET /api/v2/scores/123 "));
    assert!(log[2].starts_with("GET /api/v2/scores/mania/123/download "));
}

#[test]
fn simultaneous_cold_profile_lookups_reuse_a_single_grant() {
    let user = (200, r#"{"id":1,"username":"demo"}"#);
    let (first, cold, _, worker) = hosts(vec![(200, GRANT), (200, GRANT), user, user]);
    first.connect("1", "fixture-secret".into()).unwrap();
    assert_eq!(
        cold.user_until("demo", Ruleset::Osu, || true),
        Err(Error::Paused)
    );
    let results = thread::scope(|scope| {
        let a = scope.spawn(|| cold.user("demo", Ruleset::Osu));
        let b = scope.spawn(|| cold.user("demo", Ruleset::Mania));
        [a.join().unwrap(), b.join().unwrap()]
    });
    for r in results {
        assert_eq!(r.unwrap().id, 1);
    }
    let log = worker.join().unwrap();
    assert_eq!(
        log.iter()
            .filter(|s| s.starts_with("POST /oauth/token "))
            .count(),
        2
    );
}

#[test]
fn medal_lookup_requires_a_complete_matching_player_and_preserves_unknown_ids() {
    let valid = r#"{"id":12,"username":"test player","private":"ignored",
        "user_achievements":[{"achievement_id":990001,"achieved_at":"2021-03-24T21:05:00+00:00"}]}"#;
    let empty = r#"{"id":12,"username":"007","user_achievements":[]}"#;
    let (api, _, _, worker) = hosts(vec![
        (200, GRANT),
        (200, valid),
        (200, empty),
        (206, empty),
        (404, "ignored"),
        (429, "ignored"),
    ]);
    let lookup = |name| api.user_medals(name, || false);
    assert_eq!(lookup("Test Player"), Err(Error::Disconnected));
    api.connect("1", "fixture-secret".into()).unwrap();
    assert_eq!(api.user_medals("007", || true), Err(Error::Paused));
    let player = lookup("Test Player").unwrap();
    assert_eq!(
        serde_json::to_value(player).unwrap(),
        serde_json::json!({
            "id":12, "username":"Test Player", "awards":[{"id":990001, "earned":"2021-03-24T21:05:00+00:00"}]
        })
    );
    assert!(lookup("007").unwrap().awards.is_empty());
    assert_eq!(lookup("007"), Err(Error::Http(206)));
    assert_eq!(lookup("Missing"), Err(Error::Http(404)));
    assert!(matches!(lookup("007"), Err(Error::RateLimited(_))));
    let requests = worker.join().unwrap();
    assert!(requests[1].starts_with("GET /api/v2/users/@Test%20Player/osu "));
    assert!(requests[2].starts_with("GET /api/v2/users/@007/osu "));
}

#[test]
fn medal_lookup_rejects_aliases_missing_lists_and_bad_awards() {
    let award = r#"{"achievement_id":4,"achieved_at":"2025-01-01T00:00:00Z"}"#;
    let duplicate = format!("[{award},{award}]");
    let excessive = format!("[{}]", vec![award; 4097].join(","));
    let mut bodies = vec![
        r#"{"id":12,"username":"demo"}"#.to_owned(),
        r#"{"id":12,"username":"changed","user_achievements":[]}"#.to_owned(),
        r#"{"id":0,"username":"demo","user_achievements":[]}"#.to_owned(),
        r#"{"id":12,"username":"demo","user_achievements":["#.to_owned(),
    ];
    for list in [
        "null",
        "[{}]",
        "[null]",
        &duplicate,
        &excessive,
        r#"[{"achievement_id":0,"achieved_at":"2025-01-01T00:00:00Z"}]"#,
        r#"[{"achievement_id":1,"achieved_at":"invalid"}]"#,
        r#"[{"achievement_id":1,"achieved_at":"2999-01-01T00:00:00Z"}]"#,
    ] {
        bodies.push(format!(
            r#"{{"id":12,"username":"demo","user_achievements":{list}}}"#
        ));
    }
    let mut responses = vec![(200, GRANT)];
    responses.extend(bodies.iter().map(|s| (200, s.as_str())));
    let (api, _, _, worker) = hosts(responses);
    api.connect("1", "fixture-secret".into()).unwrap();
    for _ in bodies {
        assert_eq!(api.user_medals("demo", || false), Err(Error::Response));
    }
    worker.join().unwrap();
}
