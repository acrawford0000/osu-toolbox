//! Run the portable verifier on the in-memory fixtures embedded by the test oracle.
//! Run from the scratch directory containing its reference.json. Never resolve
//! filenames from the report against the file system.

use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    error::Error,
    fs::File,
    io::{Read, stdout},
    sync::Arc,
};
use verifier_core::{Asset, verify};

fn main() -> Result<(), Box<dyn Error>> {
    let mut data = Vec::new();
    File::open("reference.json")?
        .take(8 << 20)
        .read_to_end(&mut data)?;
    let reference: Value = serde_json::from_slice(&data)?;
    if reference["targetRevision"] != "73662af6a97e44a1c68c808d063b69a670138a48" {
        return Err("Expected the pinned Mapset Verifier 2.2.0 fixture report".into());
    }
    let sets = reference["sets"]
        .as_array()
        .ok_or("Missing synthetic sets")?;
    let mut results = Vec::new();
    for set in sets {
        let files = set["files"].as_object().ok_or("Missing synthetic files")?;
        let mut assets = Vec::new();
        for (name, value) in files {
            let data: Arc<[u8]> = match value.as_str() {
                Some(text) => text.as_bytes().into(),
                None => Vec::<u8>::deserialize(value)?.into(),
            };
            assets.push(Asset {
                name: name.clone(),
                size: data.len() as u64,
                bytes: Some(data),
                hash: None,
            });
        }
        let result = match verify(&assets, Vec::new(), &Default::default(), || false) {
            Ok(report) => json!({"name":set["name"],"report":report}),
            Err(error) => json!({"name":set["name"],"error":error}),
        };
        results.push(result);
    }
    serde_json::to_writer(stdout().lock(), &results)?;
    Ok(())
}
