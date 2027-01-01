# Music and collections

## Listen from any app in the Toolbox window

1. Open **Browse music** in the sidebar. On a narrow window open navigation first. Add or reconnect folders in **Global Settings → Game installations**. If a scan is in progress, leave the library open. It updates when Toolbox publishes the new data.
2. Search by title or artist, including romanized names. Use **Collection client** to narrow the collection list to **osu!stable** or **osu!lazer**. This keeps your search and current queue. If the selected collection is hidden, the picker returns to **All songs**. Choose the exact installation even when two collections have the same name. Pick a track, **Play all** or **Shuffle**. The collection count includes missing difficulties. Only installed songs with accessible audio can play. Several difficulties that use the same audio file appear once.
3. Open Score Explorer, inspect a play and choose **Play song**. The old audio continues until the replacement starts. The chosen track takes over temporarily. **Previous song** returns to the interrupted queue, and **Next song** continues forward. Switching apps or floating and docking the player keeps the current track. Stop releases it.
4. To reread collection membership alone, use **Filters → Refresh collections** in Score Explorer. A changed queue is cleared with a notice while its current song continues. Unchanged queues keep their position. If a saved filter points at a changed list, select the new revision or remove the filter.

The browser preview supplies fictional music and collections. Desktop uses your local profile. The sample in Score Explorer also has its own generated tracks. A closed score database alone grants no access to its original game folder. The Chart inside Toolbox uses the same player as every other app in the window.

**Global Settings → [Japanese song titles](toolbox.md#japanese-song-titles)** changes the labels of the playing song and browser results together. Hover over a converted title for its original spelling. Searching either form works in every display mode and keeps the same audio identifiers and queue order.

## When the library changes

Stay on Toolbox Home after opening the app. Approved installations are checked in the background. A stable installation with only a Songs folder can supply music without any scores. If Toolbox asks you to choose an older score history, the delayed library check uses temporary storage and leaves that choice to you.

The visible Toolbox window checks for a new publication every five seconds and after its own background checks. A new song or a changed collection refreshes an open Music browser, including changes published by another window. The current track keeps playing. An unchanged queue keeps its position. If a replacement song is still loading, it starts only if its queue still matches your selection. An unrelated collection edit won’t interrupt the switch.

With the installation disconnected you can still browse the last complete index, but playback requires an accessible copy of the audio. If only some installations are online, the next inventory lists available songs. Reconnect the drive and use **Refresh library** in Beatmap Explorer for an immediate retry. A missing or unreadable collection file keeps the previous list. A readable empty collection database clears it.

## Add a music action to a program

Use `pnpm capability shuffle`, `pnpm capability collection` and [BACKEND.md](../BACKEND.md). Toolbox and standalone Score Explorer each configure `playback.configure(music)` once in their root using the [native bridge](../packages/score-bridge/src/index.ts). A new embedded app only needs the shared [AppShell](../packages/ui/src/components/AppShell.svelte) and an existing, indexed [Song](../packages/ui/src/music.ts).

```ts
import { playback, type Song } from '@osu-toolbox/ui';

export async function playFromMap(song: Song) {
  return playback.playSong(song);
}
```

Use the exact difficulty MD5 as the opaque song ID. Do not pass a file path or guess a match from artist, title, beatmap set or online ID. A score ID is only a fallback for older imports that have no indexed song. Keep the controller alive when an app hides. The shared player owns playback state, load cancellation and object URL cleanup. A newer request wins. Automatic advancement tries up to three unavailable rows before stopping with a message. Volume and the shared title preference persist across launches. The queue stays in memory.

Pass the source `title`, optional `titleRomanized` and optional `titleReading` through to the player. Use `songTitle(song)` from `@osu-toolbox/ui` at display time so changing the shared preference can relabel an existing track.

## Shared data and memory

| Job               | Owner and contract                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| ----------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Raw membership    | [osu-stable](../crates/osu-stable/src/collections.rs) reads a bounded `collection.db`. [osu-lazer](../runtime/lazer/COLLECTIONS.md) reads a verified private snapshot, using Rust for supported format 24 layouts. Full media and collection reads share one copy. No adapter writes to the installation.                                                                                                                                                                                                                           |
| Index and refresh | [Profile](../crates/score-engine/src/collections.rs) stores ordered 16-byte members, including repeats and missing maps. Stable identities combine installation, name and occurrence. Lazer uses the installation and collection UUID. Failed sources keep their last complete list. A valid empty result clears it.                                                                                                                                                                                                                |
| Score filters     | Send only the selected list's sorted, unique hashes to the [worker](../packages/score-queries/src/collection.ts) with its revision. Match the exact difficulty before sorting, grouping or export. SHA-only references can use an MD5 verified from the original bytes. Keep the source record intact.                                                                                                                                                                                                                              |
| Library refresh   | [Map indexing](../crates/score-engine/src/maps.rs) shares folder roots and keeps a temporary path and stamp inventory for incremental scans. Music-only refresh skips the full score projection and calculator map. The [song index](../crates/score-engine/src/music.rs) streams installed map rows into SQLite. Identical revision copies prefer the first accessible path. Files copied under different paths with different map hashes may appear separately.                                                                   |
| Listening         | The [music browser](../packages/ui/src/components/MusicBrowser.svelte) requests 12 results at a time. [Playback](../packages/ui/src/components/playback.svelte.ts) keeps a query, cursor, current song, optional first song and shuffle seed. SQLite supplies ordered pages. No second song list or decoded library is kept by each app. Native audio reads are serialized and limited to 32 MiB per file. WebView decoding can use more memory. During a handoff both the current track and a muted replacement may briefly exist. |

## Review and verification

The workflow and component reviews kept the established sidebar, floating controls, dialog and Filters panel. [ListenOsu](https://github.com/narusenia/listenosu) illustrates why unplayed maps belong in the player. [Difficulty membership](https://github.com/ppy/osu/issues/34697) and [shuffle history](https://github.com/strawberrymusicplayer/strawberry/issues/1353) informed the exact revision rule and reversible queue tests. The UI showcase includes the player in History. The Toolbox browser preview exercises the full music provider.

Run `pnpm verify` and the [prepared Realm checks](../runtime/lazer/README.md). See [synthetic music tests](../crates/score-engine/tests/music.rs), [playback tests](../tests/playback.spec.ts) and [Score Explorer tests](../tests/score-explorer.spec.ts). Test a new adapter against generated fixtures before using an authorized closed installation. The [native measurements](../runtime/lazer/README.md#measurements) cover scores, media and collections. They exclude SQLite indexing, the UI and audio decoding.

### Paging benchmark

Run `cargo test --release --locked -p score-engine --test music measure_large_library_pages -- --ignored --nocapture` to seed a temporary 100,000-song SQLite projection and time the public API. Each case checks the result, warms up once and reports a median over seven calls. The test has no hardware-specific timing threshold.

A Windows x64 release probe using the same generated titles, integer keys and query parameters measured the following. A separate process ran each case while other build jobs were active. Treat the timings as local observations.

| Request                            |  Median |
| ---------------------------------- | ------: |
| First 12 songs                     |  4.2 ms |
| First page of 1,000 artist matches | 20.7 ms |
| First shuffled song                | 11.5 ms |
| Shuffled song at offset 50,000     | 59.5 ms |

The deep lookup took 597 ms when SQLite sorted titles and other song data. Sorting two integer keys and fetching the final page reduced that cost. The sample excludes filesystem scans, JSON transport, WebView rendering and decoding. A refresh still needs temporary memory for the scan inventory. A very deep shuffle can still require a temporary SQLite sort.
