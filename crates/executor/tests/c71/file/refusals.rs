//! Design note 1 §6 (03 §3.6, §3.7): every refusal of export and import, each changing nothing; a refused export
//! leaves no file and does not touch one that exists.

use serde_json::json;

use super::support::*;
use crate::common::*;
use crate::support::*;

/// The names in a folder, sorted.
fn listing(d: &std::path::Path) -> Vec<String> {
    let mut v: Vec<String> =
        std::fs::read_dir(d).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    v.sort();
    v
}

#[test]
fn export_refusals_write_nothing() {
    let d = dir();
    let h = fixture();
    let exp = |params: serde_json::Value| run(&h, "colour.palette.export", params);
    refused(&h, "colour.nothingToExport", || exp(json!({ "paletteIds": [], "path": s(&d.join("a.animpal")) })));
    refused(&h, "colour.invalidPath", || exp(json!({ "paletteIds": [MAIN], "path": s(&d.join("no/a.animpal")) })));
    refused(&h, "colour.invalidPath", || exp(json!({ "paletteIds": [MAIN], "path": "   " })));
    std::fs::create_dir(d.join("folder.animpal")).unwrap();
    refused(&h, "colour.invalidPath", || exp(json!({ "paletteIds": [MAIN], "path": s(&d.join("folder.animpal")) })));
    let e = refused(&h, "colour.notFound", || {
        exp(json!({ "paletteIds": [MAIN, "palette:\"Nope\""], "path": s(&d.join("a.animpal")) }))
    });
    assert_eq!(e.details["pointer"], "/paletteIds/1", "{e:?}");
    assert_eq!(listing(&d), ["folder.animpal"], "no file and no temporary file is left");
    // An existing file is kept unless overwrite is given.
    let f = d.join("kept.animpal");
    std::fs::write(&f, b"keep me").unwrap();
    let e = refused(&h, "colour.fileExists", || exp(json!({ "paletteIds": [MAIN], "path": s(&f) })));
    assert!(e.hint.is_some(), "the hint names overwrite");
    assert_eq!(std::fs::read(&f).unwrap(), b"keep me");
    ok(&h, "colour.palette.export", json!({ "paletteIds": [MAIN], "path": s(&f), "overwrite": true }));
    assert_eq!(manifest_of(&f)["palettes"][0]["name"], "Main");
    assert_eq!(listing(&d), ["folder.animpal", "kept.animpal"]);
    // A hidden palette is not exported.
    let hidden = fixture_with_hidden_effects();
    refused(&hidden, "colour.paletteHidden", || {
        run(&hidden, "colour.palette.export", json!({ "paletteIds": [EFFECTS], "path": s(&d.join("fx.animpal")) }))
    });
    assert_eq!(listing(&d), ["folder.animpal", "kept.animpal"]);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn import_refusals_import_nothing() {
    let d = dir();
    let h = fixture();
    let good = main_manifest();
    // The path itself.
    refused(&h, "colour.invalidPath", || import(&h, &d.join("missing.animpal"), json!({})));
    refused(&h, "colour.invalidPath", || import(&h, &d, json!({})));
    // Not a palette file: another format, another archive, no manifest, garbage.
    let case = |name: &str, bytes: &[u8]| {
        let p = d.join(name);
        std::fs::write(&p, bytes).unwrap();
        p
    };
    let mut wrong = good.clone();
    wrong["format"] = json!("animpkg");
    let p = case("wrong-format.json", wrong.to_string().as_bytes());
    refused(&h, "colour.invalidFile", || import(&h, &p, json!({})));
    let mut none = good.clone();
    none.as_object_mut().unwrap().remove("format");
    let p = case("no-format.json", none.to_string().as_bytes());
    refused(&h, "colour.invalidFile", || import(&h, &p, json!({})));
    let p = case("list.json", b"{\"format\": \"animpal\", \"formatVersion\": 1, \"palettes\": {}}");
    refused(&h, "colour.invalidFile", || import(&h, &p, json!({})));
    let p = case("not-json.json", b"{ this is not JSON");
    refused(&h, "colour.invalidFile", || import(&h, &p, json!({})));
    let p = case("garbage.animpal", b"\x00\x01 neither an archive nor JSON");
    let e = refused(&h, "colour.invalidFile", || import(&h, &p, json!({})));
    assert_eq!(e.details["reason"], "notZip", "{e:?}");
    let p = case("empty.animpal", b"");
    refused(&h, "colour.invalidFile", || import(&h, &p, json!({})));
    let p = case("package.animpal", &raw_zip(&[raw("mimetype", b"application/x-animpkg+zip")]));
    let e = refused(&h, "colour.invalidFile", || import(&h, &p, json!({})));
    assert_eq!(e.details["reason"], "wrongMimetype", "{e:?}");
    let p = case("no-manifest.animpal", &raw_zip(&[raw("mimetype", MIME), raw("other.json", b"{}")]));
    refused(&h, "colour.invalidFile", || import(&h, &p, json!({})));
    // A newer version.
    let mut newer = good.clone();
    newer["formatVersion"] = json!(2);
    let p = d.join("newer.animpal");
    archive(&p, &newer, &[]);
    let e = refused(&h, "colour.unsupportedVersion", || import(&h, &p, json!({})));
    assert_eq!((e.details["formatVersion"].clone(), e.details["supported"].clone()), (json!(2), json!(1)));
    // Unknown members are ignored (03 §12.3).
    let mut extra = good.clone();
    extra["future"] = json!({ "x": 1 });
    extra["palettes"][0]["future"] = json!(true);
    let p = d.join("extra.animpal");
    archive(&p, &extra, &[]);
    assert!(import(&h, &p, json!({})).error.is_none());
    let _ = std::fs::remove_dir_all(&d);
}

/// Finding SB-12 (ruling G-16 item 11): a relative or malformed export path answers 03's `colour.invalidPath`; a path
/// outside an agent's roots keeps its own code, `fs.outsideRoots`. (The empty string is refused by the argument layer
/// as `arg.invalid`, ruling G-18 item 6.)
#[test]
fn malformed_export_paths_answer_the_colour_code_and_roots_keep_theirs() {
    let d = dir();
    let h = fixture();
    let exp = |params: serde_json::Value| run(&h, "colour.palette.export", params);
    refused(&h, "colour.invalidPath", || exp(json!({ "paletteIds": [MAIN], "path": "relative.animpal" })));
    let nul = format!("{}\u{0}x.animpal", s(&d.join("a")));
    refused(&h, "colour.invalidPath", || exp(json!({ "paletteIds": [MAIN], "path": nul })));
    assert_eq!(listing(&d), Vec::<String>::new(), "nothing written");
    let allowed = d.join("allowed");
    std::fs::create_dir(&allowed).unwrap();
    h.grant_roots("s1", vec![allowed.clone()]).unwrap();
    let agent = |path: &std::path::Path| {
        h.invoke(tt_executor::Invocation {
            command: "colour.palette.export".into(),
            params: json!({ "paletteIds": [MAIN], "path": s(path) }),
            options: Default::default(),
            origin: tt_executor::Origin::Agent {
                session: "s1".into(),
                name: "test".into(),
                scopes: [tt_registry::Scope::Ui, tt_registry::Scope::FilesWrite].into_iter().collect(),
            },
        })
    };
    let e = agent(&d.join("outside.animpal")).error.unwrap();
    assert_eq!(e.code, "fs.outsideRoots", "{e:?}");
    assert!(agent(&allowed.join("inside.animpal")).is_ok(), "inside the roots");
    assert_eq!(listing(&d), ["allowed"]);
    let _ = std::fs::remove_dir_all(&d);
}
