# Gameplay tags

## From a pattern to a score

Choose **Score Explorer → Explore scores → Gameplay tags** with an imported history. Choose a player and mode. The graph counts a played difficulty revision once, even if it has hundreds of plays or exists in several installations. It starts from all plays for that player and mode, before the other score filters.

- The center count covers maps with that tag. An outer count covers maps with both tags. A map can belong to several circles.
- Choose a circle to move it to the center. The tag selector also reaches tags outside the visible connections. Turn off **Include estimates** to work only with community labels.
- Use **Filter scores** to see matching plays. Existing search and collection filters still apply. Multiple plays can match one revision. Clear the tag filter to return to the broader results.
- **Analyze local maps** refreshes every player and mode. Completed batches survive cancellation. Reopen the graph to pick up another app's analysis. The operation reads installed map files without changing them or uploading scores.

The **Untagged** count includes maps with missing bytes or an unresolved checksum, conversions and maps without enough evidence. The whole-library line counts unique revisions across players and modes. A revision played in multiple modes can contribute to several mode totals. Converted plays never inherit a native map's tags.

### Check which maps lack labels

Select a player and **Tag mode**, then look below **Analyze local maps**. When any revisions lack tags, the table shows total played and untagged counts for each star range. Compare the share of untagged maps below your chosen cutoff with their share of all played maps. Check the **Low confidence** column separately. A large number of easy maps in the library can make that group look large even if the classifier labels most of them.

Each revision uses the latest rated no-mod play in the selected scope, falling back to its latest rated play with mods. These are played ratings. A revision with no rated play goes under **Unknown**. The table includes both sources of labels even when estimates are hidden in the graph.

- **Unprocessed** means the cache has no current result. Choose **Analyze local maps** to check file availability.
- **File unavailable** means no approved installation supplied the exact bytes. **Unsupported** means the analyzer could read the revision but could not process it. These checks apply to this run only. Reopening the graph loads saved results and lets you check files again.
- **Low confidence** means the model returned no labels, including when a map has fewer than 32 objects. This result is cached.
- **Conversion** means the native mode differs from the selected ruleset. **Unresolved hash** means the play lacks a usable revision identifier.

## Where labels come from

Community labels take precedence for the whole revision. Estimates apply only when a revision lacks community gameplay tags. The combined display keeps their origins separate. The [benchmark](gameplay-benchmark.md) compares the model's raw guesses with published tags **before** this preference is applied.

The offline snapshot covers 18,282 revisions. It contains lower-case MD5s and gameplay tag names from the [official osu! metadata database](https://assets.ppy.sh/client-resources/online.db.bz2) dated 2026-12-13, schema 3. SHA-256 of the uncompressed database is `1ebc7d5fc96856db5d263a5ec6bc9fe74f75bd4009ba099efefdd48ea2cdd610`. The row watermark is 2026-12-11 20:58:48 UTC. The [publisher](https://github.com/ppy/osu-onlinedb-generator/blob/master/Generator.cs) applies a vote threshold, so missing tags can mean insufficient votes. [osu!lazer](https://github.com/ppy/osu/blob/master/osu.Game/Beatmaps/LocalCachedBeatmapMetadataSource.cs) uses this metadata separately from the installed Realm database.

The extractor selects ranked, approved and loved difficulties with a known set ID. It keeps skillset, jumps, streams, tech, reading, gimmick and gameplay style categories. It excludes free-text map keywords. The application can use a newer compatible read-only `online.db` from a configured lazer installation. A confirmed withdrawal for a known checksum clears its old community labels and allows an estimate to appear. An absent checksum, invalid database or older snapshot preserves known labels.

## Reuse across apps

Run `pnpm capability gameplay`. In the shared profile, call `Profile::cached_pattern_tags` for the current history, or `Profile::pattern_tags` on a blocking worker with a progress and cancellation callback for explicit local analysis. Both desktop hosts use the same bridge. The worker joins revisions to the active player and mode, then computes counts and tag pairs. Avoid storing another copy of the scores.

The [shared catalog](beatmap-catalog.md) keeps `pattern_community` by exact MD5 with a source watermark, and `pattern_estimates` by MD5 and model version, including low-confidence results. These tables have no usernames, score IDs, file paths or map contents. Only verified lazer SHA-256 aliases resolve to MD5. The engine checks file access against approved roots, verifies the exact revision and analyzes at most 32 maps per batch, with a 16 MiB input target and an 8 MiB per-file limit.

For independent verified bytes call `osu_patterns::predict`. It returns a native mode and zero or more labels. Unsafe or unsupported input returns `None`. Modifiers, filenames, scores, votes and online IDs are excluded from prediction.

| Native mode  | Evidence                                                                                              | Model                         |
| ------------ | ----------------------------------------------------------------------------------------------------- | ----------------------------- |
| osu!standard | Beat-relative timing, spacing scaled by circle size, slider travel, turns, runs and local peaks       | Six boosted tree classifiers  |
| osu!taiko    | Drum color sequences, finishers, rapid notes and sustained rhythm runs                                | Seven rule-based labels       |
| osu!catch    | Horizontal travel relative to catcher size, slider exits, changes in direction and sustained movement | Five rule-based labels        |
| osu!mania    | Columns, repeated notes, chord transitions, held notes and rhythm density                             | Five boosted tree classifiers |

Rules cover taiko and catch while labeled examples are scarce. All modes can decline to predict. The current minimum is 32 hit objects. **Estimates are experimental**, particularly in the three smaller samples. See [per-mode results](gameplay-benchmark.md) before using them for recommendations.

## Reproduce a local evaluation

The app ships Rust inference and the model weights. Python is only for offline dataset preparation, training and reporting. Keep manifests, paths, maps and databases in a private folder outside the checkout. Use a trusted local snapshot and one approved root per Songs or lazer files directory. The following example uses shell redirection in Bash.

```bash
python tooling/patterns/prepare.py "$WORK/online.db" \
  --export "$WORK/community.tsv" --library "$WORK/library.sqlite" \
  --root "$SONGS" --root "$LAZER_FILES" --manifest "$WORK/revisions.jsonl"
cargo build --release --locked -p osu-patterns --example measure
target/release/examples/measure --predict < "$WORK/revisions.jsonl" > "$WORK/predictions.jsonl"
python tooling/patterns/evaluate.py "$WORK/revisions.jsonl" "$WORK/predictions.jsonl"
```

To fit a candidate, use a private environment with scikit-learn 1.7.2 and NumPy 2.3.4. Training exports scalar tree nodes. Only the optional training script uses these packages.

```bash
target/release/examples/measure < "$WORK/revisions.jsonl" > "$WORK/features.jsonl"
python tooling/patterns/train.py "$WORK/revisions.jsonl" "$WORK/features.jsonl" "$WORK/candidate.model"
```

When replacing weights, extraction logic or thresholds, update `osu_patterns::VERSION`, rebuild the helper and rerun the prediction and evaluation steps on held-out sets. The model file is `crates/osu-patterns/src/native.model`. A community refresh also requires validating the schema, vocabulary, source date, watermark and checksum before replacing the TSV. Keep the derivative data notice current.
