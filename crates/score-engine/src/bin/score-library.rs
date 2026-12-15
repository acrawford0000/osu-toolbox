//! Local, offline entry point for exercising the managed profile without a desktop UI.
use score_engine::{Calculator, Error, Installation, Profile, Scan};
use std::{
    env,
    ffi::OsString,
    path::{Path, PathBuf},
    process::ExitCode,
};

const HELP: &str = "Usage: pnpm library <data-home> <command>
  add stable <installation> [custom-Songs]
  add lazer <installation>
  status | scan | force | resume | discard
  calculator lazer | calculator rosu
  remove <one-based folder number>

The data home is private Toolbox storage. Scanning reads configured game folders.
Close this command before opening <data-home>/score-explorer-v1/library.sqlite.";

fn local(arg: &OsString) -> Result<PathBuf, Error> {
    Ok(std::path::absolute(Path::new(arg))?)
}
fn run(home: &OsString, cmd: &OsString, args: &[OsString]) -> Result<(), Error> {
    let bad = || Error::Operation(HELP.into());
    let action = cmd.to_str().ok_or_else(bad)?;
    let profile = Profile::open(&local(home)?)?;
    match (action, args) {
        ("add", [client, root, rest @ ..]) if client == "stable" && rest.len() <= 1 => {
            profile.add(Installation::Stable(
                &local(root)?,
                rest.first().map(local).transpose()?.as_deref(),
            ))?;
        }
        ("add", [client, root]) if client == "lazer" => {
            profile.add(Installation::Lazer(&local(root)?))?
        }
        ("remove", [index]) => {
            let index = index
                .to_str()
                .and_then(|s| s.parse::<usize>().ok())
                .and_then(|n| n.checked_sub(1))
                .ok_or_else(bad)?;
            profile.remove(index)?;
        }
        ("status", []) => (),
        ("discard", []) => profile.discard_interrupted()?,
        ("calculator", [name]) => {
            profile.select(match name.to_str() {
                Some("rosu") => Calculator::Rosu,
                Some("lazer") => Calculator::Lazer,
                _ => return Err(bad()),
            })?;
            profile.wait_for_calculator()?;
        }
        ("scan" | "force" | "resume", []) => {
            let report = profile.scan(match action {
                "force" => Scan::Force,
                "resume" => Scan::Resume,
                _ => Scan::Incremental,
            })?;
            profile.wait_for_calculator()?;
            println!(
                "Completed {} · new {} · recalculated {} · reused {} · skipped {} · {} ms",
                report.completed,
                report.new_scores,
                report.calculated,
                report.reused,
                report.skipped,
                report.elapsed_ms
            );
            for error in &report.errors {
                eprintln!("{error}");
            }
            if report.cancelled || !report.errors.is_empty() {
                return Err(Error::Operation("Scan incomplete. Successful folders were retained. Check the selected folders and retry.".into()));
            }
        }
        _ => return Err(bad()),
    }
    let sources = profile.sources()?;
    println!(
        "{} plays · {} folders",
        profile.play_count()?,
        sources.len()
    );
    for (i, source) in sources.iter().enumerate() {
        println!("{} · {}", i + 1, source.kind);
    }
    Ok(())
}
fn main() -> ExitCode {
    let args = env::args_os().skip(1).collect::<Vec<_>>();
    match args.as_slice() {
        [home, cmd, rest @ ..] => match run(home, cmd, rest) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{e}");
                ExitCode::FAILURE
            }
        },
        [help] if help == "--help" || help == "-h" => {
            println!("{HELP}");
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("{HELP}");
            ExitCode::FAILURE
        }
    }
}
