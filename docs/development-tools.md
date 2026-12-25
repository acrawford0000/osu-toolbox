# Development commands

Run from the repository root after installing project dependencies. Use the smallest command that answers the question. The tools share the working checkout. Keep browser runs and builds sequential. Outputs in `.toolbox-work/` are local and ignored. Keep logs, benchmarks and captures private unless reviewed for disclosure.

## Token usage

Run `python tooling/usage.py` from the main Codex chat. It reads local session counters using `CODEX_THREAD_ID` and `CODEX_HOME` (default `~/.codex`). The main agent records the current turn and descendant work since that turn started. Run it again before delivery. The last response is still in progress when the command runs, so the next run reconciles partial turns, even across chats. Repeated runs update the same turn IDs. Use `--backfill` only for a thread devoted entirely to Toolbox.

The machine-wide default is `~/Documents/Codex/Codex-usage`. To reuse an existing local collection, put its absolute directory path on one line in `~/Documents/Codex/.osu-toolbox-usage`. An explicit `OSU_TOOLBOX_USAGE_DIR` takes precedence. Keep the collection outside version control. The command preserves the foundation collector's `tracked.json` and `usage.csv` formats. Use a single writer command across checkouts. Avoid running the older collector concurrently.

The ledger records turn IDs, role labels, timing, model, effort, token counters and tool output sizes. It excludes messages, tool contents and internal approval reviews. Cached input is already included in input, and reasoning is included in output. Totals describe local activity and cannot determine subscription charges. If session logs are unavailable, keep prior records and flag the gap.

## Find and review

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
pnpm benchmark atlas
pnpm benchmark skins
pnpm benchmark windows --windows 4
pnpm benchmark compare replay
```

Each run stores aggregate samples, commit, dirty state, workload version and local environment under `.toolbox-work/benchmarks`. Compare selects the latest pair with matching suite and environment. Repeat runs under similar load. Compare clean commits for attribution. Bump the workload version when changing fixtures or measurement methods. Positive change means a larger value, which is desirable for FPS and usually undesirable for elapsed time. Watch for small samples and timer resolution.

- Replay reuses the optimized Rust decoder measurements for short and dense synthetic inputs with and without map geometry. Database uses the existing synthetic stable generator and three disposable profiles for initial and unchanged scans of 2,000 plays. Only reported operation times count. Compiling release binaries can take longer than the measured steps.
- Atlas draws 65,536 synthetic points. Skins compares generated image loading and reusing decoded artwork after layout edits. Windows runs the production replay painter on synthetic data in 1–10 simultaneous isolated Chromium pages. Browser measurements include page task time, JS heap change after garbage collection and, for drawing, frame cadence and submission time. Results aggregate across pages. The renderer name identifies the exposed WebGL adapter. These measurements do not establish hardware utilization, native Tauri window synchronization, process memory or monitor FPS. Use [runtime diagnostics](performance.md) for native comparisons. No personal library is required.

## Preflight and housekeeping

On Windows x64 run `pnpm release:build` from a clean checkout with Tauri prerequisites, installed dependencies and Windows tar. It builds the optimized Toolbox and NSIS installer together, stages an extracted portable copy with notices, validates the ZIP against its source and writes SHA256SUMS.txt. Each run has its own directory under `.toolbox-work/releases`. The final output prints the path. The build log and intermediate config stay outside the packages. This local build does not bump versions, sign, install, publish or replace integration verification. Use `pnpm verify` before distributing a release.

`pnpm release:prepare` checks Toolbox identity and version alignment, lists package names and blocks a dirty checkout. Supply `--artifacts <directory>` containing packages and `SHA256SUMS.txt` to verify bytes. Use `--platform windows-x64`, `linux-x64` or `macos-x64` for partial sets. The complete release requires six packages. Apple silicon packaging is paused. Checksums alone cannot authenticate the publisher or identify which commit produced a file. Retain the [native packaging](../.github/workflows/package-toolbox.yml) and [signed updater](updates.md) checks. This preflight never builds, signs or publishes.

`pnpm cleanup` previews managed verification logs, preview stamps and screenshot folders older than 14 days. Use `--days 30` to change the threshold. Only use `--apply` on explicit request after reviewing the preview and stopping active runs. Benchmark history, game folders, release artifacts, dependency caches and files outside the managed directory are excluded.
