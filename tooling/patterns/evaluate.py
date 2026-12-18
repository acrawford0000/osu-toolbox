"""Compare raw Rust estimates on exact native maps with published tags.

A missing vote is not proof that a pattern is absent. Do not score merged
community results against themselves. This reads only aggregate features,
a private local manifest, and the exact Rust prediction output.
"""
import argparse
import json
from pathlib import Path

MECHANICAL = {
    1: ["skillset/streams", "streams/bursts", "streams/speed", "streams/stamina",
        "skillset/tech", "style/finisher-heavy", "style/mono-heavy"],
    2: ["tech/jump", "tech/wiggles", "tech/antiflow", "tech/flow", "gimmick/long sliders"],
}


def measure(rows, targets):
    expected = predicted = matched = 0
    for row in rows:
        actual = set(row["labels"]) & targets
        output = set(row["prediction"]) & targets
        expected += len(actual)
        predicted += len(output)
        matched += len(actual & output)

    def ratio(x, n):
        return round(x / n, 5) if n else None

    return dict(expected=expected, predicted=predicted, matched=matched,
                precision=ratio(matched, predicted), recall=ratio(matched, expected),
                f1=ratio(2 * matched, predicted + expected))


def summarize(rows, mode, tags):
    native = [r for r in rows if r["mode"] == mode]
    played = [r for r in native if mode in r["played_modes"]]
    refs = [r for r in played if r["labels"] and (mode != 0 or r["split"] == "test")]
    if mode == 0:
        fit = {r["set"] for r in native if r["split"] in ("train", "validation")}
        assert fit.isdisjoint(r["set"] for r in refs)
    names = set(tags)
    assert all(set(r["prediction"]) <= names for r in native)
    result = dict(played=len(played), official=sum(bool(r["labels"]) for r in played),
                  new=sum(bool(r["prediction"]) and not r["labels"] for r in played),
                  benchmark=len(refs), mapsets=len({r["set"] for r in refs}),
                  abstained=sum(not r["prediction"] for r in refs),
                  all=measure(refs, names), labels={t:measure(refs,{t}) for t in tags})
    if mode in MECHANICAL:
        # Sparse secondary check, kept out of the played-map totals.
        extra = [r for r in native if r["labels"] and mode not in r["played_modes"]]
        result["unplayed"] = dict(maps=len(extra), **measure(extra, names))
    if mode == 0:
        result["pair"] = measure(refs, {"skillset/jumps", "skillset/streams"})
        result["trio"] = measure(refs, {"skillset/jumps", "skillset/streams", "skillset/alt"})
    return result


if __name__ == "__main__":
    arg = argparse.ArgumentParser()
    arg.add_argument("manifest", type=Path)
    arg.add_argument("predictions", type=Path)
    args = arg.parse_args()
    models = json.loads((Path(__file__).parents[2] / "crates/osu-patterns/src/native.model").read_bytes())
    tags = {**MECHANICAL, 0:[v["tag"] for v in models["standard"]["labels"]],
            3:[v["tag"] for v in models["mania"]["labels"]]}
    with args.manifest.open(encoding="utf8") as f:
        manifest = {row["hash"]:row for row in map(json.loads, f)}
    with args.predictions.open(encoding="utf8") as f:
        rows = [dict(manifest[r["hash"]], **r) for r in map(json.loads, f)]
    assert len({r["hash"] for r in rows}) == len(rows)
    print(json.dumps([summarize(rows,m,tags[m]) for m in range(4)], indent=2))
