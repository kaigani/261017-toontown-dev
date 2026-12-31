from pathlib import Path
p=Path(__file__).parent
for name in ('input.py','run.py'):
    f=p/name
    s=f.read_text().replace('M7-C7.3b-r2-live','M8-C8.1b-r1-live').replace('review-c73b-r2/runtime','review-c81b-r1/runtime')
    if name=='run.py':
        a=s.index('async def fixture(t):');b=s.index('\nasync def main(n):',a)
        s=s[:a]+'''async def fixture(t):
    c=t.c
    await c('project.create',{'name':'Sound Live Review','cameraWidth':640,'cameraHeight':480,'frameRate':24,'onUnsaved':'discard'})
    bob=(await c('element.create',{'type':'drawing','name':'Bob'}))['elementIds'][0]
    scene=(await c('app.state.get',{}))['scene']['id']
    clip=ROOT/'tests/fixtures/audio/cc0-hesternal.mp3'
    first=await c('sound.import',{'path':str(clip),'sceneId':scene,'frame':1,'newElementName':'Dialogue'})
    await c('sound.placement.trim',{'placementId':first['placementId'],'stopFrame':24})
    second=await c('sound.import',{'path':str(clip),'elementId':first['elementId'],'frame':49})
    await c('sound.placement.trim',{'placementId':second['placementId'],'stopFrame':72})
    music=await c('sound.import',{'path':str(clip),'sceneId':scene,'frame':1,'newElementName':'Music'})
    layout={'centralPanel':'cameraView','corners':'sides','docks':{'right':[{'tabs':['properties'],'current':'properties','size':330}],'bottom':[{'tabs':['timeline'],'current':'timeline','size':220}]},'floating':[],'toolPalettes':[{'id':'soundTools','visible':True,'floating':False}],'mainToolbar':{'visible':True,'items':['playStop']},'fullScreen':{'centralPanel':'cameraView','corners':'sides','docks':{},'floating':[],'toolPalettes':[],'mainToolbar':{'visible':False,'items':[]}}}
    await c('workspace.layout.set',{'layout':layout})
    await c('app.context.set',{'elementId':first['elementId'],'frame':1})
    path=RUNTIME/'baseline.animpkg'
    await c('project.saveAs',{'path':str(path),'onExists':'overwrite'})
    await c('project.open',{'path':str(path),'onUnsaved':'discard'})
    t.ids={'Dialogue':first['elementId'],'Music':music['elementId'],'Bob':bob,'p':first['placementId'],'p2':second['placementId']}
    t.rec('fixtureDeviation','Licensed MP3 replaces requested click track and sine; no effects synthesized. Music length follows source; envelope fixture not established.')
    await asyncio.sleep(1)
''' +s[b:]
    f.write_text(s,encoding='utf-8',newline='\n')
