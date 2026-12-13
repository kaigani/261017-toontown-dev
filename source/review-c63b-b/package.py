from pathlib import Path
R=Path(__file__).resolve().parents[2];P=R/'reviews/evidence/M6-C6.3b-r1b'
# Remove superseded exploratory captures; the current evidence has matching JSON.
for name in ('step11-manual.png','step22-error.png','step22-not-started.png'):
 p=P/name
 assert p.resolve().parent==P.resolve()
 if p.exists():p.unlink()
