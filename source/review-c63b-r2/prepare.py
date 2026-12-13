from pathlib import Path
R = Path(__file__).resolve().parents[2]
P = Path(__file__).resolve().parent
s = (R/'source/review-c63b-a/bootstrap.py').read_text()
s = s.replace('source/review-c63b-a/runtime', 'source/review-c63b-r2/runtime')
(P/'bootstrap.py').write_text(s, encoding='utf-8', newline='\n')
s = (R/'source/review-c63b-a/live.py').read_text()
s = s[:s.index("        await state('initial')")]
s = s.replace("M6-C6.3b-r1a", "M6-C6.3b-r2-live")
s = s.replace("if n not in (2, 3, 24):", "if True:")
s = s.replace("'frame':12 if n in (7,8,9,10,11,15,19,20,21,22,23,24) else 1", "'frame':12")
s = s.replace("'docks': {}, 'floating': [], 'toolPalettes': [{'id'", "'docks': {'bottom':[{'tabs':['timeline'],'current':'timeline','size':240}], 'right':[{'tabs':['properties'],'current':'properties','size':320}]}, 'floating': [], 'toolPalettes': [{'id'")
s = s.replace("['playStop'] if n==22 else []", "['playStop']")
s = s[:s.index('        async def compare(label):')]
s += '''        # All launches have an explicit straight pose at frame 1.
        await c('anim.skeleton.restPose.apply', {'skeletonId':ids['sk'],'scope':'frame'})
        await frame(12)
        await c('element.create', {'type':'drawing','name':'Background'})
        click('properties.page.element')
        await state('initial')
        from steps import run
        await run({**globals(), **locals()})
        await state('final')
    except Exception as e:
        out['error']=type(e).__name__+': '+str(e)
        out['trace']=traceback.format_exc()
        try:
            out['diagnostic']={'canvas':canvas(),'text':js('document.body.innerText.slice(-1800)'),'foreground':bool(D.front())}
            await shot('error')
        except Exception:pass
    finally:
        try:button(False)
        except Exception:pass
        for st in out['checks']:
            rig=st.get('rig',{})
            if len(rig.get('bones',[]))>20:
                rig['boneCount']=len(rig['bones']);rig['bones']=rig['bones'][:3]+rig['bones'][-3:]
        (OUT/f'step{n}.json').write_text(json.dumps(out,indent=1,ensure_ascii=True)+'\\n',encoding='utf-8',newline='\\n')
        print('STEP',n,'ERROR',out.get('error'),flush=True)

old.test=test
if __name__=='__main__':asyncio.run(old.main(int(sys.argv[1])))
'''
# Selection must succeed from the real click; no agent fallback in this pass.
a = s.index('        async def select(name):')
b = s.index('        def handle(kind):', a)
s = s[:a]+'''        async def select(name):
            p=body(name);await drag(p,p)
            actual=await c('edit.selection.get',{'context':'staging'})
            if actual.get('ids') != [ids[name]]:
                raise RuntimeError('real bone click did not select '+name+': '+json.dumps(actual))
            await asyncio.sleep(.2)
'''+s[b:]
(P/'live.py').write_text(s, encoding='utf-8', newline='\n')
