from pathlib import Path
p=Path('source/review-c61c-r3/bootstrap.py');s=p.read_text();a=s.index('async def test(');b=s.index('def launch(',a);s=s[:a]+s[b:];s=s.replace('old.test=test\n','');s=s[:s.index("if __name__")];p.write_text(s,encoding='utf-8',newline='\n')
p=Path('source/review-c61c-r3/live.py');s=p.read_text();a=s.index('  elif n==8:');b=s.index('  elif n in (4,5):',a);s=s[:a]+s[b:];a=s.index('  elif n==60:');b=s.index('  else:out',a);s=s[:a]+s[b:];p.write_text(s,encoding='utf-8',newline='\n')
for name in ('prepare','extend','tools','refine','menucheck','drawing','rectfix'):
 (Path('source/review-c61c-r3')/(name+'.py')).unlink()