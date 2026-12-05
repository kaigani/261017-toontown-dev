import ctypes,importlib.util,json,os,sys,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
core,scene=sys.argv[1:3]
mask=0xffff if core=='pcores' else 0xffff0000
k=ctypes.windll.kernel32;k.GetCurrentProcess.restype=ctypes.c_void_p;k.SetProcessAffinityMask.argtypes=[ctypes.c_void_p,ctypes.c_size_t];k.SetProcessAffinityMask.restype=ctypes.c_bool
if not k.SetProcessAffinityMask(k.GetCurrentProcess(),ctypes.c_size_t(mask)):raise RuntimeError('affinity could not be set')
os.environ['TT_CORES']=core
sp=importlib.util.spec_from_file_location('measure',ROOT/'scripts/c61-top-measure.py');m=importlib.util.module_from_spec(sp);sp.loader.exec_module(m)
base=ROOT/'source/review-c61c/runtime';base.mkdir(exist_ok=True)
with tempfile.TemporaryDirectory(dir=base) as tmp:
 out=Path(tmp)/'receipt';sys.argv=['measure',str(ROOT/'target/release/toontown.exe'),str(out),'--bounds','workstation','--drags','3','--scene',scene]
 result=m.main();q=json.loads(out.with_name('receipt-'+core).joinpath('measurements.json').read_text());r=q['record'];d=r.get('drags',{})
 summary={'cores':core,'logicalProcessors':'0-15' if core=='pcores' else '16-31','scene':scene,'seconds':q['seconds'],'navigationWorkP95':r.get('navigate',{}).get('workP95'),'releaseToFrame':d.get('commitMs'),'undoAndChangeFrame':d.get('changeMs'),'dragSteps':[{'steps':x.get('steps'),'undoShownS':x.get('undoShownS')} for x in r.get('dragSteps',[])],'measurementFailures':q.get('failures')}
 (ROOT/'reviews/evidence/M6-C6.1c-r1'/('timing-'+scene+'-'+core+'.json')).write_text(json.dumps(summary,indent=2,ensure_ascii=True)+'\n',encoding='utf-8',newline='\n')
