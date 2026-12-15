//! Design note 1 §6: an exported palette imports with its ids, and exporting it again gives the same bytes; the bare
//! JSON form reads as the archive does; the archive's layout (03 §12.1).

use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

use super::support::*;
use crate::common::*;
use crate::support::*;

/// A palette object without revisions.
fn bare(mut v: Value) -> Value {
    fn strip(v: &mut Value) {
        match v {
            Value::Object(o) => {
                o.remove("rev");
                o.values_mut().for_each(strip);
            }
            Value::Array(a) => a.iter_mut().for_each(strip),
            _ => {}
        }
    }
    strip(&mut v);
    v
}

/// The palette named `name` as `colour.palette.get` answers it, without revisions.
fn palette_named(h: &ExecutorHandle, name: &str) -> Value {
    bare(palette(h, &format!("palette:\"{name}\"")))
}

/// Main with a translucent texture swatch added (Fabric's image is not in the fixture's package).
fn with_texture(h: &ExecutorHandle, d: &std::path::Path) -> String {
    let img = d.join("glass.png");
    std::fs::write(&img, translucent_png(24, 16)).unwrap();
    let r = ok(
        h,
        "colour.swatch.create",
        json!({ "paletteId": MAIN, "name": "Glass", "kind": "texture", "value": { "image": s(&img), "tile": true } }),
    );
    r["colourId"].as_str().unwrap().to_owned()
}

