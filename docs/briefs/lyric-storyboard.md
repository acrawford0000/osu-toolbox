# Lyrics to Storyboard Generator working brief

**Stage** Integration handoff · **Owner** lyric-storyboard · 2026-12-26

**Next action** Exercise the native Save As dialogs for JSON, SRT and ZIP on each supported platform. Check cancellation, overwrite refusal, protected destinations and retry. In Slint verify keyboard navigation, dismissal and return focus in both host modes.

## User goal and scope

Edit supplied or original LRC/SRT offline, inspect silent playback, adjust style and timing and download a self-contained OSB and PNG archive outside game folders. Toolbox Create and standalone use the same editor. No client reads, game writes, lyrics service or bundled music.

## Decisions

- **Design** Selection delegated by the user. Independent visual review and implementer ranked **1 A**, side-by-side editing and silent 4:3 preview, then **2 C**, tabbed editing and direct jumps. Adopted A with C’s cue jump. B’s modal editor would obscure the preview. Private planning artifacts are `.toolbox-work/{A,B,C}.png`. [Populated view](../../apps/desktop/toolbox/public/previews/lyric-storyboard-dark.webp).
- **Reuse** Component and workflow review led to AppShell, TextEditor with optional file selection and focus, PreviewFrame and MediaControl. Native Save As uses Studio’s folder guards and the CSV no-overwrite pattern. The score-engine adapter validates content and generates ZIPs. Browser downloads use fflate.
- **Research** [Storyboard commands](https://osu.ppy.sh/wiki/en/Storyboard/Scripting/Commands) informed bounded fades. [Aegisub](https://aegisub.org/docs/latest/shift_times/) informed reversible timing shifts. [LRCGET #270](https://github.com/tranxuanthang/lrcget/issues/270) motivated checking adjacent blank timestamps. [Storybrew](https://github.com/Damnae/storybrew/blob/master/editor/Storyboarding/Project.cs#L66-L87) and the local verifier informed rename guidance.

## Current work and acceptance

- **Toolbox SRT** Export all adjusted cues with an optional inclusive timing shift for the exported copy only. Reuse the existing protected Save As command. Browser and mock-IPC cases cover range overlap, size expansion, multibyte text, draft preservation, focus, retry and reopening without double offset. Synthetic Rust tests cover input validation, exact output bytes and destination protection.

- Both frontend builds and both host Cargo checks passed. Native writer tests exercise path protection, no overwrite, image validation and ZIP contents. Both-host browser tests simulate cancellation, errors and retries for native saves. Independent review exercised both built hosts and checked ZIP CRCs, paths, PNGs and timings. Visual comparison found no material drift from A. Reviewed nine fictional home previews.
- [Tests](../../tests/lyric-storyboard.spec.ts) cover offline import, keyboard seeking, preview, download, recovery and reopening. Review fixes cover the first visible frame, oversized pastes, keyboard focus during export, interrupted reads and wrapping long cues.
- See the [app guide](../lyric-storyboard.md) for limits and [backlog](../../TODO.md#planned-apps) for follow-up. Native WebViews, client rendering, release registration and combined verification remain open.

## Slint migration

User approved the released Toolbox layout for Toolbox and standalone and waived the A/B/C pause. Preserve newer behavior, accessibility and offline use. The lyric-storyboard workstream owns the module. Parent owns the host, verification and sign-off.

- Reuse Storyboard writer, file safeguards and the shared native controls.
- Slint uses the adjusted timeline and shared subtitle writer for export-only shifts. The range is independent of preview jumps. Save As retains the range on retry and preserves the dirty draft on success. The native editor checks the destination identity before publishing JSON, ZIP and SRT.
- Reopen v1 project, inspect cue sprites and verify cancellation. Check cancellation, restart and failure recovery.
- [Workflow evidence](../slint-workflows.md) and [integration status, revisions and reviews](../slint-port.md). Native parity is pending.

### Compiled evidence

- The Slint subtitle tests cover inclusive shifts, boundary contact, multiline text, expanded repeated stamps, protected folders and exact file reopening. A headless software window checks Escape during and after validation, simulated Save As outcomes, retained edits and the Home round trip. Slint previews covered the 480 × 420 minimum and wide toolbar. Real native picker behavior and assistive technology remain unverified.

- Run hosts15, ff44def, Toolbox and standalone, WGPU and software. The callback checks passed with temporary data. Jumps reach 1400 and 3700 ms. ZIP cancellation keeps a playable draft. Invalid input stops playback.
- Next release comparison against v0.10.1, a1b3b61. Cancel export and retry with the draft intact. Match storyboard.osb references to PNGs under sb/lyrics/ in the ZIP.
- 21b32f2 adds an editable clock. The compiled headless keyboard test reaches it by Tab, retains 1400 ms after invalid `1:60` and seeks to 62250 ms on Enter after correction. The clock parser tests also cover seconds and overflow.
