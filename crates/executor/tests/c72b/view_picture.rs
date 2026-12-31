//! The final renderer's picture of a Camera view, shown where the window cannot draw the effects (design note 5 §7.4).

use std::time::Duration;

use serde_json::json;
use tt_executor::{ExecutorHandle, PictureRequest, ViewPicture};

use crate::common::*;
use crate::support::*;

fn request(h: &ExecutorHandle, scale: f64) -> PictureRequest {
    let size = &ok(h, "inspect.screenshot", json!({ "target": "cameraView" }));
    let side = |k: &str| (size[k].as_f64().unwrap() * scale).round() as u32;
    PictureRequest { view_id: "cameraView".to_owned(), width: side("width"), height: side("height"), scale }
}

fn picture(h: &ExecutorHandle, scale: f64) -> ViewPicture {
    h.canvas_picture(request(h, scale)).unwrap()
}

/// Every effect that composites, over squares, and the Camera view open.
fn effects() -> (ExecutorHandle, String) {
    let h = squares();
    over(&h, "dropShadow", "Picture shadow", &["Top"], json!({ "colour": "#204020FF", "opacity": 70 }));
    let blur = over(&h, "blur", "Picture blur", &["Picture shadow"], json!({ "radius": 12 }));
    over(&h, "colourTransform", "Picture fade", &["Picture blur"], json!({ "multAlpha": 0.6, "flatten": true }));
    (h, blur)
}

/// The picture over the scene's background is the capture of the same view.
#[test]
fn the_picture_is_the_captures() {
    let (h, _) = effects();
    let p = picture(&h, 1.0);
    assert_eq!((p.document_rev, p.frame), (rev(&h), 1));
    let shot = ok(&h, "inspect.screenshot", json!({ "target": "cameraView" }));
    let png = tt_persist::b64::decode(shot["png"].as_str().unwrap()).unwrap();
    let (w, hh, shot) = tt_render::decode_png(&png, 8192).unwrap();
    assert_eq!((u32::from(w), u32::from(hh)), (p.width, p.height));
    let scene = scene(&h);
    let back: Vec<f64> = scene["background"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
    let mut drawn = 0;
    for (a, b) in p.pixels.as_chunks::<4>().0.iter().zip(shot.as_chunks::<4>().0) {
        drawn += usize::from(a[3] > 0);
        for c in 0..3 {
            let over = f64::from(a[c]) + back[c] * (255.0 - f64::from(a[3])) / 255.0;
            assert!((over - f64::from(b[c])).abs() <= 2.0, "{a:?} over {back:?} is not {b:?}");
        }
    }
    assert!(drawn > 1_000, "the picture is empty");
    let bytes = p.to_bytes(7);
    assert_eq!((&bytes[..4], bytes[8], bytes.len()), (&b"TTPX"[..], 7, 40 + p.pixels.len()));
    // A denser screen's picture is of the same view.
    let dense = picture(&h, 2.0);
    let of = |p: &ViewPicture| p.pixels.as_chunks::<4>().0.iter().map(|c| u64::from(c[3])).sum::<u64>() as f64;
    assert!((of(&dense) / of(&p) - 4.0).abs() < 0.05, "{} and {}", of(&dense), of(&p));
}

/// A drag's held value is in the picture, as its release commits it; the picture says the document's revision.
#[test]
fn a_held_value_is_in_the_picture() {
    let (h, blur) = effects();
    let params = json!({ "effectId": blur, "values": { "radius": 40 } });
    let before = picture(&h, 1.0);
    h.fx_preview(json!({ "effectId": blur, "frame": 1, "values": { "radius": 40 } })).unwrap();
    let held = picture(&h, 1.0);
    assert_eq!(held.document_rev, before.document_rev);
    assert!(held.pixels != before.pixels, "the held value changes nothing");
    ok(&h, "fx.params.set", params);
    let released = picture(&h, 1.0);
    assert!(released.pixels == held.pixels, "the release changes the held picture");
    assert!(released.document_rev > held.document_rev);
}

/// A newer request of the view ends an older one, and other callers are answered while a picture is made.
#[test]
fn the_newest_request_is_the_one_answered() {
    let (h, _) = effects();
    let r = request(&h, 1.0);
    h.hold_pictures(true);
    let ask = |n: usize| {
        let (handle, r) = (h.clone(), r.clone());
        let asked = std::thread::spawn(move || handle.canvas_picture(r));
        assert!(h.wait_pictures_held(n, Duration::from_secs(20)));
        asked
    };
    let first = ask(1);
    ok(&h, "doc.state.get", json!({}));
    let second = ask(2);
    // Still held: the older request is over at once.
    assert_eq!(first.join().unwrap().unwrap_err().code, "canvas.stale");
    h.hold_pictures(false);
    second.join().unwrap().unwrap();
}

/// What a request may ask for, at each bound and one past it.
#[test]
fn a_request_is_checked() {
    let (h, _) = effects();
    let ask = |view: &str, width: u32, height: u32, scale: f64| {
        h.canvas_picture(PictureRequest { view_id: view.to_owned(), width, height, scale })
    };
    for (w, hh, k) in [(1, 1, 0.05), (8192, 1, 1.0), (1, 8192, 16.0)] {
        let p = ask("cameraView", w, hh, k).unwrap();
        assert_eq!(p.pixels.len(), (w * hh * 4) as usize);
    }
    for (w, hh, k) in
        [(0, 9, 1.0), (9, 0, 1.0), (8193, 9, 1.0), (9, 8193, 1.0), (9, 9, 0.04), (9, 9, 16.1), (9, 9, f64::NAN)]
    {
        assert_eq!(ask("cameraView", w, hh, k).unwrap_err().code, "arg.invalid", "{w} {hh} {k}");
    }
    assert_eq!(ask("topView", 9, 9, 1.0).unwrap_err().code, "arg.invalid");
    assert_eq!(ask("nobody", 9, 9, 1.0).unwrap_err().code, "view.notFound");
}
