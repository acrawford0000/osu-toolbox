use super::*;
use crate::{
    library::{self, Score},
    replays::{
        stable_filename,
        tests::{replay_bytes, score},
    },
};
use std::fs;
use tempfile::TempDir;

struct Fixture {
    profile: Profile,
    db: Connection,
    root: TempDir,
}

impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let profile = Profile::open(root.path()).unwrap();
        let db = library::db(profile.database()).unwrap();
        Self { profile, db, root }
    }

    fn add(&self, play: &Score) {
        self.db
            .execute(
                "INSERT INTO scores(id,data) VALUES(?1,?2)",
                params![play.id, serde_json::to_string(play).unwrap()],
            )
            .unwrap();
    }

    fn collection(&self, md5: &str) -> (&'static str, &'static str) {
        let list = "11111111111111111111111111111111";
        let version = "22222222222222222222222222222222";
        self.db
            .execute(
                "INSERT INTO game_collections VALUES(?1,'stable',0,'Winter',?2,1,'stable')",
                params![list, version],
            )
            .unwrap();
        self.db
            .execute(
                "INSERT INTO collection_entries VALUES(?1,0,?2)",
                params![list, osu_source::revision_md5(md5).unwrap()],
            )
            .unwrap();

        (list, version)
    }

    fn install(&self, kind: &str) -> std::path::PathBuf {
        let path = self.root.path().join(kind);
        fs::create_dir_all(&path).unwrap();
        let path = osu_media::selected_directory(&path).unwrap();
        sources::remember(&self.db, kind, &path, None).unwrap();
        path
    }
}

#[test]
fn text_filter_finds_older_recordings_and_excludes_incorrect_headers() {
    let fixture = Fixture::new();
    let stable = fixture.install("stable");
    fs::create_dir_all(stable.join("Data/r")).unwrap();
    for i in 0..300 {
        let mut newer = score("stable");
        newer.id = format!("stable:{i:032x}");
        newer.map_hash = format!("{i:032x}");
        newer.date = "2024-01-01T00:00:00Z".into();
        fixture.add(&newer);
    }
    let mut old = score("stable");
    old.title = "Étoile des neiges".into();
    old.difficulty = "Winter Very Hard".into();
    fixture.add(&old);
    let file = stable.join("Data/r").join(stable_filename(&old).unwrap());
    fs::write(&file, replay_bytes(&old, 20_170_101)).unwrap();
    let exact = fixture
        .profile
        .search_replays(
            "éTOILE WINTER",
            Some("stable"),
            Some(0),
            Some(&old.map_hash),
            Some("history"),
            0,
        )
        .unwrap();
    assert_eq!(exact.rows.len(), 1);
    assert_eq!(exact.rows[0].id, old.id);
    assert_eq!(exact.next, None);
    let (list, version) = fixture.collection(&old.map_hash);
    let scoped = |rev| {
        fixture.profile.search_scoped_replays(
            "",
            None,
            None,
            ReplayScope {
                hash: None,
                collection: Some((list, rev)),
            },
            Some("history"),
            0,
        )
    };
    assert!(scoped(list).is_err());
    let matched = scoped(version).unwrap();
    assert_eq!(matched.rows.len(), 1);
    assert_eq!(matched.rows[0].id, old.id);
    fixture
        .db
        .execute("UPDATE collection_entries SET hash=?1", [[0xff_u8; 16]])
        .unwrap();
    assert!(scoped(version).unwrap().rows.is_empty());
    let wrong_mode = fixture
        .profile
        .search_replays("winter", None, Some(1), None, None, 0)
        .unwrap();
    assert!(wrong_mode.rows.is_empty());
    let first = fixture
        .profile
        .search_replays("", None, None, None, None, 0)
        .unwrap();
    assert!(first.rows.is_empty());
    let last = fixture
        .profile
        .search_replays("", None, None, None, None, first.next.unwrap())
        .unwrap();
    assert_eq!(last.rows[0].id, old.id);
    let mut different_play = old.clone();
    different_play.player = "Someone else".into();
    fs::write(&file, replay_bytes(&different_play, 20_170_101)).unwrap();
    let mismatch = fixture
        .profile
        .search_replays("winter", None, None, None, None, 0)
        .unwrap();
    assert!(mismatch.rows.is_empty());
}

