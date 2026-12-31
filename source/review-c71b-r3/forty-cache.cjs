const fs=require('fs'),path=require('path'),vm=require('vm');
const root=path.resolve(__dirname,'../..'),ts=require(path.join(root,'desktop/node_modules/typescript'));
const js=ts.transpileModule(fs.readFileSync(path.join(root,'desktop/src/canvas/textureCache.ts'),'utf8'),{compilerOptions:{module:ts.ModuleKind.CommonJS,target:ts.ScriptTarget.ES2022}}).outputText;
const exp={};vm.runInNewContext(js,{exports:exp,require:()=>({decodeImage:x=>x}),Map,Set,Promise,Math,Infinity,Error});
const queue=[],held=new Map();let peak=0;
const cache=new exp.TextureCache({maxImageSide:8192,upload(){},drop(){},setImage(id,px){if(px)held.set(id,px.rgba.byteLength);else held.delete(id)}},(id,side)=>new Promise(resolve=>queue.push({id,side,resolve})),()=>{peak=Math.max(peak,cache.bytes)});
const drawing=id=>({records:[{kind:'texture',imageId:id,width:4096,height:4096}]});
async function drain(){for(let cycle=0;cycle<1000;cycle++){peak=Math.max(peak,cache.bytes);if(!queue.length){await Promise.resolve();if(!queue.length)return}const r=queue.shift();r.resolve({rgba:{byteLength:r.side*r.side*4}});for(let n=0;n<4;n++)await Promise.resolve()}throw Error('did not settle')}
(async()=>{
 for(let n=0;n<40;n++){cache.upload('drawing'+n,drawing('image'+n));peak=Math.max(peak,cache.bytes)}
 cache.setPreferred(256);cache.setPreferred(0);await drain();
 const forty={sides:[...cache.uses.values()].map(u=>u.held?.side),bytes:cache.bytes,heldBytes:[...held.values()].reduce((a,b)=>a+b,0),peakCountedBytes:peak,bound:exp.TEXTURE_BOUND};
 for(let n=2;n<40;n++)cache.drop('drawing'+n);await drain();
 const two={sides:[...cache.uses.values()].map(u=>u.held?.side),bytes:cache.bytes};
 cache.drop('drawing0');cache.drop('drawing1');await drain();
 const out={forty,two,closed:{bytes:cache.bytes,held:held.size}};
 fs.writeFileSync(path.join(root,'reviews/evidence/M7-C7.1b-r3/step04-counted.json'),JSON.stringify(out,null,2)+'\n');console.log(JSON.stringify(out));
})();
