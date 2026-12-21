use crate::{Error, MAX_CATALOG_BYTES, input::Input};
use osu_db::{
    ModSet,
    listing::{Beatmap, Grade, RankedStatus, TimingPoint},
};

const FLOAT_DIFFICULTY: u32 = 20140609;
const NO_ENTRY_SIZE: u32 = 20191106;
const FLOAT_STARS: u32 = 20250107;

pub(super) fn check(bytes: &[u8]) -> Result<(), Error> {
    let mut input = Input::new(bytes, MAX_CATALOG_BYTES)?;
    let version = input.word()?;
    input.word()?; // folder count, no allocation
    input.flag()?;
    input.date()?;
    input.string()?;
    for _ in 0..input.count::<Beatmap>(500_000, 80)? {
        if version < NO_ENTRY_SIZE {
            // The legacy size excludes its own field. osu-db consumes but ignores it.
            let size = input.length()?;
            let after = input.left().checked_sub(size).ok_or(Error::Invalid)?;
            beatmap(&mut input, version)?;
            if input.left() != after {
                return Err(Error::Invalid);
            }
        } else {
            beatmap(&mut input, version)?;
        }
    }
    input.word()?; // user permissions
    input.finish().map_err(Into::into)
}

fn beatmap(input: &mut Input<'_>, version: u32) -> Result<(), Error> {
    for _ in 0..7 {
        input.string()?; // names, difficulty and audio
    }
    input.hash()?;
    input.string()?; // filename
    RankedStatus::from_raw(input.byte()?).ok_or(Error::Invalid)?;
    input.take(6)?; // object counts
    input.date()?;
    if version < FLOAT_DIFFICULTY {
        input.take(4 + 8)?; // byte difficulties, slider velocity
    } else {
        input.take(16 + 8)?; // float difficulties, slider velocity
        for _ in 0..4 {
            ratings(input, version)?;
        }
    }
    input.take(12)?; // drain, total, preview time
    for _ in 0..input.count::<TimingPoint>(100_000, 17)? {
        input.take(16)?; // BPM, offset
        input.flag()?;
    }
    input.take(12)?; // map, set and thread IDs
    for _ in 0..4 {
        Grade::from_raw(input.byte()?).ok_or(Error::Invalid)?;
    }
    input.take(6)?; // local offset and stack leniency
    input.mode()?;
    input.string()?; // source
    input.string()?; // tags
    input.take(2)?; // online offset
    input.string()?; // font
    input.flag()?;
    input.date()?;
    input.flag()?;
    input.string()?; // folder name
    input.date()?;
    for _ in 0..5 {
        input.flag()?;
    }
    if version < FLOAT_DIFFICULTY {
        input.take(2)?;
    }
    input.take(5)?; // last modified, mania scroll speed
    Ok(())
}

fn ratings(input: &mut Input<'_>, version: u32) -> Result<(), Error> {
    let (tag, width) = if version < FLOAT_STARS {
        (0x0d, 8)
    } else {
        (0x0c, 4)
    };
    for _ in 0..input.count::<(ModSet, f64)>(65_536, 6 + width)? {
        if input.byte()? != 0x08 {
            return Err(Error::Invalid);
        }
        input.word()?; // mods
        if input.byte()? != tag {
            return Err(Error::Invalid);
        }
        input.take(width)?;
    }
    Ok(())
}
