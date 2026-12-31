# PP Counter designs

Each new design gets a folder and one `design.json` file. Copy an example from [tosu](tosu) or [JKPS](jkps). The six older hand-drawn designs remain in the [renderer](../../modules/pp-counter/src/counter.js).

```json
{
  "id": "midnight",
  "name": "Midnight",
  "style": "triangles",
  "color": "#142544",
  "text": "#73e1ff"
}
```

- The folder name and ID must match. Start with a lowercase ASCII letter and use up to 24 lowercase ASCII letters, digits or hyphens. Keep IDs unique. Avoid the reserved `custom-` prefix and the six legacy names. Use a new ID for a materially different design to protect saved preferences.
- Names can contain letters, numbers, spaces, periods, hyphens and underscores, up to 48 UTF-8 bytes. Colors are six hex digits after `#`. These five fields are the entire format. No scripts, URLs, paths or extra fields.
- Put `classic`, `sakura` or `triangles` under `tosu`. The first color sets the base and the second sets the accent. Each uses the built-in 360 × 108 renderer. New rendering behavior needs a Toolbox update.
- Put `jkps` under `jkps`. The colors tint the buttons and text. These are color presets, separate from external packages with textures or fonts.

## Publish

From the repository root run `node assets/counters/reindex.mjs` and `node assets/counters/reindex.mjs --check`. Commit the folders and generated `index.json` together. Once published on `main`, compatible desktop clients request that file once per startup. No new release is needed for additional presets. The index accepts up to 128 items and 128 KiB. Keep the older IDs in the catalog.

## Try a design locally

In desktop PP Counter choose **Discover more → Open custom folder**. Create `tosu/midnight/design.json` under that folder with the example above and restart Toolbox. The same structure works for JKPS. The scanner checks up to 64 directory entries per category and at most 4 KiB per file. Use regular local folders and files. Invalid entries are skipped. Local IDs get a private prefix so they can coexist with catalog names. Remove a local design folder and restart to remove that entry from the gallery.
