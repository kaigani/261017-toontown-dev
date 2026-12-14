"""Formatting gate of CI's `lint` job: `cargo fmt -p <package> --check` for every workspace package, failing on any
file that differs except the reviewer-owned files named below, which are merged unchanged and are not edited by the
builder (declared CI edit, M5 C5.1a round 1; drop an entry once its file is formatted).

Usage (from the repository root): python scripts/check-rust-format.py
"""
import json
import re
import subprocess
import sys

# Reviewer-owned files merged unformatted, and the round that brought each.
REVIEWER_FILES = {
    'crates/executor/tests/c51a_r1_part2.rs': 'M5 C5.1a round 1 (dynamic, part 2)',
    'crates/mcp/tests/c51a_r1_notices.rs': 'M5 C5.1a round 1 (dynamic, part 2)',
    'crates/executor/tests/c52a_r1_gestures.rs': 'M5 C5.2a round 1 (dynamic)',
    'crates/executor/tests/c52a_r1_history.rs': 'M5 C5.2a round 1 (dynamic)',
    'crates/executor/tests/c52a_r1_lighttable.rs': 'M5 C5.2a round 1 (dynamic)',
    'crates/executor/tests/c52a_r1_thumbnails.rs': 'M5 C5.2a round 1 (dynamic)',
    'crates/executor/tests/c52a_r2_cells.rs': 'M5 C5.2a round 2 (dynamic)',
    'crates/executor/tests/c52a_r2_fixes.rs': 'M5 C5.2a round 2 (dynamic)',
    # Merged unchanged under ruling F-38 (M6 C6.1p round 2, headless; `review/m6-c61p-r2` at `62c2b2ba`).
    'crates/executor/tests/c61p_r2_batch.rs': 'M6 C6.1p round 2 (headless)',
    'crates/executor/tests/c61p_r2_memory.rs': 'M6 C6.1p round 2 (headless)',
    'crates/executor/tests/c61p_r2_revisions.rs': 'M6 C6.1p round 2 (headless)',
    # Merged unchanged under ruling F-72 (M6 C6.2a round 2, headless; `review/m6-c62a-r2` at `d9d8eaff`); the format
    # skip list by F-71's lint-only rule.
    'crates/executor/tests/c62a_r2_motion.rs': 'M6 C6.2a round 2 (headless)',
    'crates/executor/tests/c62a_r2_offset.rs': 'M6 C6.2a round 2 (headless)',
    'crates/executor/tests/c62a_r2_record.rs': 'M6 C6.2a round 2 (headless)',
    'crates/executor/tests/c62a_r2_samples.rs': 'M6 C6.2a round 2 (headless)',
    'crates/executor/tests/c62a_r2_sync.rs': 'M6 C6.2a round 2 (headless)',
}


def normal(path):
    p = path.replace('\\', '/')
    p = re.sub(r'^//\?/', '', p)
    return p


def per_target(package):
    """`rustfmt --check` on each target root of `package` (it follows the modules from there): (output, failed)."""
    out = []
    failed = False
    for t in package['targets']:
        r = subprocess.run(
            ['rustfmt', '--check', '--edition', package['edition'], t['src_path']],
            capture_output=True, text=True, encoding='utf-8',
        )
        if r.returncode != 0:
            failed = True
            out.append(r.stdout + r.stderr)
    return '\n'.join(out), failed


def main():
    meta = subprocess.run(
        ['cargo', 'metadata', '--no-deps', '--format-version', '1', '--locked'],
        capture_output=True, text=True, encoding='utf-8', check=True,
    )
    infos = {p['name']: p for p in json.loads(meta.stdout)['packages']}
    packages = list(infos)
    bad = []
    skipped = set()
    for name in packages:
        r = subprocess.run(['cargo', 'fmt', '-p', name, '--check'], capture_output=True, text=True, encoding='utf-8')
        if r.returncode == 0:
            continue
        out = r.stdout + r.stderr
        if not re.search(r'Diff in ', out):
            # `cargo fmt` passes every file on one command line, which Windows refuses past its length limit (os error
            # 206) once a package has many test files: check each target's root with rustfmt itself (M6 C6.1p).
            out, failed = per_target(infos[name])
            if not failed:
                continue
        files = set()
        for line in out.splitlines():
            m = re.match(r'Diff in (.+?):\d+:', line)
            if m:
                files.add(normal(m.group(1)))
        if not files:
            print(r.stdout + r.stderr)
            bad.append(f'{name}: cargo fmt failed without a diff')
            continue
        for f in sorted(files):
            owned = [k for k in REVIEWER_FILES if f.endswith(k)]
            if owned:
                skipped.add(owned[0])
            else:
                bad.append(f)
    for k in sorted(skipped):
        print(f'not checked (reviewer-owned, {REVIEWER_FILES[k]}): {k}')
    if bad:
        print('rustfmt differs in:')
        for b in bad:
            print(f'  {b}')
        return 1
    print(f'{len(packages)} packages formatted')
    return 0


if __name__ == '__main__':
    sys.exit(main())
