# Development commands

Start with [one live UI session](ui-development.md) for a frontend change. Use the [app and component catalog](catalog.md) for paths. `pnpm catalog` checks the index without writing. Run `pnpm catalog --write` after changing the launcher, a guide path or a public component. Slint has a [native lookup command](../packages/ui/native/README.md).

Run from the repository root after installing project dependencies. Use the smallest command that answers the question. Build and test apps in the unified Toolbox. Only the UI showcase needs a separate browser host. The tools share the working checkout. Keep browser runs and builds sequential. Outputs in `.toolbox-work/` are local and ignored. Keep logs, benchmarks and captures private unless reviewed for disclosure.

## Token usage

Run `python tooling/usage.py` from the main Codex chat. It reads local session counters using `CODEX_THREAD_ID` and `CODEX_HOME` (default `~/.codex`). The main agent records the current turn and descendant work since that turn started. Run it again before delivery. The last response is still in progress when the command runs, so the next run reconciles partial turns, even across chats. Repeated runs update the same turn IDs. Use `--backfill` only for a thread devoted entirely to Toolbox.

The machine-wide default is `~/Documents/Codex/Codex-usage`. To reuse an existing local collection, put its absolute directory path on one line in `~/Documents/Codex/.osu-toolbox-usage`. An explicit `OSU_TOOLBOX_USAGE_DIR` takes precedence. Keep the collection outside version control. The command preserves the foundation collector's `tracked.json` and `usage.csv` formats. Use a single writer command across checkouts. Avoid running the older collector concurrently.

The ledger records turn IDs, role labels, timing, model, effort, token counters and tool output sizes. It excludes messages, tool contents and internal approval reviews. Cached input is already included in input, and reasoning is included in output. Totals describe local activity and cannot determine subscription charges. If session logs are unavailable, keep prior records and flag the gap.

## Find and review

Use the launcher ID, for example `chart` for Player Progress. Context and handoffs include the guide, primary browser test and Toolbox URL even for a topic with no matches. Review summaries also resolve guide aliases. Try `pnpm ui:find "skin search"`, `pnpm ui:find "music search"` and `pnpm ui:find "stars>5"`. The results point to relevant controls. Check each consumer against the [search plan](search.md) to see what it supports today.

| When                           | Command                                        | Result                                                                                                                                             |
| ------------------------------ | ---------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------- |
| Starting in an unfamiliar app  | `pnpm context replay-viewer --topic hitsounds` | Ranked file and line references, direct package consumers, guide, tests, TODO and capability leads                                                 |
| Choosing a shared control      | `pnpm ui:find "searchable dropdown"`           | Ranked public exports, visible prop names and example, consumer and test references                                                                |
| Handing a change to a reviewer | `pnpm review:summary`                          | Changed paths, app guides and planned checks without copying source diffs                                                                          |
| Editing Svelte                 | `pnpm svelte:validate`                         | Changed components and reactive modules in one pinned MCP process. Use `--plan`, `--details` or list explicit relative files with forward slashes. |

Discovery uses text matches and favors a short list. Inspect declarations, aliases, inherited props and indirect calls in source. Keep using `pnpm capability <terms>` for Rust. For review, include the user's goal and actual verification evidence. Check the diff independently. The MCP runner requires Python 3.11+, Node and npx access. It never edits source. Correct findings, rerun and use the [skill](../.agents/skills/svelte-development/SKILL.md) for documentation and fallback.

## Iterate and integrate

