//! Stable resolves skin overrides by file name and playfield context.
//! Check whole names so unrelated artwork such as "scoreboard.png" is not hidden.
use super::{Assets, Map, split_extension};
use regex::RegexSet;
use std::{collections::BTreeSet, sync::LazyLock};

pub(super) enum Use {
    Stable,
    Lazer,
    Unused,
}

#[derive(Default)]
pub(super) struct Skin {
    modes: [bool; 4],
    slider: [bool; 4],
    spinner: [bool; 4],
    reverse: bool,
    countdown: bool,
    breaks: bool,
    files: BTreeSet<String>,
}

impl Skin {
    pub(super) fn for_set(maps: &[Map], assets: &Assets<'_>) -> Self {
        let mut skin = Self::default();
        for m in maps {
            let mode = usize::from(m.mode);
            if mode > 3 {
                continue;
            }
            skin.modes[mode] = true;
            skin.countdown |= m.get("Countdown").parse::<u8>().is_ok_and(|n| n > 0);
            skin.breaks |= !m.breaks.is_empty();
            for obj in &m.objects {
                skin.slider[mode] |= obj.kind & 2 != 0;
                skin.spinner[mode] |= obj.kind & 8 != 0;
                skin.reverse |= obj.repeats > 1;
            }
        }
        for name in assets.by_name.keys() {
            let (stem, ext) = split_extension(name.rsplit('/').next().unwrap_or(name));
            if ext == "png" {
                skin.files.insert(stem.trim_end_matches("@2x").to_owned());
            }
        }
        skin
    }

    pub(super) fn classify(&self, stem: &str, ext: &str) -> Use {
        let [standard, taiko, catch, mania] = self.modes;
        if matches!(ext, "ogg" | "wav" | "mp3") {
            return match stem {
                "applause" | "failsound" | "combobreak" | "pause-loop" | "comboburst" => {
                    Use::Stable
                }
                "sectionpass" | "sectionfail" if self.breaks => Use::Stable,
                "count" | "count1s" | "count2s" | "count3s" | "gos" | "readys"
                    if self.countdown =>
                {
                    Use::Stable
                }
                "spinnerbonus" | "spinnerspin" if self.spinner[0] => Use::Stable,
                "spinnerbonus-max" if self.spinner[0] => Use::Lazer,
                "fountain-shoot" | "rank-up" | "rank-down" | "applause-a" | "applause-b"
                | "applause-c" | "applause-d" | "applause-s" => Use::Lazer,
                _ if stem.strip_prefix("comboburst-").is_some_and(digits) => Use::Stable,
                _ => Use::Unused,
            };
        }
        if ext == "jpg" && matches!(stem, "pause-overlay" | "fail-background") {
            return Use::Stable;
        }
        if ext != "png" {
            return Use::Unused;
        }
        let stem = stem.trim_end_matches("@2x");
        let frame = stem
            .rsplit_once('-')
            .filter(|(_, tail)| digits(tail))
            .map_or(stem, |(base, _)| base);
        if stem == "score-pp" || (standard && matches!(frame, "sliderendmiss" | "slidertickmiss")) {
            return Use::Lazer;
        }
        if matches!(stem, "particle50" | "particle100" | "particle300")
            && self.files.contains(&stem.replace("particle", "hit"))
        {
            return Use::Stable;
        }
        // Each expression pairs with a condition. The regexes are constant and
        // compiled once, never constructed from map content.
        static NAMES: LazyLock<RegexSet> = LazyLock::new(|| {
            RegexSet::new([
            r"^(?:cursor(?:middle|trail|-smoke)?|pause-(?:back|continue|overlay|replay|retry)|fail-background|menu-button-background|multi-skipped|selection-tab|star2|play-(?:skip(?:-\d+)?|unranked)|scorebar-(?:bg|colour(?:-\d+)?)|score(?:entry)?-(?:\d|comma|dot|percent|x)|ranking-(?:[abcd]|[sx]h?)-small|selection-mod-(?:autoplay|cinema|doubletime|easy|flashlight|halftime|hardrock|hidden|nightcore|nofail|perfect|scorev2|suddendeath))$",
            r"^(?:default-\d|hitcircle(?:select|overlay(?:-\d+)?)?|(?:hit(?:0|50|100k?|300[gk]?)|followpoint|comboburst)(?:-\d+)?|selection-mod-(?:relax2|spunout|target))$",
            r"^(?:approachcircle|taiko-slider|taiko-flower-group(?:-\d+)?|taiko(?:big|hit)circle(?:overlay(?:-\d+)?)?|taiko-hit(?:0|100k?|300k?)(?:-\d+)?|pippidon(?:clear|fail|idle|kiai)\d*)$",
            r"^(?:inputoverlay-(?:background|key)|comboburst-fruits(?:-\d+)?|fruit-(?:(?:apple|pear|grapes|orange)(?:-overlay)?(?:-0)?|(?:ryuuta|catcher-(?:fail|idle|kiai))(?:-\d+)?))$",
            r"^(?:mania-(?:stage-(?:left|right)|hit(?:0|50|100|200|300g?)(?:-\d+)?)|comboburst-mania(?:-\d+)?|selection-mod-(?:fadein|key(?:[1-9]|coop)|random))$",
            r"^(?:scorebar-(?:ki(?:danger2?)?|marker)|selection-mod-relax|lighting)$",
            r"^(?:count[123]|ready|go)$",
            r"^section-(?:pass|fail)$",
            r"^reversearrow$",
            r"^slider(?:b(?:\d+|-nd|-spec)?|(?:end|start)circle(?:overlay(?:-\d+)?)?|followcircle(?:-\d+)?|point(?:10|30)|scorepoint)$",
            r"^(?:taiko-roll-(?:middle|end)|sliderscorepoint)$",
            r"^fruit-drop(?:-overlay)?$",
            r"^spinner-(?:approachcircle|background|bottom|circle|clear|glow|metre|middle2?|osu|rpm|spin|top)$",
            r"^spinner-warning$",
            r"^fruit-bananas(?:-overlay)?$",
        ]).expect("fixed skin filename patterns")
        });
        let conditions = [
            true,
            standard,
            standard || taiko,
            standard || catch,
            standard || mania,
            standard || taiko || catch,
            self.countdown,
            self.breaks,
            self.reverse,
            self.slider[0],
            self.slider[0] || self.slider[1],
            self.slider[0] || self.slider[2],
            self.spinner[0],
            self.spinner[0] || self.spinner[1],
            self.spinner[0] || self.spinner[2],
        ];
        if NAMES
            .matches(stem)
            .into_iter()
            .any(|i| conditions.get(i) == Some(&true))
        {
            Use::Stable
        } else {
            Use::Unused
        }
    }
}

fn digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}
