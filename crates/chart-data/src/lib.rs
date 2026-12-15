//! Metric definitions and nearest observations for osu! player histories.
//!
//! The metric catalog and lookup behavior follow osu-chart's `metrics.js`
//! and `chartData.js`. The default `serde` feature supports metric keys and
//! serializable chart responses. Disable it for dependency-free queries.
//!
//! # Examples
//!
//! ```
//! use chart_data::{Metric, Series, Snapshot, Value};
//!
//! let history = [
//!     Snapshot { timestamp: 1000, count_rank_ss: Some(0), ..Snapshot::default() },
//!     Snapshot { timestamp: 3000, count_rank_ss: Some(1), ..Snapshot::default() },
//! ];
//! let series = Series::new(&history, Metric::default());
//! assert_eq!(series.nearest(2000).map(|point| point.value), Some(Value::Integer(0)));
//! ```

/// One normalized observation for a player and ruleset.
///
/// The source adapter validates incoming timestamps and bounds the history.
/// A missing field leaves other metrics at the same instant available.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    /// UTC milliseconds since the Unix epoch.
    pub timestamp: i64,
    /// Total performance points.
    pub pp_raw: Option<f64>,
    /// Global rank.
    pub pp_rank: Option<u64>,
    /// Hit accuracy in percent.
    pub accuracy: Option<f64>,
    /// Player level, including fractional progress.
    pub level: Option<f64>,
    /// Total plays.
    pub playcount: Option<u64>,
    /// Combined ranked score.
    pub ranked_score: Option<u64>,
    /// Combined score across all plays.
    pub total_score: Option<u64>,
    /// Number of SS grades.
    pub count_rank_ss: Option<u64>,
    /// Number of S grades.
    pub count_rank_s: Option<u64>,
    /// Number of A grades.
    pub count_rank_a: Option<u64>,
    /// Number of 300 hit results.
    pub count300: Option<u64>,
    /// Number of 100 hit results.
    pub count100: Option<u64>,
    /// Number of 50 hit results.
    pub count50: Option<u64>,
}

/// A selectable statistic, serialized by its osu!track field name.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "snake_case")
)]
pub enum Metric {
    /// Performance points.
    PpRaw,
    /// Global rank, where smaller values are better.
    PpRank,
    /// Overall hit accuracy.
    Accuracy,
    /// Player level.
    Level,
    /// Play count.
    Playcount,
    /// Ranked score.
    RankedScore,
    /// Total score.
    TotalScore,
    /// SS grades, the initial selection.
    #[default]
    CountRankSs,
    /// S grades.
    CountRankS,
    /// A grades.
    CountRankA,
    /// 300 hits.
    Count300,
    /// 100 hits.
    Count100,
    /// 50 hits.
    Count50,
}

/// Display and number formatting rules for a metric.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct MetricMetadata {
    /// Field selected by this entry.
    pub key: Metric,
    /// Section label in the metric selector.
    pub group: &'static str,
    /// Short display name.
    pub label: &'static str,
    /// Explanatory text.
    pub description: &'static str,
    /// Maximum fractional digits for locale-aware number formatting.
    pub decimals: u8,
    /// Text to append to the formatted number.
    pub suffix: &'static str,
    /// Whether the lowest number belongs at the top of the axis.
    pub inverted: bool,
}

impl Metric {
    /// All metrics in the original selector order, grouped by category.
    pub const ALL: [Self; 13] = [
        Self::PpRaw,
        Self::PpRank,
        Self::Accuracy,
        Self::Level,
        Self::Playcount,
        Self::RankedScore,
        Self::TotalScore,
        Self::CountRankSs,
        Self::CountRankS,
        Self::CountRankA,
        Self::Count300,
        Self::Count100,
        Self::Count50,
    ];

