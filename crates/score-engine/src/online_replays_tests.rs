use super::*;
use std::{
    fs,
    io::{Read, Write},
    net::TcpListener,
    sync::Arc,
    time::{Duration, Instant},
};
fn fixture() -> (tempfile::TempDir, PathBuf, PathBuf, Score) {
    let root = tempfile::tempdir().unwrap();
    let output = root.path().join("exports");
    fs::create_dir(&output).unwrap();
    let path = root.path().join("library.sqlite");
    let mut s = replays::tests::score("stable");
    s.legacy_online_id = Some("7".into());
    let c = library::db(&path).unwrap();
    c.execute(
        "INSERT INTO scores(id,data) VALUES(?1,?2)",
        params![s.id, serde_json::to_string(&s).unwrap()],
    )
    .unwrap();
    (root, path, output, s)
}
type Reply = (String, u16, String, Vec<u8>);
fn server(
    replies: Vec<Reply>,
) -> (
    Service,
    Arc<Mutex<Vec<String>>>,
    std::thread::JoinHandle<()>,
) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    let worker = std::thread::spawn(move || {
        for (expected, status, headers, body) in replies {
            let until = Instant::now() + Duration::from_secs(12);
            let mut socket = loop {
                if let Ok((s, _)) = listener.accept() {
                    break s;
                }
                assert!(Instant::now() < until, "Missing request for {expected}");
                std::thread::sleep(Duration::from_millis(5));
            };
            socket.set_nonblocking(false).unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut bytes = Vec::new();
            let mut buffer = [0; 4096];
            while !bytes.windows(4).any(|w| w == b"\r\n\r\n") {
                let n = socket.read(&mut buffer).unwrap();
                assert!(n > 0);
                bytes.extend_from_slice(&buffer[..n]);
            }
            let request = String::from_utf8_lossy(&bytes).to_string();
            assert_eq!(request.split_whitespace().nth(1), Some(expected.as_str()));
            if expected.starts_with("/api/") {
                assert!(
                    request
                        .to_lowercase()
                        .contains("authorization: bearer fixture-token")
                );
                assert!(!request.contains("fixture-secret"));
            }
            log.lock().unwrap().push(request);
            write!(
                socket,
                "HTTP/1.1 {status} OK\r\nContent-Length: {}\r\n{headers}Connection: close\r\n\r\n",
                body.len()
            )
            .unwrap();
            socket.write_all(&body).unwrap();
        }
    });
    (
        Service {
            api: osu_api::OsuApi::fixture(port),
            ..Service::default()
        },
        seen,
        worker,
    )
}
fn auth() -> Reply {
    (
        "/oauth/token".into(),
        200,
        "Content-Type: application/json\r\n".into(),
        br#"{"access_token":"fixture-token","expires_in":3600}"#.to_vec(),
    )
}
fn details(s: &Score, available: bool) -> Vec<u8> {
    serde_json::json!({"id":900,"legacy_score_id":7,"ruleset_id":s.mode,"ended_at":s.date,"has_replay":available,"beatmap":{"checksum":s.map_hash}}).to_string().into_bytes()
}
fn connect(service: &Service) {
    service.api.connect("123", "fixture-secret".into()).unwrap();
}

#[test]
fn downloader_exports_without_history_and_refuses_duplicates_changed_grants_and_game_data() {
    let root = tempfile::tempdir().unwrap();
    let registry = crate::FolderRegistry::open(&root.path().join("settings")).unwrap();
    let output = root.path().join("exports");
    fs::create_dir(&output).unwrap();
    let chosen = ReplayDestination::select(&registry, &output).unwrap();
    let score = replays::tests::score("stable");
    let mut expected = replays::tests::replay_bytes(&score, 20_170_101);
    let at = expected.len() - 8;
    expected[at..].copy_from_slice(&7_i64.to_le_bytes());
    let (service, _, worker) = server(vec![
        auth(),
        (
            "/api/v2/scores/900".into(),
            200,
            String::new(),
            details(&score, true),
        ),
        (
            "/api/v2/scores/900/download".into(),
            200,
            String::new(),
            expected.clone(),
        ),
    ]);
    connect(&service);
    for id in ["", "0", "001", "-1", "123/file", "scores/7", "../90", "9:2"] {
        assert!(chosen.save_with(&registry, id, &service).is_err());
    }
    assert_eq!(
        chosen.save_with(&registry, "900", &service).unwrap(),
        "score-900.osr"
    );
    worker.join().unwrap();
    let saved = output.join("score-900.osr");
    assert_eq!(fs::read(&saved).unwrap(), expected);
    fs::write(&saved, b"existing file").unwrap();
    assert_eq!(
        chosen.save_with(&registry, "900", &service).unwrap_err(),
        EXISTS
    );
    assert_eq!(fs::read(&saved).unwrap(), b"existing file");
    fs::write(output.join("osu!.db"), b"").unwrap();
    assert!(ReplayDestination::select(&registry, &output).is_err());
    assert_eq!(
        chosen.save_with(&registry, "901", &service).unwrap_err(),
        FOLDER_ERROR
    );
    assert_eq!(fs::read_dir(&output).unwrap().count(), 2);
}

