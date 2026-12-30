//! Direct-file archive contract used by both desktop hosts.
use score_engine::write_osz;
use std::io::{self, Cursor, Read, Seek, SeekFrom, Write};

#[test]
fn direct_file_round_trips_the_same_stored_members_as_memory() -> io::Result<()> {
    let audio = vec![42; 2 << 20];
    let members = [
        ("Map.osu", b"osu file format v14\n".as_slice()),
        ("Media/音楽.ogg", audio.as_slice()),
    ];
    let mut file = write_osz(tempfile::tempfile()?, members)?;
    let expected = write_osz(Cursor::new(Vec::new()), members)?.into_inner();
    assert_eq!(file.metadata()?.len(), expected.len() as u64);
    file.rewind()?;
    let mut archive = zip::ZipArchive::new(file)?;
    assert_eq!(archive.len(), members.len());
    for (index, (name, bytes)) in members.into_iter().enumerate() {
        let mut entry = archive.by_index(index)?;
        assert_eq!(entry.name(), name);
        assert_eq!(entry.compression(), zip::CompressionMethod::Stored);
        let mut decoded = Vec::new();
        entry.read_to_end(&mut decoded)?;
        assert_eq!(decoded, bytes);
    }
    Ok(())
}

#[test]
fn rejects_unsafe_members_ambiguous_names_and_existing_destinations() {
    let chart = ("Map.osu", b"fixture".as_slice());
    for path in [
        "../x", "dir/../x", "dir\\x", "/x", "NUL.mp3", "C:/x", "MAP.OSU", "empty//x",
    ] {
        assert!(
            write_osz(Cursor::new(Vec::new()), [chart, (path, b"asset")]).is_err(),
            "{path}"
        );
    }
    assert!(write_osz(Cursor::new(Vec::new()), [("audio.ogg", b"song".as_slice())]).is_err());
    let nested = ("map.osu/cover.jpg", b"image".as_slice());
    for order in [[chart, nested], [nested, chart]] {
        assert!(write_osz(Cursor::new(Vec::new()), order).is_err());
    }
    let mut existing = Cursor::new(b"preserve".to_vec());
    assert!(write_osz(&mut existing, [chart]).is_err());
    assert_eq!(existing.into_inner(), b"preserve");
}

#[derive(Default)]
struct FailingOutput {
    data: Cursor<Vec<u8>>,
    fail_flush: bool,
}

impl Seek for FailingOutput {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.data.seek(pos)
    }
}

impl Write for FailingOutput {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        // Fail only after member data was written, while finalizing the directory.
        if !self.fail_flush && bytes.starts_with(b"PK\x01\x02") {
            return Err(io::Error::other("directory write failed"));
        }
        self.data.write(bytes)
    }
    fn flush(&mut self) -> io::Result<()> {
        if self.fail_flush {
            return Err(io::Error::other("flush failed"));
        }
        Ok(())
    }
}

#[test]
fn never_reports_success_when_finalization_fails() {
    for fail_flush in [false, true] {
        let file = FailingOutput {
            fail_flush,
            ..Default::default()
        };
        assert!(write_osz(file, [("a.osu", b"asset".as_slice())]).is_err());
    }
}
