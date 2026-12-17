# Four-folder benchmark · December 17, 2026

Measured on Windows x64 with release builds. The baseline is `4dd1de0`. Each build used fresh disposable profiles and the same four real, read-only game folders. Only two folders contain map libraries. The other two supply score history. No machine paths, user records or game assets are included here.

The benchmark used the native APIs behind the desktop commands. The first profile ran a fresh incremental scan and waited for the calculator, then an unchanged scan and an explicit music refresh. Next it searched for Guinea Pig Bridge and browsed the first page of 40 sets three times per installation. The second profile opened with separate history, queried music and searched sets before an explicit refresh. The after build also checked exact map and audio access, installation filters and uncached verification. Timings exclude extra correctness checks. This measures engine operations, excluding webview rendering and audio output.

## Repeat use

| Operation                            |   Before |  Shared |
| ------------------------------------ | -------: | ------: |
| Stable set search                    |  19.2 ms |  7.6 ms |
| Lazer set search                     | 346.0 ms | 13.2 ms |
| Stable first page · all sets         |   1.11 s | 41.4 ms |
| Lazer first page · all sets          | 447.7 ms |  7.0 ms |
| Stable verification · 6 difficulties |  11.9 ms | 12.4 ms |
| Lazer verification · 6 difficulties  |  12.0 ms | 11.9 ms |

## First use

| Operation                        |   Before |  Shared |
| -------------------------------- | -------: | ------: |
| New profile · four folders       |  43.68 s | 49.20 s |
| Including background calculator  |  56.35 s | 61.85 s |
| Unchanged scan                   |   6.51 s |  6.39 s |
| Unchanged · including calculator |   6.96 s |  6.84 s |
| Explicit music refresh           |  17.58 s | 15.04 s |
| First stable set search          |  19.0 ms | 37.6 ms |
| First lazer set search           | 344.4 ms |  1.92 s |

## Second app

| Operation              |   Before |  Shared |
| ---------------------- | -------: | ------: |
| Stable set search      |  18.5 ms |  7.6 ms |
| Lazer set search       | 377.2 ms | 12.9 ms |
| Explicit music refresh |  25.98 s | 17.95 s |

The second app initially returned zero songs before the change. The new app could page **16,534 songs in 6.0 ms** and **63,768 distinct map revisions in 6.4 ms** without importing scores. These are first-page and total-count timings. Reading the entire catalog into memory was never required.

## Changes and trade-offs

- The shared publication makes initial import more expensive. It also adds 195.5 MiB on disk. The primary host used 375.8 MiB privately. The second host's private file reached 211.7 MiB after a manual refresh. Retaining private staging protects existing profile formats and resumable imports.
- The first lazer search builds the full preview index once per Realm revision. It takes about 1.57 seconds longer. Repeat search amortizes that cost after roughly five more similar queries. Stable checks folder membership and uses saved revision metadata when current. Both clients re-read selected files for verification.
- Initial shared-index testing found slow filters. Ordering the search projection by title and adding an installation-specific index cut a title and mapper search from 287.2 to 46.6 ms and the slowest empty folder result from 1,275.4 to 2.3 ms. The two populated folders returned a first page and count in 10.6 and 9.7 ms.
- Sampled peak working set for the complete process went from 557.2 to 553.4 MiB. Do not infer a meaningful memory reduction from one run.
- Repeat timings average requests two and three. Other rows represent one measured operation per build. The filesystem was already warm. Background load and OS caching were uncontrolled. An initial cold-filesystem baseline took 284.2 seconds with concurrent disk activity. That outlier was excluded from the comparison. Small differences may be noise.

## Integrity checks

- Both builds showed 61,244 plays. Exact record comparisons passed for 72,534 raw scores, 11,290 duplicate links, 65,455 calculator results, 106,579 installed map locations, 51,211 SHA-to-MD5 links, 63,369 song mappings, 16,534 song assets, 99 collections and 15,704 membership rows. Both music refreshes reported one warning. No personal history was copied into the shared database. SQLite's quick check passed.
- The stable installation held 55,368 map files and 55,069 distinct revisions. Lazer held 51,211. Exact MD5 deduplication across both left 63,768 distinct revisions. There were 11,820 selectable stable sets and 11,173 lazer sets.
- The Sotarks set had six difficulties and 15 loaded assets in both clients. The selected map and audio bytes resolved for every revision. All six cached and uncached report comparisons matched field for field, with 28 findings each. One previously calculated rating was usable on the first stable check. All six were hits on subsequent checks. The checks themselves took about 12 ms either way.
