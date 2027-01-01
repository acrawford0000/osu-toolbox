//! Match acronym sets without changing the mods used for difficulty or playback.
use rosu_mods::{GameMod, GameModKind, GameMode};
use serde::Deserialize;

/// The same filter as score-queries. An absent filter accepts unknown recordings.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReplayModFilter {
    values: Vec<String>,
    strict: bool,
    #[serde(default)]
    any_fun: bool,
}

fn fun(code: &[u8; 2], mode: u8) -> bool {
    if mode > 3 || !code.is_ascii() {
        return false;
    }
    // Catch gained Synesthesia after the pinned rosu-mods catalog.
    (mode == 2 && code == b"SY")
        || std::str::from_utf8(code)
            .is_ok_and(|name| GameMod::new(name, GameMode::from(mode)).kind() == GameModKind::Fun)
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
        (self.any_fun || !self.values.is_empty())
            && self.values.len() <= 64
            && !(self.strict && self.any_fun)
            && self.values.iter().enumerate().all(|(i, code)| {
                code.len() == 2
                    && code
                        .bytes()
                        .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
                    && (code != "NM" || (!self.any_fun && self.values.len() == 1))
                    && !self.values[..i].contains(code)
            })
    }

    pub(super) fn matches(&self, display: &str, mode: u8) -> bool {
        if display.is_empty() || display == "Unknown" {
            return false;
        }
        let no_mod = self.values.first().is_some_and(|value| value == "NM");
        if display == "NM" || no_mod {
            return display == "NM" && no_mod;
        }
        let (mods, rest) = display.as_bytes().as_chunks::<2>();
        let selected = self
            .values
            .iter()
            .filter_map(|s| s.as_bytes().first_chunk::<2>())
            .map(canonical);
        rest.is_empty()
            && (!self.any_fun || mods.iter().any(|code| fun(code, mode)))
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
