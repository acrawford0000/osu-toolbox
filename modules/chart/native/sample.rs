//! Fictional anchor observations from the released src/preview.ts, in minutes from Sep 1.
use chart_data::Snapshot;
const ANCHORS: [&[(i64, u64)]; 3] = [
    &[
        (0, 31),
        (5760, 31),
        (12960, 34),
        (18720, 34),
        (23040, 37),
        (25920, 43),
        (27360, 43),
        (30240, 45),
        (34560, 45),
        (37440, 52),
        (43200, 51),
        (48960, 52),
        (53280, 56),
        (57600, 56),
        (63360, 56),
        (69120, 60),
        (73440, 61),
        (77760, 63),
        (84960, 63),
        (92160, 70),
        (97920, 72),
        (105120, 72),
        (109440, 79),
        (113760, 84),
        (115200, 84),
        (118080, 91),
        (123031, 94),
        (129600, 94),
        (133920, 98),
        (141120, 97),
        (146880, 98),
        (152640, 100),
        (155520, 104),
        (159840, 105),
        (167040, 105),
        (171360, 108),
        (175680, 108),
    ],
    &[
        (0, 54),
        (12960, 55),
        (17280, 55),
        (24480, 55),
        (28800, 54),
        (36000, 54),
        (41760, 57),
        (43200, 62),
        (47520, 63),
        (53280, 63),
        (59040, 62),
        (64800, 62),
        (76320, 63),
        (80640, 67),
        (86400, 69),
        (95040, 68),
        (99360, 71),
        (106560, 71),
        (112320, 71),
        (120240, 72),
        (126000, 73),
        (136800, 75),
        (141120, 74),
        (151200, 78),
        (155520, 78),
        (159840, 80),
        (164160, 85),
        (169920, 85),
        (175680, 86),
    ],
    &[
        (12960, 7),
        (17280, 8),
        (21600, 9),
        (27360, 12),
        (31680, 16),
        (37440, 16),
        (43200, 18),
        (50400, 18),
        (53280, 19),
        (60480, 26),
        (64800, 28),
        (69120, 28),
        (74880, 28),
        (82080, 26),
        (89280, 29),
        (95040, 33),
        (97920, 37),
        (103680, 38),
        (106560, 42),
        (109440, 42),
        (112320, 43),
        (118080, 43),
        (124395, 47),
        (128160, 50),
        (136800, 51),
        (142560, 51),
        (148320, 52),
        (152640, 57),
        (155520, 57),
        (159840, 57),
        (167040, 60),
        (169920, 60),
        (174240, 62),
    ],
];

pub(super) const MODES: [i32; 3] = [0, 1, 3];
pub(super) const DAY: i64 = 86_400_000;
pub(super) const START: i64 = 1_725_148_800_000;
pub(super) const SPAN: i64 = 122 * DAY;
pub(super) fn history(index: usize, mode: i32) -> Vec<Snapshot> {
    let anchors = ANCHORS[index];
    let extra = [182, 96, 121][index] - anchors.len();
    let first = anchors[0].0 * 60_000;
    let factor = if mode == MODES[index] {
        1.0
    } else {
        0.5 + 0.08 * f64::from(mode)
    };
    let fill = (0..extra).map(|i| {
        let time =
            first + ((76 * DAY - first) as f64 * (i as f64 + 0.5) / extra as f64).round() as i64;
        let idx = anchors.partition_point(|(minutes, _)| minutes * 60_000 <= time);
        (time, anchors[idx - 1].1)
    });
    anchors
        .iter()
        .map(|&(minutes, count)| (minutes * 60_000, count))
        .chain(fill)
        .map(|(offset, count)| {
            let x = (count as f64 * factor).round();
            let n = x as u64;
            Snapshot {
                timestamp: START + offset,
                pp_rank: Some((294000.0 / (1.0 + x * 0.13)).round() as u64),
                pp_raw: Some(2050.0 + x * 39.38),
                accuracy: Some(93.0 + x * 0.034),
                level: Some(84.0 + x * 0.14),
                playcount: Some(10100 + n * 212),
                ranked_score: Some(1_000_500_000 + n * 7204804),
                total_score: Some(17_000_000_000 + n * 47082031),
                count_rank_ss: Some(n),
                count_rank_s: Some(n * 5 + 32),
                count_rank_a: Some(n * 3 + 228),
                count300: Some(n * 47892 + 982172),
                count100: Some(n * 5467 + 87380),
                count50: Some(n * 1041 + 14523),
            }
        })
        .collect()
}