#[test]
fn an_exported_palette_imports_with_its_ids_and_exports_to_the_same_bytes() {
    let d = dir();
    let a = fixture();
    with_texture(&a, &d);
    let f1 = d.join("one.animpal");
    let r = export(&a, &[MAIN], &f1);
    assert_eq!(r["paletteCount"], 1);
    let m = manifest_of(&f1);
    let named: Vec<String> = m["palettes"][0]["swatches"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|s| s["values"].as_object().unwrap().values().filter_map(|v| v["image"].as_str().map(str::to_owned)))
        .collect();
    let present: Vec<String> =
        entries_of(&f1).into_iter().map(|(n, _)| n).filter(|n| n.starts_with("textures/")).collect();
    assert_eq!(r["textureCount"], json!(present.len()));
    assert!(!present.is_empty(), "the new texture is written");
    let lacking: Vec<String> = {
        let mut v: Vec<String> = named.iter().filter(|n| !present.contains(n)).cloned().collect();
        v.sort();
        v.dedup();
        v
    };

    // A project without Main takes the file's ids, names and values.
    let b = fixture();
    ok(&b, "colour.palette.delete", json!({ "paletteId": MAIN, "confirm": true }));
    let got = import(&b, &f1, json!({}));
    let res = got.result.clone().unwrap();
    assert_eq!(res["paletteIds"], json!([palette_id(&a, MAIN)]), "the palette keeps its id");
    assert_eq!(res["renamed"], json!([]));
    assert_eq!(res["reIdentified"], json!([]), "no colour id is in use, so none changes");
    assert_eq!(res["missingTextures"], json!(lacking), "only the textures the file lacks");
    let mut want = palette_named(&a, "Main");
    let mut have = palette_named(&b, "Main");
    // A texture the file lacks (the fixture's Fabric images are not in its package) is the placeholder in the
    // importing project (03 §3.6 item 3): compare everything else.
    for p in [&mut want, &mut have] {
        for sw in p["swatches"].as_array_mut().unwrap() {
            for v in sw["values"].as_object_mut().unwrap().values_mut() {
                if v["image"].as_str().is_some_and(|i| !present.iter().any(|p| p == i)) {
                    *v = json!("a texture the file lacks");
                }
            }
        }
    }
    assert_eq!(have, want, "the imported palette equals the exported one");

    // Exported again from the importing project, the file is the same, byte for byte.
    let f2 = d.join("two.animpal");
    export(&b, &[MAIN], &f2);
    if lacking.is_empty() {
        assert_eq!(std::fs::read(&f1).unwrap(), std::fs::read(&f2).unwrap(), "byte-stable");
    } else {
        let one: Vec<_> = entries_of(&f1).into_iter().filter(|(n, _)| n.starts_with("textures/")).collect();
        let two: Vec<_> = entries_of(&f2).into_iter().filter(|(n, _)| present.contains(n)).collect();
        assert_eq!(one, two, "every texture the file carried comes back byte for byte");
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_translucent_texture_keeps_its_bytes_through_export_and_import() {
    let d = dir();
    let a = fixture();
    let glass = with_texture(&a, &d);
    let entry = ok(&a, "colour.swatch.get", json!({ "colourId": glass }))["swatch"]["values"]
        .as_object()
        .unwrap()
        .values()
        .next()
        .unwrap()["image"]
        .as_str()
        .unwrap()
        .to_owned();
    let f1 = d.join("glass.animpal");
    export(&a, &[MAIN], &f1);
    let b = fixture();
    let r = ok(&b, "colour.palette.import", json!({ "path": s(&f1) }));
    let new_id = r["paletteIds"][0].as_str().unwrap().to_owned();
    let p = palette(&b, &new_id);
    let glass_copy = p["swatches"].as_array().unwrap().iter().find(|s| s["name"] == "Glass").unwrap().clone();
    for v in glass_copy["values"].as_object().unwrap().values() {
        assert_eq!(v["image"], json!(entry), "the same content gives the same entry (no premultiplication drift)");
        assert_eq!((v["width"].clone(), v["height"].clone()), (json!(24), json!(16)));
    }
    let f2 = d.join("again.animpal");
    export(&b, &[&new_id], &f2);
    let t1: Vec<_> = entries_of(&f1).into_iter().filter(|(n, _)| *n == entry).collect();
    let t2: Vec<_> = entries_of(&f2).into_iter().filter(|(n, _)| *n == entry).collect();
    assert_eq!(t1.len(), 1);
    assert_eq!(t1, t2, "the texture's bytes are unchanged");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn the_bare_json_form_reads_as_the_archive() {
    let d = dir();
    let a = fixture();
    let f = d.join("fx.animpal");
    export(&a, &[EFFECTS], &f);
    let json_file = d.join("fx.json");
    // Leading white space: the form is told by the zip signature (finding SB-04, ruling G-16 item 4), so any JSON
    // white space, past the 64 bytes the first reader looked at, and a UTF-8 byte-order mark are read as the bare form.
    std::fs::write(&json_file, format!("\n  {}", manifest_of(&f))).unwrap();
    let spaces = d.join("spaces.json");
    std::fs::write(&spaces, format!("{}{}", " ".repeat(64), manifest_of(&f))).unwrap();
    let bom = d.join("bom.json");
    std::fs::write(&bom, [b"\xEF\xBB\xBF".as_slice(), format!("\r\n\t{}", manifest_of(&f)).as_bytes()].concat())
        .unwrap();
    for path in [&f, &json_file, &spaces, &bom] {
        let b = fixture();
        ok(&b, "colour.palette.delete", json!({ "paletteId": EFFECTS, "confirm": true }));
        let r = ok(&b, "colour.palette.import", json!({ "path": s(path) }));
        assert_eq!(r["paletteIds"], json!([palette_id(&a, EFFECTS)]));
        // The exchange object has no `meta` (03 §12.3): the fixture's tags stay in its own project.
        let mut want = palette_named(&a, "Effects");
        want.as_object_mut().unwrap().remove("meta");
        assert_eq!(palette_named(&b, "Effects"), want, "{}", path.display());
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn the_archive_has_the_exchange_layout() {
    let d = dir();
    let h = fixture();
    with_texture(&h, &d);
    // No extension: `.animpal` is appended. Repeated ids are written once, in the order given.
    let r =
        ok(&h, "colour.palette.export", json!({ "paletteIds": [EFFECTS, MAIN, EFFECTS], "path": s(&d.join("both")) }));
    let path = std::path::PathBuf::from(r["path"].as_str().unwrap());
    assert_eq!(path, d.join("both.animpal"));
    assert_eq!(r["paletteCount"], 2);
    let e = entries_of(&path);
    assert_eq!(e[0], ("mimetype".to_owned(), MIME.to_vec()), "mimetype first");
    assert_eq!(e[1].0, "palettes.json");
    assert!(e.len() > 2, "Main's texture is written: {:?}", e.iter().map(|(n, _)| n).collect::<Vec<_>>());
    assert!(e[2..].iter().all(|(n, _)| n.starts_with("textures/") && n.ends_with(".png")));
    let z = tt_persist::zip::ZipArchive::open(&path, Some("application/x-animpal+zip"), Default::default()).unwrap();
    assert_eq!(z.entry("mimetype").unwrap().method, tt_persist::zip::Method::Stored);
    assert_eq!(z.entry("palettes.json").unwrap().method, tt_persist::zip::Method::Deflate);
    let m = manifest_of(&path);
    assert_eq!((m["format"].clone(), m["formatVersion"].clone()), (json!("animpal"), json!(1)));
    let names: Vec<&str> = m["palettes"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["Effects", "Main"]);
    // The exchange object has no stored-form members (03 §12.3).
    for p in m["palettes"].as_array().unwrap() {
        assert!(p.get("rev").is_none() && p.get("type").is_none() && p.get("hidden").is_none(), "{p}");
        for sw in p["swatches"].as_array().unwrap() {
            assert!(sw.get("rev").is_none() && sw.get("type").is_none(), "{sw}");
        }
    }
    let _ = std::fs::remove_dir_all(&d);
}
