//! Statistics on bounded, window-local projections.
use std::collections::BTreeMap;

pub(super) const SKILLS: [&str; 7] = [
    "Jumps",
    "Precision",
    "Reading",
    "Stamina",
    "Streams",
    "Tech",
    "Untagged",
];

#[derive(Default)]
pub(super) struct Play {
    pub recording: Option<super::recordings::Recording>,
    pub player: String,
    pub title: String,
    pub hash: String,
    pub day: String,
    pub mode: u8,
    pub lazer: bool,
    pub mods: String,
    pub stars: Option<f64>,
    pub accuracy: Option<f64>,
    pub misses: u32,
    pub total: u32,
    pub pp: Option<f64>,
    pub tags: Vec<usize>,
    pub community: bool,
    pub jumps: Vec<Jump>,
}

#[derive(Clone, Copy)]
pub(super) struct Jump {
    pub at: f64,
    pub error: f64,
    pub side: f64,
    pub timing: f64,
}

impl Play {
    pub fn bias(&self) -> Option<f64> {
        median(
            self.jumps
                .iter()
                .filter(|j| j.timing.abs() <= 16.)
                .map(|j| j.error),
        )
    }
    pub fn tagged(&self, index: usize) -> bool {
        self.tags.contains(&index) || (index == 6 && self.tags.is_empty())
    }
}

pub(super) fn median(values: impl Iterator<Item = f64>) -> Option<f64> {
    let mut v: Vec<_> = values.filter(|x| x.is_finite()).collect();
    v.sort_unstable_by(f64::total_cmp);
    let mid = v.len() / 2;
    Some((*v.get(mid)? + v[(v.len() - 1) / 2]) / 2.)
}

pub(super) fn revisions(plays: &[&Play], f: impl Fn(&Play) -> Option<f64>) -> Vec<f64> {
    let mut maps = BTreeMap::<_, Vec<f64>>::new();
    for p in plays {
        if let Some(v) = f(p) {
            maps.entry(&p.hash).or_default().push(v);
        }
    }
    maps.into_values()
        .filter_map(|v| median(v.into_iter()))
        .collect()
}

pub(super) fn sample(mut plays: Vec<&Play>, kind: i32) -> Vec<&Play> {
    plays.sort_by(|a, b| b.day.cmp(&a.day));
    if kind == 1 {
        plays.retain(|p| p.pp.is_some());
        plays.sort_by(|a, b| b.pp.partial_cmp(&a.pp).unwrap_or(std::cmp::Ordering::Equal));
        let mut seen = std::collections::HashSet::new();
        plays.retain(|p| seen.insert(&p.hash));
    }
    if kind != 2 {
        plays.truncate(200);
    }
    plays
}

pub(super) fn number(value: Option<f64>, suffix: &str) -> String {
    value.map_or_else(|| "—".into(), |v| format!("{v:.2}{suffix}"))
}

fn band(p: &Play) -> Option<(i32, bool, &str)> {
    Some(((p.stars? * 2.).floor() as i32, p.lazer, &p.mods))
}

pub(super) struct Skill {
    pub label: String,
    pub finding: &'static str,
    pub accuracy: String,
    pub misses: String,
    pub gap: String,
    pub coverage: String,
    pub advice: &'static str,
    pub count: usize,
}

