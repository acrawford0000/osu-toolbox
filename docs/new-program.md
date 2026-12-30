# Add a program

## Maintain the working brief

During planning for a new app, migration, major redesign or multi-session or multi-team effort, copy [the template](briefs/TEMPLATE.md) to `docs/briefs/<app-id>.md` using the app's kebab-case ID. Keep one active brief per app. Reuse it for concurrent work with separate owners. For changes across apps, link shared decisions from each affected brief. Routine fixes need no new brief.

1. **Resume.** Read the brief and app guide, then reconcile them with the latest user request and current code. Correct stale entries before delegating. Keep unconfirmed proposals separate from explicit approvals.
2. **Update.** The main agent owns the brief. Refresh it when scope, decisions, blockers or verification change, at milestones, and before pausing or handing off. Commit updates with the relevant work. Even a small fix should correct an existing brief if it changes the next step.
3. **Hand off.** Give each isolated agent its assignment, constraints, file ownership, relevant section links and acceptance checks. Fold material findings back into the brief. Replace stale text instead of appending a diary. Aim for one screen and link to evidence. Omit transcripts, private paths, credentials and personal data.
4. **Finish.** Transfer durable decisions, design approval, verification evidence and limitations to the app guide. Move deferred work to `TODO.md`. Once no work remains active, remove the working brief and update links in the same change. Git retains its history.

## Maintain the app guide

Use these headings where relevant. **Using the app** covers the normal path, supported hosts and client differences. **Search and navigation** records filters, shortcuts and what persists. **Recovery** explains empty, offline, partial and retry behavior. **Ownership and checks** links the module, shared services, data boundaries, tests and open risks.

Create `docs/<app-id>.md` when introducing an app. Link it from the repository README or an existing app index. Before modifying an existing app, read its guide. Refresh the relevant sections in the same change whenever the behavior, data model, shared services, compatibility or verification process changes. Backfill missing guides when doing substantial work on an older app.

- Describe the user’s goal, supported hosts, main entry points, ordinary workflow, navigation, recovery and offline behavior.
- Map the frontend, native commands and portable code to their owners. Include shared storage and cache keys, invalidation, permissions, resource limits and read/write boundaries where relevant.
- For upstream-inspired work, record the release tag and immutable commit, the features compared, approved differences, intentionally excluded behavior, licensing and the procedure to evaluate a newer version. Separate source inspection from test evidence. Do not vendor a reference checkout or copy its app code into a test.
- Link the approved design and shared components, existing tests, expected outcomes, acceptance cases, and a short list of important unverified conditions. Keep test data synthetic and reports free of personal information.
- Give the next agent runnable checks, how to interpret failures, known limitations and links to relevant backlog items. Avoid duplicating shared architecture and styling rules.

See the [Mapset Verifier app guide](mapset-verifier.md) and [version maintenance procedure](mapset-verifier-maintenance.md) for an example.

## 1. Describe the user task before writing code

Use the following checklist to fill in the working brief. Link it from the issue or pull request when one exists.

| Decision        | Evidence to record                                                                                                                                                   |
| --------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Outcome         | First launch, ordinary task, return visit and recovery. Identify the Toolbox route and the state to preserve on return.                                              |
| Client and data | Per-operation stable/lazer coverage, coexistence, read/write intent, offline behavior and the source of safe fixtures.                                               |
| Workflow        | Primary action, shortcuts, focus after navigation, cancellation and errors. Record the next action for empty, loading, partial, success and failure states.          |
| Reuse           | Existing components and variants by screen, missing interactions, candidate shared Rust code and platform-specific adapters.                                         |
| Review          | Findings and decisions from `feature_completeness`, `project_reviewer`, `ui_workflow` and `component_reviewer`. Cite comparison sources and distinguish later ideas. |

For a migration, run a usage-only workflow review first. Supply the existing screenshot in a second pass. Compare task speed, information density, accessibility, recovery and reuse. Record what to keep and why. See the [Score Explorer decision](score-explorer.md).

For a migration, record source commit, licenses, user data, compatibility and performance baselines. Preserve the original installation.

### Before scaffolding or implementation

