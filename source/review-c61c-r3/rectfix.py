from pathlib import Path
p=Path('source/review-c61c-r3/live.py');s=p.read_text().replace('"+v+"', '"+v+"')
s=s.replace("\\\"'+v+'.canvas\\\"", "\\\"\"+v+\".canvas\\\"")
p.write_text(s,encoding='utf-8',newline='\n')