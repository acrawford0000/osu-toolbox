//! Write the portable metric catalogue for browser and offline clients.
fn main() -> Result<(), serde_json::Error> {
    let metrics = chart_data::Metric::ALL.map(chart_data::Metric::metadata);
    println!("{}", serde_json::to_string_pretty(&metrics)?);
    Ok(())
}
