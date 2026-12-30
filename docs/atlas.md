# How the two maps work

**The same tag can appear in different places for different users.** Identical inputs produce identical layouts. Searching or filtering hides points and leaves the rest in place. Adding data, updating tags or changing **Include estimates** can change the layout.

- [Score map](score-explorer.md#score-map) uses a fixed outline. Each play gets a dot, including retries. The layout divides the land by mode, then by the first available gameplay tag. More plays give a group more land. Within each mode, the layout sorts groups by tag ID and keeps attempts on the same revision near each other. Two libraries with the same songs can have different boundaries if one has more retries.
- [Beatmap Explorer](beatmap-explorer.md#how-locations-are-chosen) gives each installed difficulty revision one dot, even if nobody has played it. The sizes and outlines of the mode regions depend on the installed library. The first tag picks a group, and shared secondary tags help determine which groups are neighbors.

Untagged entries have their own space. Both maps use [the same placement code](../packages/score-queries/src/atlas.ts) to divide regions into districts and fill them with dots. Color separates districts. The distance between two dots is not a measure of difficulty or similarity.

## Panning a dense map

The [shared painter](../packages/ui/src/components/atlas/paint.ts) uses a cached overview at up to two CSS pixels per map unit. At higher magnification, redrawing every visible dot and boundary during a drag caused the biggest slowdown just past that threshold. A large part of the map was still visible there.

Above the threshold, with more than 1,000 matching points, the [detail layer](../packages/ui/src/components/atlas/detail.ts) stores the terrain and dots at the current render resolution with a 96-device-pixel margin. Small pans reuse those pixels. Larger pans shift the overlap and paint the newly exposed strips. Only the raster translation rounds to whole device pixels. The camera, selection, labels, hit testing and highlights stay live. Zooming or resizing rebuilds the detail layer. Returning to the overview, replacing the filter or leaving the map releases it.

The additional bitmap is limited to 8,388,608 pixels (32 MiB of RGBA). Larger surfaces use the original direct rendering path. The two cases below add about 4.6 and 13.9 MiB respectively. These estimates exclude the existing overview, visible canvas, temporary drawing buffers and browser overhead.

## Dense dot rendering

[PointAtlas](../packages/ui/src/components/PointAtlas.svelte) shares a lazy [WebGL2 dot renderer](../packages/ui/src/components/atlas/gpu.ts) across camera and filter changes. The [painter](../packages/ui/src/components/atlas/paint.ts) still uses the spatial index and the original point IDs for filtering, brightness and tone. It projects coordinates in JavaScript before packing each visible center and palette index into three floats. A single instanced draw paints antialiased circles into a transparent surface. The painter copies this surface into the same overview or detail cache used by Canvas. Terrain, text, highlights, hit testing, keyboard selection and the focusable canvas stay on their existing paths. Cached drags and label changes require no instance upload.

The GPU path applies to software-backed dense caches (at least 32,000 source points) when at least 16,000 dots intersect the raster being painted, including its margin. Small exposed strips usually use Canvas. The GPU surface has the same 8,388,608-pixel limit as the detail cache. If WebGL2 or the adapter name is unavailable, a software adapter is reported, or setup or drawing fails, the painter uses Canvas. Context loss invalidates the current cache and redraws via Canvas even with an idle camera.

A crossover probe on the RTX 3070 used eight fresh detail renders per size, a 1638 × 788 viewport at device scale 1.5, synthetic points and a one-pixel readback. At 4,000 visible dots, median times were about 21 ms on Canvas and 21 ms with a reused context. At 8,000 they were 30 and 19 ms, and at 16,000 they were 60 and 22 ms. The conservative 16,000 cutoff allows for startup and copy costs. Other GPUs may cross over at different counts.

## Hardware comparison

Windows, Chromium 160.0.8195.19 with ANGLE D3D11 on an NVIDIA GeForce RTX 3070. Three runs per production standalone build and fixture, compared with `8b16931`. Score map used 61,206 synthetic plays and Beatmap Explorer used 64,000 synthetic revisions. The first timing column measures median duration of the first draw callback, excluding layout and presentation. The remaining columns show pooled p95 gaps in milliseconds between animation callbacks using actual callback entry times. Each pair goes from Canvas to instanced rendering.

| Map              | First overview draw | Overview pan |   Wheel zoom |   225% pan |
| ---------------- | ------------------: | -----------: | -----------: | ---------: |
| Score map        |        179.4 → 84.3 |   25.3 → 7.5 | 198.4 → 44.8 | 35.4 → 9.1 |
| Beatmap Explorer |       226.4 → 115.1 |   27.6 → 7.3 | 198.7 → 39.2 | 34.9 → 8.6 |

The worst zoom gap fell from 203.8 to 58.0 ms on Score map and from 229.6 to 45.4 ms on Beatmap Explorer. Of 66 intervals per map, 17 and 8 respectively still exceeded 33 ms, down from 45 each. The drags relied on cache reuse and small strip repaints in both builds. No instanced draws ran during the drags, so the change in drag timing cannot be attributed to instancing alone. Browser scheduling and background load can vary between runs.

The shader smooths circle edges and blends overlapping dots individually. Canvas fills a path once per tone and brightness batch. In four matched overview and panned detail screenshots, mean absolute RGB channel differences ranged from 0.83 to 1.36 on a 0–255 scale. Overviews were slightly brighter. The point centers, label layout and picking use the same camera and source coordinates.

Zoom uploads totaled 6,727,200 bytes on Score map and 6,273,240 bytes on Beatmap Explorer per 20 wheel events, across 15 instanced draws. Median CPU time in `bufferData` was 0.1 ms and p95 was 0.2 ms for both. Overview uploads were 734,472 and 768,000 bytes respectively. Neither pan uploaded instances. The additional RGBA surface peaked at 14,558,904 bytes (13.9 MiB), plus at most 768,000 bytes of instance data on these fixtures and an equal-sized JS upload array. These are logical sizes, excluding coordinate batches, driver copies, shader storage and browser overhead. Submission times exclude asynchronous transfer completion. This run did not measure power, integrated GPUs, native WebView2 or physical display cadence.

For a new Toolbox baseline, run `pnpm build` and use the [opt-in metrics](../tests/atlas-metrics.ts) with `ATLAS_METRICS=1` and `pnpm exec playwright test tests/score-map.spec.ts tests/beatmap-explorer.spec.ts -g "atlas metrics" --workers=1 --repeat-each=3` with the production Toolbox preview. Keep these measurements separate from the historical standalone results. Set `ATLAS_CAPTURE` to a private directory for optional comparisons. Confirm the logged adapter and instance counts. The default `pnpm benchmark atlas` covers a separate fixed-scale painter workload.

The route settles at 1920 × 1080 with device scale 1.5 (1638 × 788 CSS pixel map), pans 48 times by six pixels right and two down, fits, then wheels to 225% at the center. Five cycles of 338%, 225%, 150% and 225% precede a second 48-step pan. Each timed segment includes two trailing frames to capture stalls. The harness checks draw counts and forces idle context loss after the timed route. The [pixel tests](../tests/atlas-pan.spec.ts) also cover missing WebGL, software fallback, filtering, culling, fractional placement and resize.

## Earlier Canvas drag measurements

Windows, headless Chromium 160.0.8195.19, production standalone builds, synthetic [61,206 plays](../tests/score-map.spec.ts) and [64,000 revisions](../tests/beatmap-explorer.spec.ts). Each cell shows animation frame callbacks per second before and after the change. The baseline was `d1d9aca`.

| Window in CSS pixels | Device scale | Map              | 100%    | 150%    | 225%      | 338%      | 506%      | 759%      |
| -------------------- | -----------: | ---------------- | ------- | ------- | --------- | --------- | --------- | --------- |
| 1500 × 960           |            1 | Score map        | 60 → 60 | 60 → 60 | 34.7 → 60 | 60 → 60   | 60 → 60   | 60 → 60   |
| 1500 × 960           |            1 | Beatmap Explorer | 60 → 60 | 60 → 60 | 29.7 → 60 | 60 → 60   | 60 → 60   | 60 → 60   |
| 1920 × 1080          |          1.5 | Score map        | 60 → 60 | 60 → 60 | 13.4 → 60 | 17.3 → 60 | 25.5 → 60 | 36 → 60   |
| 1920 × 1080          |          1.5 | Beatmap Explorer | 60 → 60 | 60 → 60 | 13.9 → 60 | 24.4 → 60 | 37.9 → 60 | 53.3 → 60 |

For each case, fit the map and use the wheel at its center to multiply zoom by 1.5 per step. Allow 250 ms to settle. Press at the center, dispatch 48 pointer moves of six CSS pixels right and two down, one per animation frame, then release. The canvases measured 1218 × 668 and 1638 × 788 CSS pixels. The [frame meter](performance.md) recorded one short drag per case. At 225% and device scale 1.5, the 95th percentile callback interval fell from 83.4 to 16.7 ms on Score map and from 100 to 16.8 ms on Beatmap Explorer. A strip repaint occasionally took longer than a cached frame. These numbers exclude initial zoom and layout, and cannot establish on-screen presentation rates in a native WebView2 window.

The [regression test](../tests/atlas-pan.spec.ts) compares panned pixels with fresh renders through reversals, diagonals, a large jump, resizing and zoom. It checks how many points the renderer revisits without requiring a particular test machine speed.
