import sys,importlib.util
from pathlib import Path
root=Path(__file__).resolve().parents[2]
sp=importlib.util.spec_from_file_location('live',root/'source/review-c71b-r2/live.py');l=importlib.util.module_from_spec(sp);sp.loader.exec_module(l)
surface=sys.argv[1] if len(sys.argv)>1 else None
import urllib.request,json,threading
at=json.load(urllib.request.urlopen('http://127.0.0.1:9237/json'))[0]
p=l.D.Cdp.__new__(l.D.Cdp);p.lock,p.answers,p.waiting,p.n,p.calls,p.bodies=threading.Lock(),{},{},0,[],set()
p.ws=l.D.WebSocket(at['webSocketDebuggerUrl']);p.reader=threading.Thread(target=p._read,daemon=True);p.reader.start()
print(json.dumps(p.js('({body:document.body.innerText.slice(-2200),focus:document.activeElement.dataset.ttId})'),ensure_ascii=True))
