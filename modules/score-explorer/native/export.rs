//! Score Explorer's filtered CSV and current-page table, matching score-queries.
#[cfg(test)]
use super::sample;
use super::{History, Play, Query};
use crate::destination::Guard;
use score_engine::Client;
use std::{
    fmt::Write as _,
    io::{ErrorKind, Write as _},
    path::{Path, PathBuf},
    sync::Arc,
};

const LIMIT: usize = 32 << 20;
const INVALID: &str = "Choose a new filename ending in .csv.";
const FAILED: &str = "Could not save scores. Choose a writable folder and retry.";
const EXISTS: &str = "That file already exists. Choose a new CSV filename.";
const EMPTY: &str = "No matching plays.";
const HEADER: &str = "\u{feff}Player,Player ID,Source,Mode,Artist,Title,Difficulty,Mapper,Map hash,Mods,Mod settings,Gameplay,Stars,Accuracy %,Misses,Combo,FC,PP,PP if FC,Estimated FC PP gain per play,Played UTC,Score ID\r\n";

pub(super) enum Target {
    File(PathBuf),
    Clipboard,
}

pub(super) fn output(
    query: &Query,
    target: Target,
    history: &History,
    players: &[String],
) -> Result<String, &'static str> {
    let fixture;
    let plays = if query.imported {
        history
    } else {
        fixture = super::preview().map_err(|_| "Sample scores unavailable.")?;
        &fixture
    };
    let rows = query.all(plays, players);
    if rows.is_empty() {
        return Err(EMPTY);
    }
    match target {
        Target::File(path) => {
            let data = csv(&rows)?;
            save(path, data.as_bytes())?;
            Ok(format!("{} scores exported.", rows.len()))
        }
        Target::Clipboard => {
            let page = current_page(&rows, query)?;
            arboard::Clipboard::new()
                .and_then(|mut c| c.set_text(table(page)))
                .map_err(|_| "Clipboard unavailable. Try exporting a CSV.")?;
            Ok("Page copied.".into())
        }
    }
}

fn current_page<'a, 'p>(
    rows: &'a [&'p Arc<Play>],
    query: &Query,
) -> Result<&'a [&'p Arc<Play>], &'static str> {
    let start = query.page.max(0) as usize * query.size;
    rows.get(start..rows.len().min(start + query.size))
        .filter(|p| !p.is_empty())
        .ok_or(EMPTY)
}

fn cell(out: &mut String, value: &str) {
    out.push('"');
    // Spreadsheets may ignore whitespace and controls before a formula.
    if value
        .trim_start_matches(|c: char| c.is_whitespace() || c.is_control() || c == '\u{feff}')
        .starts_with(['=', '+', '-', '@'])
    {
        out.push('\'');
    }
    for c in value.chars() {
        if c == '"' {
            out.push('"');
        }
        out.push(c);
    }
    out.push('"');
}

fn csv(rows: &[&Arc<Play>]) -> Result<String, &'static str> {
    if rows.is_empty() {
        return Err(EMPTY);
    }
    let mut out = String::from(HEADER);
    for p in rows {
        let sources = p
            .sources
            .iter()
            .map(|client| match client {
                Client::Stable => "stable",
                Client::Lazer => "lazer",
            })
            .collect::<Vec<_>>()
            .join(" + ");
        let artist = p
            .artist_romanized
            .as_deref()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or(&p.artist);
        let title = p
            .title_romanized
            .as_deref()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or(&p.title);
        let gain = p
            .fc_pp
            .zip(p.pp)
            .map(|(fc, pp)| format!("{:.2}", fc - pp))
            .unwrap_or_default();
        let mode = if p.mode == 0 { "standard" } else { p.mode() };
        let gameplay = if p.gameplay_lazer { "lazer" } else { "legacy" };
        let number = |v: Option<f64>| v.map(|n| n.to_string()).unwrap_or_default();
        let fields: [&str; 22] = [
            &p.player,
            &p.player_id.map(|id| id.to_string()).unwrap_or_default(),
            &sources,
            mode,
            artist,
            title,
            &p.difficulty,
            &p.mapper,
            &p.map_hash,
            &p.mods(),
            &p.mods_json,
            gameplay,
            &number(p.stars),
            &number(p.accuracy),
            &p.misses.to_string(),
            &p.combo.to_string(),
            if p.fc { "true" } else { "false" },
            &number(p.pp),
            &number(p.fc_pp),
            &gain,
            &p.date,
            &p.id,
        ];
        for (index, value) in fields.into_iter().enumerate() {
            if value.contains('\0') {
                return Err("A score contains invalid text. Narrow the selection and retry.");
            }
            if index > 0 {
                out.push(',');
            }
            cell(&mut out, value);
            if out.len() + 2 > LIMIT {
                return Err("CSV exceeds 32 MiB. Narrow your filters and retry.");
            }
        }
        out.push_str("\r\n");
    }
    Ok(out)
}

