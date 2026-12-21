//! Differential tests against the original JS implementation. Never built into the app.
use crate::{
    Error, checkpoint,
    collection::CollectionExport,
    export::{self, Export},
    reader::snapshot,
};
use std::{
    env,
    io::BufReader,
    mem::DropGuard,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const NODE: &str = if cfg!(windows) { "node.exe" } else { "node" };
const TIMEOUT: Duration = Duration::from_secs(180);

fn runtime() -> Result<PathBuf, Error> {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../runtime/lazer");
    let name = "dist";
    let base = osu_media::directory(&base).ok_or(Error::Runtime)?;
    let dir = osu_media::directory(&base.join(name)).ok_or(Error::Runtime)?;
    for name in [
        NODE,
        "import-lazer.cjs",
        "statistics.cjs",
        "node_modules/realm/package.json",
        "node_modules/realm/prebuilds/node/realm.node",
    ] {
        osu_media::safe_file(&dir, Path::new(name)).ok_or(Error::Runtime)?;
    }
    Ok(dir)
}

fn run(
    dir: &Path,
    scratch: &Path,
    arg: &str,
    cancelled: &mut impl FnMut() -> bool,
) -> Result<(), Error> {
    let mut command = Command::new(dir.join(NODE));
    command
        .current_dir(scratch)
        .env_clear()
        .env("REALM_DISABLE_ANALYTICS", "1")
        .arg("--no-global-search-paths")
        .arg("--max-old-space-size=512")
        .arg(dir.join("import-lazer.cjs"))
        .arg(arg)
        .arg(export::MAX_OUTPUT.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        if let Some(root) = env::var_os("SystemRoot") {
            command.env("SystemRoot", root);
        }
        command.creation_flags(0x0800_0000);
    }
    let child = command.spawn().map_err(|_| Error::Runtime)?;
    let mut child = DropGuard::new(child, |mut child| {
        let _ = child.kill();
        let _ = child.wait();
    });
    let started = Instant::now();
    loop {
        checkpoint(cancelled)?;
        if let Some(status) = child.try_wait().map_err(|_| Error::Runtime)? {
            return match status.code() {
                Some(0) => Ok(()),
                Some(2) => Err(Error::Schema),
                Some(3) => Err(Error::Limit),
                Some(4) => Err(Error::Runtime),
                Some(5) => Err(Error::Workspace),
                _ => Err(Error::Invalid),
            };
        }
        if started.elapsed() >= TIMEOUT {
            return Err(Error::Timeout);
        }
        thread::sleep(Duration::from_millis(30));
    }
}

fn read<T: Export>(root: &Path, cancelled: impl FnMut() -> bool) -> Result<T, Error> {
    snapshot(root, cancelled, |scratch, cancel| {
        helper(root, scratch, cancel)
    })
}

fn helper<T: Export>(
    root: &Path,
    scratch: &Path,
    cancelled: &mut impl FnMut() -> bool,
) -> Result<T, Error> {
    run(&runtime()?, scratch, T::ARG, cancelled)?;
    let output = osu_media::open_file(&scratch.join(T::FILE)).map_err(|_| Error::Workspace)?;
    if output.metadata().map_err(|_| Error::Workspace)?.len() > export::MAX_OUTPUT {
        return Err(Error::Limit);
    }
    export::decode(BufReader::new(output), root, cancelled)
}

#[path = "../tests/common/mod.rs"]
mod common;

// Compare the full ordered result, but never print row contents or filenames.
fn same<T: PartialEq>(actual: &[T], expected: &[T], table: &str) {
    assert_eq!(actual.len(), expected.len(), "{table} count");
    for (i, (a, b)) in actual.iter().zip(expected).enumerate() {
        assert!(a == b, "{table} row {i} differs");
    }
}

fn compare(path: &Path) {
    let source = crate::scores(path, || false).expect("native scores");
    let expected = read::<crate::Scores>(path, || false).expect("JS scores");
    assert_eq!(source.schema, expected.schema);
    same(&source.rows, &expected.rows, "scores");
    let (media, rows) = crate::media_and_collections(path, || false).expect("native media");
    let expected = read::<crate::Media>(path, || false).expect("JS media");
    assert_eq!(media.schema, expected.schema);
    same(&media.rows, &expected.rows, "replays");
    same(&media.maps, &expected.maps, "maps");
    same(&media.audio, &expected.audio, "audio");
    let collections = read::<CollectionExport>(path, || false)
        .and_then(CollectionExport::finish)
        .expect("JS collections");
    same(
        &rows.expect("native collections"),
        &collections,
        "collections",
    );
}

#[test]
#[ignore = "requires the prepared Realm JS reference reader and synthetic fixtures"]
fn native_matches_reference() {
    if let Some(root) = env::var_os("OSU_TOOLBOX_LAZER_FIXTURE") {
        compare(Path::new(&root));
    } else {
        for scenario in [
            "scores",
            "empty",
            "sha-only",
            "refresh-4",
            "set-links",
            "set-pending",
        ] {
            compare(common::fixture(scenario).path());
        }
    }
}
