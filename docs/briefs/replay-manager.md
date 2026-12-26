# Replay Manager working brief

**Updated** 2026-12-25 · **Stage** Awaiting design choice · **Owner** Replay Manager

**Next action** Dalton chooses A, B or C. Record explicit approval, changes and a reference to the chosen mockup under docs before scaffolding. No implementation authorized yet.

## User goal and scope

- Find a saved recording offline, distinguish retries from copies, favorite it in Toolbox and open the chosen file in Replay Viewer. No game writes, Auto, automatic network or new credentials.
- Toolbox and standalone share approved installations, score history and beatmap catalog. Browse stable Replays and lazer exports before import. Explain that stable Data/r and linked lazer recordings need a Score Explorer scan. Refresh exports separately.

## Decisions

- **Design** Open. External review packet `replay-manager/` contains A.png (persistent inspector), B.png (expanding table), C.png (cover dialog), C-grid.png and design.md. A keeps attempts visible. B favors comparison. C favors recognition.
- **Reuse** [Storage](../shared-score-storage.md), [Viewer](../replay-viewer.md), [host precedent](../collection-manager.md) and [UI](../../DESIGN_SYSTEM.md). Register standalone in toolbox-storage. Use score-bridge search_profile with history or media-only access. Embed Viewer in both hosts and preserve playback.
- **Evidence** Product review found [unplayable imports](https://github.com/ppy/osu/issues/20932) and [duplicate inspection precedent](https://docs.digikam.org/en/left_sidebar/similarity_view.html). Propose reversible Favorites first. Defer named lists, batch actions and copy-out.

## Current work

- **Done** Isolated project, product, backend, workflow, component, designer and independent visual reviews. Project and visual checks support presenting all three. Use AppShell, quick SearchField, Select, Pager and explicit Inspect separate from Favorite. A uses SplitCollection and MediaRow actions, B compact Table disclosure, C MediaCard and Modal.
- **Blocked on selection** Backend and project review found [search suppression](../../crates/score-engine/src/replays/search.rs) before paging, [path-dependent IDs](../../crates/score-engine/src/replays/loose.rs) and [lost source on open](../../modules/replay-viewer/src/Program.svelte). Expose per-installation occurrences, status and opaque grants. Confirm byte equality before grouping. Keep uncertain copies separate. Store durable favorite references outside disposable indexes.
- **Open question** Which desktop layout should both hosts use?

## Acceptance and verification

- [ ] Offline, add roots via Settings. Search with slash. Inspect and choose a verified copy. Recheck its grant and inputs, offer surviving copies explicitly. Back restores query, page, scroll and focus. Escape returns to Inspect.
- [ ] Locate exact .osu/.osz across approved sources or picker. Reject mismatch, preserve choice on cancel and allow silent playback. Distinguish zero matches, indexing, partial sources and errors. Cancel, retry and ignore stale responses. Follow next after an empty page.
- [ ] Test equal headers with different frames, a renamed favorite, concurrent Undo, disconnected media and restart in both hosts using synthetic trees. Confirm game files unchanged.
- **Checked** d1de80d source and 1440 × 900 Explorer Dark concept renders. **Unverified** Native behavior, compact layouts, keyboard, accessibility, theme coverage and scale await approval.
