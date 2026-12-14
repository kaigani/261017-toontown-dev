#![allow(clippy::unwrap_used, missing_docs, reason = "review")]
mod common;
use common::*;
use serde_json::json;

// Spec 05:836. Headless preview takes effective values, commit takes animated values.
#[test]
fn effective_pixels_and_preview_commit() {
 let h=fixture();
 let n=ok(&h,"element.create",json!({"type":"peg","name":"Offset"}))["elementIds"][0].clone();
 ok(&h,"anim.transform.set",json!({"nodeIds":[n],"target":"static","position":{"x":10}}));
 for (f,x) in [(1,0),(24,2)] {
  ok(&h,"anim.path.point.add",json!({"nodeId":n,"kind":"key","frame":f,"position":{"x":x,"y":0,"z":0}}));
 }
 let req=json!({"nodeId":n,"channel":"position","projection":"x","frames":[1,24],"width":127,"height":193});
 let p=h.function_plot(req.clone()).unwrap();
 let lo=p["values"][0].as_f64().unwrap(); let hi=p["values"][1].as_f64().unwrap();
 for (k,v) in p["keys"].as_array().unwrap().iter().zip([10.0,12.0]) {
  let expected=193.0*(hi-v)/(hi-lo);
  assert!((k["at"][1].as_f64().unwrap()-expected).abs()<0.01,"{k}");
 }
 let target_pixel=193.0*(hi-15.0)/(hi-lo);
 let effective=hi-target_pixel/193.0*(hi-lo);
 let mut preview=req.clone(); preview["preview"]=json!({"frame":24,"value":effective});
 let shown=h.function_plot(preview).unwrap();
 let before=ok(&h,"anim.path.get",json!({"nodeId":n}));
 assert_eq!(before["points"][1]["x"].as_f64().unwrap(),2.0);
 ok(&h,"anim.function.key.set",json!({"nodeId":n,"channel":"position.x","frame":24,"value":effective-10.0}));
 let after=ok(&h,"anim.path.get",json!({"nodeId":n}));
 assert!((after["points"][1]["x"].as_f64().unwrap()-5.0).abs()<1e-9);
 assert_eq!(h.function_plot(req).unwrap()["keys"],shown["keys"]);
}
