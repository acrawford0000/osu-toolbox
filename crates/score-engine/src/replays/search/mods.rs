//! Match acronym sets without changing the mods used for difficulty or playback.
use serde::Deserialize;

/// The same filter as score-queries. An absent filter accepts unknown recordings.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct ReplayModFilter {
    values: Vec<String>,
    strict: bool,
}

fn canonical(code: &[u8; 2]) -> [u8; 2] {
    match code {
        b"NC" => *b"DT",
        [b'K', digit @ b'1'..=b'9'] => [*digit, b'K'],
        _ => *code,
    }
}

impl ReplayModFilter {
    pub(super) fn valid(&self) -> bool {
        (1..=64).contains(&self.values.len())
            && self.values.iter().enumerate().all(|(i, code)| {
                code.len() == 2
                    && code
                        .bytes()
                        .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
                    && (code != "NM" || self.values.len() == 1)
                    && !self.values[..i].contains(code)
            })
    }

    pub(super) fn matches(&self, display: &str) -> bool {
        if display.is_empty() || display == "Unknown" {
            return false;
        }
        if display == "NM" || self.values[0] == "NM" {
            return display == self.values[0];
        }
        let (mods, rest) = display.as_bytes().as_chunks::<2>();
        let selected = self
            .values
            .iter()
            .filter_map(|s| s.as_bytes().first_chunk::<2>())
            .map(canonical);
        rest.is_empty()
            && selected
                .clone()
                .all(|want| mods.iter().map(canonical).any(|m| m == want))
            && (!self.strict
                || mods
                    .iter()
                    .map(canonical)
                    .all(|m| selected.clone().any(|want| want == m)))
    }
}
