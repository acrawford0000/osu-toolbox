# Retry and Compare design review

**Status** — Three visual alternatives presented. Awaiting the user's choice. No implementation selected.

## What to preserve

The [original retry algorithm](https://github.com/acrawford0000/osu-score-explorer/blob/d4c00c27cd1f25ef6381ce60372a4c1c0f4d4a8c/src/lib/retry.ts) already has a [local query implementation](../packages/score-queries/src/retry.ts). It ranks near misses by the player's recent performance, mod family, repeat attempts, difficulty, misses, precision, combo and potential gain. The current [workspace](../modules/score-explorer/src/workspace.svelte.ts) skips the retry query and displays saved targets alone. Comparison already has a paired query and needs the same pairing in both presentations. The current request hardcodes ten rows.

- Score Explorer keeps its rail, player, mode, selected collection, playback, detailed play dialog and prior-page history. The player's own saved targets should remain available while browsing suggestions.
- Recommendations use full compatible history, deduplicate attempts before paging and preserve the original skill and recency model. Give SS and PP distinct goal criteria. An imperfect full combo may be a good SS target. A full combo alone does not establish an SS. Label projected PP as an estimate, avoid promising unavailable values and check for a later completion.
- Pin the chosen attempt to the right, retain manual pins, and allow completion, undo, inspection and removal. Keep suggestions on the left. Preserve access when a pinned play is temporarily absent or when account aliases change.
- Use the same revision, ruleset and settings for a pair. Retain the [original comparison](https://github.com/acrawford0000/osu-score-explorer/blob/d4c00c27cd1f25ef6381ce60372a4c1c0f4d4a8c/src/lib/comparison.ts) behavior for best plays, ties, missing data, unmatched maps and filters. Keep one compact player card on each side, with a list alternative. Cards are the default.
- Use 20 items initially, with 10, 20, 30, 40 and 50 available on Retry and both Compare presentations. Remove the five-suggestion cap before pagination. Preserve the user's place when switching views and keep Explore's separate page-size preference.

## Layout review

| Alternative | Retry                                                                         | Compare                                                             |
| ----------- | ----------------------------------------------------------------------------- | ------------------------------------------------------------------- |
| A           | Horizontal recommendation cards with current PP, full-combo estimate and gain | Shared map header above both score cards                            |
| B           | Larger covers for recognition                                                 | More cover space per play and fewer comparisons visible             |
| C           | Denser rows with a narrow saved column                                        | One cover, two compact cards, signed player-one minus player-two PP |

The workflow, component and visual reviews favored the horizontal recommendations in A and the compact paired cards in C. This is a recommendation only. The previews use the same fictional plays and Toolbox palette, at 1560 × 970. Their scrolling results show a visible thumb with a persistent pager.

Reuse the shared `AppShell`, `PageHeader`, `Panel`, `MediaCover`, `Badge`, `Button`, `Select`, `Pager`, `Table`, `Dialog` and `StateView`. Keep list and card pages on the same query result. Extend shared layout components for paired cards if needed. Review the selected design in the Toolbox and standalone host at desktop and narrow widths, including long titles, keyboard order, empty states, SS eligibility and stale pins.
