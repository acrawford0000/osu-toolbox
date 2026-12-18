# How well do the gameplay estimates agree with community tags?

Windows measurement on 2026-12-18 with model `native-20261218.1` and the December 13 [community snapshot](gameplay-tags.md). This is one library across four installations, with all players selected. Results describe that library. They cannot establish how well the model generalizes to other players or maps with no votes.

## What the graph adds

A hidden desktop run used a private copy of 61,239 distinct plays. All four mode graphs loaded. Filtering from the mania graph opened the matching scores. The first analysis took 19.8 seconds in the Windows debug build. Two repeat analyses took 1.6 and 2.1 seconds including the UI. Timing varies with disk cache and machine load. After import, the shared catalog returned the same 9,279 tagged revisions. All pre-existing catalog tables matched their backup row for row.

| Mode                  | Played revisions | Community | Additional estimates | Tagged | Coverage |
| --------------------- | ---------------: | --------: | -------------------: | -----: | -------: |
| osu!standard          |           12,131 |     3,624 |                4,737 |  8,361 |    68.9% |
| osu!taiko             |            1,349 |         8 |                  441 |    449 |    33.3% |
| osu!catch             |              268 |         0 |                   80 |     80 |    29.9% |
| osu!mania             |            1,325 |       141 |                  248 |    389 |    29.4% |
| Distinct across modes |           14,826 |     3,773 |                5,506 |  9,279 |    62.6% |

The denominator includes conversions and unresolved maps. The same hash played in two modes appears in each of their totals. Only its native mode is eligible for a label. Across the whole history, 3,283 revisions lacked strong enough evidence, 2,113 were unresolved and 151 had only converted plays. A repeat analysis reused 8,789 model decisions including abstentions.

## Method

The benchmark runs **raw Rust predictions** for exact, readable, native revisions with community labels. The application prioritizes the community result on those maps, so evaluating the merged display would measure agreement with itself. The benchmark requires verified file bytes. Standard community matches can appear in the graph from a known exact checksum even when the file is missing. This accounts for part of the difference between scored and displayed coverage.

The reference can omit legitimate patterns. Precision is the share of predicted labels also published. Recall is the share of published labels recovered. F1 balances both by dividing twice the matches by the sum of predicted and published counts. Pooled scores add the counts across supported labels first. An empty prediction still costs recall. A dash means the denominator is zero.

- **Standard** trained on 3,700 local tagged difficulties and selected thresholds on 950 others. The played test sample covered 866 difficulties from 556 different mapsets. A hash of the mapset ID keeps siblings together in disjoint training, validation and test sets. The model abstained on 71 test difficulties.
- **Mania** trained on 412 install-only difficulties, using five folds grouped by mapset to choose thresholds. The final fit excluded the sets represented by the 141 labeled played charts from 109 sets. An earlier prototype was evaluated on a subset of these charts. Treat this as a development result until a fresh external test. The model abstained on 49.
- **Taiko** had just eight labeled played maps. The rule model abstained on two. On a separate 23 tagged native difficulties with no native plays, 16 of 47 predictions matched 24 published tags, for 45.1% F1.
- **Catch** had zero labeled native maps with plays. On four other installed native difficulties the rule model matched two of four published tags with ten predictions, for 28.6% F1. This very small check suggests overprediction. A played-map F1 is unavailable.

## Comparison with a published Rust analyzer

