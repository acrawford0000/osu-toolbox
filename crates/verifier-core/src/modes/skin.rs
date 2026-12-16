use super::{Asset, Level, Map, Output};

struct Skin<'a> {
    check: &'static str,
    files: Vec<(String, &'a Asset)>,
}

impl Skin<'_> {
    fn report(&self, out: &mut Output, level: Level, message: impl Into<String>) {
        out.issue(self.check, None, level, None, message);
    }

    fn file(&self, pattern: &str) -> Option<&Asset> {
        self.files
            .iter()
            .find(|(name, _)| matches_stem(name, pattern))
            .map(|(_, a)| *a)
    }

    fn group(&self, out: &mut Output, label: &str, required: &[&str], optional: &[&str]) -> bool {
        let mut missing = Vec::new();
        let mut present = false;
        for (i, &name) in required.iter().chain(optional).enumerate() {
            if let Some(file) = self.file(name) {
                present = true;
                if !file.name.to_ascii_lowercase().ends_with(".png") {
                    self.report(
                        out,
                        Level::Warning,
                        format!(
                            "Use a PNG for {} if the image needs transparency.",
                            file.name
                        ),
                    );
                }
            } else if i < required.len() {
                missing.push(name.trim_end_matches('#').trim_end_matches('-'));
            }
        }
        if present && !missing.is_empty() {
            self.report(
                out,
                Level::Problem,
                format!("{label} skin is missing {}.", missing.join(", ")),
            );
        }
        present
    }

    fn catch(&self, out: &mut Output, sliders: bool, spinners: bool, files: &[Asset]) {
        let mut fruits = vec![
            "fruit-apple",
            "fruit-apple-overlay",
            "fruit-grapes",
            "fruit-grapes-overlay",
            "fruit-orange",
            "fruit-orange-overlay",
            "fruit-pear",
            "fruit-pear-overlay",
        ];
        if spinners {
            fruits.extend(["fruit-bananas", "fruit-bananas-overlay"]);
        }
        if sliders {
            fruits.extend(["fruit-drop", "fruit-drop-overlay"]);
        }
        self.group(out, "Fruit", &fruits, &[]);
        let catcher = [
            "fruit-catcher-fail-#",
            "fruit-catcher-idle-#",
            "fruit-catcher-kiai-#",
        ];
        let skinned = self.group(out, "Catcher", &catcher, &["lighting"]);
        for (name, file) in &self.files {
            let expected = if catcher.iter().any(|s| matches_stem(name, s)) {
                (306, 320)
            } else if matches!(name.as_str(), "fruit-drop" | "fruit-drop-overlay") {
                (82, 103)
            } else if fruits.contains(&name.as_str())
                || matches!(name.as_str(), "fruit-bananas" | "fruit-bananas-overlay")
            {
                (128, 128)
            } else {
                continue;
            };
            let Some(size) = file
                .bytes
                .as_deref()
                .and_then(|data| imagesize::blob_size(data).ok())
            else {
                out.skip(
                    self.check,
                    None,
                    "One or more catch sprite dimensions could not be read.",
                );
                continue;
            };
            if (size.width, size.height) != expected {
                self.report(
                    out,
                    Level::Problem,
                    format!(
                        "{} is {}×{}. The expected size is {}×{}.",
                        file.name, size.width, size.height, expected.0, expected.1
                    ),
                );
            }
        }
        if skinned
            && let Some(ini) = files
                .iter()
                .find(|a| a.name.eq_ignore_ascii_case("skin.ini"))
        {
            let Some(text) = ini
                .bytes
                .as_deref()
                .filter(|b| b.len() as u64 == ini.size)
                .and_then(|b| std::str::from_utf8(b).ok())
            else {
                out.skip(self.check, None, "The skin.ini version could not be read.");
                return;
            };
            let version = text
                .lines()
                .filter_map(|line| line.split_once(':'))
                .find(|(k, _)| k.trim().eq_ignore_ascii_case("Version"))
                .map(|(_, v)| v.trim());
            if !version.is_some_and(|v| {
                v.eq_ignore_ascii_case("latest")
                    || v.parse::<f64>().is_ok_and(|n| n.is_finite() && n >= 2.0)
            }) {
                self.report(
                    out,
                    Level::Problem,
                    "A custom catcher needs skin.ini version 2 or later.",
                );
            }
        }
    }

    fn standard(
        &self,
        out: &mut Output,
        sliders: bool,
        repeats: bool,
        spinners: bool,
        maps: &[&Map],
    ) {
        self.group(
            out,
            "Cursor",
            &["cursor", "cursortrail"],
            &["cursormiddle", "cursor-smoke"],
        );
        self.group(
            out,
            "Hitburst",
            &[
                "hit0-#",
                "hit50-#",
                "hit100-#",
                "hit100k-#",
                "hit300-#",
                "hit300g-#",
                "hit300k-#",
            ],
            &[
                "particle50",
                "particle100",
                "particle300",
                "sliderpoint10",
                "sliderpoint30",
            ],
        );
        self.group(
            out,
            "Circle numbers",
            &[
                "default-0",
                "default-1",
                "default-2",
                "default-3",
                "default-4",
                "default-5",
                "default-6",
                "default-7",
                "default-8",
                "default-9",
            ],
            &[],
        );
        let mut circles = vec![
            "approachcircle",
            "followpoint-#",
            "hitcircle",
            "hitcircleoverlay-#",
        ];
        if repeats {
            circles.push("reversearrow");
        }
        if sliders {
            circles.extend([
                "sliderendcircle",
                "sliderendcircleoverlay-#",
                "sliderstartcircle",
                "sliderstartcircleoverlay-#",
            ]);
        }
        let circles_skinned = self.group(out, "Hit circle", &circles, &["hitcircleselect"]);
        let tracks_skinned = sliders
            && self.group(
                out,
                "Slider track",
                &["sliderb#", "sliderfollowcircle-#", "sliderscorepoint"],
                &["sliderb-nd", "sliderb-spec"],
            );
        if circles_skinned || tracks_skinned {
            for m in maps {
                if let Some(border) = colour(m.get("SliderBorder")) {
                    if let Some(track) = colour(m.get("SliderTrackOverride"))
                        && border
                            .into_iter()
                            .zip(track)
                            .map(|(a, b)| (a - b).powi(2))
                            .sum::<f64>()
                            < 900.0
                    {
                        out.issue(
                            self.check,
                            None,
                            Level::Problem,
                            None,
                            format!(
                                "Choose more distinct slider border and track colours in {}.",
                                m.get("Version")
                            ),
                        );
                    }
                } else {
                    out.issue(
                        self.check,
                        None,
                        Level::Problem,
                        None,
                        format!(
                            "Define SliderBorder under [Colours] for the custom skin in {}.",
                            m.get("Version")
                        ),
                    );
                }
            }
        }
        for (a, b) in [
            ("hit100-#", "hit100k-#"),
            ("hit300-#", "hit300g-#"),
            ("hit300-#", "hit300k-#"),
        ] {
            let (Some(a), Some(b)) = (self.file(a), self.file(b)) else {
                continue;
            };
            if a.size != b.size {
                continue;
            }
            let identical = if let (Some(x), Some(y)) = (&a.hash, &b.hash) {
                x == y
            } else if let (Some(x), Some(y)) = (&a.bytes, &b.bytes)
                && x.len() as u64 == a.size
                && y.len() as u64 == b.size
            {
                x == y
            } else {
                out.skip(
                    self.check,
                    None,
                    "Hitburst contents were unavailable for comparison.",
                );
                continue;
            };
            if identical {
                self.report(
                    out,
                    Level::Problem,
                    format!(
                        "{} and {} are identical. Use distinct hitbursts.",
                        a.name, b.name
                    ),
                );
            }
        }
        if !spinners {
            return;
        }
        let old = ["spinner-background", "spinner-circle", "spinner-metre"];
        let new = [
            "spinner-bottom",
            "spinner-glow",
            "spinner-middle",
            "spinner-middle2",
            "spinner-top",
        ];
        let has = |s: &str| {
            self.file(s)
                .is_some_and(|a| a.name.to_ascii_lowercase().ends_with(".png"))
        };
        if has("spinner-osu") {
            self.report(
                out,
                Level::Warning,
                "spinner-osu.png only appears on old skins.",
            );
        }
        let exclusive = match (old.iter().any(|s| has(s)), new.iter().any(|s| has(s))) {
            (true, true) => {
                self.report(
                    out,
                    Level::Problem,
                    "The skin mixes old and new spinner styles. The old style takes precedence.",
                );
                return;
            }
            (true, false) => old.as_slice(),
            (false, true) => {
                self.report(
                    out,
                    Level::Warning,
                    "The new spinner style depends on the player's preferred skin.",
                );
                new.as_slice()
            }
            _ => return,
        };
        let mut required = exclusive.to_vec();
        required.extend(["spinner-approachcircle", "spinner-clear", "spinner-spin"]);
        self.group(out, "Spinner", &required, &[]);
    }
}