- `pnpm test:affected --plan` lists Playwright specs and preview hosts for the current diff. Run without `--plan` for the selected browser checks. A focused reproduction such as `pnpm test:affected --spec tests/osu-chart.spec.ts` intentionally bypasses automatic selection. Keep the host map in [affected-tests.mjs](../tooling/affected-tests.mjs) current for dynamic URLs and cross-app tests. Uncertain coverage warrants the full suite.
- `pnpm screenshot --app showcase --route '#components' --theme 'dark,light' --viewport '800x650,1200x860'` captures isolated Chromium previews in `.toolbox-work/screenshots`. Quote comma lists. Add `--ready <selector>` for async views. Use `--plan` to inspect the matrix. Review the images and check native windows separately. This command never approves a design or updates baselines.
- Both commands support `--reuse` for local iteration. A successful build seeds the cache. Input and output digests must match to reuse dist. Use normal pnpm-managed installs. Omit the flag after manual dependency edits or unusual environment changes. Never reuse local preview output as a release artifact.
- `pnpm verify:summary --changed` wraps [changed-file checks](../CONTRIBUTING.md#verify-a-change). `pnpm verify:summary` alone runs the complete **pnpm verify** with the original exit status. It prints the log location, counts, warnings and bounded failure context. Use `--log <path>` to inspect a saved log. Missing counts and past logs cannot establish a pass. Look up the first failing step in the raw log if needed.
- Diff-based commands include staged, unstaged and untracked work. Use `--base HEAD~1` after a commit or provide the actual branch point. Ship only after full integration. Browser commands require `pnpm exec playwright install chromium`.

## Measure

```sh
pnpm benchmark replay
pnpm benchmark database
pnpm benchmark cards
pnpm benchmark atlas
pnpm benchmark skins
pnpm benchmark windows --windows 4
pnpm benchmark auto --csv
pnpm benchmark compare auto
pnpm benchmark grid --csv
pnpm benchmark grid --webview2 --csv
pnpm benchmark compare grid
pnpm benchmark compare replay
```

**Toolbox Auto.** `pnpm benchmark auto` runs the actual Replay Viewer search and playback UI in offline Chromium. It measures playfield updates with the input history visible, including the cost of updating the rest of the window. The default map has 4,800 synthetic circles in 1.6 seconds. To check a copied osu!standard map, set `.toolbox-work/benchmarks/auto.local.json` to `{"chart":"stress.osu","targets":[43500,55000,64000]}`. Chart paths are relative to the settings file. Use one to eight window starts in milliseconds with 500 ms of lead-in and 1.5 seconds of objects remaining. Each trial plays the window at 1× with the default skin. Audio and native performance curves are disabled. Results measure canvas updates, not display presentation. Use `--csv` for all three trials or `--synthetic` to ignore local settings.

**Replay grids.** Use `pnpm benchmark grid --webview2` on Windows for performance decisions. Build `target/release/osu-toolbox.exe` first. The JSON records its SHA-256 separately from the checkout revision so you can identify an older binary. The command rejects older executables without preview-only startup and launches one Toolbox instance directly into a preview with a temporary WebView2 profile and an ephemeral loopback debugging port. Keep both windows visible. The main window and four-tile preview play simultaneously on the same clock. The harness closes its own instance and removes the temporary profile. Use `pnpm benchmark grid` for sequential offline Chromium runs on any platform. Comparisons require a matching host and runtime.

For a build with the Replay Viewer Unlimited option, run `pnpm benchmark grid --webview2 --unlimited --csv`. The script enables the setting in the temporary profile and in both linked clocks. It waits for completed samples before timing, keeps workers warm across seeks, and rejects builds without completion counters. Leave off `--unlimited` to compare refresh-synced playback. The history keeps the two modes and observed renderers separate.

The Unlimited summary counts one completed sample after every tile has returned the same clock sample. The CSV repeats the window metrics on each tile row. Do not sum them. Compare complete p95, p99 and worst gaps with the 2.78 ms and 2.08 ms budgets for 360 and 480 Hz. The budget columns count intervals between consecutive completions over each budget. Displayed/s counts commits to the visible canvas. rAF/s measures browser callbacks. Neither proves physical scanout. The [Mayday procedure](../tooling/native-grid/README.md#mayday-playback-and-frame-pacing) uses the same measurements with three local recordings, Auto and four skins.

Both runs require four independent grid workers and use 1× playback, floating inputs, a generated legacy skin and silent playback. Three trials per timestamp measure canvas updates during a 1.94-second window after 500 ms of playback. The summary uses the slowest tile for each metric per trial, then the median across trials. Use `--csv` for individual tiles and pauses. These timings include canvas work and worker delivery. Monitor presentation requires a separate measurement.

The default synthetic fixture needs no files. To reuse copied local recordings, create the ignored `.toolbox-work/benchmarks/grid.local.json` with `{"manifest":"pairs.json","targets":[226959,230662,239950]}`. Use one to four chart/replay pairs in the same format as `pnpm replay:parity --manifest`, relative to the manifest. The first pair runs solo. The grid cycles through the list to fill four tiles. Choose up to eight distinct timestamps in milliseconds inside the recording, at least 1600 ms from the start. Use `--synthetic` to bypass the local configuration. The comparison checks fixture fingerprint, timestamps, canvas sizes, workers, browser and graphics adapter. No recordings or paths go into the results.

Each run stores aggregate samples, commit, dirty state, workload version and local environment under `.toolbox-work/benchmarks`. Compare selects the latest pair with matching suite and environment. Repeat runs under similar load. Compare clean commits for attribution. Bump the workload version when changing fixtures or measurement methods. Positive change means a larger value, which is desirable for FPS and usually undesirable for elapsed time. Watch for small samples and timer resolution.

- Replay reuses the optimized Rust decoder measurements for short and dense synthetic inputs with and without map geometry. Database uses the existing synthetic stable generator and three disposable profiles for initial and unchanged scans of 2,000 plays. Only reported operation times count. Compiling release binaries can take longer than the measured steps.
- Atlas draws 65,536 synthetic points. Skins compares generated image loading and reusing decoded artwork after layout edits. Windows runs the production replay painter on synthetic data in 1–10 simultaneous isolated Chromium pages. Browser measurements include page task time, JS heap change after garbage collection and, for drawing, frame cadence and submission time. Results aggregate across pages. The renderer name identifies the exposed WebGL adapter. These measurements do not establish hardware utilization, native Tauri window synchronization, process memory or monitor FPS. Use [runtime diagnostics](performance.md) for native comparisons. No personal library is required.

## Preflight and housekeeping

On Windows x64 run `pnpm release:build` from a clean checkout with Tauri prerequisites, installed dependencies and Windows tar. It builds the optimized Toolbox and NSIS installer together, stages an extracted portable copy with notices, validates the ZIP against its source and writes SHA256SUMS.txt. Each run has its own directory under `.toolbox-work/releases`. The final output prints the path. The build log and intermediate config stay outside the packages. This local build does not bump versions, sign, install, publish or replace integration verification. Use `pnpm verify` before distributing a release.

`pnpm release:prepare` checks Toolbox identity and version alignment, lists package names and blocks a dirty checkout. Supply `--artifacts <directory>` containing packages and `SHA256SUMS.txt` to verify bytes. Use `--platform windows-x64`, `linux-x64` or `macos-x64` for partial sets. Use `--host tauri` for six packages, `--host slint` for three portable previews or `--host both` for all nine. The default is Tauri. Apple silicon packaging is paused. Checksums alone cannot authenticate the publisher or identify which commit produced a file. Retain the [native packaging](../.github/workflows/package-toolbox.yml) and [signed updater](updates.md) checks. This preflight never builds, signs or publishes.

`pnpm cleanup` previews managed verification logs, preview stamps and screenshot folders older than 14 days. Use `--days 30` to change the threshold. Only use `--apply` on explicit request after reviewing the preview and stopping active runs. Benchmark history, game folders, release artifacts, dependency caches and files outside the managed directory are excluded.

Use `pnpm db:audit` for a read-only inventory of the marked app profiles. See [storage compatibility](shared-score-storage.md#history-schema-3) and the [replay card benchmark](card-benchmark.md).

## Task tools

Run from the root with the repository Node version and Python 3.11+. Keep generated evidence in ignored `.toolbox-work` directories. Review it before sharing.

| Command                                                                                                                                     | When to use it                                                                                                                                                                                                                                 |
| ------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `pnpm task:start replay-viewer --topic mania`                                                                                               | Find applicable rules, role files, skills, changed files and relevant context. Read the actual instructions before editing.                                                                                                                    |
| `pnpm inspect score_curve --scope crates --limit 8 --around 1`                                                                              | Find likely definitions and callers by text. Confirm them in source.                                                                                                                                                                           |
| `pnpm task:handoff replay-viewer --goal "Check timing" --decision "Keep Rust scoring" --check "Ran synthetic cases" --next "Compare holds"` | Save a local Markdown summary. Use `--base` for committed changes and `--log` for a specific verification log. Check freshness.                                                                                                                |
| `pnpm agent:brief project_reviewer --goal "Review timing" --own crates/osu-replay --check "Report uncovered cases"`                         | Print an isolated brief. Optionally add `--handoff .toolbox-work/handoffs/file.md --include Decision,Evidence`. This does not spawn agents or open chats.                                                                                      |
| `pnpm verify:smart --plan`                                                                                                                  | Inspect selected checks. Drop the flag to run. Use `--base HEAD~1` after a commit. Optional `--reuse` requires a matching successful development run and intact log within an hour. Use `--full` for fresh agent checks and full verification. |
| `pnpm ui:review --app score-downloader --theme light,dark --viewport 1280x800,800x600`                                                      | Capture the app inside Toolbox. Add `--baseline <folder> --threshold 0.5` to fail above 0.5% changed pixels per image. Changes over 16 in any channel count. Inspect images and native behavior separately.                                    |
| `pnpm db:verify --count 200`                                                                                                                | Check an isolated fictional stable library through warm, incremental and forced scans, reopen and recovery. Requires Cargo.                                                                                                                    |
| `pnpm replay:parity`                                                                                                                        | Run synthetic client and mode smoke checks using Rust and the viewer. These cannot establish real score parity.                                                                                                                                |
| `pnpm usage:report --by agent --compare --export`                                                                                           | Compare UTC days and export a local summary. Other groups include day, model and task. Task attribution uses parent turn times.                                                                                                                |
| `pnpm release --plan`                                                                                                                       | Preview manual release stages. Check existing packages with `--check <folder>`.                                                                                                                                                                |

For trusted local test fixtures only, pass `pnpm replay:parity --manifest pairs.json`. Use an array like `[{"replay":"one.osr","chart":"one.osu","expected":{"times":[1000],"grades":[3],"curve":[300]}}]` with relative paths below the manifest directory. Optional numeric arrays add reference checks to mandatory header comparisons. Keep fixtures private. Use synthetic data for repository testing.

On a clean checkout `pnpm release --bump X.Y.Z` edits version files. Review, commit and push separately. With build authorization on Windows x64, `pnpm release --build` verifies pushed main, dispatches Linux and Intel macOS builds and prepares Windows packages. To resume collection use `--collect RUN_ID --windows <Windows build folder>` with the original receipt and same checkout. Verify all selected packages before separately authorized publication. The wrapper does not tag or publish.

### Choose desktop builds

Pass the same `--host tauri`, `--host slint` or `--host both` option to the plan, preparation, build, collection and artifact checks. For example, use `pnpm release --plan --host both`, `pnpm release:prepare --host both`, then `pnpm release --build --host both` when authorized. For just the local Windows packages use `pnpm release:build --host slint`. Keep the generated receipt with the Windows folder to resume a dispatched release.

Toolbox uses the Rust WASM renderer for Replay Viewer. Install the wasm32-unknown-unknown Rust target and wasm-bindgen-cli 0.2.130. Slint builds directly against the shared crate. Windows packaging uses PowerShell 7 and runs portable launch checks. The Linux tarball and Intel macOS app archive are portable previews. Keep each host's preferences separate.