    /// Describe this metric without rounding or changing its stored values.
    #[must_use]
    pub const fn metadata(self) -> MetricMetadata {
        let (group, label, description) = match self {
            Self::PpRaw => (
                "Performance",
                "Performance (pp)",
                "Total performance points",
            ),
            Self::PpRank => (
                "Performance",
                "Global rank",
                "Worldwide player ranking · lower is better",
            ),
            Self::Accuracy => ("Performance", "Accuracy (%)", "Overall hit accuracy"),
            Self::Level => ("Performance", "Level", "Player level"),
            Self::Playcount => ("Activity", "Play count", "Total plays"),
            Self::RankedScore => ("Activity", "Ranked score", "Combined ranked score"),
            Self::TotalScore => ("Activity", "Total score", "Combined score across all plays"),
            Self::CountRankSs => ("Grades", "SS ranks", "Number of SS grades"),
            Self::CountRankS => ("Grades", "S ranks", "Number of S grades"),
            Self::CountRankA => ("Grades", "A ranks", "Number of A grades"),
            Self::Count300 => ("Hit results", "300 hits", "Total 300 hit results"),
            Self::Count100 => ("Hit results", "100 hits", "Total 100 hit results"),
            Self::Count50 => ("Hit results", "50 hits", "Total 50 hit results"),
        };
        MetricMetadata {
            key: self,
            group,
            label,
            description,
            decimals: if matches!(self, Self::PpRaw | Self::Accuracy | Self::Level) {
                2
            } else {
                0
            },
            suffix: if matches!(self, Self::Accuracy) {
                "%"
            } else {
                ""
            },
            inverted: matches!(self, Self::PpRank),
        }
    }

    fn value(self, row: &Snapshot) -> Option<Value> {
        let decimal = |value: f64| value.is_finite().then_some(Value::Decimal(value));
        match self {
            Self::PpRaw => row.pp_raw.and_then(decimal),
            Self::PpRank => row.pp_rank.map(Value::Integer),
            Self::Accuracy => row.accuracy.and_then(decimal),
            Self::Level => row.level.and_then(decimal),
            Self::Playcount => row.playcount.map(Value::Integer),
            Self::RankedScore => row.ranked_score.map(Value::Score),
            Self::TotalScore => row.total_score.map(Value::Score),
            Self::CountRankSs => row.count_rank_ss.map(Value::Integer),
            Self::CountRankS => row.count_rank_s.map(Value::Integer),
            Self::CountRankA => row.count_rank_a.map(Value::Integer),
            Self::Count300 => row.count300.map(Value::Integer),
            Self::Count100 => row.count100.map(Value::Integer),
            Self::Count50 => row.count50.map(Value::Integer),
        }
    }
}

/// The saved number before any axis scaling or display rounding.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value {
    /// A count or global rank.
    Integer(u64),
    /// Performance points, accuracy or level.
    Decimal(f64),
    /// An exact score total, serialized as a decimal string for JavaScript.
    Score(u64),
}

#[cfg(feature = "serde")]
impl serde::Serialize for Value {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Integer(value) => serializer.serialize_u64(*value),
            Self::Decimal(value) => serializer.serialize_f64(*value),
            Self::Score(value) => serializer.collect_str(value),
        }
    }
}

/// A single observation of the selected metric.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Point {
    /// Saved time in UTC milliseconds since the Unix epoch.
    pub timestamp: i64,
    /// Value observed at this instant.
    pub value: Value,
}

/// A full-resolution time index for one player, ruleset and metric.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Series {
    points: Box<[Point]>,
}

impl Series {
    /// Index the available finite observations, preserving input order among equal timestamps.
    #[must_use]
    pub fn new(history: &[Snapshot], metric: Metric) -> Self {
        let mut points = Vec::with_capacity(history.len());
        points.extend(history.iter().filter_map(|row| {
            Some(Point {
                timestamp: row.timestamp,
                value: metric.value(row)?,
            })
        }));
        points.sort_by_key(|point| point.timestamp);
        Self {
            points: points.into_boxed_slice(),
        }
    }

    /// Borrow all saved points in chronological order.
    #[must_use]
    pub fn points(&self) -> &[Point] {
        &self.points
    }

    /// Find this player's closest observation in O(log n), including endpoints.
    ///
    /// Exact matches use the first observation at that timestamp. Otherwise
    /// compare the last earlier and first later observation, preferring the
    /// earlier one on a tie. An empty index returns `None`.
    #[must_use]
    pub fn nearest(&self, timestamp: i64) -> Option<&Point> {
        let split = self
            .points
            .partition_point(|point| point.timestamp < timestamp);
        let (before, after) = self.points.split_at(split);
        match (before.last(), after.first()) {
            (Some(left), Some(right)) => {
                if timestamp.abs_diff(left.timestamp) <= timestamp.abs_diff(right.timestamp) {
                    Some(left)
                } else {
                    Some(right)
                }
            }
            (left, right) => left.or(right),
        }
    }
}
