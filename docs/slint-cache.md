# Native build storage

Run `pwsh -NoProfile -File tooling/slint-cache.ps1` from the repository root.
It reads file metadata with Python 3.10+ (`python`) and uses Git to list linked
worktrees. It never runs Cargo, creates targets, removes files or changes settings.

The first row follows [slint.ps1](../tooling/slint.ps1). It uses
`CARGO_TARGET_DIR` (relative to this checkout if needed), otherwise the
`feature/slint-port` worktree's target, falling back to this checkout's target.
Remaining rows cover other worktree targets, including older local builds.
Custom locations outside these paths require an explicit list. In PowerShell 7
you can bypass discovery and inspect just the directories you supply.

```powershell
$report = ./tooling/slint-cache.ps1 -Target @('D:\shared\target', '.\target') -Json | ConvertFrom-Json
$report.targets | Format-Table
$report.bytes
$report.partial
```

- Each row adds only the logical bytes first encountered there. Volume and file
  IDs deduplicate hard links and overlapping roots. Identical copies still use
  separate space. Compression, sparse files and allocation overhead can make
  actual disk usage differ. All profiles and packages under a target count.
- Root junctions resolve to their destinations. Only supply trusted roots.
  Nested reparse points are skipped (`skipped_links`). A `covered` directory
  was already visited. `duplicates` counts repeated file or directory entries.
- `missing` includes unused paths and broken root links. A `partial` row flags
  errors such as inaccessible entries or missing file IDs. Check the JSON
  `partial` flag before relying on totals. Retry while builds are idle.

## Reuse one target

Use `pwsh -File tooling/slint.ps1 build` for development and the same wrapper
with `test`, `lint` and `smoke` for verification. Keep the port worktree checked
out or pass the same absolute `CARGO_TARGET_DIR` to each process. Coordinate
one builder at a time, including captures that consume its executable.
Avoid a separate default debug build in every checkout. The wrapper uses
the release directory with 16 codegen units, LTO disabled and incremental
compilation off. Tests and feature changes can still add artifacts.

For normal optimized builds, tests and packaging run `pnpm slint build`,
`pnpm slint test` and `pnpm slint package -Destination ../portable` from the
same checkout. Use a fresh destination for each package. Toolbox and the
standalone launchers share a single executable, the native UI and the replay
library. Use `pnpm slint size` for a quick logical size estimate and the
read-only report above for hard-link accounting. `pnpm slint verify` runs
the existing repository checks with debug info off in dev and test, which
still requires some artifacts outside the optimized release profile.

Direct Cargo invocations without these settings can create an additional
build. The [workspace release profile](../Cargo.toml) uses thin LTO and one
codegen unit. Switching profiles will recompile dependencies. None of the
port commands changes global Cargo settings or deletes existing caches.