#[test]
fn legacy_mod_flags_and_literal_names_are_searchable_across_fields() {
    let fixture = Fixture::new();
    let stable = fixture.install("stable");
    fs::create_dir_all(stable.join("Data/r")).unwrap();
    let mut play = score("stable");
    play.title = "SNOW \"Étoile\" \\Encore".into();
    play.player_aliases = vec!["One \"Nickname\"".into()];
    play.mods = (1 << 3) | (1 << 6);
    assert!(play.mods_display.is_empty());
    fixture.add(&play);
    let bytes = replay_bytes(&play, 20_170_101);
    fs::write(
        stable.join("Data/r").join(stable_filename(&play).unwrap()),
        bytes,
    )
    .unwrap();

    let page = fixture
        .profile
        .search_replays(
            "hd dt \"éTOILE\" \\encore \"nickname\" 2017-01-01",
            Some("stable"),
            Some(0),
            None,
            Some("history"),
            0,
        )
        .unwrap();
    assert_eq!(page.rows.len(), 1);
    assert_eq!(page.rows[0].id, play.id);
    assert_eq!(page.rows[0].mods_display, "DTHD");

    let missing = fixture
        .profile
        .search_replays(
            "hr \"éTOILE\" 2017-01-01",
            Some("stable"),
            Some(0),
            None,
            Some("history"),
            0,
        )
        .unwrap();
    assert!(missing.rows.is_empty());
}

#[test]
fn linked_lazer_alias_is_searchable_by_hash_and_owns_the_fallback_file() {
    let fixture = Fixture::new();
    let lazer = fixture.install("lazer");
    super::super::table(&fixture.db).unwrap();
    fs::create_dir_all(lazer.join("files")).unwrap();
    let mut primary = score("stable");
    primary.title = "Old song".into();
    let mut alias = primary.clone();
    alias.id = "lazer:linked".into();
    alias.source = "lazer".into();
    let bytes = replay_bytes(&alias, 20_170_101);
    let stable = fixture.install("stable");
    fs::create_dir_all(stable.join("Data/r")).unwrap();
    let primary_bytes = replay_bytes(&primary, 20_170_102);
    fs::write(
        stable
            .join("Data/r")
            .join(stable_filename(&primary).unwrap()),
        &primary_bytes,
    )
    .unwrap();
    let file = lazer.join("files/verified");
    fs::write(&file, &bytes).unwrap();
    alias.map_hash = "a".repeat(64);
    fixture.add(&primary);
    fixture.add(&alias);
    fixture
        .db
        .execute(
            "INSERT INTO verified_revisions(sha,md5) VALUES(?1,?2)",
            params![alias.map_hash, primary.map_hash],
        )
        .unwrap();
    fixture
        .db
        .execute(
            "INSERT INTO score_links(alias_id,canonical_id) VALUES(?1,?2)",
            params![alias.id, primary.id],
        )
        .unwrap();
    fixture
        .db
        .execute(
            "INSERT INTO replay_locations(id,source_key,path) VALUES(?1,?2,?3)",
            params![
                alias.id,
                sources::key("lazer", &lazer),
                file.to_string_lossy()
            ],
        )
        .unwrap();
    let page = fixture
        .profile
        .search_replays(
            "old song",
            Some("lazer"),
            Some(0),
            Some(&primary.map_hash),
            Some("history"),
            0,
        )
        .unwrap();
    assert_eq!(page.rows.len(), 1);
    assert_eq!(page.rows[0].source, "lazer");
    assert_eq!(page.rows[0].id, primary.id);
    assert_eq!(
        fixture
            .profile
            .open_replay_result(&primary.id, None)
            .unwrap(),
        Some(primary_bytes)
    );
    assert_eq!(
        fixture
            .profile
            .open_replay_result(&page.rows[0].id, Some("lazer"))
            .unwrap(),
        Some(bytes)
    );
}

#[test]
fn collection_resolves_lazer_only_through_a_verified_revision() {
    let fixture = Fixture::new();
    let lazer = fixture.install("lazer");
    super::super::table(&fixture.db).unwrap();
    fs::create_dir_all(lazer.join("files")).unwrap();
    let mut play = score("lazer");
    let file = lazer.join("files/verified");
    fs::write(&file, replay_bytes(&play, 20_170_101)).unwrap();
    let md5 = std::mem::replace(&mut play.map_hash, "b".repeat(64));
    fixture.add(&play);
    fixture
        .db
        .execute(
            "INSERT INTO replay_locations(id,source_key,path) VALUES(?1,?2,?3)",
            params![
                play.id,
                sources::key("lazer", &lazer),
                file.to_string_lossy()
            ],
        )
        .unwrap();
    let scope = fixture.collection(&md5);
    let search = || {
        fixture
            .profile
            .search_scoped_replays(
                "",
                Some("lazer"),
                None,
                ReplayScope {
                    hash: None,
                    collection: Some(scope),
                },
                Some("history"),
                0,
            )
            .unwrap()
    };
    assert!(search().rows.is_empty());
    fixture
        .db
        .execute(
            "INSERT INTO verified_revisions(sha,md5) VALUES(?1,?2)",
            params![play.map_hash, md5],
        )
        .unwrap();
    assert_eq!(search().rows.len(), 1);
}

