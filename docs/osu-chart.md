# osu! Chart migration

**Approved December 15, 2026.** The user chose [A · Full chart](osu-chart-design/A.png) with a separate Players view. Standardize the shared parent sidebar across every app. Keep the app name at the top, Back to Toolbox directly below in the combined host, then Settings and the theme picker at the bottom. Omit Contact in both hosts. Use the Toolbox UI library and its chart tokens. Do not add ECharts.

## Use the app

Open **osu! Chart** in Toolbox or run `pnpm chart` independently. Choose **Try sample** to explore the fictional histories offline. **Manage players** opens the roster. Configure the [shared osu! connection](shared-api.md) in Settings for real lookups. Enter a username and choose its game mode. **Update osu!track when adding a player** starts unchecked. Checking it requests a public snapshot before reading the player's history. Retry and ordinary mode changes only read history.

Choose **View chart**. The legend toggles lines. Hover, touch or use the arrow keys to inspect observations, scroll to zoom and drag to pan. Use Reset zoom to restore the full view. The date at the top follows the cursor. Each row shows the independently selected observation and its actual UTC time. The in-memory comparison survives returning to Toolbox in the same window.

The [app module](../modules/chart), [native bridge](../packages/chart-bridge) and [shared chart](../packages/ui/src/components/HistoryChart.svelte) implement A in both hosts. The Windows sample walkthrough exercised independent cursor values, zoom, modes, player visibility, navigation, narrow screens and keyboard access. Loopback tests exercise native profile and history calls, with and without a requested update. No real credentials or updates were used.

## Source and workflow

