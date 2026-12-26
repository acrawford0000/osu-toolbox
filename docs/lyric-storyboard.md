# Lyrics to Storyboard Generator

Open **Create → Lyrics to Storyboard Generator** in Toolbox or start the standalone app. Both work offline without an installation, library, sign-in or audio. Use original text or material you have permission to use. Nothing is fetched from lyric or music services.

## Make a storyboard

1. **Open file** accepts UTF-8 LRC, SRT, TXT or an editable project JSON. You can also paste directly. For example, enter `[00:01.20]The lift stops on twelve` on one line and `[00:03.50]A blue lamp blinks` on the next. Confirm before replacing an existing draft. Escape cancels. If a timed file fails validation, the old draft remains. Save it first, then paste the new text to fix the indicated line.
2. Pick Fade, Bold fade or Cut, a position and a text colour. Positive **Offset** moves all cues later. **Reset settings** leaves text intact. LRC `[offset:+100]` advances text by 100 ms before the editor offset is applied. Check the adjusted times below the preview.
3. Use **Play**, **Previous**, **Next** or **Jump to cue**. The preview is silent and independent of the shared music player. Jumps land at full opacity. Use arrow keys on the slider for milliseconds, or type seconds or minutes and seconds in the clock and press Enter. Tab moves between controls. Playback pauses on edits and on leaving the editor.
4. **Save project** downloads editable text and settings as JSON, including unfinished edits. Each host keeps one plain-text draft in local storage under `lyric-storyboard.draft.v1`. Back to Toolbox retains your session. Reload opens the saved draft paused. Clear resets the draft after confirmation. If storage fails, keep a project file before closing.
5. **Download ZIP** requests a download containing `storyboard.osb` and transparent line PNGs. Choose a location outside game directories. Check the download before closing. Cancel a long render or retry without changing the project. A repeat click can reuse the prepared ZIP.
6. Extract in a separate working copy. Rename the OSB to match the set, for example `Artist - Title (Creator).osb`. Keep the relative `sb/lyrics/` directory. For an existing storyboard, back it up, resolve any image name collisions in both the events and files, then merge the sprite blocks into its existing `[Events]` section. Never overwrite existing work blindly. The app does not install a storyboard or change stable or lazer.

## Timing and limits

- LRC accepts minute and second stamps with optional one to three fractional digits, repeated stamps, standard metadata and timed blanks to end a cue. The next timestamp ends the preceding line. The last unterminated cue uses 3,000 ms by default, adjustable from 1 to 60,000 ms. Word timing is unsupported.
- SRT accepts optional cue numbers, explicit hour, minute, second and millisecond ranges and blank-line separators. Text is literal, including markup. Gaps remain empty. Combine simultaneous text in one multiline cue. Overlaps and negative starts block export.
- Up to 128 KiB per text file, 131,072 UTF-16 units in the editor, 1 MiB per project file, 500 timestamps or cues, 320 UTF-16 units and three lines per cue. Offsets are limited to ±600,000 ms and the timeline to four hours.
- The [module](../modules/lyric-storyboard/src) owns parsing, draft validation, playback, rendering and downloads. Both hosts use the shared AppShell, TextEditor, PreviewFrame and MediaControl. Only selected files are read. The generated Tauri shell adds no storyboard IPC or filesystem permission.
- The preview and export use the same 640 × 480 coordinates, local sans-serif font, outlined text and opacity functions. Inspect unfamiliar glyphs on the exporting machine. Font support varies by OS. Very wide cues shrink to fit or require splitting. Fades are capped at 200 ms and half a cue. One foreground sprite per cue references a generated numeric PNG path. Identical lines reuse the same PNG. Total image data is limited to 16 MiB.

## Design and verification

The user delegated selection. Option A ranked first for side-by-side editing. It incorporates direct jumps from second-ranked C. The inspector dialog in B would hide the preview during edits. See the [integration brief](briefs/lyric-storyboard.md). Compact windows stack the two panels.

Development uses port 1433 and standalone preview uses 4433. Run `pnpm test:affected --spec tests/lyric-storyboard.spec.ts` to build and test both frontends. [Both-host tests](../tests/lyric-storyboard.spec.ts) cover offline editing, replacement, keyboard seeking, project reopening, invalid inputs, storage failures and independently reading ZIP entries and PNG pixels. See the [Toolbox capture procedure](toolbox.md#preview-assets) for launcher assets.

Chromium tests cover the web frontends. Before shipping, test file selection and actual download destinations in WebView2, WKWebView and WebKitGTK, including cancellation and denied downloads. Check the resulting storyboard in an authorized disposable mapset separately. Native client rendering and release registration remain unverified.