For new apps, UI migrations and major redesigns (including resumed work), follow [risk routing](../AGENTS.md#route-by-risk). Give reviewers the goal, platform, client constraints and scope. Collect the workflow and component reuse map before design. For existing screens use the two-pass screenshot review above. Reuse approved decisions and reviews for unchanged scope. Revisit material changes with the affected reviewers.

1. Ask `ui_designer` for three distinct layouts using the workflow and reuse map. The main agent renders three labeled mockups **A, B and C** with the same task, fictional data, window size and Toolbox palette. Vary structure or interaction. Color changes, text descriptions and the original screenshot do not count as alternatives.
2. Have `visual_design_reviewer` inspect the rendered options independently. If options are too similar or a design loses an important workflow, send the specific finding back to `ui_designer` and render the revision. Show the user all three images or directly viewable previews together, with a short trade-off for each. Ask which to build and **stop until the user explicitly chooses**. A recommendation, silence or a request for revisions is not approval.
3. Until selection, limit work to research, planning and isolated mockup artifacts. Do not run `pnpm new-program`, change product code or delegate implementation. If rendering fails, report the blocker and keep the decision open. On resumption, honor an existing explicit choice for the same scope. If none exists, present the options and wait.
4. Record the user's choice, any agreed changes and a reference to the selected mockup under `docs/` before coding. Implement that direction. Have `visual_design_reviewer` compare the rendered result with the selected mockup in Toolbox before delivery. Resolve material discrepancies and report any unverified views.

## 2. Create a Toolbox module

After design approval run `pnpm new-program <slug>` once with a lowercase kebab-case ID. The command creates `modules/<slug>/package.json` and `src/Program.svelte` under that module. It refuses conflicting paths and package names. It leaves the launcher, desktop configuration and lockfiles untouched.

Keep app state and task-specific controls in the module. Import [shared components](../DESIGN_SYSTEM.md), supply the rail and settings through AppShell and inject typed operations from Toolbox. Use the [shared API bridge](shared-api.md) for account access. Keep installation management in Global Settings. Opening settings or browsing maps must never trigger a score import.

## 3. Integrate into Toolbox

1. Add `@osu-toolbox/module-<slug>` as a `workspace:*` dependency of [Toolbox](../apps/desktop/toolbox/package.json). Run `pnpm install` and include the updated lockfile.
2. Register the ID, title and `#<slug>` link in the [launcher catalog](../apps/desktop/toolbox/src/catalog.ts). Mount the default export in [App.svelte](../apps/desktop/toolbox/src/App.svelte). Follow the visible-state and `backToToolbox="#tools"` pattern. Keep the session alive across Home visits. Add only required native operations through the existing Toolbox adapter.
3. Write `docs/<slug>.md` and `tests/<slug>.spec.ts`. Exercise the actual Toolbox route. Register the spec for Toolbox in [affected tests](../tooling/affected-tests.mjs). Keep exceptional filenames in [the catalog resolver](../tooling/catalog.mjs).
4. Run `pnpm catalog --write` and review the new row. Run `pnpm catalog`. Check that Home lists the app, the route opens correctly and keyboard navigation returns to the launcher.

Use the existing Toolbox package, updater, port, permissions and storage ownership. Older desktop shells remain in the repository. New apps need no separate executable, app ID for packaging, test server or updater feed.

## 4. Verify the Toolbox workflow

Use [one live preview](ui-development.md) for the team. Check a round trip from selected results to Home and back at wide and narrow widths. Exercise local tasks offline and verify that a changed or forgotten connection is respected on the next online request.

- Exercise clean startup without osu! or a network. Use stable-only, lazer-only, both, missing, corrupt and unsupported-version fixtures as relevant. Cover long work, cancellation, retry, partial success, retained selection and safe rollback for changes.
- Try the ordinary workflow with keyboard alone, narrow and wide windows, zoom, both system schemes and a named palette. Check names, live feedback, focus return, local scrolling, theme persistence and reduced motion.
- Update the inventory and showcase before accepting new shared components. Run `pnpm verify` and check native behavior in Toolbox. Check WebView2, WKWebView and WebKitGTK, including X11 and Wayland for changes to Linux window behavior.
- Have `visual_design_reviewer` compare the rendered Toolbox views with the selected mockup. Have `project_reviewer` repeat the normal user path. Report results, differences and remaining gaps. Keep optional ideas in the backlog.

## Why these checks matter

[PowerToys’ contribution guide](https://microsoft.github.io/PowerToys/development/new-powertoy/) treats design review and clean installation as part of adding a utility. [CollectionManager 1.0.270](https://github.com/Piotrekol/CollectionManager/releases/tag/1.0.270) addressed offline startup and cancellation of lazer loading. [Version 1.0.277](https://github.com/Piotrekol/CollectionManager/releases/tag/1.0.277) addressed selection visibility and export. These are useful scenarios for the first migration.

Later, once there are enough programs to make navigation hard, trial a [keyboard command palette](https://learn.microsoft.com/en-us/windows/powertoys/command-palette/settings). Compare time to find an unfamiliar tool against the normal navigation. No player study or program benchmark has been conducted for this foundation.
