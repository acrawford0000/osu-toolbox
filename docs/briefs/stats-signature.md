# Stats Signature working brief

**Updated** 2026-12-31 · **Stage** Implementation · **Owner** Stats Signature

**Next action** Complete repository verification and transfer results to the guide.

## User goal and scope

- [Stats Signature](../stats-signature.md) in unified Tauri Toolbox at #stats-signature. Start with an offline fictional example. Enter username or UID, choose mode and layout, customize, inspect a local layout example and generate links offline. Open SVG independently regenerates and opens the current public URL externally. Explain that opening or embedding sends the identifier and options to osu-sig.s23.moe. No account, game reads or writes, or stable/lazer dependency.
- Retain input, mode, options, output selection, last result, scroll and focus across Home and Settings. Keep shell playback. Tab through labeled controls, Enter to submit, Escape to dismiss and return focus. Announce result once. Keep text selectable if clipboard fails.

## Decisions

- **Design** Dalton explicitly approved [B quick generate](stats-signature-B.png) on 2026-12-31 with no changes. Alternatives considered. [A editor](stats-signature-A.png), [B quick generate](stats-signature-B.png), [C review and edit](stats-signature-C.png). Same fictional Full with Stats card and linked Markdown.
- **Reuse** Follow [Player Progress](../osu-chart.md) for identity and mode. No roster or automatic requests. Shared AppShell, Panel, Layout, Field, Select, RangeField, Checkbox, Button, LabelValue and Note. Bounded sample image. No new primitive. [Shared auth](../shared-api.md) only for official API operations. Never send tokens to the signature host.
- **Evidence** [Upstream](https://github.com/solstice23/osu-stats-signature/tree/a8ae3fcadbe5f225c2ebf0d2cd2c43f1e7434292), no tag. See [comparison and update procedure](../stats-signature-maintenance.md).

## Current work

- **Done** B integrated with shared components, a local fictional sample, offline exports and a restricted browser command. Independent reviewers checked product parity, backend, components, workflow, the actual route and visual comparison. Addressed copy feedback, Settings, playback access, return focus and disclosure.
- **In progress** Full verification. No game or account operations, shared UI changes, push or release.

## Acceptance and verification

- [x] Generate a name with spaces. Check all seven outputs, both hosted paths, layout controls, dimensions and mode fallback.
- [x] Reject stale outputs. Test clipboard denial and browser failure with retained links.
- [x] Check Home, Settings, keyboard, 360–1280 px, zoom, schemes, named palette, reduced motion and native rejection.
- **Checked** Three isolated Playwright cases, Svelte MCP and Windows WebView2 with synthetic IPC for valid launches. See [tests](../../tests/stats-signature.spec.ts).
- **Unverified** Actual public player lookup, external browser association, WKWebView and WebKitGTK.
