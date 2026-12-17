"""Reach the live view's EffectFallback.redrawn diagnostic boundary without editing product code."""
import json,urllib.request

class HookClient:
    """A separate read/debug connection; the input harness's observer only expects scalar replies."""
    def __init__(self,bindings):
        targets=json.load(urllib.request.urlopen('http://127.0.0.1:9237/json'))
        target=next(p for p in targets if p.get('type')=='page' and 'float' not in p.get('url','') and 'surface=' not in p.get('url',''))
        self.ws=bindings.WebSocket(target['webSocketDebuggerUrl']);self.n=0
    def call(self,method,params):
        self.n+=1;self.ws.send(json.dumps({'id':self.n,'method':method,'params':params}))
        while True:
            value=json.loads(self.ws.recv())
            if value.get('id')==self.n:return value

def controller(page):
    expression='''(()=>{const e=document.querySelector('[data-tt-id="cameraView.canvas"]');let f=e[Object.keys(e).find(k=>k.startsWith('__reactFiber'))];const out=[];for(let depth=0;f&&depth<8;depth++,f=f.return){for(let h=f.memoizedState,n=0;h&&n++<100;h=h.next){const s=h.memoizedState;const d=s?.inst?.destroy||s?.destroy;if(typeof d==='function')out.push(d)}}return out})()'''
    obj=page.call('Runtime.evaluate',{'expression':expression,'returnByValue':False})['result']['result']['objectId']
    def properties(ident):return page.call('Runtime.getProperties',{'objectId':ident,'ownProperties':False})['result']
    seen_scopes=set();seen_objects=set()
    for entry in properties(obj).get('result',[]):
        fn=entry.get('value',{})
        if fn.get('type')!='function':continue
        scopes=next((p.get('value',{}).get('objectId') for p in properties(fn['objectId']).get('internalProperties',[]) if p['name']=='[[Scopes]]'),None)
        if not scopes:continue
        for scope in properties(scopes).get('result',[]):
            sid=scope.get('value',{}).get('objectId')
            if not sid or sid in seen_scopes:continue
            seen_scopes.add(sid)
            for item in properties(sid).get('result',[]):
                value=item.get('value',{});ident=value.get('objectId')
                if value.get('type')!='object' or not ident or ident in seen_objects:continue
                seen_objects.add(ident)
                got=page.call('Runtime.callFunctionOn',{'objectId':ident,'functionDeclaration':'function(){return typeof this.redrawn==="function"&&typeof this.frame==="function"&&"slowSize" in this}','returnByValue':True})
                if got.get('result',{}).get('result',{}).get('value') is True:return ident
    raise RuntimeError('the live fallback controller was not reachable through its view cleanup scope')

def redrawn(page,ident,size,software,count=1,ms=120):
    answer=page.call('Runtime.callFunctionOn',{'objectId':ident,'functionDeclaration':'function(ms,size,software,count){for(let k=0;k<count;k++)this.redrawn(ms,size,software);return {cause:this.cause,slow:this.slow,slowSize:this.slowSize}}','arguments':[{'value':ms},{'value':size},{'value':software},{'value':count}],'returnByValue':True})
    return answer['result']['result']['value']
