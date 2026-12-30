//! Numeric terms parsed by score-queries, evaluated before ordering or paging.
use crate::PlayedDifficulty;
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Field {
    Stars,
    Ar,
    Od,
    Cs,
    Hp,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
enum Operator {
    #[serde(rename = "<")]
    Less,
    #[serde(rename = "<=")]
    AtMost,
    #[serde(rename = ">")]
    Greater,
    #[serde(rename = ">=")]
    AtLeast,
    #[serde(rename = "=", alias = "==")]
    Equal,
    #[serde(rename = "!=")]
    Different,
}

/// One condition on the calculated stars or effective difficulty of a recording.
/// Missing values never satisfy a comparison, even for inequality.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ReplayComparison {
    field: Field,
    operator: Operator,
    value: f64,
}

impl ReplayComparison {
    pub(super) fn valid(&self) -> bool {
        self.value.is_finite() && self.value >= 0.
    }

    pub(super) fn needs_rating(&self) -> bool {
        self.field == Field::Stars
    }

    pub(super) fn matches(&self, stars: Option<f64>, stats: Option<PlayedDifficulty>) -> bool {
        let actual = match self.field {
            Field::Stars => stars,
            Field::Ar => stats.map(|s| s.ar),
            Field::Od => stats.map(|s| s.od),
            Field::Cs => stats.map(|s| s.cs),
            Field::Hp => stats.map(|s| s.hp),
        };
        let Some(value) = actual.filter(|v| v.is_finite()) else {
            return false;
        };
        // Match exact query boundaries, including strict and inclusive operators.
        match self.operator {
            Operator::Less => value < self.value,
            Operator::AtMost => value <= self.value,
            Operator::Greater => value > self.value,
            Operator::AtLeast => value >= self.value,
            Operator::Equal => value == self.value,
            Operator::Different => value != self.value,
        }
    }
}
