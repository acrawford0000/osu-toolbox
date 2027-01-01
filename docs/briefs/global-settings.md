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

## Beatmap mirror assessment

Use the [score engine queue](../../crates/score-engine/src/download_queue.rs) for both batch recovery and [individual game imports](../../crates/score-engine/src/downloads/bundle.rs). The settings and provider controls below are proposed. They are not available yet.

| Operation                                  | Current owner                                         | What settings can safely offer                                                                   |
| ------------------------------------------ | ----------------------------------------------------- | ------------------------------------------------------------------------------------------------ |
| Find a local revision                      | Installed catalog and saved map IDs                   | Always check locally first. No network test is needed.                                           |
| Resolve an unknown checksum                | [Official client](../shared-api.md) through the queue | Keep the existing account controls separate. Display a missing ID if the account is unavailable. |
| Fetch a known set                          | Native `osu-downloader` 0.22 queue                    | Expose the first enabled download provider and optional fallback pool. Show limits by provider.  |
| Search by title or resolve IDs on a mirror | No adapter registered in this workflow                | Hide these actions until an adapter verifies support and handles ambiguous results.              |

The current primary uses the Nekoha no-video template. The fallback pool uses the pinned library's built-ins except Nekoha, Nzbasic and providers requiring authentication. The queue gives the primary first chance and shares a scheduler across the pool within a batch. It does not promise strict ordering of the remaining providers. A transfer can follow a provider's CDN redirect even when no other mirror was selected.

Keep provider identifiers, enabled state, order and fallback preference in shared settings. Resolve identifiers to native adapters when a job starts. If none qualify for that step, show why and leave the job retryable. Never substitute a disabled service. For strict priority beyond the first provider, try each eligible adapter in order while respecting cooldowns, pauses, the existing three-transfer limit and exact revision checks. Changing settings should not restart active work or silently retry failed imports.

Make **Test connection** an explicit action. Only offer it where a bounded, documented check is available. Distinguish a reachable service, rate limit, timeout, unsupported operation and missing mapset. A probe must not read account secrets, download an archive or change a job. Keep the approved four-card layout and verify the Performance controls remain reachable at the existing test sizes.

The [loopback tests](../../crates/score-engine/src/downloads_tests.rs) exercise official checksum lookup, a missing set on the primary, a fallback redirect and archive recovery. They check that neither mirror nor the CDN receives the account credentials or the requested checksum. Before enabling preferences, also test disabled and reordered providers, no eligible provider, fallback off, changed settings on resume and connection checks with offline fixtures. Live availability is unverified.

## Native Slint migration

The user approved the released design across both hosts and waived alternate designs. Preserve the four cards, installation-specific song paths and separate validation of player and account changes. Verify account actions with disposable credentials only. At dd7fdd9 the native host has theme and layout controls, folder registration and explicit API actions. Updater parity and the four-installation visibility check are pending. See [integration checks](../slint-port.md).
