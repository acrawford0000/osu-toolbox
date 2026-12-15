//! Public behavior of the full-resolution history index.

use chart_data::{Metric, Point, Series, Snapshot, Value};

fn rank(timestamp: i64, rank: u64) -> Snapshot {
    Snapshot {
        timestamp,
        pp_rank: Some(rank),
        ..Snapshot::default()
    }
}

fn ranked_point(timestamp: i64, rank: u64) -> Point {
    Point {
        timestamp,
        value: Value::Integer(rank),
    }
}

#[test]
fn players_with_offset_save_dates_use_the_same_cursor_independently() {
    const DAY: i64 = 86_400_000;
    const OCT_1: i64 = 1_601_510_400_000;
    let a = Series::new(
        &[rank(OCT_1, 10), rank(OCT_1 + 4 * DAY, 50)],
        Metric::PpRank,
    );
    let b = Series::new(
        &[rank(OCT_1 + 2 * DAY, 30), rank(OCT_1 + 8 * DAY, 90)],
        Metric::PpRank,
    );
    let cursor = OCT_1 + 3 * DAY;

    assert_eq!(a.nearest(cursor), Some(&ranked_point(OCT_1 + 4 * DAY, 50)));
    assert_eq!(b.nearest(cursor), Some(&ranked_point(OCT_1 + 2 * DAY, 30)));
}

#[test]
fn exact_matches_ties_endpoints_and_empty_histories() {
    let series = Series::new(&[rank(100, 0), rank(300, 3), rank(900, 9)], Metric::PpRank);
    assert_eq!(series.nearest(200), Some(&ranked_point(100, 0)));
    assert_eq!(series.nearest(300), Some(&ranked_point(300, 3)));
    assert_eq!(series.nearest(i64::MIN), Some(&ranked_point(100, 0)));
    assert_eq!(series.nearest(i64::MAX), Some(&ranked_point(900, 9)));
    assert_eq!(Series::new(&[], Metric::PpRank).nearest(0), None);

    let wide = Series::new(&[rank(i64::MIN, 1), rank(i64::MAX, 2)], Metric::PpRank);
    assert_eq!(wide.nearest(0), Some(&ranked_point(i64::MAX, 2)));
    assert_eq!(wide.nearest(-1), Some(&ranked_point(i64::MIN, 1)));
}

#[test]
fn sorting_preserves_duplicate_order_and_matches_the_original_lower_bound() {
    let rows = [rank(50, 3), rank(10, 1), rank(50, 4), rank(10, 2)];
    let series = Series::new(&rows, Metric::PpRank);
    assert_eq!(
        series.points(),
        &[
            ranked_point(10, 1),
            ranked_point(10, 2),
            ranked_point(50, 3),
            ranked_point(50, 4)
        ]
    );
    assert_eq!(rows[0].timestamp, 50);
    assert_eq!(series.nearest(10), Some(&ranked_point(10, 1)));
    assert_eq!(series.nearest(30), Some(&ranked_point(10, 2)));
    assert_eq!(series.nearest(50), Some(&ranked_point(50, 3)));
    assert_eq!(series.nearest(51), Some(&ranked_point(50, 4)));
}

#[test]
fn a_missing_or_nonfinite_value_only_removes_that_observation_for_that_metric() {
    let history = [
        Snapshot {
            pp_raw: Some(30.25),
            ..rank(3, 3)
        },
        Snapshot {
            pp_raw: Some(0.0),
            ..rank(1, 0)
        },
        Snapshot {
            timestamp: 2,
            ..Snapshot::default()
        },
        Snapshot {
            timestamp: 4,
            pp_raw: Some(f64::NAN),
            level: Some(f64::NEG_INFINITY),
            accuracy: Some(f64::INFINITY),
            ..Snapshot::default()
        },
    ];
    assert_eq!(
        Series::new(&history, Metric::PpRank).points(),
        &[ranked_point(1, 0), ranked_point(3, 3)]
    );
    assert_eq!(
        Series::new(&history, Metric::PpRaw).points(),
        &[
            Point {
                timestamp: 1,
                value: Value::Decimal(0.0)
            },
            Point {
                timestamp: 3,
                value: Value::Decimal(30.25)
            },
        ]
    );
    for metric in [Metric::Level, Metric::Accuracy, Metric::CountRankSs] {
        assert!(Series::new(&history, metric).points().is_empty());
    }
}

fn dense_history() -> Vec<Snapshot> {
    (0..100_000_u32)
        .map(|i| rank(i64::from(i) * 1_000, u64::from(i)))
        .collect()
}

#[test]
fn large_histories_keep_every_observation_in_the_search_index() {
    let series = Series::new(&dense_history(), Metric::PpRank);
    assert_eq!(series.points().len(), 100_000);
    assert_eq!(
        series.nearest(45_678_123),
        Some(&ranked_point(45_678_000, 45_678))
    );
}

#[test]
#[ignore = "run with cargo test --release -p chart-data --test history -- --ignored --nocapture"]
fn time_dense_history_queries() {
    use std::hint::black_box;
    use std::time::Instant;

    let rows = dense_history();
    let start = Instant::now();
    let series = Series::new(black_box(&rows), Metric::PpRank);
    let build = start.elapsed();

    let start = Instant::now();
    let mut sum = 0;
    for i in 0..1_000_000_i64 {
        // A coprime stride visits every sample ten times, out of order.
        let query = (i * 7_919 % 100_000) * 1_000 + 123;
        let point = black_box(series.nearest(black_box(query))).expect("nonempty history");
        sum += point.timestamp;
    }
    let lookup = start.elapsed();
    assert_eq!(sum, 49_999_500_000_000_i64);
    eprintln!(
        "100,000 rows indexed in {build:?}, {} bytes of points, 1,000,000 lookups in {lookup:?}",
        size_of_val(series.points())
    );
}
