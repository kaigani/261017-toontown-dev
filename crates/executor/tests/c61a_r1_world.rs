#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "review tests")]
mod common;
use common::*;
use serde_json::{json, Value};
use tt_executor::ExecutorHandle;
const B: &str = "scene:\"Intro\"/element:\"Bob\"";
const P: &str = "scene:\"Intro\"/element:\"Bob-P\"";
fn world(h: &ExecutorHandle) -> Value {
 ok(h,"anim.evaluate",json!({"nodeIds":[B],"frames":[10],"include":["world"]}))["frames"][0]["nodes"][0]["world"]["matrix"].clone()
}
#[test]
fn keyed_child_keeps_world_through_detach_and_attach() {
 let h=fixture();
 ok(&h,"app.frame.set",json!({"frame":10}));
 ok(&h,"anim.transform.set",json!({"nodeIds":[P],"target":"static","rotation":31,"scale":{"x":1.7,"y":1.7},"position":{"x":2,"y":-3,"z":1}}));
 ok(&h,"anim.transform.set",json!({"nodeIds":[B],"target":"key","frame":10,"rotation":23,"position":{"x":1,"y":2,"z":0.3}}));
 let q=ok(&h,"anim.peg.create",json!({"name":"Destination"}))["pegId"].clone();
 ok(&h,"anim.transform.set",json!({"nodeIds":[q],"target":"static","rotation":-17,"scale":{"x":0.8,"y":0.8},"position":{"x":-4,"y":1,"z":-2}}));
 for (cmd,args) in [("anim.hierarchy.detach",json!({"nodeIds":[B],"keepWorld":true})),("anim.hierarchy.attach",json!({"childIds":[B],"parentId":q,"keepWorld":true}))] {
 let before=world(&h);
 ok(&h,cmd,args);
 let after=world(&h);
 // 05 line 531: keepWorld preserves the current world transform. C61A-R1-01.
 for (a,b) in before.as_array().unwrap().iter().zip(after.as_array().unwrap()) {
 assert!((a.as_f64().unwrap()-b.as_f64().unwrap()).abs()<=1e-6,"{cmd}: before={before}, after={after}");
 }
 }
}
// 05 line 1132: one undo step restores each hierarchy operation.
#[test]
fn hierarchy_undo_restores_node_state() {
 let h=fixture();
 let before=get(&h,B);
 let hist=ok(&h,"edit.history.get",json!({}))["entries"].as_array().unwrap().len();
 ok(&h,"anim.hierarchy.detach",json!({"nodeIds":[B],"keepWorld":true}));
 assert_eq!(ok(&h,"edit.history.get",json!({}))["entries"].as_array().unwrap().len(),hist+1);
 ok(&h,"edit.undo",json!({}));
 let mut a=before; let mut b=get(&h,B);
 a.as_object_mut().unwrap().remove("rev"); b.as_object_mut().unwrap().remove("rev");
 assert_eq!(a,b);
}