#[test]
fn downloader_rejects_mismatched_checksum_before_any_write() {
    let root = tempfile::tempdir().unwrap();
    let registry = crate::FolderRegistry::open(&root.path().join("settings")).unwrap();
    let output = root.path().join("exports");
    fs::create_dir(&output).unwrap();
    let selected = ReplayDestination::select(&registry, &output).unwrap();
    let mut score = replays::tests::score("stable");
    let mut data = replays::tests::replay_bytes(&score, 20_170_101);
    let offset = data.len() - 8;
    data[offset..].copy_from_slice(&7_i64.to_le_bytes());
    score.map_hash = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into();
    let (service, _, worker) = server(vec![
        auth(),
        (
            "/api/v2/scores/900".into(),
            200,
            String::new(),
            details(&score, true),
        ),
        (
            "/api/v2/scores/900/download".into(),
            200,
            String::new(),
            data,
        ),
    ]);
    connect(&service);
    assert_eq!(
        selected.save_with(&registry, "900", &service).unwrap_err(),
        ReplayDownloadError::Mismatch.to_string()
    );
    worker.join().unwrap();
    assert_eq!(fs::read_dir(&output).unwrap().count(), 0);
}

#[test]
fn playback_reuses_authorized_download_checks_without_exporting_or_caching() {
    let (_root, path, output, score) = fixture();
    let expected = replays::tests::replay_bytes(&score, 20_170_101);
    let mut wrong = score.clone();
    wrong.map_hash = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into();
    let (service, _, worker) = server(vec![
        auth(),
        (
            "/api/v2/scores/900".into(),
            200,
            String::new(),
            details(&score, true),
        ),
        (
            "/api/v2/scores/900/download".into(),
            200,
            String::new(),
            expected.clone(),
        ),
        (
            "/api/v2/scores/osu/7/download".into(),
            200,
            String::new(),
            expected.clone(),
        ),
        (
            "/api/v2/scores/osu/7/download".into(),
            200,
            String::new(),
            replays::tests::replay_bytes(&wrong, 20_170_101),
        ),
    ]);
    connect(&service);
    let before = fs::read(&path).unwrap();
    assert_eq!(
        service.load_link("https://osu.ppy.sh/scores/900").unwrap(),
        expected
    );
    let rows = replays::records(&replays::open_read_only(&path).unwrap(), &score.id).unwrap();
    assert_eq!(service.for_play(&rows).unwrap(), expected);
    assert!(matches!(
        service.for_play(&rows),
        Err(ReplayDownloadError::Mismatch)
    ));
    worker.join().unwrap();
    assert_eq!(fs::read_dir(output).unwrap().count(), 0);
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn invalid_replay_links_never_contact_a_remote_host() {
    let service = Service::default();
    for bad in [
        "file:///song.osr",
        "https://osu.ppy.sh.evil/scores/1",
        "https://osu.ppy.sh/scores/0",
        "https://osu.ppy.sh/scores/1/download",
        "https://osu.ppy.sh/scores/mania/1?api_key=foo",
    ] {
        assert!(matches!(
            service.load_link(bad),
            Err(ReplayDownloadError::InvalidLink)
        ));
    }
}
#[test]
fn namespace_ids_are_strict_and_all_four_legacy_rulesets_are_supported() {
    let mut s = replays::tests::score("stable");
    s.legacy_online_id = Some("7".into());
    for (mode, name) in ["osu", "taiko", "fruits", "mania"].iter().enumerate() {
        s.mode = mode as u8;
        assert_eq!(candidates(&[s.clone()])[0].key, format!("scores/{name}/7"));
    }
    s.solo_online_id = Some("900".into());
    assert_eq!(candidates(&[s.clone()])[0].key, "scores/900");
    s.legacy_online_id = Some("../7".into());
    s.solo_online_id = Some("0".into());
    assert!(candidates(&[s]).is_empty());
}
#[test]
fn availability_is_cached_and_no_online_id_does_not_make_a_request() {
    let (root, path, _, s) = fixture();
    let (service, seen, worker) = server(vec![
        auth(),
        (
            "/api/v2/scores/osu/7".into(),
            200,
            String::new(),
            details(&s, true),
        ),
    ]);
    connect(&service);
    assert_eq!(service.check(&path, &s.id).unwrap().state, "available");
    assert_eq!(service.check(&path, &s.id).unwrap().state, "available");
    let c = library::db(&path).unwrap();
    let mut offline = s.clone();
    offline.id = "offline".into();
    offline.legacy_online_id = None;
    c.execute(
        "INSERT INTO scores(id,data) VALUES(?1,?2)",
        params![offline.id, serde_json::to_string(&offline).unwrap()],
    )
    .unwrap();
    assert_eq!(service.check(&path, &offline.id).unwrap().state, "no-id");
    worker.join().unwrap();
    assert_eq!(seen.lock().unwrap().len(), 2);
    drop(c);
    root.close().unwrap();
}
#[test]
fn exports_verified_original_bytes_preserves_extensions_and_reuses_the_saved_copy() {
    let (root, path, output, s) = fixture();
    let bytes = replays::tests::replay_bytes(&s, 30_000_019);
    let (service, seen, worker) = server(vec![
        auth(),
        (
            "/api/v2/scores/osu/7".into(),
            200,
            String::new(),
            details(&s, true),
        ),
        (
            "/api/v2/scores/osu/7/download".into(),
            200,
            "Content-Type: application/x-osu-replay\r\n".into(),
            bytes.clone(),
        ),
    ]);
    connect(&service);
    assert_eq!(service.check(&path, &s.id).unwrap().state, "available");
    let first = service.export(&path, &s.id, &output).unwrap();
    assert_eq!(fs::read(&first).unwrap(), bytes);
    service.api.disconnect().unwrap();
    let second = replays::export(&path, &s.id, &output).unwrap();
    assert_ne!(first, second);
    assert_eq!(fs::read(second).unwrap(), bytes);
    assert_eq!(
        replays::availability(&path, std::slice::from_ref(&s.id), None)
            .unwrap()
            .available
            .len(),
        1
    );
    worker.join().unwrap();
    assert_eq!(seen.lock().unwrap().len(), 3);
    root.close().unwrap();
}
#[test]
fn rate_limits_and_temporary_errors_never_cache_replays_as_missing() {
    for status in [429, 503] {
        let (root, path, _, s) = fixture();
        let (service, _, worker) = server(vec![
            auth(),
            (
                "/api/v2/scores/osu/7".into(),
                status,
                "Retry-After: 60\r\n".into(),
                vec![],
            ),
        ]);
        connect(&service);
        let result = service.check(&path, &s.id);
        if status == 429 {
            let result = result.unwrap();
            assert_eq!(result.state, "rate-limited");
            assert!(result.retry_after.unwrap() > 0);
            assert_eq!(service.check(&path, &s.id).unwrap().state, "rate-limited");
        } else {
            assert!(result.is_err());
        }
        let c = library::db(&path).unwrap();
        assert_eq!(
            c.query_row("SELECT count(*) FROM online_replay_checks", [], |r| r
                .get::<_, u32>(0))
                .unwrap(),
            0
        );
        drop(c);
        worker.join().unwrap();
        root.close().unwrap();
    }
}

#[test]
fn score_link_prefers_a_matching_unified_id_and_rejects_stale_aliases() {
    let (_root, path, _, mut primary) = fixture();
    let db = library::db(&path).unwrap();
    let store = |play: &Score| {
        db.execute(
            "INSERT OR REPLACE INTO scores(id,data) VALUES(?1,?2)",
            params![play.id, serde_json::to_string(play).unwrap()],
        )
        .unwrap();
    };
    let mut alias = primary.clone();
    alias.id = "lazer:alias".into();
    alias.source = "lazer".into();
    alias.date = "2017-01-01T00:00:00.000+00:00".into();
    alias.solo_online_id = Some("900".into());
    store(&alias);
    db.execute(
        "INSERT INTO score_links VALUES(?1,?2)",
        params![alias.id, primary.id],
    )
    .unwrap();
    let legacy = "https://osu.ppy.sh/scores/osu/7";
    assert_eq!(
        preferred_score_url(&path, &primary.id).unwrap(),
        "https://osu.ppy.sh/scores/900"
    );
    alias.solo_online_id = Some("+900".into());
    store(&alias);
    assert_eq!(preferred_score_url(&path, &primary.id).unwrap(), legacy);
    alias.solo_online_id = Some("900".into());
    alias.legacy_online_id = Some("8".into());
    store(&alias);
    assert_eq!(preferred_score_url(&path, &primary.id).unwrap(), legacy);
    alias.legacy_online_id = None;
    for index in 0..65 {
        alias.id = format!("lazer:copy-{index}");
        store(&alias);
        db.execute(
            "INSERT INTO score_links VALUES(?1,?2)",
            params![alias.id, primary.id],
        )
        .unwrap();
    }
    assert_eq!(preferred_score_url(&path, &primary.id).unwrap(), legacy);
    db.execute(
        "DELETE FROM score_links WHERE alias_id LIKE 'lazer:copy-%'",
        [],
    )
    .unwrap();
    alias.id = "lazer:alias".into();
    alias.combo -= 1;
    store(&alias);
    assert_eq!(preferred_score_url(&path, &primary.id).unwrap(), legacy);
    primary.legacy_online_id = None;
    store(&primary);
    assert!(preferred_score_url(&path, &primary.id).is_err());
    primary.map_hash.clear();
    primary.solo_online_id = Some("901".into());
    store(&primary);
    assert_eq!(
        preferred_score_url(&path, &primary.id).unwrap(),
        "https://osu.ppy.sh/scores/901"
    );
    db.execute("DELETE FROM scores WHERE id=?1", [&primary.id])
        .unwrap();
    assert!(preferred_score_url(&path, &primary.id).is_err());
}

#[test]
fn merged_stable_score_can_download_through_its_lazer_online_id_after_legacy_not_found() {
    let (root, path, output, s) = fixture();
    let mut alias = s.clone();
    alias.id = "lazer:alias".into();
    alias.source = "lazer".into();
    alias.solo_online_id = Some("900".into());
    alias.legacy_online_id = None;
    let c = library::db(&path).unwrap();
    c.execute(
        "INSERT INTO scores(id,data) VALUES(?1,?2)",
        params![alias.id, serde_json::to_string(&alias).unwrap()],
    )
    .unwrap();
    c.execute(
        "INSERT INTO score_links VALUES(?1,?2)",
        params![alias.id, s.id],
    )
    .unwrap();
    drop(c);
    let mut old_name = s.clone();
    old_name.player = "Historical username".into();
    let bytes = replays::tests::replay_bytes(&old_name, 30_000_019);
    let (service, _, worker) = server(vec![
        auth(),
        ("/api/v2/scores/osu/7".into(), 404, String::new(), vec![]),
        (
            "/api/v2/scores/900".into(),
            200,
            String::new(),
            details(&s, true),
        ),
        (
            "/api/v2/scores/900/download".into(),
            200,
            String::new(),
            bytes.clone(),
        ),
    ]);
    connect(&service);
    assert_eq!(service.check(&path, &s.id).unwrap().state, "available");
    assert_eq!(
        fs::read(service.export(&path, &s.id, &output).unwrap()).unwrap(),
        bytes
    );
    worker.join().unwrap();
    root.close().unwrap();
}
#[test]
fn missing_replays_and_mismatches_are_cached_separately_across_restarts() {
    for mismatch in [false, true] {
        let (root, path, _, s) = fixture();
        let mut value: serde_json::Value = serde_json::from_slice(&details(&s, false)).unwrap();
        if mismatch {
            value["ruleset_id"] = serde_json::json!(1);
        }
        let (service, _, worker) = server(vec![
            auth(),
            (
                "/api/v2/scores/osu/7".into(),
                200,
                String::new(),
                value.to_string().into_bytes(),
            ),
        ]);
        connect(&service);
        let result = service.check(&path, &s.id);
        if mismatch {
            assert_eq!(result.unwrap().state, "mismatch");
            // A fresh service has no token: a successful read proves no request.
            assert_eq!(
                Service::default().check(&path, &s.id).unwrap().state,
                "mismatch"
            );
            let c = library::db(&path).unwrap();
            assert_eq!(
                c.query_row("SELECT COUNT(*) FROM online_replay_checks", [], |r| r
                    .get::<_, i64>(0))
                    .unwrap(),
                0
            );
            let choice = candidates(std::slice::from_ref(&s)).remove(0);
            assert!(cached_mismatch(&c, &choice).unwrap());
            let mut changed_score = s.clone();
            changed_score.combo += 1;
            let changed = Candidate {
                key: choice.key.clone(),
                score: &changed_score,
            };
            assert!(!cached_mismatch(&c, &changed).unwrap());
            c.execute("UPDATE online_replay_mismatches SET checked=0", [])
                .unwrap();
            assert!(!cached_mismatch(&c, &choice).unwrap());
        } else {
            assert_eq!(result.unwrap().state, "unavailable");
            assert_eq!(service.check(&path, &s.id).unwrap().state, "unavailable");
        }
        worker.join().unwrap();
        root.close().unwrap();
    }
}
#[test]
fn wrong_replay_and_html_downloads_are_rejected_without_writing_an_export() {
    for html in [false, true] {
        let (root, path, output, s) = fixture();
        let mut other = s.clone();
        other.map_hash = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into();
        let bytes = if html {
            b"<html>sign in</html>".to_vec()
        } else {
            replays::tests::replay_bytes(&other, 20_170_101)
        };
        let (service, _, worker) = server(vec![
            auth(),
            (
                "/api/v2/scores/osu/7/download".into(),
                200,
                String::new(),
                bytes,
            ),
        ]);
        connect(&service);
        assert!(service.export(&path, &s.id, &output).is_err());
        assert_eq!(fs::read_dir(&output).unwrap().count(), 0);
        worker.join().unwrap();
        root.close().unwrap();
    }
}

#[test]
fn mismatching_online_id_does_not_hide_a_valid_alternative() {
    let (root, path, _, mut s) = fixture();
    s.solo_online_id = Some("900".into());
    library::db(&path)
        .unwrap()
        .execute(
            "UPDATE scores SET data=?1 WHERE id=?2",
            params![serde_json::to_string(&s).unwrap(), s.id],
        )
        .unwrap();
    let (service, seen, worker) = server(vec![
        auth(),
        (
            "/api/v2/scores/900".into(),
            200,
            String::new(),
            br#"{"id":901}"#.to_vec(),
        ),
        (
            "/api/v2/scores/osu/7".into(),
            200,
            String::new(),
            details(&s, true),
        ),
    ]);
    connect(&service);
    assert_eq!(service.check(&path, &s.id).unwrap().state, "available");
    assert_eq!(
        Service::default().check(&path, &s.id).unwrap().state,
        "available"
    );
    worker.join().unwrap();
    assert_eq!(seen.lock().unwrap().len(), 3);
    root.close().unwrap();
}

#[test]
fn reconstructed_standard_replay_omits_bonus_counters_but_keeps_play_identity() {
    let (root, path, output, mut s) = fixture();
    s.n_geki = 25;
    s.n_katu = 3;
    library::db(&path)
        .unwrap()
        .execute(
            "UPDATE scores SET data=?1 WHERE id=?2",
            params![serde_json::to_string(&s).unwrap(), s.id],
        )
        .unwrap();
    let bytes = replays::tests::replay_bytes(&s, 20_151_228);
    assert!(verify(&bytes, std::slice::from_ref(&s)).is_ok());
    for field in ["combo", "judgment", "score", "map", "date"] {
        let mut wrong = s.clone();
        match field {
            "combo" => wrong.combo += 1,
            "judgment" => wrong.n100 += 1,
            "score" => wrong.raw_score += 1,
            "map" => wrong.map_hash = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
            _ => wrong.date = "2017-01-02T00:00:00Z".into(),
        }
        assert!(verify(&bytes, &[wrong]).is_err(), "{field}");
    }
    let (service, _, worker) = server(vec![
        auth(),
        (
            "/api/v2/scores/osu/7/download".into(),
            200,
            String::new(),
            bytes.clone(),
        ),
    ]);
    connect(&service);
    let file = service.export(&path, &s.id, &output).unwrap();
    assert_eq!(file.parent().unwrap(), output.canonicalize().unwrap());
    assert_eq!(fs::read(&file).unwrap(), bytes);
    assert!(
        saved_bytes(
            &library::db(&path).unwrap(),
            &s.id,
            std::slice::from_ref(&s),
            &mut replays::ReadBudget::default()
        )
        .unwrap()
        .is_some()
    );
    worker.join().unwrap();
    root.close().unwrap();
}
#[test]
fn catch_and_mania_meaningful_auxiliary_judgments_still_must_match() {
    for mode in [2_u8, 3] {
        let mut s = replays::tests::score("stable");
        s.mode = mode;
        let base = replays::tests::replay_bytes(&s, 20_151_228);
        let mut replay = osu_db::Replay::from_bytes(&base).unwrap();
        replay.mode = if mode == 2 {
            osu_db::Mode::CatchTheBeat
        } else {
            osu_db::Mode::Mania
        };
        let mut bytes = Vec::new();
        replay.to_writer(&mut bytes, None).unwrap();
        assert!(verify(&bytes, std::slice::from_ref(&s)).is_ok());
        s.n_katu = 1;
        assert!(verify(&bytes, std::slice::from_ref(&s)).is_err());
        if mode == 3 {
            s.n_katu = 0;
            s.n_geki = 1;
            assert!(verify(&bytes, &[s]).is_err());
        }
    }
}

#[test]
fn profile_operations_use_the_shared_entry_without_reading_or_writing_library_settings() {
    use crate::{Profile, Service as Action};
    let home = tempfile::tempdir().unwrap();
    let mut left = Profile::open(&home.path().join("left")).unwrap();
    let mut right = Profile::open(&home.path().join("right")).unwrap();
    let (service, _, worker) = server(vec![auth()]);
    right.online.api = service.api.clone();
    left.online = service;
    let output = left
        .request(Action::Connect("123".into(), "fixture-secret".into()))
        .unwrap();
    assert!(
        !String::from_utf8(output)
            .unwrap()
            .contains("fixture-secret")
    );
    assert!(right.online.api.status().unwrap().connected);
    right.request(Action::Disconnect).unwrap();
    assert!(!left.online.api.status().unwrap().enabled);
    left.request(Action::Forget).unwrap();
    assert!(!right.online.api.status().unwrap().saved);
    for profile in [left, right] {
        let db = library::db(profile.database()).unwrap();
        let count: i64 = db.query_row(
            "SELECT count(*) FROM metadata WHERE key LIKE 'osu_api%' OR data LIKE '%fixture-secret%' OR data LIKE '%fixture-token%'",
            [], |row| row.get(0),
        ).unwrap();
        assert_eq!(count, 0);
    }
    worker.join().unwrap();
}

#[test]
fn downloader_checks_the_legacy_namespace_even_with_an_exact_map() {
    let score = replays::tests::score("stable");
    let mut recording = replays::tests::replay_bytes(&score, 20_170_101);
    let offset = recording.len() - 8;
    recording[offset..].copy_from_slice(&900_i64.to_le_bytes());
    let (service, _, worker) = server(vec![
        auth(),
        (
            "/api/v2/scores/900".into(),
            200,
            String::new(),
            details(&score, true),
        ),
        (
            "/api/v2/scores/900/download".into(),
            200,
            String::new(),
            recording,
        ),
    ]);
    connect(&service);
    assert!(matches!(
        service.load_key("scores/900", true),
        Err(ReplayDownloadError::Mismatch)
    ));
    worker.join().unwrap();
}

#[test]
fn lazer_clock_skew_requires_matching_online_id_and_revision() {
    const MAP: &str = "0123456789abcdef0123456789abcdef";
    let mut data = serde_json::json!({"id":99,"ruleset_id":0,"beatmap":{"checksum":MAP},"ended_at":"1970-01-01T00:00:00Z"});
    let check =
        |v: &serde_json::Value, delta, id| matches_details(v, "scores/99", 0, MAP, delta, || id);
    assert!(check(&data, 1217, Some(99)));
    assert!(!check(&data, 1217, Some(98)));
    assert!(!check(&data, 1217, None));
    assert!(!check(&data, 5001, Some(99)));
    data["beatmap"]["checksum"] = serde_json::Value::Null;
    assert!(!check(&data, 1217, Some(99)));
    data["beatmap"]["checksum"] = serde_json::json!("mismatch");
    assert!(!check(&data, 1217, Some(99)));
}

#[test]
fn parallel_destination_checks_do_not_compete_for_the_registry_file() {
    let dir = tempfile::tempdir().unwrap();
    let registry = crate::FolderRegistry::open(&dir.path().join("settings")).unwrap();
    let output = dir.path().join("exports");
    fs::create_dir(&output).unwrap();
    let chosen = ReplayDestination::select(&registry, &output).unwrap();
    std::thread::scope(|scope| {
        for _ in 0..3 {
            scope.spawn(|| {
                for _ in 0..10 {
                    chosen.check(&registry).unwrap();
                }
            });
        }
    });
}
