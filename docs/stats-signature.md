# Stats Signature

## Using the app

Open **Stats Signature** from [Toolbox Home](toolbox.md) in the unified Tauri app. Enter a username or numeric UID, choose a mode and layout, then press Enter or **Generate links**. Choose URL, Markdown, BBCode or HTML. For markup, **Link to profile** switches between plain and profile-linked embeds. **Copy** uses the clipboard. The public link contains the player and options.

**Open SVG** generates from the current settings and opens the hosted card in your browser. Opening the link or loading an embed sends the identifier and settings to [osu! Stats Signature](https://osu-sig.s23.moe/). The host supplies the stats and may cache them. Generating and copying work offline. No Toolbox login, local scores, client installation or account changes are involved. Stable and lazer users follow the same steps.

The sample illustrates the selected layout with fictional stats and original artwork. It never fetches your profile. The actual card, animation, cycles and outer margins are visible through Open SVG. Full with Stats and Mini support all four modes. Both Skills layouts require standard mode. Switching away selects Full with Stats. Set either dimension to adjust the other proportionally. Clearing a dimension resets the pair. **More options** includes margins, cover reflection, applicable skills options and a settings reset that keeps the player and mode.

## Search and navigation

The player field identifies the signature subject. It does not search or send requests as you type. Use Tab to reach controls and Escape inside More options to collapse it. The current window remembers the draft, output, advanced controls, scroll and last editor control across Home and Global Settings. Restarting clears the session. A playing track follows you. Use the music button to show the idle player.

## Recovery

An empty or invalid player focuses the field. Use the username or UID alone. The app accepts up to 32 letters, digits, spaces, square brackets, underscores or hyphens. It trims the input and encodes both links. Changes that affect the signature hide stale code until you regenerate. If copying fails, copy the selected text manually. If launching fails, retry Open SVG or choose URL under Embed and press Copy. A working link cannot confirm a successful profile lookup. Check the name and mode, try Full with Stats when skills are unavailable or retry later after rate limiting.

## Ownership and checks

- Dalton approved [B, quick generate](briefs/stats-signature-B.png) on 2026-12-31. The shared hue slider includes numeric input and the profile checkbox avoids a truncated format name. [Program.svelte](../modules/stats-signature/src/Program.svelte) uses AppShell, Panel, Layout, Field, Select, RangeField, MediaControl, Checkbox, FilterPanel, Note and Button. [Link generation](../modules/stats-signature/src/signature.ts) and [local examples](../modules/stats-signature/src/sample.ts) stay in the module.
- [Toolbox](../apps/desktop/toolbox/src/App.svelte) injects the external action. The [native command](../apps/desktop/toolbox/src-tauri/src/signature.rs) only accepts bounded HTTPS card and skills links on the fixed host. It delegates to the system browser and passes no credentials. There is no profile cache, game access or expanded WebView network permission.
- See [source comparison, licenses and repeatable update procedure](stats-signature-maintenance.md) for the untagged reference revision, exact controls and asset exclusions. This implementation uses independent code and illustrations. The [MIT notice](../licenses/osu-stats-signature-MIT.txt) credits solstice23. PNG export is outside the seven upstream text formats.
- Run `pnpm test:affected --spec tests/stats-signature.spec.ts` and `cargo test --locked -p osu-toolbox signature::tests` from the checkout. [Browser scenarios](../tests/stats-signature.spec.ts) use fictional names, intercepted IPC and denied clipboard access. Verify the local example, seven formats, fresh links after edits, keyboard return, linked sizes, mode fallback, reset and narrow layouts. Native URL tests never start a browser. A hosted response, system browser association and other desktop platforms need separate verification.

## Verification evidence

The approved design was checked against the [integrated desktop view](../apps/desktop/toolbox/public/previews/stats-signature-dark.webp). The independent visual review covered light and dark views. Browser checks covered 360–1280 px, keyboard navigation, Home and Settings focus return, offline use, a named palette, reduced motion, stale output and recovery. A separate 150% zoom check found no horizontal page overflow.

On Windows, an isolated development WebView2 loaded the unified host and rejected an invalid external address through the real command. With background services and the valid browser launch stubbed, the launcher opened the app, generated a fictional link, showed browser failure recovery and retained output after returning Home. No signature service requests or game operations were used. Actual system browser dispatch, hosted rendering, WKWebView and WebKitGTK remain unverified.

The full verification run passed formatting, UI checks, Svelte diagnostics, builds, Clippy and Rust tests. Of 525 browser cases, 523 passed initially. The two Home failures identified missing launcher images. After adding all nine palette previews and rebuilding Toolbox, all 15 Home and Stats Signature cases passed on an isolated port. The complete browser suite was not repeated after this asset-only fix.
