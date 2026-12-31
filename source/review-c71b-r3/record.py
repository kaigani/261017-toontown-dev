import json,sys
from pathlib import Path
root=Path(__file__).resolve().parents[2]
path=root/'reviews/M7-C7.1b-review-r3.md'
if not path.exists():
    path.write_text('# M7 C7.1b closure review, round 3\n\nProduct files: 0142209a; review base e4219674. Independent physical input with the round 2 harness, foreground checks, scan-code keys and twelve-point drags. Isolated runtime data stays inside this checkout.\n\n## Findings\n\nNone established so far.\n\n## Steps\n\n',encoding='utf-8',newline='\n')
n=sys.argv[1];line=sys.argv[2]
with path.open('a',encoding='utf-8',newline='\n') as f:f.write(n+'. '+line+'\n\n')
