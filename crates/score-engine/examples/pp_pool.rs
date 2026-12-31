//! Convert an authorized aggregate and exact charts from stdin into a PP pool on stdout.
use serde::Deserialize;
use serde_json::json;
use std::{collections::BTreeMap, error::Error, io::Read};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    date: String,
    mode: u8,
    players: u32,
    charts: Vec<Record>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    id: u32,
    revision: String,
    status: String,
    support: u32,
    chart: String,
}

fn main() -> Result<(), Box<dyn Error>> {
    let limit = 64 << 20;
    let mut bytes = Vec::new();
    std::io::stdin().take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err("Input exceeds 64 MiB".into());
    }
    let input: Input = serde_json::from_slice(&bytes)?;
    if input.players < 3
        || input.mode > 3
        || !(1..=256).contains(&input.charts.len())
        || input.date.parse::<chrono::NaiveDate>()? > chrono::Utc::now().date_naive()
        || input.date.len() != 10
    {
        return Err("Invalid date, mode, cohort or pool size".into());
    }
    let mut maps = BTreeMap::new();
    for r in input.charts {
        if !matches!(r.status.as_str(), "ranked" | "approved")
            || !(3..=input.players).contains(&r.support)
        {
            return Err("Invalid support or status".into());
        }
        let candidate = score_engine::catalog::recommendations::project(r.chart.as_bytes())
            .ok_or("Invalid chart")?;
        if candidate.id != r.id
            || candidate.mode != input.mode
            || candidate.revision != r.revision
            || maps.contains_key(&r.id)
        {
            return Err("Duplicate or mismatched chart".into());
        }
        let mut value = serde_json::to_value(candidate)?;
        value["support"] = json!(r.support);
        maps.insert(r.id, value);
    }
    let output = json!({"version":"gemini-ba174151-stable-v1","date":input.date,"mode":input.mode,"players":input.players,"maps":maps.into_values().collect::<Vec<_>>()});
    let text = serde_json::to_string(&output)?;
    if text.len() >= 2 << 20 {
        return Err("Pool exceeds 2 MiB".into());
    }
    println!("{text}");
    Ok(())
}