We evaluated [osu-map-analyzer 0.2.9](https://github.com/yorunoken/osu-map-analyzer-lib/tree/b9133d7d7ce15a47e6b23423341bdf51d4bcbe57) on the same 866 standard difficulties. The two programs overlap on Jumps and Streams. We chose the external analyzer's best output and per-label cutoffs on the 950 validation difficulties before measuring the test set. Density won for both labels, with cutoffs 0.07165109 and 0.12692308 respectively. We also reviewed [a classifier trained on Echo categories](https://github.com/AliKhairy/osu-beatmap-classifier/blob/main/VERIFIED.md). Its targets differ from the community labels used here. Neither project is a runtime dependency.

| Supported labels         | Toolbox F1 | External F1 | Difference in points, paired 95% interval |
| ------------------------ | ---------: | ----------: | ----------------------------------------: |
| Jumps                    |      91.1% |       82.0% |                      +9.1 (+6.8 to +11.7) |
| Streams                  |      74.5% |       64.1% |                     +10.3 (+5.4 to +15.4) |
| Jumps and Streams pooled |      87.2% |       77.5% |                      +9.6 (+7.3 to +12.1) |

Toolbox matched 607 of 709 reference tags from 684 predictions. The external analyzer matched 569 from 759 predictions. The intervals resample whole test mapsets with replacement 10,000 times using the same draw for both models, seed 20261217. They omit uncertainty from retraining and from the votes themselves. Adding Alt to the two Toolbox labels gave 84.2% pooled F1.

With verified bytes already in memory, median decode and prediction time was 0.474 ms for Toolbox and 0.635 ms for the external analyzer. The 95th percentiles were 1.446 and 2.102 ms. Both ran single-threaded in one Windows release benchmark with alternating execution order and three measurements per difficulty. The external analysis included its required map clone. Disk reads and checksum verification were excluded.

## Played difficulties by label

### osu!standard

| Label                  | Published | Estimated | Matched | Precision | Recall |    F1 |
| ---------------------- | --------: | --------: | ------: | --------: | -----: | ----: |
| skillset/alt           |        81 |        80 |      47 |     58.8% |  58.0% | 58.4% |
| skillset/jumps         |       535 |       525 |     483 |     92.0% |  90.3% | 91.1% |
| skillset/streams       |       174 |       159 |     124 |     78.0% |  71.3% | 74.5% |
| streams/bursts         |       264 |       275 |     187 |     68.0% |  70.8% | 69.4% |
| streams/spaced streams |        42 |        23 |      20 |     87.0% |  47.6% | 61.5% |
| streams/stamina        |        61 |        55 |      36 |     65.5% |  59.0% | 62.1% |
| All supported labels   |      1157 |      1117 |     897 |     80.3% |  77.5% | 78.9% |

### osu!mania

| Label                | Published | Estimated | Matched | Precision | Recall |    F1 |
| -------------------- | --------: | --------: | ------: | --------: | -----: | ----: |
| skillset/speedjack   |        22 |         9 |       4 |     44.4% |  18.2% | 25.8% |
| streams/stamina      |        33 |        39 |      17 |     43.6% |  51.5% | 47.2% |
| style/chordjack      |        48 |        41 |      30 |     73.2% |  62.5% | 67.4% |
| style/handstream     |        12 |         3 |       1 |     33.3% |   8.3% | 13.3% |
| style/jumpstream     |        38 |        24 |      12 |     50.0% |  31.6% | 38.7% |
| All supported labels |       153 |       116 |      64 |     55.2% |  41.8% | 47.6% |

### osu!taiko

| Label                | Published | Estimated | Matched | Precision | Recall |    F1 |
| -------------------- | --------: | --------: | ------: | --------: | -----: | ----: |
| skillset/streams     |         1 |         2 |       1 |     50.0% | 100.0% | 66.7% |
| streams/bursts       |         2 |         5 |       1 |     20.0% |  50.0% | 28.6% |
| streams/speed        |         4 |         1 |       1 |    100.0% |  25.0% | 40.0% |
| streams/stamina      |         1 |         1 |       0 |      0.0% |   0.0% |  0.0% |
| skillset/tech        |         1 |         3 |       1 |     33.3% | 100.0% | 50.0% |
| style/finisher-heavy |         0 |         0 |       0 |         — |      — |     — |
| style/mono-heavy     |         0 |         0 |       0 |         — |      — |     — |
| All supported labels |         9 |        12 |       4 |     33.3% |  44.4% | 38.1% |

## Reproduction and priorities

Follow the [offline evaluation steps](gameplay-tags.md#reproduce-a-local-evaluation). The weights in Git have SHA-256 `01aa432c208bca9a3880569cb3e8f62e9352f9ccdc7025a374342d086bb41a5d` with LF line endings. The measured Windows artifact has the same JSON with a final CRLF and SHA-256 `164f44021c633a10bd8783fa59ec398e8d01e0bd2acfc2ddde0e5a1add44921a`. Only aggregate results are included here. Exact counts require the same private installed maps and history.

Collect independent catch and taiko samples first. Recheck mania handstream and speedjack on new sets. Keep the community-only switch available while assessing improvements. Test conversions as a separate problem before using their movement patterns.
