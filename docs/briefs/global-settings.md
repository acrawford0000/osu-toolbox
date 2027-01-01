# Global Settings working brief

**Stage** Integration handoff · **Owner** Shared settings

## Goal and scope

Keep the Performance checkbox visible on entry with four installations at 1920×1040. Preserve keyboard access, standalone navigation, username focus, scan results and independent player and API forms.

## Design decision

The user approved the four-card layout recorded in the Global Settings roadmap. Toolbox keeps Home layout above the grid. The first row pairs Game installations with a shared card for Default player and osu! API connection. Each form has its own heading, validation and submit action. App updates and Performance share the second row. The overlay, customization and profiler stay in the Performance column.

The shared two-column layout stacks in reading order on narrow screens. Score Explorer supplies its installation editor to the shared grid and renders the library and player management controls afterward. The API form stays disabled during the initial status check to preserve room for scroll restoration.

## Integration checks

The [settings tests](../../tests/global-settings.spec.ts) check Toolbox, Chart and Score Explorer with four synthetic installations at 1920×1040. They cover card order, the overlay and recording controls before scrolling, the expanded overlay editor at 320 px, and keyboard access with one installation at 1280×720, 1200×860 and 1920×1080.

Integration owns full verification and native WebView checks. See the [Toolbox guide](../toolbox.md).

## Japanese title preference

The Toolbox host groups the existing Home selector and the Japanese song title selector above the same four cards. Only the preference persists, under `osu-toolbox.japanese-song-titles`. Other windows follow the storage event. A blocked save announces the session-only fallback. See [usage and coverage](../toolbox.md#japanese-song-titles) and [dictionary evidence](../../BACKEND.md#offline-japanese-title-readings).

Synthetic browser checks cover switching titles in an already open Score Explorer, unchanged snapshot and scan counts, keyboard changes during playback, a paused restore, queue query count, reload and the four-card layout. Additional fixtures cover ambiguous Han-only titles, mixed scripts, retained audit selections and filtered collection positions. Native multiwindow delivery, large catalog measurements and the remaining title surfaces are open.

## Beatmap mirror assessment

The Toolbox host opens [Beatmap mirrors](../../apps/desktop/toolbox/src/MirrorSettings.svelte) beside Home layout. It is available on the desktop Global Settings route. The editor reads on demand and saves an explicit draft using the [shared native registry](../../crates/score-engine/src/downloads/mirrors.rs). The existing four cards and account forms are unchanged.

| Operation                                  | Owner                                                 | Scope                                                                                           |
| ------------------------------------------ | ----------------------------------------------------- | ----------------------------------------------------------------------------------------------- |
| Find a local revision                      | Installed catalog and saved map IDs                   | Local maps remain usable with every mirror off.                                                 |
| Resolve an unknown checksum                | [Official client](../shared-api.md) through the queue | Account credentials stay outside the mirror registry.                                           |
| Fetch a known set                          | Native `osu-downloader` 0.22 queue                    | Eight fixed providers, enabled state, strict order, optional fallback and limits where known.   |
| Search by title or resolve IDs on a mirror | No adapter registered in this workflow                | Keep these actions unavailable until an adapter verifies support and handles ambiguous results. |

[Batch recovery](../../crates/score-engine/src/download_queue.rs) reads the order at start or explicit resume. [Game imports](../../crates/score-engine/src/downloads/bundle.rs) read it when they need a missing set. Both use the same ordered transfers with a shared scheduler within each job. The default starts with the Nekoha no-video template. The remaining anonymous providers retain the previous order. A provider can follow a CDN redirect or use an upstream service. Turning fallback off limits the queue to one enabled provider.

The [loopback tests](../../crates/score-engine/src/downloads_tests.rs) check credential isolation through a redirect, ordered transfers, single-provider rate limits, all-off retry and the three-transfer limit. Registry tests cover stale writes, malformed settings and two temporary profiles. [Browser fixtures](../../tests/global-settings.spec.ts) cover keyboard order, cancelled and delayed loads, stale and failed saves, Home return, and the all-off warning at 320 px. The browser substitutes desktop commands. Native WebView and real service checks remain open.

Only catboy.best exposes **Test connection** in this release. Its [Mino contract](https://catboy.best/api/openapi.json) defines `GET /api/health` with a plain-text `ok` response. The [native adapter](../../crates/score-engine/src/downloads/mirrors.rs) accepts a fixed provider ID, uses a five-second total timeout, rejects redirects and accepts at most eight bytes. The check runs only after an explicit action and does not use account storage or request a mapset. Loopback tests cover success, timeout, rate limit, unavailable endpoint, server failure, redirection, unexpected types and oversized bodies. Check other providers' documented contracts before offering probes. A successful response cannot establish that any particular map is available.

## Native Slint migration

The user approved the released design across both hosts and waived alternate designs. Preserve the four cards, installation-specific song paths and separate validation of player and account changes. Verify account actions with disposable credentials only. At dd7fdd9 the native host has theme and layout controls, folder registration and explicit API actions. Updater parity and the four-installation visibility check are pending. See [integration checks](../slint-port.md).
