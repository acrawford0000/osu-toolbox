"""Validate the installed score history offline. Only open SQLite on a private copy."""
import os
from pathlib import Path
import re
import shutil
import sqlite3
import stat
import subprocess
import sys
import tempfile


def signature(path, directory=False):
    meta = path.lstat()
    expected = stat.S_ISDIR if directory else stat.S_ISREG
    if not expected(meta.st_mode) or getattr(meta, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT:
        raise ValueError("Expected ordinary local profile files")
    if not directory and meta.st_nlink != 1:
        raise ValueError("Unexpected link to profile data")
    return meta.st_size, meta.st_mtime_ns, meta.st_ino, meta.st_dev


def manifest(folder, database, settings):
    for parent in folder.parents:
        signature(parent, True)
    signature(folder, True)
    if os.path.lexists(folder / (database + "-journal")):
        raise ValueError("Close Toolbox and retry after database recovery")
    names = [settings, database]
    if os.path.lexists(folder / (database + "-wal")):
        names.append(database + "-wal")
    return {name: signature(folder / name) for name in names}


def copy_database(source, dest, database, settings):
    before = manifest(source, database, settings)
    for name in before:
        with (source / name).open("rb") as src, (dest / name).open("xb") as dst:
            opened = os.fstat(src.fileno())
            if (opened.st_nlink != 1 or (opened.st_size, opened.st_mtime_ns, opened.st_ino, opened.st_dev) != before[name]):
                raise ValueError("Profile file changed while opening")
            shutil.copyfileobj(src, dst, length=1024 * 1024)
    if before != manifest(source, database, settings):
        raise ValueError("Score history changed during copy. Close Toolbox and retry.")
    db = sqlite3.connect(dest / database)
    try:
        if db.execute("pragma wal_checkpoint(TRUNCATE)").fetchone()[0] != 0:
            raise ValueError("Database snapshot busy")
        if db.execute("pragma quick_check").fetchall() != [("ok",)]:
            raise ValueError("Database snapshot failed integrity check")
    finally:
        db.close()


def main(binary, artwork):
    source = Path(os.environ["LOCALAPPDATA"]) / "dev.acrawford.osu-toolbox.folders" / "score-explorer-v1"
    with tempfile.TemporaryDirectory(prefix="scores-check-") as scratch:
        dest = Path(scratch).resolve()
        copy_database(source, dest, "library.sqlite", ".toolbox-profile")
        options = []
        if artwork:
            copy_database(source.parent, dest, "beatmaps-v1.sqlite", "game-folders-v1.json")
            options.append("--score-snapshot-artwork")
        result = subprocess.run(
            [binary, "--software", "--workflows", "--score-explorer", "--score-snapshot", "--capture", "--size=1200x760", *options],
            env=dict(os.environ, TOOLBOX_SCORE_SNAPSHOT=str(dest)),
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=240, text=True, errors="replace",
        )
        for line in result.stdout.splitlines():
            if re.fullmatch(
                r"Snapshot loaded [0-9]+ plays|Snapshot artwork loaded on page two|"
                r"Evidence score-explorer phase [0-9]+ elapsed \(ms\) [0-9]+|Passed score-explorer",
                line,
            ):
                print(line)
            elif "no matching cover loaded on page two" in line:
                raise RuntimeError("No matching cover loaded on page two")
        result.check_returncode()
        if not any(line.startswith("Snapshot loaded ") and line.endswith(" plays")
                   for line in result.stdout.splitlines()) or "Passed score-explorer" not in result.stdout:
            raise RuntimeError("The supplied build did not confirm the installed history workflow")
        if artwork and "Snapshot artwork loaded" not in result.stdout:
            raise RuntimeError("The supplied build did not confirm installed artwork")


if __name__ == "__main__":
    main(sys.argv[1], "--artwork" in sys.argv[2:])
