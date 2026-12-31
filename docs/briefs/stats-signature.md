# Stats Signature working brief

**Updated** 2026-12-31 · **Stage** Design pending · **Owner** Stats Signature

**Next action** Wait for explicit user selection. Record choice and changes here before scaffolding.

## User goal and scope

- [Planned app](../../TODO.md#stats-signature) in unified Tauri Toolbox, proposed #stats-signature. Start with an offline fictional example. Enter username or UID, choose mode and layout, customize, inspect a local layout example and generate links offline. Open SVG independently regenerates and opens the current public URL externally. Explain that opening or embedding sends the identifier and options to osu-sig.s23.moe. No account, game reads or writes, or stable/lazer dependency.
- Retain input, mode, options, output selection, last result, scroll and focus across Home and Settings. Keep shell playback. Tab through labeled controls, Enter to submit, Escape to dismiss and return focus. Announce result once. Keep text selectable if clipboard fails.

## Decisions

- **Design** Pending. [A editor](stats-signature-A.png), [B quick generate](stats-signature-B.png), [C review and edit](stats-signature-C.png). Same fictional Full with Stats card and linked Markdown.
- **Reuse** Follow [Player Progress](../osu-chart.md) for identity and mode. No roster or automatic requests. Shared AppShell, Panel, Layout, Field, Select, RangeField, Checkbox, Button, LabelValue and Note. Bounded sample image. No new primitive. [Shared auth](../shared-api.md) only for official API operations. Never send tokens to the signature host.
- **Evidence** [Upstream](https://github.com/solstice23/osu-stats-signature/tree/a8ae3fcadbe5f225c2ebf0d2cd2c43f1e7434292), no tag. See [comparison and update procedure](stats-signature-research.md).

## Current work

- **Done** Product, project, workflow, backend and component reviews informed the three designer proposals. Native CSP excludes direct hosted images. Upstream uses example previews and local link generation, so avoid fetching player images. No need for OsuApi::user or a new renderer.
- **In progress** Design comparison only. No module, shared edits or implementation.
- **Open questions** Layout pending user choice. Verify external opening through the existing host and dimension edge cases after approval.

## Acceptance and verification

- [ ] Generate a fictional name with spaces. Example follows layout. Open SVG and seven outputs agree. Verify linked profiles, layout-specific controls, language, sizes and mode fallback.
- [ ] After editing A to B, invalidate old output and regenerate before copying. Browser failure retains selectable links. Hosted missing skills or 429 cannot be detected from link creation.
- [ ] Test Home round trip, keyboard, narrow and wide, zoom, palettes, reduced motion and native browser opening with synthetic fixtures.
- **Checked** Source at 7721e0a and isolated static renders at 1280×820. Independent visual review confirmed all three revised concepts fit and distinguish the sample, offline output and external action.
- **Unverified** Running app, native launcher and service responses. No real player requests.
