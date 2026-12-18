//! Private offline benchmark helper. Reads a trusted, locally prepared manifest.
//! Only checksums and aggregate features go to stdout.
use rayon::prelude::*;
use serde_json::{Value, json};
use std::{
    fs,
    io::{self, BufRead, Read, Write},
};

fn measure(line: &str, infer: bool) -> Option<String> {
    let row: Value = serde_json::from_str(line).ok()?;
    let path = row.get("path")?.as_str()?;
    let hash = row.get("hash")?.as_str()?;
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.len() > 8 * 1024 * 1024 {
        return None;
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(meta.len() + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 != meta.len() {
        return None;
    }
    if format!("{:x}", md5::compute(&bytes)) != hash {
        return None;
    }
    let (mode, x, tags) = if infer {
        let (mode, tags) = osu_patterns::predict(&bytes)?;
        (mode, vec![], tags)
    } else {
        let (mode, x) = osu_patterns::features(&bytes)?;
        (mode, x, vec![])
    };
    Some(json!({"hash":hash,"mode":mode,"x":x,"prediction":tags}).to_string())
}

fn main() -> io::Result<()> {
    let infer = std::env::args().nth(1).as_deref() == Some("--predict");
    let mut out = io::BufWriter::new(io::stdout().lock());
    let mut lines = io::stdin().lock().lines();
    loop {
        let batch = lines.by_ref().take(256).collect::<io::Result<Vec<_>>>()?;
        if batch.is_empty() {
            break;
        }
        for row in batch
            .par_iter()
            .filter_map(|line| measure(line, infer))
            .collect::<Vec<_>>()
        {
            writeln!(out, "{row}")?;
        }
    }
    out.flush()
}
