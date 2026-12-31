const fs=require('fs'),path=require('path'),vm=require('vm');
const root=path.resolve(__dirname,'../..');
const ts=require(path.join(root,'desktop/node_modules/typescript'));
const source=fs.readFileSync(path.join(root,'desktop/src/canvas/textureCache.ts'),'utf8');
const js=ts.transpileModule(source,{compilerOptions:{module:ts.ModuleKind.CommonJS,target:ts.ScriptTarget.ES2022}}).outputText;
const exportsObject={};
vm.runInNewContext(js,{exports:exportsObject,require:()=>({decodeImage:x=>x}),Map,Set,Promise,Math,Infinity,Error});
const {TextureCache}=exportsObject;
const image=(id)=>({records:[{kind:'texture',imageId:id,width:4096,height:4096}]});
const requests=[],held=new Map();let changes=0;
const cache=new TextureCache({maxImageSide:4096,upload(){},drop(){},setImage(id,px){if(px)held.set(id,px.rgba.byteLength);else held.delete(id)}},(id,side)=>new Promise((resolve,reject)=>requests.push({id,side,resolve,reject,done:false})),()=>changes++);
const flush=async()=>{for(let k=0;k<100;k++)await Promise.resolve()};
const answer=async(r)=>{r.done=true;r.resolve({rgba:{byteLength:r.side*r.side*4}});await flush()};
(async()=>{
 cache.upload('a',image('a'));await answer(requests[0]);
 // A real load boundary that never answers; no product function is changed.
 cache.upload('b',image('b'));const lost=requests.find(r=>r.id==='b');
 await flush();const before=requests.length;
 for(let k=0;k<100;k++){cache.upload('b',image('b'));cache.setPreferred(0);await flush()}
 const noAnswer={image:'b',side:lost.side,uploads:100,requestsBefore:before,requestsAfter:requests.length,askedStillPresent:cache.uses.get('b').asked!==null,heldImage:held.has('b'),bytes:cache.bytes,changes};
 lost.done=true;lost.reject(new Error('refused'));await flush();
 const refused={asked:cache.uses.get('b').asked,failed:cache.uses.get('b').failed,heldA:held.has('a')};
 cache.upload('b',image('b'));await flush();const retry=requests.at(-1);const retrySent=retry!==lost;await answer(retry);
 cache.upload('c',image('c'));const late=requests.at(-1);cache.drop('a');cache.drop('b');cache.drop('c');await flush();const closedBytes=cache.bytes;await answer(late);
 const closed={bytesBeforeLateAnswer:closedBytes,bytesAfterLateAnswer:cache.bytes,held:held.size};
 const out={noAnswer,refused,retrySent,closed};fs.writeFileSync(path.join(root,'reviews/evidence/M7-C7.1b-r3/step10-cache.json'),JSON.stringify(out,null,2)+'\n');console.log(JSON.stringify(out));
})();
