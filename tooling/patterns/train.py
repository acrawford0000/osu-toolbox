"""Fit the small native models offline. Never open the held-out samples to choose thresholds."""
import argparse
import json
import os
from pathlib import Path

os.environ.setdefault("OMP_NUM_THREADS", "4")
import numpy as np
from sklearn.ensemble import HistGradientBoostingClassifier
from sklearn.model_selection import GroupKFold
from sklearn.base import clone


def fit(rows, mode):
    train = [r for r in rows if r["mode"] == mode and r["split"] == "train"]
    valid = [r for r in rows if r["mode"] == mode and r["split"] == "validation"]
    if mode == 3:
        # Reserve every mapset with a played native mania chart. Use grouped
        # out-of-fold calibration on the remaining install-only sets.
        exclude = {r["set"] for r in rows if r["mode"] == 3 and 3 in r["played_modes"]}
        train = [r for r in rows if r["mode"] == 3 and r["set"] not in exclude]
        valid = train
        groups = np.array([r["set"] for r in train])
    else:
        assert not set(r["set"] for r in train).intersection(r["set"] for r in valid)
    x = np.array([r["x"] for r in train], dtype=np.float32)
    v = np.array([r["x"] for r in valid], dtype=np.float32)
    print("Fit", mode, len(x), "validation", len(v))
    models = []
    for tag in sorted({tag for row in train for tag in row["labels"]}):
        y = np.array([tag in r["labels"] for r in train])
        ref = np.array([tag in r["labels"] for r in valid])
        if y.sum() < (60 if mode == 0 else 25) or ref.sum() < (15 if mode == 0 else 6):
            continue
        model = HistGradientBoostingClassifier(
            learning_rate=0.085, max_iter=80, min_samples_leaf=25 if mode == 0 else 10,
            max_leaf_nodes=9 if mode == 0 else 5, l2_regularization=2.0,
            early_stopping=False, random_state=42,
        ).fit(x, y)
        if mode == 0:
            logits = model.decision_function(v)
        else:
            logits = np.zeros(len(y))
            for fit_idx, val_idx in GroupKFold(n_splits=5).split(x, y, groups):
                block = clone(model).fit(x[fit_idx], y[fit_idx])
                logits[val_idx] = block.decision_function(x[val_idx])
        # Prioritize matches. A tag not reaching the publication threshold may
        # still be present musically. Report apparent precision against votes.
        choices = []
        for p in np.arange(0.32 if mode == 0 else 0.18, 0.91, 0.02):
            threshold = float(np.log(p / (1-p)))
            mask = logits >= threshold
            tp = int((mask & ref).sum())
            precision = tp / max(1, int(mask.sum()))
            recall = tp / int(ref.sum())
            f1 = 2 * tp / int(mask.sum() + ref.sum())
            if precision >= (0.60 if mode == 0 else 0.47) and f1 >= 0.48 and tp >= 10:
                choices.append((f1, precision, recall, threshold))
        if not choices:
            print("  abstain", tag, int(y.sum()), int(ref.sum()))
            continue
        f1, precision, recall, threshold = max(choices)
        print(" ", tag, int(y.sum()), int(ref.sum()), "P/R/F1", *(round(x, 3) for x in (precision,recall,f1)))
        trees = []
        for predictor, in model._predictors:
            # [feature index, threshold or leaf value, left child, right child]
            trees.append([[0, float(n["value"]), 0, 0] if n["is_leaf"] else
                          [int(n["feature_idx"]), float(n["num_threshold"]), int(n["left"]), int(n["right"])]
                          for n in predictor.nodes])
        models.append(dict(tag=tag, intercept=float(model._baseline_prediction[0, 0])-threshold, trees=trees))
    if not models:
        raise ValueError("No validated tags")
    return dict(width=x.shape[1], labels=models)


if __name__ == "__main__":
    arg = argparse.ArgumentParser()
    arg.add_argument("manifest", type=Path)
    arg.add_argument("features", type=Path)
    arg.add_argument("model", type=Path)
    args = arg.parse_args()
    with args.manifest.open(encoding="utf8") as f:
        fit_rows = {r["hash"]: r for r in map(json.loads, f) if r["labels"]}
    with args.features.open(encoding="utf8") as f:
        rows = [dict(fit_rows[r["hash"]], **r) for r in map(json.loads,f) if r["hash"] in fit_rows]
    rows = [r for r in rows if r["mode"] in (0,3) and r["x"][0 if r["mode"] == 0 else 1] >= 32]
    weights = dict(standard=fit(rows,0), mania=fit(rows,3))
    args.model.write_text(
        json.dumps(weights, allow_nan=False, separators=(",", ":")) + "\n",
        encoding="utf8", newline="\n",
    )
