//! Keep all selected siblings in one .osz. Importing a second partial set can
//! replace the first in lazer. Only read archives created by the local packer.
use super::{CHANGED, Slot, WRITE, archive_file};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{Cursor, Read, Seek},
};
use zip::{ZipArchive, ZipWriter};

type Key = (bool, u32);
struct Set {
    zip: ZipWriter<File>,
    members: BTreeMap<String, [u8; 32]>,
    size: u64,
}
#[derive(Default)]
pub(super) struct Sets(BTreeMap<Key, Set>);
impl Sets {
    pub(super) fn add(&mut self, slot: &Slot, bytes: &[u8], revision: &str) -> Result<(), String> {
        let mut zip = ZipArchive::new(Cursor::new(bytes)).map_err(|_| CHANGED)?;
        let key = {
            let mut chart = zip.by_index(0).map_err(|_| CHANGED)?;
            if !chart.name().to_ascii_lowercase().ends_with(".osu")
                || chart.size() > osu_media::MAX_MAP_BYTES as u64
            {
                return Err(CHANGED.into());
            }
            let mut data = Vec::new();
            chart.read_to_end(&mut data).map_err(|_| CHANGED)?;
            let meta = osu_media::parse(&data).map_err(|_| CHANGED)?;
            if meta.beatmap_id != Some(slot.beatmap_id) || meta.hash != revision {
                return Err(CHANGED.into());
            }
            meta.set_id
                .map_or((false, slot.beatmap_id), |id| (true, id))
        };
        if let std::collections::btree_map::Entry::Vacant(entry) = self.0.entry(key) {
            entry.insert(Set {
                zip: ZipWriter::new(tempfile::tempfile().map_err(|_| WRITE)?),
                members: BTreeMap::new(),
                size: 0,
            });
        }
        let set = self.0.get_mut(&key).ok_or(WRITE)?;
        for i in 0..zip.len() {
            let mut member = zip.by_index(i).map_err(|_| CHANGED)?;
            let name = member.name().to_string();
            let canonical = name.to_lowercase();
            if i > 0 && canonical.ends_with(".osu") {
                return Err(CHANGED.into());
            }
            let mut data = Vec::new();
            member.read_to_end(&mut data).map_err(|_| CHANGED)?;
            let hash: [u8; 32] = Sha256::digest(&data).into();
            if let Some(first) = set.members.get(&canonical) {
                if first != &hash {
                    return Err(format!(
                        "{} · Conflicting filenames in a mapset. Choose the same set revision for every slot.",
                        slot.slot
                    ));
                }
                continue;
            }
            set.size += data.len() as u64;
            if set.size > 256 << 20 {
                return Err("A combined set exceeds 256 MiB.".into());
            }
            archive_file(&mut set.zip, &name, &data)?;
            set.members.insert(canonical, hash);
        }
        Ok(())
    }
    pub(super) fn finish(
        self,
        put: &mut impl FnMut(&str, &[u8]) -> Result<(), String>,
    ) -> Result<(), String> {
        for ((online, id), set) in self.0 {
            let mut out = set.zip.finish().map_err(|_| WRITE)?;
            out.rewind().map_err(|_| WRITE)?;
            let mut bytes = Vec::new();
            out.read_to_end(&mut bytes).map_err(|_| WRITE)?;
            let name = if online {
                format!("Songs/{id}.osz")
            } else {
                format!("Songs/difficulty-{id}.osz")
            };
            put(&name, &bytes)?;
        }
        Ok(())
    }
}
