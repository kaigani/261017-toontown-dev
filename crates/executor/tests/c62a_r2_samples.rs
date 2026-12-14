#![allow(clippy::unwrap_used, missing_docs, reason = "review")]
mod common;
use common::*;
use serde_json::json;

// F-70 item 1; spec 05:836.
#[test]
fn ten_integral_span_step_endpoints() {
 let h=fixture(); let n="scene:\"Intro\"/element:\"Bob\"";
 for (a,b,w) in [(1,24,127),(1,24,200),(1,12,63),(2,24,127),(1,48,193),(5,23,101),(1,2,127),(12,24,97),(3,19,31),(7,24,113)] {
  let s=ok(&h,"anim.function.sample",json!({"nodeId":n,"channel":"rotation","from":a,"to":b,"step":f64::from(b-a)/f64::from(w)}));
  let samples=s["samples"].as_array().unwrap();
  assert_eq!(samples.len(),w as usize+1);
  assert_eq!(samples.last().unwrap()["frame"].as_f64().unwrap(),f64::from(b));
  let p=h.function_plot(json!({"nodeId":n,"channel":"rotation","frames":[a,b],"width":w,"height":193})).unwrap();
  let lo=p["values"][0].as_f64().unwrap(); let hi=p["values"][1].as_f64().unwrap();
  let v=samples.last().unwrap()["value"].as_f64().unwrap();
  let y=p["curve"][w as usize].as_f64().unwrap();
  assert!((y-193.0*(hi-v)/(hi-lo)).abs()<0.02);
 }
}
