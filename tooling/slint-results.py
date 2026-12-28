"""Report verified per-host native checks from one slint-hosts run."""

from pathlib import Path
import argparse
import hashlib
import re

def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('directory', type=Path)
    parser.add_argument('binary', type=Path)
    parser.add_argument('revision')
    args = parser.parse_args()
    root = args.directory
    results = (root / 'results.txt').read_text(encoding='utf-8-sig').splitlines()
    coverage = (Path(__file__).resolve().parents[1] / 'docs/slint-coverage.md').read_text(encoding='utf8')
    rows = []
    for line in coverage.splitlines():
        match = re.match(r'^\| \[([a-z-]+)\]', line)
        if match:
            rows.append((match[1], *[x.strip() for x in line.split('|')[2:4]]))
    if len(rows) != 14 or len({row[0] for row in rows}) != 14:
        raise ValueError('Expected 14 distinct launch routes')
    success = len(set(results)) == 38 and len(results) == 38 and all(line.endswith(' 0') for line in results)
    print('# Native workflow results\n')
    print(f'Build `{args.revision}` · Run `{root.name}` · {sum(r.endswith(" 0") for r in results)}/{len(results)} host checks returned success.\n')
    print('EXE SHA-256 `' + hashlib.sha256(args.binary.read_bytes()).hexdigest() + '`\n')
    print('A pass means the named callback assertions completed with disposable data. Standalone uses the same executable. Mapset Verifier runs inside Toolbox only. The suite also includes keyboard and screenshot checks. Full released workflow and visual equivalence remain open for all apps.\n')
    print('| App | Toolbox GPU | Toolbox CPU | Standalone GPU | Standalone CPU | Checked | Remaining example |')
    print('|---|---|---|---|---|---|---|')
    for app, assertion, remaining in rows:
        values = []
        for host in ('toolbox',app):
            for backend in ('gpu','software'):
                if host == 'mapset-verifier':
                    values.append('—')
                    continue
                path = root / f'{backend}-{host}-workflows.log'
                lines = path.read_text(encoding='utf-8-sig').splitlines() if path.exists() else []
                ok = f'{backend} {host} workflows 0' in results and f'Passed {app}' in lines
                success &= ok
                values.append('Pass' if ok else 'Check log')
        print('| ' + ' | '.join([app,*values,assertion,remaining]) + ' |')
    return 0 if success else 1

if __name__ == '__main__':
    raise SystemExit(main())
