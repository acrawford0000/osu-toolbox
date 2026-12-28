#requires -Version 7.0
[CmdletBinding()]
param(
    [ValidateNotNullOrEmpty()][string[]]$Target,
    [switch]$Json
)
$ErrorActionPreference = 'Stop'

# Python exposes Windows volume and file identity without compiling a helper.
$scan = @'
import json
import os
from pathlib import Path
import stat
import subprocess
import sys

repo = Path(sys.argv[1])
roots = [Path(p) for p in sys.argv[3:]]
if not roots:
    listing = subprocess.check_output(
        ["git", "-C", str(repo), "worktree", "list", "--porcelain", "-z"]
    )
    trees = []
    for record in listing.split(b"\0\0"):
        fields = record.split(b"\0")
        if not fields[0].startswith(b"worktree ") or b"bare" in fields:
            continue
        tree = Path(fields[0][9:].decode("utf-8"))
        trees.append(tree / "target")
    override = os.environ.get("CARGO_TARGET_DIR")
    active = repo / override if override else repo / "target"
    roots = [active, *trees]

seen = set()
rows = []
for root in dict.fromkeys(roots):
    row = dict(target=str(root.absolute()), status="ok", files=0, bytes=0,
               duplicates=0, skipped_links=0, errors=0)
    rows.append(row)
    try:
        resolved = root.resolve(strict=True)
    except FileNotFoundError:
        row["status"] = "missing"
        continue
    except (OSError, RuntimeError):
        row.update(status="partial", errors=1)
        continue

    pending = [resolved]
    while pending:
        path = pending.pop()
        try:
            info = path.lstat()
            if (stat.S_ISLNK(info.st_mode) or
                    getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT):
                row["skipped_links"] += 1
                continue
            directory = stat.S_ISDIR(info.st_mode)
            if not info.st_ino or (path == resolved and not directory):
                row["errors"] += 1
                continue
            identity = (info.st_dev, info.st_ino)
            if identity in seen:
                row["duplicates"] += 1
                if path == resolved:
                    row["status"] = "covered"
                continue
            seen.add(identity)
            if directory:
                pending.extend(path.iterdir())
            elif stat.S_ISREG(info.st_mode):
                row["files"] += 1
                row["bytes"] += info.st_size
        except OSError:
            row["errors"] += 1
    if row["errors"]:
        row["status"] = "partial"

total = sum(r["bytes"] for r in rows)
partial = any(r["errors"] for r in rows)
if sys.argv[2] == "True":
    print(json.dumps(dict(targets=rows, bytes=total, partial=partial)))
else:
    for r in rows:
        print("{status:8} {bytes:15,d} B  {files:7,d} files  {target}".format(**r))
        if r["duplicates"] or r["skipped_links"] or r["errors"]:
            print("         duplicates={duplicates} skipped_links={skipped_links} errors={errors}".format(**r))
    print(f"Unique logical size: {total:,} bytes ({total / 2**30:.3f} GiB)")
    if partial:
        print("Incomplete scan. Check permissions and retry with builds idle.")
'@
$repo = Split-Path -Parent $PSScriptRoot
$scan | python -I -B - $repo $Json.IsPresent @Target
if ($LASTEXITCODE) { throw "Cache scan failed (exit $LASTEXITCODE)" }
