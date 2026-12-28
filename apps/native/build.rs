//! Bundle the release catalog previews for offline use.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use std::{env, fmt::Write, fs, path::PathBuf};
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        // Workspace builds unify rfd with Tauri's TaskDialogIndirect feature.
        println!("cargo::rustc-link-arg=/MANIFEST:EMBED");
        println!(
            "cargo::rustc-link-arg=/MANIFESTDEPENDENCY:type='win32' name='Microsoft.Windows.Common-Controls' version='6.0.0.0' processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'"
        );
    }
    let dir = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").ok_or("Manifest directory")?)
        .join("../desktop/toolbox/public/previews");
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut names = fs::read_dir(dir)?
        .map(|e| e.map(|f| f.path()))
        .collect::<Result<Vec<_>, _>>()?;
    names.sort();
    let mut code = String::from("fn thumbnail(key:&str)->Option<&'static [u8]>{Some(match key {\n");
    for path in names {
        if path.extension().is_some_and(|s| s == "webp") {
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .ok_or("Invalid preview")?;
            writeln!(code, "{stem:?} => include_bytes!({path:?}),")?;
        }
    }
    code.push_str("_=>return None,})}");
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").ok_or("Output directory")?).join("previews.rs"),
        code,
    )?;
    slint_build::compile("window.slint")?;
    Ok(())
}
