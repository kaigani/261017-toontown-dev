"""M7 C7.1b (ruling G-28 item 4): the layout of every dialog and window of C7.1, judged in the running application.

Usage: python scripts/c71b-layout-check.py <toontown diagnostics build> <out dir>

The application's windows open the colour editor (a solid, a gradient, a texture; at its first and at its least size),
the colour chooser in each place it has, both tint dialogs and the Colour panel's dialogs, and judge every control
(`desktop/src/diagnostics/LayoutCheck.tsx`, `layoutRules.ts`): it has a size, a visible name, and a place wholly inside
its window with nothing over its middle. The main window is judged at 100 and at 150 percent, and the colour chooser
also in a floating panel 260 and 160 wide (ruling G-34 item 5). The last row is a control
that must find the first build's defects, put back for it.

Output: `report.json` (the window's rows) and `manifest.json` (kind `toontown.c71b.layout`). Exit 0 when every row holds.
"""

from __future__ import annotations

import json
import os
import shutil
import struct
import subprocess
import sys
import tempfile
import time
import zlib
from pathlib import Path

BOUND_S = 1200


def texture(path: Path) -> None:
    """An 8 by 8 picture of one colour."""
    def chunk(tag: bytes, data: bytes) -> bytes:
        body = tag + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body) & 0xFFFFFFFF)

    pixels = b"".join(b"\x00" + bytes([200, 60, 40, 255] * 8) for _ in range(8))
    path.write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", 8, 8, 8, 6, 0, 0, 0))
                     + chunk(b"IDAT", zlib.compress(pixels)) + chunk(b"IEND", b""))


def main() -> int:
    if len(sys.argv) != 3:
        print(__doc__)
        return 2
    app, out = sys.argv[1], Path(sys.argv[2]).resolve()
    out.mkdir(parents=True, exist_ok=True)
    report = out / "report.json"
    report.unlink(missing_ok=True)
    texture(out / "texture.png")
    work = Path(tempfile.mkdtemp(prefix="tt-c71b-layout-"))
    env = dict(os.environ, WEBVIEW2_USER_DATA_FOLDER=str(work / "webview2"))
    started = time.monotonic()
    proc = subprocess.Popen([app, "--layout-check", str(report), "--user-dir", str(work / "user")], env=env)
    error = None
    try:
        proc.wait(timeout=BOUND_S)
    except subprocess.TimeoutExpired:
        error = f"no report within {BOUND_S} s"
        proc.kill()
        proc.wait()
    finally:
        shutil.rmtree(work, ignore_errors=True)
    frontend = {}
    if report.exists():
        frontend = (json.loads(report.read_text(encoding="utf-8")) or {}).get("frontend") or {}
    rows = frontend.get("rows") or []
    failed = [r["name"] for r in rows if not r.get("ok")]
    ok = bool(rows) and not failed and frontend.get("ok") is True and error is None
    for r in rows:
        print(f"{'ok   ' if r.get('ok') else 'FAIL '}{r['name']} ({r.get('controls')} controls)"
              + (f"  {r['error']}" if r.get("error") else ""), flush=True)
        if not r.get("ok"):
            for p in r.get("problems") or []:
                print(f"       {p['id']}: {p['rule']}, {p['detail']}", flush=True)
    manifest = {"kind": "toontown.c71b.layout", "exitCode": proc.returncode,
                "seconds": round(time.monotonic() - started, 1), "rows": len(rows), "failed": failed,
                "error": error or frontend.get("error"), "ok": ok}
    (out / "manifest.json").write_text(json.dumps(manifest, indent=1) + "\n", encoding="utf-8")
    print(json.dumps(manifest, indent=1))
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
