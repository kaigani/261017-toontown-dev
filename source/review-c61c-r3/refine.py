from pathlib import Path
p=Path('source/review-c61c-r3/live.py');s=p.read_text().replace("await c('tool.active.set',{'toolId':'zoom'})\n    await", "await c('tool.active.set',{'toolId':'zoom'})\n    if typ=='camera':await c('anim.tool.set',{'tool':'zoom'})\n    await")
# track small capture hashes as evidence of both captures
s=s.replace("'difference':ImageChops.difference(a,b).getbbox()", "'agentHash':hashlib.sha256(a.tobytes()).hexdigest(),'windowHash':hashlib.sha256(b.tobytes()).hexdigest(),'difference':ImageChops.difference(a,b).getbbox()")
p.write_text(s,encoding='utf-8',newline='\n')