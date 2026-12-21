# How the two maps work

**The same tag can appear in different places for different users.** Identical inputs produce identical layouts. Searching or filtering hides points and leaves the rest in place. Adding data, updating tags or changing **Include estimates** can change the layout.

- [Score map](score-explorer.md#score-map) uses a fixed outline. Each play gets a dot, including retries. The layout divides the land by mode, then by the first available gameplay tag. More plays give a group more land. Within each mode, the layout sorts groups by tag ID and keeps attempts on the same revision near each other. Two libraries with the same songs can have different boundaries if one has more retries.
- [Beatmap Explorer](beatmap-explorer.md#how-locations-are-chosen) gives each installed difficulty revision one dot, even if nobody has played it. The sizes and outlines of the mode regions depend on the installed library. The first tag picks a group, and shared secondary tags help determine which groups are neighbors.

Untagged entries have their own space. Both maps use [the same placement code](../packages/score-queries/src/atlas.ts) to divide regions into districts and fill them with dots. Color separates districts. The distance between two dots is not a measure of difficulty or similarity.

## Panning a dense map

The [shared painter](../packages/ui/src/components/atlas/paint.ts) uses a cached overview at up to two CSS pixels per map unit. At higher magnification, redrawing every visible dot and boundary during a drag caused the biggest slowdown just past that threshold. A large part of the map was still visible there.

Above the threshold, with more than 1,000 matching points, the [detail layer](../packages/ui/src/components/atlas/detail.ts) stores the terrain and dots at the current render resolution with a 96-device-pixel margin. Small pans reuse those pixels. Larger pans shift the overlap and paint the newly exposed strips. Only the raster translation rounds to whole device pixels. The camera, selection, labels, hit testing and highlights stay live. Zooming or resizing rebuilds the detail layer. Returning to the overview, replacing the filter or leaving the map releases it.

The additional bitmap is limited to 8,388,608 pixels (32 MiB of RGBA). Larger surfaces use the original direct rendering path. The two cases below add about 4.6 and 13.9 MiB respectively. These estimates exclude the existing overview, visible canvas, temporary drawing buffers and browser overhead.

## Drag measurements

Windows, headless Chromium 160.0.8195.19, production standalone builds, synthetic [61,206 plays](../tests/score-map.spec.ts) and [64,000 revisions](../tests/beatmap-explorer.spec.ts). Each cell shows animation frame callbacks per second before and after the change. The baseline was `d1d9aca`.

| Window in CSS pixels | Device scale | Map              | 100%    | 150%    | 225%      | 338%      | 506%      | 759%      |
| -------------------- | -----------: | ---------------- | ------- | ------- | --------- | --------- | --------- | --------- |
| 1500 × 960           |            1 | Score map        | 60 → 60 | 60 → 60 | 34.7 → 60 | 60 → 60   | 60 → 60   | 60 → 60   |
| 1500 × 960           |            1 | Beatmap Explorer | 60 → 60 | 60 → 60 | 29.7 → 60 | 60 → 60   | 60 → 60   | 60 → 60   |
| 1920 × 1080          |          1.5 | Score map        | 60 → 60 | 60 → 60 | 13.4 → 60 | 17.3 → 60 | 25.5 → 60 | 36 → 60   |
| 1920 × 1080          |          1.5 | Beatmap Explorer | 60 → 60 | 60 → 60 | 13.9 → 60 | 24.4 → 60 | 37.9 → 60 | 53.3 → 60 |

For each case, fit the map and use the wheel at its center to multiply zoom by 1.5 per step. Allow 250 ms to settle. Press at the center, dispatch 48 pointer moves of six CSS pixels right and two down, one per animation frame, then release. The canvases measured 1218 × 668 and 1638 × 788 CSS pixels. The [frame meter](performance.md) recorded one short drag per case. At 225% and device scale 1.5, the 95th percentile callback interval fell from 83.4 to 16.7 ms on Score map and from 100 to 16.8 ms on Beatmap Explorer. A strip repaint occasionally took longer than a cached frame. These numbers exclude initial zoom and layout, and cannot establish on-screen presentation rates in a native WebView2 window.

The [regression test](../tests/atlas-pan.spec.ts) compares panned pixels with fresh renders through reversals, diagonals, a large jump, resizing and zoom. It checks how many points the renderer revisits without requiring a particular test machine speed.
