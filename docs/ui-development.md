# Fast UI development

For a Tauri frontend change, start one Toolbox Vite server per working directory. Share its URL with everyone reviewing that checkout. Vite watches the Svelte, TypeScript and CSS sources. Save a change and inspect it in the existing browser tabs. There is no Rust build in this loop.

## Pick the smallest preview

Run commands from the [workspace root](../CONTRIBUTING.md#build-from-source) after installing dependencies. The [catalog](catalog.md) lists each app’s route, source and tests.

| Working on                                           | Start once      | Open                                                                                                                                                                                |
| ---------------------------------------------------- | --------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| An app inside Toolbox                                | `pnpm dev`      | [Home](http://127.0.0.1:1420/) or [Replay Viewer](http://127.0.0.1:1420/#replay-viewer). Use the catalog ID after `#`.                                                              |
| A shared control or theme                            | `pnpm showcase` | [Components](http://127.0.0.1:1421/#components), [Patterns](http://127.0.0.1:1421/#patterns), [History](http://127.0.0.1:1421/#history) or [Tokens](http://127.0.0.1:1421/#tokens). |
| Desktop IPC, window behavior or native file handling | `pnpm desktop`  | Keep that dev window running for subsequent frontend edits. Use disposable fixtures for native checks.                                                                              |

A Tauri dev command already launches Vite through `beforeDevCommand`. It uses the same port as the corresponding browser-only command. If native checks are needed throughout the session, let the coordinator start Tauri once and share its Vite URL for browser reviews. Browser tabs still lack native IPC. If a browser-only server already owns that port, coordinate a switch before starting Tauri.

## One owner per shared server

1. **Coordinator.** Confirm `git rev-parse --show-toplevel`, the app and the current branch. Check whether this checkout already has a matching server. Record the working directory, command, URL, owner and fixture in the handoff. Assign files and name one integration owner for the combined checks.
2. **Editors and reviewers.** Open separate browser contexts against the shared URL. Isolate local storage, theme and fixture data. Verify the expected page and a known current change. Keep route and theme details with screenshots. Do not restart someone else’s process. Stay on the same server while iterating.
3. **Separate worktrees.** A server observes only its own source tree. A matching port or commit does not prove that it serves your uncommitted files. Use the coordinator’s integrated checkout for shared review. When isolated edits need a separate preview, use an available loopback port in that worktree, for example `pnpm --filter @osu-toolbox/toolbox exec vite --host 127.0.0.1 --port 1520 --strictPort`. Keep the Tauri config and committed ports unchanged.
4. **Close out.** The owner stops only the process they started after the last reviewer finishes. Record what ran against which revision, including uncommitted changes. Refresh or relaunch explicitly to test startup, persistence and recovery. Hot replacement alone cannot prove those cases.

Example handoff for a UI pass

```text
Checkout  <absolute path returned by git rev-parse --show-toplevel>
Owner     Integration lead, pnpm dev already running
Preview   http://127.0.0.1:1420/#replay-viewer
Fixture   Browser demo, clean context, narrow and wide, both themes
Review    Search, Escape, reopen and focus return
Checks    Lead runs combined builds and browser tests after edits settle
```

## When to rebuild

| Change or evidence needed                                                   | Action                                                                                                                                                                                                |
| --------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Markup, copy, shared controls, browser-side logic or CSS                    | Keep Vite running. Check the actual component used by the selected route or layout. Reload once if hot replacement leaves stale state.                                                                |
| Dependencies, Vite plugins, environment or generated files                  | Coordinate one restart of the affected server. Install or regenerate only what changed.                                                                                                               |
| Rust, Tauri commands, capabilities, native resources or build configuration | Use the owning desktop dev process and confirm its rebuild or restart. A browser mock cannot verify the IPC boundary.                                                                                 |
| Replay WASM, packaged assets, performance or release behavior               | Follow the [renderer guide](../crates/replay-renderer/README.md) and [build instructions](../CONTRIBUTING.md). Verify the actual renderer in use. Debug timing is unsuitable for release comparisons. |

## Verify the integrated change once

Use `pnpm ui:find` and focused examples during editing. Batch changed Svelte files with `pnpm svelte:validate`. The integration owner reviews `pnpm test:affected --plan` and `pnpm verify:smart --plan`, runs the selected checks and shares evidence. Use `pnpm check:ui` for shared controls. Keep [required final checks](../AGENTS.md#verify) and independent reviews.

Use `pnpm ui:review --app replay-viewer --plan` to check the target before a batch. App IDs open routes in the unified Toolbox. The only other browser build is the component showcase.

The Playwright suites, `pnpm screenshot` and `pnpm ui:review` use built previews. Their ports and assets are separate from live Vite. Run these on settled changes. Avoid running builds, verification suites, screenshot batches or Rust checks in parallel for every UI editor.

For Slint, start with the [native library and galleries](../packages/ui/native/README.md). Vite does not serve Slint.
