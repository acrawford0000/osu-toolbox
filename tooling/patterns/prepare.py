"""Offline preparation only. No map paths, scores or identifiers go into the fitted model."""
import argparse
import collections
import hashlib
import json
import re
import sqlite3
from pathlib import Path


def read_only(path):
    db = sqlite3.connect(path.resolve(strict=True).as_uri() + "?mode=ro", uri=True)
    db.execute("PRAGMA query_only=ON")
    db.execute("PRAGMA trusted_schema=OFF")
    db.execute("BEGIN")
    return db


def labels(snapshot):
    groups = {"skillset", "jumps", "streams", "tech", "reading", "gimmick"}
    result = collections.defaultdict(set)
    sets = {}
    for md5, set_id, tag, tag_id in snapshot.execute("""
        SELECT lower(b.checksum), b.beatmapset_id, trim(t.name), t.id FROM beatmap_tags x
        JOIN osu_beatmaps b USING(beatmap_id) JOIN tags t ON t.id=x.tag_id
        WHERE b.approved IN (1,2,4) AND b.beatmapset_id > 0
    """):
        if tag.partition("/")[0] in groups or (tag_id >= 72 and tag.startswith("style/")):
            if not re.fullmatch("[a-f0-9]{32}", md5) or not re.fullmatch(r"[a-z]+/[a-zA-Z0-9 +\-]+", tag):
                raise ValueError("Unexpected snapshot row")
            result[md5].add(tag)
            sets[md5] = set_id
    return result, sets


def partition(set_id):
    # Same set always in the same partition, including unplayed siblings.
    if not set_id:
        return "unknown"
    bucket = int(hashlib.sha256(f"patterns-v1/{set_id}".encode()).hexdigest(), 16) % 20
    return "test" if bucket < 5 else "validation" if bucket < 8 else "train"


def manifest(library, output, roots, tags, sets):
    dirs = [p.resolve(strict=True) for p in roots]
    played = collections.defaultdict(set)
    for key, mode in library.execute("""
        WITH plays AS (
          SELECT id, lower(json_extract(data,'$.mapHash')) AS hash,
                 json_extract(data,'$.mode') AS mode, json_extract(data,'$.source') AS client
          FROM scores
        )
        SELECT DISTINCT CASE length(p.hash) WHEN 64 THEN v.md5 ELSE p.hash END, p.mode
        FROM plays p LEFT JOIN verified_revisions v
          ON p.client='lazer' AND length(p.hash)=64 AND v.sha=p.hash
        WHERE p.mode IN (0,1,2,3) AND NOT EXISTS (
          SELECT 1 FROM score_links l JOIN scores c ON c.id=l.canonical_id
          WHERE l.alias_id=p.id AND NOT EXISTS (
            SELECT 1 FROM score_links a WHERE a.alias_id=c.id))
    """):
        if key:
            played[key].add(mode)
    seen = set()
    stats = collections.Counter()
    with output.open("w", encoding="utf-8") as dest:
        for md5, path in library.execute("SELECT hash,path FROM beatmap_files WHERE present=1 ORDER BY hash,path"):
            if md5 in seen or (md5 not in played and md5 not in tags):
                continue
            try:
                source = Path(path.removeprefix("\\\\?\\")).resolve(strict=True)
                if not any(source.is_relative_to(p) for p in dirs):
                    continue
                if not source.is_file() or source.stat().st_size > 8 * 1024 * 1024:
                    continue
            except OSError:
                continue
            group = sets.get(md5, 0)
            row = dict(hash=md5, path=str(source), set=group, split=partition(group),
                       labels=sorted(tags.get(md5, [])), played_modes=sorted(played.get(md5, ())))
            print(json.dumps(row), file=dest)
            seen.add(md5)
            stats[md5 in played, row["split"]] += 1
    print("Local candidates before checksum and mode verification", stats)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("snapshot", type=Path)
    parser.add_argument("--export", type=Path)
    parser.add_argument("--library", type=Path)
    parser.add_argument("--manifest", type=Path)
    parser.add_argument("--root", action="append", type=Path)
    args = parser.parse_args()
    tags, sets = labels(read_only(args.snapshot))
    if args.export:
        with args.export.open("w", encoding="utf-8", newline="\n") as out:
            for key, values in sorted(tags.items()):
                print(key, ",".join(sorted(values)), sep="\t", file=out)
        print(len(tags), "community revisions")
    if args.manifest and args.library and args.root:
        manifest(read_only(args.library), args.manifest, args.root, tags, sets)
