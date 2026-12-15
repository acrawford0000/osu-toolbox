# Score Explorer design review

**Updated December 15, 2026.** The user replaced the right-hand inspector with the original Tauri-style popup for both Cards and Table. Use a stable grid with 36 plays by default, a saved page-size selector, and the shared sidebar player with floating controls. The user also confirmed playback across Toolbox apps. This supersedes the inline placement and page counts in the initial design.

**Initial choice.** The user chose [B](score-explorer-design/B.png) as the default, [A](score-explorer-design/A.png) when the inspector is closed, and [C](score-explorer-design/C.png) for table view in both hosts. Keep the same selection and search while switching. Use shared shadcn-svelte components and one optional osu! API credential across Toolbox programs.

## Task

Nori opens a mixed stable and lazer history, selects osu!standard and **1× miss chokes**, then sorts by highest PP. The first result is Afterglow on Beyond with HD. Compare it with the previous attempt on the same difficulty and settings. Export the local replay or pin this play for another try without losing the search.

The fictional selection has 308.4 PP, 98.61% accuracy, one miss and 832× combo. The earlier attempt has 287.2 PP, 97.90%, three misses and 701×. The 21.2 PP improvement and the possible 41.6 PP gain from a full combo answer different questions. Keep those values separate. Show the earlier attempt even though it has three misses and falls outside the search. Never infer that a missing replay means the score is absent.

## Two review passes

1. Before seeing a screenshot, the workflow reviewer prioritized comparing the selected attempt without losing context. The component reviewer proposed a dense table with either an inline comparison or a persistent panel. The original developers highlighted rapid browsing, exact revision matching, linked identities and responsiveness on large histories.
2. The [original Tauri project's published screenshot](https://github.com/acrawford0000/osu-score-explorer/blob/d4c00c27cd1f25ef6381ce60372a4c1c0f4d4a8c/docs/images/ss-chokes.png) shows version 0.11.0. The [backend reference](score-explorer-backend.md) is 0.12.1. The image makes three shortcuts clear. Players recognize songs from artwork, diagnose a close play from the hit counts and get a replay directly from the result. Preserve all three. Also retain Library and Discover grouping, persistent audio, active filters, calculator state, settings and the ability to switch views.

### Check against the current desktop app

The [results grid](score-explorer-design/Tauri-results.png) and [attempt history](score-explorer-design/Tauri-attempts.png) were captured from the original Windows Tauri 0.12.1 project, built with a separate app identifier and an isolated profile. The grid shows six complete cards at this size. The attempt dialog verifies that the previous play falls outside the current search and confirms the +21.2 PP difference. Keep the options to compare the previous play, best other PP and best accuracy. Preserve a way to add a new installation from Rescan, save the current search and see the filtered summary.

All shots use fictional data. The real app has nine fixture plays and no replay for Afterglow. The mockups use the same artwork and selected scores with illustrative library totals, replay availability and playback state. Both UI reviewers recommend B because the comparison stays visible beside the three-column grid.

## Approved views

Each concept uses the same 1560 × 970 canvas, shared Bento tokens, Inter type, Toolbox mark, Lucide icons, fictional songs and selected attempt. The intentionally different result counts reflect the space available to each design.

| Preview                                        | Main interaction                                                               | Trade-off                                                                                              |
| ---------------------------------------------- | ------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------ |
| [A · Cover grid](score-explorer-design/A.png)  | Eight large covers. The selected play stays in a comparison bar at the bottom. | Closest to the original browsing experience. Open history to see changes beyond PP.                    |
| [B · Side panel](score-explorer-design/B.png)  | Keep a detailed comparison beside six cards as the selection moves.            | Fastest for repeated comparisons. The inspector costs one column of cards.                             |
| [C · Score table](score-explorer-design/C.png) | Scan aligned numbers and expand a comparison under the selected row.           | Most useful for checking several metrics at once. Smaller covers and opening a row shifts later plays. |

The app should remember the preferred card or table view. At the hosts' 1100 × 760 default size, collapse navigation and wrap the toolbar before reducing readability. Move a wide comparison inline or into a dedicated inspection view with a clear return action. Keep the table's horizontal scroll local. The 480 × 420 minimum and 200% zoom require separate acceptance checks. These still images do not verify interactions or adaptive behavior.

The independent visual review found the three layouts distinct. The revised designs retain the original sort-direction shortcut, distinguish local replay coverage from optional online checks, and identify which previous attempt is being compared. The badge tint was removed to improve contrast.

## Initial implementation and verification

Both hosts start in B on wide screens. Close the inspector for A or switch to Table for C. Cards and Table retain the active query and selection. Narrow windows show the selected play on demand with a return to results, following the [Windows list/details pattern](https://learn.microsoft.com/en-us/windows/apps/develop/ui/controls/list-details). Only the combined shell includes **Back to Toolbox**. The internal showcase covers the shared controls.

The Windows walkthrough imported nine synthetic plays through the native folder picker in each host. A one-miss filter kept the matching play visible and the inspector could still compare it to an earlier three-miss attempt. See [browser regressions](../tests/score-explorer.spec.ts) and the [remaining parity work](../TODO.md).

## Initial design review criteria

- Use one AppShell and Brand in each host. Extend AppShell centrally for a full-width workspace and optional grouped navigation. Keep the single theme picker and shared mark. Avoid a second brand or redundant header when embedded.
- Compose Field, Select, Button, Badge, Layout, Panel, Note, Table and StateView. Add a general-purpose media card with optional media, body, footer and fallback only in the shared package. Keep judgments, scores, mod formatting and game logic in the feature. Extend the shared Icon vocabulary and add gallery coverage for every new variant.
- Supply a trusted native host adapter for explicit folder selection, import status, cancellation, credential access and verified exports. Keep the existing closed-file reader distinct from the managed session. Send one full worker snapshot to score-queries and request pages. Keep selection by score ID, suppress stale responses, and preserve the exact scroll position and focus on return.
- Support keyboard activation of a play, movement between attempts, Escape to return, and distinct actions for changing the reference, pinning and exporting. Preserve actions when a map or replay is missing. Support paused, cancelled, interrupted and partial imports and explicit recovery. Show unknown estimates as unavailable.
- Test both hosts with the same synthetic linked score, a previous play outside active filters, changed mod settings, a missing replay, an offline source and a cancelled export. Compare the eventual implementation with the user's chosen mockup before delivery.
