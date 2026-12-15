//! Regression coverage for metric definitions and serialized responses.

#![cfg(feature = "serde")]

use chart_data::{Metric, Series, Snapshot};
use serde_json::{json, to_value};

#[test]
fn all_original_keys_select_their_own_values_in_display_order() -> serde_json::Result<()> {
    let rows = [Snapshot {
        timestamp: 123,
        pp_raw: Some(1234.5678),
        pp_rank: Some(42),
        accuracy: Some(98.75),
        level: Some(100.5),
        playcount: Some(56),
        ranked_score: Some(9_007_199_254_740_993),
        total_score: Some(u64::MAX),
        count_rank_ss: Some(3),
        count_rank_s: Some(4),
        count_rank_a: Some(5),
        count300: Some(6),
        count100: Some(7),
        count50: Some(8),
    }];
    let expected = [
        ("pp_raw", "Performance", json!(1234.5678), 2),
        ("pp_rank", "Performance", json!(42), 0),
        ("accuracy", "Performance", json!(98.75), 2),
        ("level", "Performance", json!(100.5), 2),
        ("playcount", "Activity", json!(56), 0),
        ("ranked_score", "Activity", json!("9007199254740993"), 0),
        ("total_score", "Activity", json!("18446744073709551615"), 0),
        ("count_rank_ss", "Grades", json!(3), 0),
        ("count_rank_s", "Grades", json!(4), 0),
        ("count_rank_a", "Grades", json!(5), 0),
        ("count300", "Hit results", json!(6), 0),
        ("count100", "Hit results", json!(7), 0),
        ("count50", "Hit results", json!(8), 0),
    ];

    assert_eq!(to_value(Metric::default())?, "count_rank_ss");
    assert_eq!(Metric::default().metadata().label, "SS ranks");
    assert!(serde_json::from_value::<Metric>(json!("unknown")).is_err());
    assert_eq!(Metric::ALL.len(), expected.len());
    for (metric, (key, group, value, decimals)) in Metric::ALL.into_iter().zip(expected) {
        let details = metric.metadata();
        assert_eq!(to_value(details)?["key"], key);
        assert_eq!(serde_json::from_value::<Metric>(json!(key))?, metric);
        assert_eq!(details.group, group);
        assert_eq!(details.decimals, decimals);
        assert_eq!(details.inverted, key == "pp_rank");
        assert_eq!(details.suffix, if key == "accuracy" { "%" } else { "" });
        assert!(!details.label.is_empty() && !details.description.is_empty());
        let series = Series::new(&rows, metric);
        assert_eq!(
            to_value(series.nearest(125))?,
            json!({"timestamp":123,"value":value})
        );
    }
    Ok(())
}

#[test]
fn score_strings_include_zero_and_skip_missing_fields() -> serde_json::Result<()> {
    let rows = [
        Snapshot {
            timestamp: 1,
            ranked_score: Some(1_234_567_890_123),
            ..Snapshot::default()
        },
        Snapshot {
            timestamp: 2,
            ..Snapshot::default()
        },
        Snapshot {
            timestamp: 4,
            ranked_score: Some(0),
            ..Snapshot::default()
        },
    ];
    let ranked = Series::new(&rows, Metric::RankedScore);
    assert_eq!(
        to_value(ranked.points())?,
        json!([
            {"timestamp":1,"value":"1234567890123"},
            {"timestamp":4,"value":"0"}
        ])
    );
    let total = Series::new(&rows, Metric::TotalScore);
    assert!(to_value(total.nearest(1))?.is_null());
    Ok(())
}