pub(super) fn skills(plays: &[&Play]) -> Vec<Skill> {
    let mut bands = BTreeMap::<_, Vec<&Play>>::new();
    for p in plays {
        if let Some(key) = band(p) {
            bands.entry(key).or_default().push(p);
        }
    }
    let baselines: BTreeMap<_, _> = bands
        .into_iter()
        .filter_map(|(k, rows)| {
            let values = revisions(&rows, |p| p.accuracy);
            (values.len() >= 6)
                .then(|| median(values.into_iter()).map(|v| (k, v)))
                .flatten()
        })
        .collect();
    SKILLS.iter().enumerate().map(|(i,name)|{
        let rows: Vec<_> = plays.iter().copied().filter(|p|p.tagged(i)).collect();
        let maps = revisions(&rows, |_|Some(1.)).len();
        let community = revisions(&rows, |p|p.community.then_some(1.)).len();
        let gaps = revisions(&rows, |p|Some(p.accuracy? - baselines.get(&band(p)?)?));
        let gap = median(gaps.iter().copied());
        let finding = match gap {
            _ if gaps.len()<5 || i==6 => "Sparse",
            Some(g) if g.abs()>=0.5 && gaps.iter().filter(|x|**x*g>0.).count()*100 >= 65*gaps.len() => if g>0. {"Strength"} else {"Practice"},
            _ => "Mixed",
        };
        let advice = match finding {
            "Strength" => "Try another difficulty with this pattern and check whether the advantage holds.",
            "Practice" => "Try a lower difficulty with this pattern, then revisit the plays below at the same rate.",
            "Mixed" => "Results vary across maps. Compare similar difficulties with the same mods.",
            _ if i==6 => "These plays have no skill tag. They still count toward your saved plays.",
            _ => "A finding needs five matched revisions and at least six revisions in each comparison band.",
        };
        let accuracy = number(median(revisions(&rows,|p|p.accuracy).into_iter()),"%");
        let misses = number(median(revisions(&rows,|p|(p.total>0).then(||1000.*f64::from(p.misses)/f64::from(p.total))).into_iter()),"");
        let confidence = if gaps.len()<5 {"Sparse"} else if gaps.len()>=12 && community>=6 {"Moderate"} else {"Low"};
        let estimated = if i==6 {0} else {maps-community};
        let coverage = format!("{} plays on {maps} exact maps · {community} community · {estimated} estimated · {} matched maps · {confidence} confidence",rows.len(),gaps.len());
        Skill{
            label:format!("{name} · {} / {maps}",rows.len()),
            finding,accuracy,misses,
            gap:gap.map_or_else(||"—".to_string(),|g|format!("{g:+.2}")),
            coverage,advice,count:rows.len()
        }
    }).collect()
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Period {
    pub player: String,
    pub sample: bool,
    pub observed: bool,
    pub client: bool,
    pub setup: String,
    pub area: [f64; 5],
    pub start: String,
    pub end: String,
}
impl Period {
    pub fn contains(&self, p: &Play) -> bool {
        self.client == p.lazer && self.start <= p.day && (self.end.is_empty() || p.day < self.end)
    }
    pub fn compatible(&self, b: &Self) -> bool {
        self.observed == b.observed
            && self.setup == b.setup
            && self.client == b.client
            && self.area[2..] == b.area[2..]
            && (self.area[0] / self.area[1] / (b.area[0] / b.area[1]) - 1.).abs() < 0.005
    }
    pub fn label(&self) -> String {
        format!(
            "{} · {} · {} × {} · {} – {}",
            self.setup,
            if self.client { "lazer" } else { "stable" },
            self.area[0],
            self.area[1],
            self.start,
            if self.end.is_empty() {
                "active"
            } else {
                &self.end
            }
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn utc_periods_are_half_open_and_client_specific() {
        let period = Period {
            player: "sample".into(),
            sample: true,
            observed: false,
            client: false,
            setup: "test".into(),
            area: [100., 50., 50., 20., 0.],
            start: "2026-05-01".into(),
            end: "2026-05-10".into(),
        };
        let mut play = Play {
            day: "2026-05-01T00:00:00Z".into(),
            ..Play::default()
        };
        assert!(period.contains(&play));
        play.lazer = true;
        assert!(!period.contains(&play));
        play.lazer = false;
        play.day = "2026-05-10T00:00:00Z".into();
        assert!(!period.contains(&play));
        let mut b = Period {
            player: "sample".into(),
            sample: true,
            observed: false,
            client: false,
            setup: "test".into(),
            area: [120., 60., 50., 20., 0.],
            start: "2026-05-10".into(),
            end: String::new(),
        };
        assert!(period.compatible(&b));
        b.area[1] = 61.;
        assert!(!period.compatible(&b));
    }
    #[test]
    fn incomplete_bands_do_not_claim_a_strength() {
        let plays: Vec<_> = (0..5)
            .map(|i| Play {
                tags: vec![0],
                hash: i.to_string(),
                accuracy: Some(98.),
                stars: Some(5.2),
                ..Play::default()
            })
            .collect();
        let rows: Vec<_> = plays.iter().collect();
        let results = skills(&rows);
        assert_eq!(results[0].finding, "Sparse");
        assert!(results[0].coverage.contains("0 matched maps"));
    }
    #[test]
    fn repeated_revisions_have_one_vote() {
        let plays: Vec<_> = (0..8)
            .map(|i| Play {
                hash: (i % 6).to_string(),
                pp: Some(i as f64),
                accuracy: Some(i as f64),
                ..Play::default()
            })
            .collect();
        let rows: Vec<_> = plays.iter().collect();
        assert_eq!(revisions(&rows, |p| p.accuracy), [3., 4., 2., 3., 4., 5.]);
        let best = sample(rows, 1);
        assert_eq!(best.len(), 6);
        assert_eq!(best[0].pp, Some(7.));
    }
    #[test]
    fn exclude_late_bias() {
        let mut p = Play::default();
        let jump = Jump {
            at: 0.,
            error: -0.25,
            side: 0.,
            timing: 16.,
        };
        p.jumps = vec![
            jump,
            Jump {
                timing: 17.,
                error: 0.8,
                ..jump
            },
        ];
        assert_eq!(p.bias(), Some(-0.25));
        assert_eq!(median(std::iter::empty()), None);
    }
}
