use crate::{Hits, Ruleset};

/// Version of the Rust lazer performance overlay in Score Explorer's database.
pub const LAZER_OVERLAY: &str = "lazer-2026-parsecore-1.0.1-ba174151-v4";
/// Version of the base calculation for stable plays.
pub const STABLE_ROSU: &str = "rosu-pp 4.0.1 / stable / policy-2";
/// Version of the base calculation for lazer plays.
pub const LAZER_ROSU: &str = "rosu-pp 4.0.1 / lazer / policy-1";

/// Borrowed inputs to a performance result. Both the writer and closed-cache reader
/// use this exact representation to detect stale overlays.
pub struct CalculationInput<'a> {
    /// Beatmap revision checksum.
    pub map_hash: &'a str,
    /// Ruleset for this play.
    pub mode: Ruleset,
    /// Stable mod bits.
    pub mods: u32,
    /// Original serialized custom mod settings.
    pub mods_json: &'a str,
    /// Whether lazer gameplay rules were in effect.
    pub gameplay_lazer: bool,
    /// Recorded accuracy in percent. Some historical plays use different slider weights.
    pub accuracy: Option<f64>,
    /// Original score value.
    pub raw_score: u32,
    /// Maximum achieved combo.
    pub combo: u32,
    /// Recorded judgements.
    pub hits: Hits,
    /// Additional native judgements, if recorded.
    pub extra: Option<&'a str>,
}
impl CalculationInput<'_> {
    /// Compute the legacy MD5 cache key. Field order and JSON nulls are part of
    /// the file format. Never use this as an authenticity check.
    ///
    /// # Errors
    /// Returns the underlying serialization error if encoding fails.
    pub fn key(&self) -> Result<String, serde_json::Error> {
        let h = self.hits;
        let bytes = serde_json::to_vec(&(
            self.map_hash,
            self.mode,
            self.mods,
            self.mods_json,
            self.gameplay_lazer,
            self.raw_score,
            self.combo,
            h.n300,
            h.n100,
            h.n50,
            h.n_geki,
            h.n_katu,
            h.misses,
            self.accuracy.or_else(|| {
                if self.gameplay_lazer {
                    None
                } else {
                    h.stable_accuracy(self.mode)
                }
            }),
            self.extra,
        ))?;
        Ok(format!("{:x}", md5::compute(bytes)))
    }
}