fn colour(raw: &str) -> Option<[f64; 3]> {
    let mut channels = raw
        .split(',')
        .map(|s| s.trim().parse::<u8>().ok().map(f64::from));
    Some([channels.next()??, channels.next()??, channels.next()??])
}

// '#' represents an optional numerical animation frame with the preceding
// hyphen, when specified. A plain filename such as default-0 stays literal.
fn matches_stem(name: &str, pattern: &str) -> bool {
    let Some(prefix) = pattern.strip_suffix('#') else {
        return name == pattern;
    };
    name == prefix.trim_end_matches('-')
        || name
            .strip_prefix(prefix)
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|v| v.is_ascii_digit()))
}

pub(super) fn run(mode: u8, maps: &[&Map], has_standard: bool, files: &[Asset], out: &mut Output) {
    let check = [
        "CheckSkinningStandard",
        "CheckSkinningTaiko",
        "CheckSkinningCatch",
        "CheckSkinningMania",
    ][usize::from(mode)];
    let skin = Skin {
        check,
        files: files
            .iter()
            .map(|f| {
                let file = f.name.rsplit(['/', '\\']).next().unwrap_or(&f.name);
                (
                    file.rsplit_once('.')
                        .map_or(file, |(stem, _)| stem)
                        .to_ascii_lowercase(),
                    f,
                )
            })
            .collect(),
    };
    out.ran(check, None);
    let any = |f: fn(&super::Object) -> bool| maps.iter().any(|m| m.objects.iter().any(f));
    let sliders = any(|o| o.kind & 2 != 0);
    let spinners = any(|o| o.kind & 8 != 0);
    match mode {
        0 => skin.standard(out, sliders, any(|o| o.repeats > 1), spinners, maps),
        1 => {
            let mut objects = vec![
                "taikobigcircle",
                "taikobigcircleoverlay-#",
                "taikohitcircle",
                "taikohitcircleoverlay-#",
            ];
            if sliders {
                objects.extend(["taiko-roll-middle", "taiko-roll-end"]);
                if !has_standard {
                    objects.push("sliderscorepoint");
                }
            }
            if spinners {
                objects.push("spinner-warning");
            }
            skin.group(out, "Hit object", &objects, &[]);
            skin.group(
                out,
                "Hitburst",
                &[
                    "taiko-hit0-#",
                    "taiko-hit100-#",
                    "taiko-hit100k-#",
                    "taiko-hit300-#",
                    "taiko-hit300k-#",
                ],
                &[],
            );
            skin.group(
                out,
                "Pippidon",
                &[
                    "pippidonclear#",
                    "pippidonfail#",
                    "pippidonidle#",
                    "pippidonkiai#",
                ],
                &["taiko-flower-group-#"],
            );
        }
        2 => skin.catch(out, sliders, spinners, files),
        3 => {
            skin.group(
                out,
                "Hitburst",
                &[
                    "mania-hit0-#",
                    "mania-hit50-#",
                    "mania-hit100-#",
                    "mania-hit200-#",
                    "mania-hit300-#",
                    "mania-hit300g-#",
                ],
                &[],
            );
            skin.group(out, "Combo burst", &[], &["comboburst-mania-#"]);
        }
        _ => {}
    }
}
