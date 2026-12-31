# Stats Signature comparison and update check

Reference for the [Stats Signature guide](stats-signature.md). Source inspection only. The [public generator](https://osu-sig.s23.moe/) and [untagged upstream HEAD](https://github.com/solstice23/osu-stats-signature/tree/a8ae3fcadbe5f225c2ebf0d2cd2c43f1e7434292) may deploy at different times.

## Behavior to compare

- Inspect static/index.html and static/script.js together. Layout choices show example images with animation off. Generate produces text locally and reveals results. Open SVG separately generates from the current draft and opens the hosted image. Never claim a preview fetched the player. The Toolbox equivalent uses original fictional samples offline, with a sample for each layout. Only opening or embedding the public link discloses the player and options to the host. No automatic remote user preview.
- Username or UID, trimmed nonempty, std by default, taiko, catch or mania. English or Chinese (browser language upstream, cn omitted). Full with Stats and Mini on all modes. Full with Skills and Skills only on std. On switching away from std fall back from either skills layout to Full with Stats.
- Linked width and height in px, round the other dimension on edit. Full layouts share 550×320, Mini 400×120, Skills 400×250. Source width fields allow 20–9999. Height fields respectively 12–5817, 6–2999 and 6–2999. Toolbox preserves the rounded result even beyond the other input’s editing range. For example, Skills at 9999 px wide yields 6249 px high. Check both directions when limits change. Omit default dimensions.
- Blur initially off, 6 px when enabled, 0–100. Round avatar off, animation on. Hue 0–360 with pink 333 default, purple 255, blue 200, green 125, lime 90, yellow 45, orange 20 and red 360. Extra options include margins 0–999 each (top,right,bottom,left) and horizontal cover flip. Default zero and off.
- Full with Skills adds cycling stats, chart figures (both off) and skill tags (on). Both skills layouts can replace Reaction with Memory. Skills alone offers global, country or cycling rank. Check handler.js for presence flags such as flop, skillmemory and skillfigures. Omit disabled flags and inapplicable parameters. Check API-independent and missing skills cases separately.
- Absolute https://osu-sig.s23.moe/card with mini or skills flags as appropriate, /skills for Skills alone. URL, Markdown, BBCode and HTML with plain and profile-linked variants of each markup. Use the same player at https://osu.ppy.sh/u/ for links. Compare actual strings including escaping for spaces, numeric names, delimiters and empty input. The [absolute URL fix](https://github.com/solstice23/osu-stats-signature/pull/15) is a regression case. A link is dynamic and may be cached. worker.js specifies 3600 seconds on success and 60 on error. Opening can show an error card even when link creation succeeded.
- Clipboard fallback uses selectable output. Keep focus after copying. Invalidate stale results after edits. Never silently launch a previous player. No claims of successful lookup. Optional later snapshot export has [two](https://github.com/solstice23/osu-stats-signature/issues/6) [requests](https://github.com/solstice23/osu-stats-signature/issues/10). Keep it outside parity.

## Attribution and boundaries

[Upstream license](https://github.com/solstice23/osu-stats-signature/blob/a8ae3fcadbe5f225c2ebf0d2cd2c43f1e7434292/LICENSE) is MIT, Copyright (c) 2021 solstice23. Retain that copyright and full permission and warranty notice with any future substantial reuse. No upstream code, artwork or fonts imported. The [MIT notice](../licenses/osu-stats-signature-MIT.txt) is retained in the repository.

[Comfortaa](https://github.com/google/fonts/blob/main/ofl/comfortaa/OFL.txt) and [Source Han Sans](https://github.com/adobe-fonts/source-han-sans/blob/release/LICENSE.txt) publish OFL 1.1 with reserved names. Verify exact versions and retain notices before redistribution. One flag file (1f1e6-1f1e8.svg) matches [Twemoji](https://github.com/twitter/twemoji#license) artwork under CC BY 4.0. Do not assume that identifies the whole set. No independent clearance established for bundled Torus, all flags, supporter or mode icons, templates with outlined glyphs, banners or example avatar. Exclude them. Mockups use original vector art, text and Toolbox branding.

## Repeat on update

Run in a separate scratch directory outside the Toolbox checkout. Inspect changes without installing or executing upstream code.

```powershell
$pin = 'a8ae3fcadbe5f225c2ebf0d2cd2c43f1e7434292'
$url = 'https://github.com/solstice23/osu-stats-signature.git'
git ls-remote $url HEAD 'refs/tags/*'
git clone --filter=blob:none --no-checkout $url signature-review
$next = git -C signature-review rev-parse HEAD
git -C signature-review log --oneline "$pin..$next"
git -C signature-review diff --name-status $pin $next
git -C signature-review diff $pin $next -- LICENSE README.md static/index.html static/script.js handler.js api.js render.js worker.js
```

Check changed assets and notices separately, compare public form and deployed script without player queries, then run the synthetic matrix above on the Toolbox route. Include keyboard, Home and return, stale output, clipboard refusal, failure to open the browser, offline and small windows. Record exact revision, deliberate differences, approval and evidence in the guide before moving the pin. An unchanged SHA alone cannot verify deployment.

For launcher art, open the local Toolbox route in an isolated Playwright page, fill KiriLoop with the default English Full with Stats layout, generate linked Markdown, focus main and wait for the example to decode. Use [captureHomePreviews](../tooling/home-previews.ts) with the page and app ID `stats-signature`. Review all nine staged images before copying only this app’s WebP files to `apps/desktop/toolbox/public/previews`. Rebuild Toolbox and run [Home](../tests/home.spec.ts) alongside the app suite.
