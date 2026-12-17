from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
for name in ('run.py', 'input.py', 'cases.py', 'fallback_hook.py'):
    text = (HERE.parent / 'review-c72b-r1' / name).read_text(encoding='utf-8')
    text = text.replace('M7-C7.2b-r1-live', 'M7-C7.2b-r2-live').replace('source/review-c72b-r1/runtime', 'source/review-c72b-r2/runtime')
    if name == 'run.py':
        text = text.replace("'--canvas-metrics',", '')
        text = text.replace("else:proc=L.M.measure42.launch(str(ROOT/'target/release/toontown.exe'),user,work/'discovery.json','webgpu' if n==77 else 'webgl2')", "else:\n        import subprocess\n        (work/'discovery.json').unlink(missing_ok=True)\n        proc=subprocess.Popen([str(ROOT/'target/release/toontown.exe'),'--user-dir',str(user),'--mcp-http','127.0.0.1:0','--mcp-discovery',str(work/'discovery.json'),'--canvas-backend','webgl2'],stdout=open(work/'app.log','ab'),stderr=subprocess.STDOUT)")
        text = text.replace('from cases import run_case', 'from round2 import run_case')
    (HERE / name).write_text(text, encoding='utf-8', newline='\n')