#[test]
fn loose_exports_page_and_revalidate_paths() {
    let fixture = Fixture::new();
    let stable = fixture.install("stable");
    let lazer = fixture.install("lazer");
    fs::create_dir(stable.join("Replays")).unwrap();
    fs::create_dir(lazer.join("exports")).unwrap();
    let mut play = score("stable");
    play.player = "Fixture".into();
    let bytes = replay_bytes(&play, 20_170_101);
    for i in 0..25 {
        play.date = format!("2017-01-01T00:00:{i:02}Z");
        fs::write(
            stable.join(format!("Replays/Uncommon {i}.osr")),
            replay_bytes(&play, 20_170_101),
        )
        .unwrap();
    }
    fs::write(
        stable.join("Replays/Uncommon duplicate.osr"),
        replay_bytes(&play, 20_170_101),
    )
    .unwrap();
    let file = lazer.join("exports/Lazer Uncommon.OSR");
    fs::write(&file, &bytes).unwrap();

    let initial = fixture
        .profile
        .search_replays(
            "uncommon fixture 2017-01-01",
            None,
            Some(0),
            None,
            Some("exports"),
            0,
        )
        .unwrap();
    assert!(initial.indexing);
    let started = std::time::Instant::now();
    let page = loop {
        let page = fixture
            .profile
            .search_replays(
                "uncommon fixture 2017-01-01",
                None,
                Some(0),
                None,
                Some("exports"),
                0,
            )
            .unwrap();
        if !page.indexing {
            break page;
        }
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    assert_eq!((page.rows.len(), page.next), (24, Some(24)));
    let scope = fixture.collection(&play.map_hash);
    let scoped = || {
        fixture
            .profile
            .search_scoped_replays(
                "",
                Some("lazer"),
                None,
                ReplayScope {
                    hash: None,
                    collection: Some(scope),
                },
                Some("exports"),
                0,
            )
            .unwrap()
    };
    assert_eq!(scoped().rows.len(), 1);
    fixture
        .db
        .execute("UPDATE collection_entries SET hash=?1", [[0xff_u8; 16]])
        .unwrap();
    assert!(scoped().rows.is_empty());
    let last = fixture
        .profile
        .search_replays(
            "uncommon fixture 2017-01-01",
            None,
            Some(0),
            None,
            Some("exports"),
            page.next.unwrap(),
        )
        .unwrap();
    assert_eq!((last.rows.len(), last.next), (2, None));
    assert!(
        page.rows
            .iter()
            .all(|r| r.id.starts_with("export:") && r.id.len() == 71)
    );

    let lazer_only = fixture
        .profile
        .search_replays("uncommon", Some("lazer"), None, None, None, 0)
        .unwrap();
    assert_eq!(lazer_only.rows.len(), 1);
    let found = &lazer_only.rows[0];
    assert_eq!(found.filename.as_deref(), Some("Lazer Uncommon.OSR"));
    assert_eq!(
        fixture
            .profile
            .open_replay_result(&found.id, Some("lazer"))
            .unwrap(),
        Some(bytes)
    );
    assert!(
        fixture
            .profile
            .open_replay_result("export:../Uncommon.osr", None)
            .is_err()
    );
    fs::remove_file(file).unwrap();
    assert!(
        fixture
            .profile
            .open_replay_result(&found.id, Some("lazer"))
            .unwrap()
            .is_none()
    );
}

#[cfg(unix)]
#[test]
fn loose_replays_skip_symlinks_and_redirected_export_folders() {
    use std::os::unix::fs::symlink;

    let fixture = Fixture::new();
    let stable = fixture.install("stable");
    let lazer = fixture.install("lazer");
    let private = fixture.root.path().join("ungranted");
    fs::create_dir(&private).unwrap();
    fs::create_dir(stable.join("Replays")).unwrap();
    let file = private.join("hidden.osr");
    fs::write(&file, replay_bytes(&score("stable"), 20_170_101)).unwrap();
    symlink(&file, stable.join("Replays/linked.osr")).unwrap();
    symlink(&private, lazer.join("exports")).unwrap();
    let started = std::time::Instant::now();
    let page = loop {
        let page = fixture
            .profile
            .search_replays("", None, None, None, Some("exports"), 0)
            .unwrap();
        if !page.indexing {
            break page;
        }
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    assert!(page.rows.is_empty());
    assert!(page.unavailable);
}
