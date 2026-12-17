//! Opt-in local comparison for saved mapsets. This calls the same bounded
//! loader and verification engine as the desktop picker. Reports contain
//! local metadata. Keep output outside the repository.
use score_engine::mapsets;
use std::{collections::BTreeMap, env, io, path::Path};
use verifier_core::Asset;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args_os().skip(1).peekable();
    if args.peek().is_none() {
        return Err("Pass one or more saved mapset directories.".into());
    }
    let mut stdout = io::BufWriter::new(io::stdout().lock());
    use io::Write;
    for arg in args {
        let folder = Path::new(&arg);
        let set = mapsets::folder(folder, || false)?;
        let files: Vec<_> = set
            .files
            .into_iter()
            .map(|a| Asset {
                name: a.name,
                size: a.size,
                bytes: a.bytes,
                hash: a.hash,
            })
            .collect();
        let report = verifier_core::verify(&files, set.warnings, &BTreeMap::new(), || false)?;
        let name = folder
            .file_name()
            .ok_or("Select a mapset folder.")?
            .to_string_lossy();
        serde_json::to_writer(
            &mut stdout,
            &serde_json::json!({"name":name,"report":report}),
        )?;
        writeln!(stdout)?;
    }
    stdout.flush()?;
    Ok(())
}
