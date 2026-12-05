from pathlib import Path
r=Path('.');p=r/'reviews/M6-C6.1c-review-r3-live.md';s=p.read_text().replace('Free disk: 509 GB before and after build','Free disk: 509 GB before build; 508 GB at final check')
a=s.index('## Steps');b=s.index('## Not covered')
block=s[a:b]
# Three physical lines per step, keeping the full content.
import re
parts=re.split(r'\n(?=[1-6]\. )',block)
out=[parts[0].strip()]
for part in parts[1:]:
 lines=part.strip().splitlines();ev=lines[-1].strip()
 # Preserve sentence text, group into three review lines.
 full=' '.join(x.strip() for x in lines)
 words=full.split();n=len(words);k=n//3
 out.append(' '.join(words[:k])+'\n   '+' '.join(words[k:2*k])+'\n   '+' '.join(words[2*k:]))
s=s[:a]+'\n\n'.join(out)+'\n\n'+s[b:];p.write_text(s,encoding='utf-8',newline='\n')
paths=[p]+list((r/'source/review-c61c-r3').glob('*.py'))+list((r/'reviews/evidence/M6-C6.1c-r3').glob('*.json'))
for q in paths:
 t=q.read_text(encoding='utf-8-sig');q.write_text(t,encoding='utf-8',newline='\n')
 assert b'\r' not in q.read_bytes() and not q.read_bytes().startswith(b'\xef\xbb\xbf')
print('review lines',len(p.read_text().splitlines()))