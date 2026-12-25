//! Use the same pinned Rust converter as difficulty calculations. Never
//! reinterpret standard x coordinates as mania chords or taiko drum notes.
use super::{Beatmap, Error, HitObject, MAX_TIME};
use rosu_map::section::general::GameMode;
use rosu_pp::model::hit_object::HitObjectKind;

impl Beatmap {
    /// Project a validated native map onto the replay's target ruleset.
    /// Catch uses the original path and timing in the fruit generator.
    ///
    /// # Errors
    /// Unsupported rulesets, invalid data, unsafe geometry or cancellation.
    pub fn for_replay(
        mut self,
        bytes: &[u8],
        mode: u8,
        mods: u32,
        cancelled: impl Fn() -> bool,
    ) -> Result<Self, Error> {
        if self.mode == mode || (self.mode == 0 && mode == 2) {
            return Ok(self);
        }
        if self.mode != 0 || !matches!(mode, 1 | 3) {
            return Err(Error::Beatmap);
        }
        if cancelled() {
            return Err(Error::Cancelled);
        }
        if bytes.len() > 8 << 20 || self.objects.len() > 40_000 {
            return Err(Error::Limit);
        }
        let map = rosu_pp::Beatmap::from_bytes(bytes).map_err(|_| Error::Beatmap)?;
        if map.mode != GameMode::Osu || map.hit_objects.len() != self.objects.len() {
            return Err(Error::Beatmap);
        }
        map.check_suspicion().map_err(|_| Error::Limit)?;
        let target = if mode == 1 {
            GameMode::Taiko
        } else {
            GameMode::Mania
        };
        let converted = map
            .convert(target, &mods.into())
            .map_err(|_| Error::Beatmap)?;
        if converted.hit_objects.len() > 80_000 || converted.hit_objects.is_empty() {
            return Err(Error::Limit);
        }
        let mut roll_start = 0;
        let mut objects = Vec::with_capacity(converted.hit_objects.len());
        for (index, note) in converted.hit_objects.iter().enumerate() {
            if index % 256 == 0 && cancelled() {
                return Err(Error::Cancelled);
            }
            let time = note.start_time;
            let pos = self.objects.partition_point(|obj| obj.time < time);
            let source = self.objects.get(pos).filter(|obj| obj.time == time);
            let (kind, end) = match &note.kind {
                HitObjectKind::Circle => ("circle", time),
                HitObjectKind::Hold(hold) => ("hold", time + hold.duration),
                HitObjectKind::Spinner(spinner) => ("spinner", time + spinner.duration),
                HitObjectKind::Slider(_) => {
                    // The converter leaves longer taiko rolls intact.
                    roll_start = roll_start.max(pos);
                    let skip = self.objects[roll_start..]
                        .iter()
                        .take_while(|o| o.time == time)
                        .position(|o| o.kind == "slider")
                        .ok_or(Error::Beatmap)?;
                    roll_start += skip;
                    let roll = &self.objects[roll_start];
                    roll_start += 1;
                    objects.push(roll.clone());
                    continue;
                }
            };
            if !(-MAX_TIME..=MAX_TIME).contains(&time)
                || !(time..=MAX_TIME).contains(&end)
                || !note.pos.x.is_finite()
                || !note.pos.y.is_finite()
            {
                return Err(Error::Beatmap);
            }
            objects.push(HitObject {
                x: f64::from(note.pos.x),
                y: f64::from(note.pos.y),
                time,
                end,
                kind: kind.into(),
                path: Vec::new(),
                ticks: Vec::new(),
                spans: 1,
                sound: converted
                    .hit_sounds
                    .get(index)
                    .copied()
                    .map_or_else(|| source.map_or(0, |o| o.sound), u8::from),
                combo: source.is_some_and(|o| o.combo),
                samples: source.and_then(|o| o.samples.clone()),
            });
        }
        self.objects = objects;
        self.mode = mode;
        self.cs = f64::from(converted.cs);
        Ok(self)
    }
}

#[cfg(test)]
mod tests {
    use crate::{Error, beatmap};
    const CHART:&[u8]=b"osu file format v14\n[General]\nMode:0\n[Difficulty]\nCircleSize:4\nOverallDifficulty:6\n[TimingPoints]\n0,500,4,1,0,100,1,0\n[HitObjects]\n128,120,1000,1,0\n384,120,1500,1,2\n256,120,2000,1,0\n";
    #[test]
    fn conversion_respects_target_and_key_count() -> Result<(), Error> {
        let original = beatmap(CHART)?;
        let drum = original.clone().for_replay(CHART, 1, 0, || false)?;
        assert_eq!(drum.mode, 1);
        assert_eq!(drum.objects[1].sound, 2);
        let keys = original.clone().for_replay(CHART, 3, 1 << 15, || false)?;
        assert_eq!(keys.mode, 3);
        assert_eq!(keys.cs, 4.);
        assert!(keys.objects.iter().all(|o| (0.0..512.0).contains(&o.x)));
        assert_eq!(
            original.clone().for_replay(CHART, 2, 0, || false)?,
            original
        );
        assert_eq!(
            original.for_replay(CHART, 3, 0, || true),
            Err(Error::Cancelled)
        );
        Ok(())
    }
}
