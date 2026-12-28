"""Read-only comparison of two local replay-renderer source trees."""
import argparse
import hashlib
import os
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
CRATE = "crates/replay-renderer"


def git(root, *args):
    return subprocess.check_output(["git", "-C", root, *args], timeout=30)


def snapshot(root):
    if git(root, "rev-parse", "--show-prefix").strip() or not (root / CRATE / "Cargo.toml").is_file():
        raise ValueError(f"Expected a checkout root containing {CRATE} at {root}")
    paths = git(root, "ls-files", "-zc", "--others", "--exclude-standard", "--", CRATE)
    files = {}
    for raw in sorted(set(paths.split(b"\0")) - {b""}):
        path = root / os.fsdecode(raw)
        if path.is_symlink() or not path.resolve().is_relative_to((root / CRATE).resolve()):
            raise ValueError(f"Unexpected redirect at {path}")
        if path.is_file():
            data = path.read_bytes()
            if path.suffix in {".rs", ".wgsl", ".toml", ".md"}:
                data = data.replace(b"\r\n", b"\n")
            files[raw] = hashlib.sha256(data).digest()
    if os.fsencode(CRATE + "/Cargo.toml") not in files:
        raise ValueError("Crate manifest is ignored or missing")
    digest = hashlib.sha256()
    for name, value in files.items():
        digest.update(name + b"\0" + value)
    dirty = bool(git(root, "status", "--porcelain", "--", CRATE))
    head = git(root, "rev-parse", "--short", "HEAD").decode().strip()
    print(f"{head}  {digest.hexdigest()}  {'modified' if dirty else 'clean'}  {root}")
    return files, dirty


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("other", type=Path, help="Other host checkout root")
    parser.add_argument("--require-clean", action="store_true", help="Fail on local crate edits too")
    args = parser.parse_args()
    other = args.other.resolve(strict=True)
    if other.samefile(ROOT):
        raise ValueError("Choose a different checkout")
    left, local_dirty = snapshot(ROOT)
    right, other_dirty = snapshot(other)
    for name in sorted(left.keys() | right.keys()):
        if left.get(name) != right.get(name):
            state = "only here" if name not in right else "only there" if name not in left else "changed"
            print(f"{state:10} {os.fsdecode(name)}")
    if left != right:
        print("Renderer sources differ. Reconcile on a shared commit before claiming parity.")
        return 1
    if args.require_clean and (local_dirty or other_dirty):
        print("Sources match but local changes remain.")
        return 1
    print("Renderer sources match. Check dependencies, host features and rebuilt artifacts separately.")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, subprocess.SubprocessError, ValueError) as error:
        sys.exit(f"Cannot compare renderer sources: {error}")
