//! Launch only the packaged helper with a private working directory.
use crate::{
    Collection, Error, checkpoint,
    collection::CollectionExport,
    export::{self, Export},
    realm,
    snapshot::Source,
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
    let exe = env::current_exe().map_err(|_| Error::Runtime)?;
    let mut base = exe.parent().ok_or(Error::Runtime)?.join("runtime");
    let mut name = "lazer";
    if cfg!(debug_assertions)
        && env::var_os("OSU_TOOLBOX_LAZER_DEV").as_deref() == Some("1".as_ref())
    {
        base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../runtime/lazer");
        name = "dist";
    }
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

pub(crate) fn read<T: Export>(root: &Path, cancelled: impl FnMut() -> bool) -> Result<T, Error> {
    snapshot(root, cancelled, |scratch, cancel| {
        helper(root, scratch, cancel)
    })
}

pub(crate) fn snapshot<T, F: FnMut() -> bool>(
    root: &Path,
    mut cancelled: F,
    read: impl FnOnce(&Path, &mut F) -> Result<T, Error>,
) -> Result<T, Error> {
    checkpoint(&mut cancelled)?;
    let mut source = Source::open(root)?;
    let mut builder = tempfile::Builder::new();
    builder.prefix("toolbox-lazer-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(std::fs::Permissions::from_mode(0o700));
    }
    let scratch = builder.tempdir().map_err(|_| Error::Workspace)?;
    source.copy(scratch.path(), &mut cancelled)?;
    checkpoint(&mut cancelled)?;
    let result = read(scratch.path(), &mut cancelled)?;
    source.verify()?;
    checkpoint(&mut cancelled)?;
    scratch.close().map_err(|_| Error::Workspace)?;
    Ok(result)
}

pub(crate) fn helper<T: Export>(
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

pub(crate) fn collections(
    root: &Path,
    scratch: &Path,
    cancelled: &mut impl FnMut() -> bool,
) -> Result<Vec<Collection>, Error> {
    let file =
        osu_media::open_file(&scratch.join("snapshot.realm")).map_err(|_| Error::Workspace)?;
    match realm::read(file, cancelled) {
        Err(Error::Schema) => helper::<CollectionExport>(root, scratch, cancelled)?.finish(),
        result => result,
    }
}
