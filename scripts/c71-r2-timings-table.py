"""Print the C7.1a round 2 timing tables (ruling G-20 items 1 and 3b) from the pinned receipts.

Usage: python scripts/c71-r2-timings-table.py [evidence dir]
Reads replay-{pcores,ecores}.json and removal-walk-{pcores,ecores}.json (`c71_budgets replay` and `removalWalk`
through scripts/pinned-receipt.ps1) and prints markdown: p95 on each core type, the worse compared with the bound.
"""

import json
import pathlib
import sys

DIR = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else "reviews/evidence/M7-C7.1a-r2")


def load(stem: str, cores: str) -> dict:
    return json.loads((DIR / f"{stem}-{cores}.json").read_text(encoding="utf-8"))


def ms(x: float) -> str:
    return f"{x:,.1f}" if x < 100 else f"{x:,.0f}"


def row(label: str, p: dict, e: dict) -> str:
    worse = max(p["p95Ms"], e["p95Ms"])
    bound = p["boundP95Ms"]
    verdict = "met" if worse <= bound else "**not met**"
    return f"| {label} | {ms(p['p95Ms'])} | {ms(e['p95Ms'])} | {ms(worse)} | {ms(bound)} | {verdict} |"


def main() -> None:
    rp, re_ = load("replay", "pcores")["replay"], load("replay", "ecores")["replay"]
    print("One step's commit, undo and redo by palette size (`c71_budgets replay`, release, p95 ms):\n")
    print("| Swatches | Step | | P-cores | E-cores | Worse | Bound | |")
    print("|---|---|---|---|---|---|---|---|")
    names = {"swatchEdit": "one swatch edit", "swatchMove": "a move", "tintOffset": "a tint"}
    for n in sorted(rp, key=int):
        for key, label in names.items():
            for way in ("commit", "undo", "redo"):
                print(f"| {int(n):,} | {label} " + row(way, rp[n][key][way], re_[n][key][way]))
    wp, we = load("removal-walk", "pcores")["removalWalk"], load("removal-walk", "ecores")["removalWalk"]
    print("\nA swatch delete (one step, `keep_removed` walking every drawing; `c71_budgets removalWalk`, p95 ms):\n")
    print("| Drawings | P-cores | E-cores | Worse | Bound | |")
    print("|---|---|---|---|---|---|")
    for n in sorted(wp, key=int):
        print(row(f"{int(n):,}", wp[n]["delete"], we[n]["delete"]))


if __name__ == "__main__":
    main()
