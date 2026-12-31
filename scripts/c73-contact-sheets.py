"""Contact sheets of every built-in particle preset at three frames (M7 C7.3a; hand script reviews/manual/M7/C7.3-particles.md).

Usage: python scripts/c73-contact-sheets.py <output folder> [types]

Runs the release example `c73_presets` into a fresh temporary folder and writes one JPEG a particle type: two presets a row,
each at frames 6, 24 and 60 of its block, under its number and name. `types` names some of the types, with commas between. Needs Pillow.
"""
import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parents[1]
WIDTH, HEIGHT, LINE, GAP = 208, 117, 18, 8
FRAMES = ("06", "24", "60")


def sheet(folder: Path, out: Path) -> int:
    names = sorted({p.stem.rsplit("-", 1)[0] for p in folder.glob("*.png")})
    cell = (3 * WIDTH + GAP, HEIGHT + LINE + GAP)
    page = Image.new("RGB", (2 * cell[0] - GAP, -(-len(names) // 2) * cell[1]), "white")
    draw, font = ImageDraw.Draw(page), ImageFont.load_default(13)
    for i, name in enumerate(names):
        x, y = i % 2 * cell[0], i // 2 * cell[1]
        number, title = name.split("-", 1)
        draw.text((x + 2, y + 1), f"{int(number) + 1}  {title}", fill="black", font=font)
        for c, frame in enumerate(FRAMES):
            with Image.open(folder / f"{name}-{frame}.png") as one:
                small = one.convert("RGB").resize((WIDTH, HEIGHT), Image.Resampling.LANCZOS)
            page.paste(small, (x + c * WIDTH, y + LINE))
    # No file of the repository's evidence is over 200 KB (D-42): a busy sheet gives some of its quality.
    for quality in range(82, 40, -6):
        page.save(out, quality=quality, optimize=True)
        if out.stat().st_size <= 195_000:
            break
    return len(names)


def main() -> int:
    if len(sys.argv) not in (2, 3):
        print(__doc__)
        return 2
    out = Path(sys.argv[1]).resolve()
    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="tt-c73-") as work:
        run = ["cargo", "run", "--release", "-j", "4", "-p", "tt-executor", "--example", "c73_presets", "--", work, *sys.argv[2:]]
        subprocess.run(run, cwd=ROOT, check=True)
        for folder in sorted(p for p in Path(work).iterdir() if p.is_dir()):
            file = out / f"{folder.name}.jpg"
            count = sheet(folder, file)
            print(f"{file.name}: {count} presets, {file.stat().st_size} bytes")
    return 0


if __name__ == "__main__":
    sys.exit(main())