The [Wails v1.1.2 release](https://github.com/acrawford0000/osu-chart/releases/tag/v1.1.2) at [dfa1a19](https://github.com/acrawford0000/osu-chart/tree/dfa1a196328be0c6d1cdff8253c12b443fcf76f6) is the reference. The Go APIs, Wails player state, chart logic, metric list and original chart/state tests reviewed locally match that tag after normalizing line endings. The original installation and its credentials remain separate. The original discussion **Run osu-chart with Wails** identified the central failure mode. A player's row disappeared whenever their friend had saved a value on another day.

The first usage review prioritized comparing multiple friends, retaining a mode per player, recovering one failed lookup and maintaining the visible time range. The second pass compared [Players](https://github.com/acrawford0000/osu-chart/blob/v1.1.2/docs/screenshots/players.png) and [Chart](https://github.com/acrawford0000/osu-chart/blob/v1.1.2/docs/screenshots/chart.png). Keep the original chart's compact legend, time cursor and one nearby tooltip. Keep country and snapshot counts, a default mode for new players, editable modes, confirmed clear, retry and individual removal. Retain loaded data across in-app navigation. Distinguish missing data, no saved history, all series hidden and failed requests.

### Same task in each proposal

Hover at **November 25, 2024 at 12:00 UTC** while comparing SS ranks. The Explorer Dark images use the same fictional players and 1560 × 970 canvas. These are review images only.

| Layout                                    | Advantage                                                   | Trade-off                       |
| ----------------------------------------- | ----------------------------------------------------------- | ------------------------------- |
| [A · Full chart](osu-chart-design/A.png)  | More room to inspect the lines                              | Open Players to edit the roster |
| [B · Live roster](osu-chart-design/B.png) | Change players and modes beside the graph                   | Less horizontal timeline space  |
| [C · Readings](osu-chart-design/C.png)    | Keep exact dates and values visible after moving the cursor | Less height for the graph       |

| Player | Mode      | Nearest SS ranks | Actual saved time in UTC |
| ------ | --------- | ---------------: | ------------------------ |
| Nori   | osu!      |               94 | Nov 25 at 10:31          |
| Kiri   | osu!taiko |               72 | Nov 23 at 12:00          |
| Sumi   | osu!mania |               47 | Nov 26 at 09:15          |

Kiri also has 73 on Nov 27 at noon. Both observations are 48 hours away, so the earlier one wins. The [end-to-end fixture](../crates/chart-engine/src/tests.rs) checks these readings using two independent loopback servers. The original [chart tests](https://github.com/acrawford0000/osu-chart/blob/v1.1.2/frontend/tests/chartData.test.mjs) also cover unsynchronized and large histories.

## Backend and desktop adapter

- [osu-api](../crates/osu-api/src/http/user.rs) uses the [shared Toolbox connection](shared-api.md). The [official controller](https://github.com/ppy/osu-web/blob/master/app/Http/Controllers/UsersController.php) accepts an explicit @username, including numeric names. Map Catch to fruits. Retain only public profile fields and validated artwork references. No legacy key import.
- [osu-track](../crates/osu-track) reads saved history by account ID and numeric ruleset. Catch is 2 and Mania is 3. This client has its own fixed origin, no OAuth token, no redirects, a 20-second deadline, 32 MiB history and 1 MiB update limits, at most 100,000 raw observations per response and independent rate-limit cooldowns. Discard undated records, reject a wholly undated nonempty history and keep unavailable metrics separate from genuine zeroes.
- [chart-data](../crates/chart-data) is portable. Its 13 metrics keep the original four groups, SS ranks default, precision, suffixes and inverted rank axis. Score totals stay exact decimal strings across serialization. The nearest query binary-searches full-resolution observations independently. Empty series have no reading. Edges clamp to the first or last observation.
- [chart-engine](../crates/chart-engine) coordinates roster changes, identity deduplication, five-minute per-player and mode caching, retry, explicit update, visibility, removal and clear. Each comparison is an immutable index for one metric. Rebuild on roster, visibility, data or metric changes. Reuse the index across hover, zoom and pan. Never make network requests from the cursor handler.

### Implementation choices and limits

The [Go client](https://github.com/acrawford0000/osu-chart/blob/v1.1.2/backend/api/osutrack/osutrack.go) updates before reading uncached history. Toolbox reads saved observations by default. The optional Add checkbox and explicit **Update** action can each record a public snapshot. If it fails, try saved history and show a warning. Scope the confirmation to the affected players and show results individually. The [service limits](https://github.com/Ameobea/osutrack-api#rate-limiting) are 5 updates and 600 reads per minute per IP. Clones of one client share budgets. Separate applications on the same network can consume the same quota. Never poll updates.

A session currently allows 32 players, 400,000 retained observations and two running loads. These are local resource limits. Evict the oldest inactive ruleset histories first. Reject work that would displace active histories. Queue on the session, move each Load to a bounded blocking executor and ignore superseded results. Removing a player drops every mode. The adapter rejects stale comparison builds. New app instances must reuse the OS connection and keep roster state separate.

The reuse search found [rosu-v2](https://docs.rs/rosu-v2/0.11.0/rosu_v2/) and [osynic_osuapi](https://docs.rs/osynic_osuapi/0.1.11/osynic_osuapi/) with their own authentication and no osu!track history adapter. [Bathbot](https://github.com/MaxOhn/Bathbot/blob/435bef5f956a79b609e20d4f24b1bf89472e7b39/bathbot-client/src/osutrack.rs) confirmed the separate requests, but couples the client to a bot workspace and includes response content in some errors. Reuse the existing Toolbox authentication, request and serialization dependencies. Keep service errors redacted.

### Verify offline

```sh
pnpm capability chart
cargo test --locked -p chart-engine -p chart-data -p osu-api -p osu-track
cargo test --locked --release -p chart-data time_dense_history_queries -- --ignored --nocapture
cargo check --locked -p chart-data --all-features --target wasm32-unknown-unknown
```

The Windows release fixture indexed 100,000 synthetic points in about 1.6 ms and did a million lookups in about 44 ms in one run. The index occupied 2.4 MB. This excludes drawing, network, IPC and storage. Live service behavior and a real OS credential round trip remain unverified.

## Implementation and release checklist

1. Recheck each layout with a narrow viewport, keyboard, multiple themes, missing artwork and screen reader. Validate asynchronous identity changes, offline recovery, cleared rosters, actual window navigation and an extended session. Test live integration with disposable credentials and explicit update intent. Do not weaken content security policy for profile images.
2. Later, consider saved comparison groups and export. Evaluate pinning a date in usability tests. These are optional proposals outside the current port.
