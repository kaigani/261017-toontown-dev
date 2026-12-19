from pathlib import Path
root=Path(__file__).resolve().parents[2]
here=Path(__file__).parent
for name in ('input.py','run.py'):
    text=(root/'source/review-c73b-r1'/name).read_text(encoding='utf-8').replace('review-c73b-r1','review-c73b-r2').replace('M7-C7.3b-r1-live','M7-C7.3b-r2-live')
    if name=='run.py':
        text=text.replace('n in (116,616)','n in (102,)')
        text=text.replace("if n==11:args.append('--canvas-metrics')", "if n==8:\n        args[0]=str(ROOT/'target/debug/toontown.exe');os.environ['TT_TEST_DEGRADE_TRIGGER']=str(work/'degrade.trigger')")
        text=text.replace('await fixture(t)', "if n==7:\n                await t.c('project.open',{'path':str(RUNTIME/'baseline.animpkg'),'onUnsaved':'discard'});await asyncio.sleep(1)\n            else:await fixture(t)")
    (here/name).write_text(text,encoding='utf-8',newline='\n')