fn destination(mut path: PathBuf) -> Result<PathBuf, &'static str> {
    if path.extension().is_none() {
        path.set_extension("csv");
    }
    if !path.is_absolute()
        || !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("csv"))
        || path
            .file_name()
            .is_none_or(|n| n.as_encoded_bytes().contains(&b':'))
    {
        return Err(INVALID);
    }
    Ok(path)
}

fn save(path: PathBuf, data: &[u8]) -> Result<(), &'static str> {
    let path = destination(path)?;
    let dir = path.parent().ok_or(INVALID)?;
    let guard = Guard::new(dir)?;
    let mut temp = tempfile::NamedTempFile::new_in(dir).map_err(|_| FAILED)?;
    temp.write_all(data)
        .and_then(|()| temp.as_file().sync_all())
        .map_err(|_| FAILED)?;
    guard.check(dir)?;
    publish(temp, &path)
}

fn publish(temp: tempfile::NamedTempFile, path: &Path) -> Result<(), &'static str> {
    temp.persist_noclobber(path)
        .map(|_| ())
        .map_err(|e| match e.error.kind() {
            ErrorKind::AlreadyExists => EXISTS,
            _ => FAILED,
        })
}

fn table(rows: &[&Arc<Play>]) -> String {
    let mut lines = vec![["Song", "Mods", "PP", "Accuracy", "Misses", "Combo"].map(String::from)];
    for p in rows {
        let text = if p.title == "Unmatched beatmap" {
            &p.map_hash
        } else {
            &p.title
        };
        let clean = text
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .replace('`', "'");
        let song = if clean.chars().count() > 60 {
            format!("{}…", clean.chars().take(59).collect::<String>())
        } else {
            clean
        };
        lines.push([
            song,
            p.mods(),
            p.pp.map_or_else(|| "—".into(), |v| format!("{v:.1}")),
            p.accuracy
                .map_or_else(|| "—".into(), |v| format!("{v:.2}%")),
            p.misses.to_string(),
            format!("{}×", p.combo),
        ]);
    }
    let widths: [usize; 6] = std::array::from_fn(|i| {
        lines
            .iter()
            .map(|row| row[i].chars().count())
            .max()
            .unwrap_or_default()
    });
    let mut out = String::from("```\nScore Explorer\n");
    for (i, line) in lines.iter().enumerate() {
        for (j, value) in line.iter().enumerate() {
            if j > 0 {
                out.push_str(" | ");
            }
            let width = if j == 5 { 0 } else { widths[j] };
            let _ = write!(out, "{value:width$}");
        }
        out.push('\n');
        if i == 0 {
            out.push_str(&widths.map(|w| "-".repeat(w)).join("-+-"));
            out.push('\n');
        }
    }
    out.push_str("```");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    type Test = Result<(), Box<dyn std::error::Error>>;

    fn query() -> Query {
        Query {
            filters: Default::default(),
            reports: Default::default(),
            query: String::new(),
            mode: 0,
            source: 0,
            sample_player: None,
            client: 0,
            outcome: 0,
            order: 1,
            reverse: false,
            page: 1,
            size: 12,
            imported: false,
        }
    }

    fn ids(data: &str) -> Vec<&str> {
        data.split_terminator("\r\n")
            .skip(1)
            .filter_map(|row| row.rsplit_once(',').map(|(_, id)| id.trim_matches('"')))
            .collect()
    }

    #[test]
    fn csv_preserves_score_ids_from_every_page_in_result_order() -> Test {
        let scores = sample()?;
        let mut q = query();
        let second = q.run(&scores, &[]);
        assert_eq!((second.pages, second.rows.len()), (2, 4));
        let data = csv(&q.all(&scores, &[]))?;
        let all = q.all(&scores, &[]);
        let page = current_page(&all, &q)?;
        assert_eq!(page.len(), 4);
        assert_eq!(page[0].id, "sample-12");
        assert_eq!(table(page).lines().count(), 9);
        assert!(data.starts_with(HEADER));
        assert!(data.contains("\"Hoshi no Nami\""));
        assert_eq!(
            ids(&data),
            (0..16).map(|i| format!("sample-{i}")).collect::<Vec<_>>()
        );
        q.reverse = true;
        assert_eq!(
            ids(&csv(&q.all(&scores, &[]))?),
            (0..16)
                .rev()
                .map(|i| format!("sample-{i}"))
                .collect::<Vec<_>>()
        );
        Ok(())
    }

    #[test]
    fn date_filters_match_display_and_csv_across_pages() -> Test {
        let scores = sample()?;
        let mut q = query();
        q.size = 1;
        let mut fields = vec![slint::SharedString::default(); 11];
        fields[8] = "2026-06-21".into();
        fields[9] = "2026-06-27".into();
        q.filters =
            super::super::searches::Filters::read(slint::ModelRc::from(fields.as_slice()), 0)?;
        let second = q.run(&scores, &[]);
        assert_eq!((second.total, second.pages), (2, 2));
        assert_eq!(second.rows[0].0.id, "sample-1");
        assert_eq!(ids(&csv(&q.all(&scores, &[]))?), ["sample-0", "sample-1"]);
        Ok(())
    }

    #[test]
    fn player_client_ruleset_and_outcome_constrain_export_even_off_page() -> Test {
        let scores = sample()?;
        let mut q = query();
        q.imported = true;
        q.source = 1;
        q.client = 2;
        q.mode = 1;
        q.outcome = 1;
        q.size = 1;
        let players = ["Rin".to_string(), "Noa".to_string()];
        let rows = q.all(&scores, &players);
        assert_eq!(ids(&csv(&rows)?), ["sample-0", "sample-9"]);
        assert_eq!(q.run(&scores, &players).rows[0].0.id, "sample-9");
        q.query = "hoshi hd".into();
        assert_eq!(ids(&csv(&q.all(&scores, &players))?), ["sample-0"]);
        for source in [2, 3] {
            q.source = source;
            assert_eq!(csv(&q.all(&scores, &players)), Err(EMPTY));
        }
        Ok(())
    }

    #[test]
    fn escapes_metadata_and_keeps_missing_metrics_blank() -> Test {
        let mut play = serde_json::from_str::<Vec<Play>>(include_str!("sample.json"))?.remove(3);
        play.player = " \t=1,\"text\"\nline".into();
        play.player_id = Some(42);
        play.mods_json = r#"[{"acronym":"HD"}]"#.into();
        let row = Arc::new(play);
        let data = csv(&[&row])?;
        assert!(data.contains("\"' \t=1,\"\"text\"\"\nline\",\"42\""));
        assert!(data.contains("\"[{\"\"acronym\"\":\"\"HD\"\"}]\""));
        assert!(data.contains("\"false\",\"\",\"\",\"\","));
        let mut dangerous = String::new();
        for name in ["-1", "@call", "+2", "\u{feff}=3"] {
            cell(&mut dangerous, name);
        }
        assert_eq!(dangerous.matches("\"'").count(), 4);
        Ok(())
    }

    #[test]
    fn publishes_new_csv_only_and_preserves_existing_bytes() -> Test {
        let root = tempfile::tempdir()?;
        let path = destination(root.path().join("scores"))?;
        assert!(path.ends_with("scores.csv"));
        assert_eq!(destination(root.path().join("scores.txt")), Err(INVALID));
        assert_eq!(
            destination(root.path().join("file:stream.csv")),
            Err(INVALID)
        );
        let mut first = tempfile::NamedTempFile::new_in(root.path())?;
        std::io::Write::write_all(&mut first, b"first")?;
        publish(first, &path)?;
        let second = tempfile::NamedTempFile::new_in(root.path())?;
        assert!(publish(second, &path).is_err());
        assert_eq!(std::fs::read(&path)?, b"first");
        Ok(())
    }
}
