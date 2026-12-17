# Retry and Compare design review

**Approved December 17, 2026.** Use [A for Retry](score-explorer-design/retry-A.png) and [C for Compare](score-explorer-design/compare-C.png). The user asked for the [winning card treatment from B](score-explorer-design/compare-B.png) and left the choice of compact layout to us. Keep C’s single cover and short side-by-side cards. Replace its separate difference column with a positive PP lead on the winning player’s card only. Keep ties, missing PP and unmatched plays neutral.

**Control placement update.** The user moved page size to the bottom beside pagination. Use the shared pager across Score Explorer and keep the separate sizing preferences. In the Compare header, keep Cards and List together immediately to the left of Back to scores. Keep Back to scores last in visual and keyboard order on every subpage. Each Compare card shows the score’s UTC date in the small label at top right. Leave that space empty for unmatched plays. Match Explore’s compact toolbar in both visual and keyboard order. Put Search first, both players next and Mode last. The question mark beside Recommendations opens a guide to PP and SS eligibility, ranking and the difficulty limit.

## What to preserve

The [original retry algorithm](https://github.com/acrawford0000/osu-score-explorer/blob/d4c00c27cd1f25ef6381ce60372a4c1c0f4d4a8c/src/lib/retry.ts) already has a [local query implementation](../packages/score-queries/src/retry.ts). It ranks near misses by the player's recent performance, mod family, repeat attempts, difficulty, misses, precision, combo and potential gain. The [workspace](../modules/score-explorer/src/workspace.svelte.ts) now requests a page of ranked suggestions alongside the saved targets. Both Compare presentations use the same paired query.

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

The workflow, component and visual reviews favored the horizontal recommendations in A and the compact paired cards in C. The chosen variant keeps those structures and moves the PP lead onto the winning card. The previews use the same fictional plays and Toolbox palette, at 1560 × 970. Their scrolling results show a visible thumb with a persistent pager.

Reuse the shared `AppShell`, `PageHeader`, `Panel`, `MediaCover`, `Badge`, `Button`, `Select`, `Pager`, `Table`, `Dialog` and `StateView`. Keep list and card pages on the same query result. Extend shared layout components for paired cards if needed. [Workflow tests](../tests/retry-compare.spec.ts) exercise both the Toolbox and standalone host, including keyboard navigation, goal switching, saved targets, player swaps and paging.

## Ranking and completion

- PP considers near misses with a positive estimated gain for a full combo. A later play earning more than the pinned PP completes that goal.
- SS considers plays with accuracy from 99% up to, but excluding, 100% and at least one known imperfect judgment. This threshold controls suggestions only. A later SS clears the goal. Existing pins without a goal keep their full-combo completion rule.
- When a mod family has too few recent maps to calibrate a difficulty ceiling, rank PP and SS targets by play quality until the history is sufficient. Never invent a ceiling. Manual limits still apply.
- Compute rank and deduplicate once per active query in the worker. Keep the scores there and transfer one page plus saved targets. Changing the selected goal, filters, pins or source data invalidates the ranking.
- Compare rounds each displayed PP value to a tenth before calculating the lead. The badge always agrees with the numbers on screen. The list uses the same rule as the cards.
