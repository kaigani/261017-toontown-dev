//! Ruling G-9 (design note 1 §6): the palette file reader is an attack surface. Each hostile file is refused with a
//! declared code and nothing imported; a truncated or corrupted archive never stops the engine. The one exception is
//! 03's own: a texture the file names but lacks is the `Deleted texture` placeholder, with a warning.

use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

use super::support::*;
use crate::common::*;

/// A file in `d` with these bytes.
fn file(d: &std::path::Path, name: &str, bytes: &[u8]) -> std::path::PathBuf {
    let p = d.join(name);
    std::fs::write(&p, bytes).unwrap();
    p
}

/// The archive's container reason of a refusal.
fn reason(h: &ExecutorHandle, p: &std::path::Path) -> Value {
    refused(h, "colour.invalidFile", || import(h, p, json!({}))).details["reason"].clone()
}

/// A manifest with one texture swatch naming `image`.
fn texture_manifest(image: &str) -> Value {
    let mut m = main_manifest();
    let pal = &mut m["palettes"][0];
    // A value for every style (03 §12.3: values has one per style).
    let values: serde_json::Map<String, Value> = pal["styles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|st| (st["id"].as_str().unwrap().to_owned(), json!({ "image": image, "tile": true })))
        .collect();
    pal["swatches"] = json!([{ "colourId": "col_01K7YYYYYYYYYYYYYYYYYYYYY1", "name": "Tex", "kind": "texture",
                               "deformable": false, "values": values }]);
    pal["name"] = json!("Textured");
    pal.as_object_mut().unwrap().remove("id");
    m
}

#[test]
fn duplicate_entries_and_size_lies_are_refused() {
    let d = dir();
    let h = fixture();
    let body = main_manifest().to_string();
    let p = file(
        &d,
        "dup.animpal",
        &raw_zip(&[raw("mimetype", MIME), raw("palettes.json", body.as_bytes()), raw("palettes.json", b"{}")]),
    );
    assert_eq!(reason(&h, &p), "duplicateEntry");
    let png = png(2, 2, [255, 0, 0, 255]);
    let tex = texture_manifest("textures/a.png").to_string();
    let p = file(
        &d,
        "dup-texture.animpal",
        &raw_zip(&[
            raw("mimetype", MIME),
            raw("palettes.json", tex.as_bytes()),
            raw("textures/a.png", &png),
            raw("textures/a.png", &png),
        ]),
    );
    assert_eq!(reason(&h, &p), "duplicateEntry");
    // An entry whose declared size is smaller than its data: the manifest, then a texture.
    let mut lie = raw("palettes.json", body.as_bytes());
    lie.declared = Some(10);
    let p = file(&d, "lie.animpal", &raw_zip(&[raw("mimetype", MIME), lie]));
    assert_eq!(reason(&h, &p), "sizeLimit");
    let mut lie = raw("textures/a.png", &png);
    lie.declared = Some(8);
    let p =
        file(&d, "lie-texture.animpal", &raw_zip(&[raw("mimetype", MIME), raw("palettes.json", tex.as_bytes()), lie]));
    assert_eq!(reason(&h, &p), "sizeLimit");
    // A deflated entry that inflates past its declared size (a decompression bomb), and declared sizes past the
    // archive bound.
    let mut bomb_text = body.clone().into_bytes();
    bomb_text.extend(std::iter::repeat_n(b' ', 8 << 20));
    let mut bomb = raw("palettes.json", &bomb_text);
    bomb.deflated = Some(deflate(&bomb_text));
    bomb.declared = Some(body.len() as u32);
    let p = file(&d, "bomb.animpal", &raw_zip(&[raw("mimetype", MIME), bomb]));
    assert_eq!(reason(&h, &p), "sizeLimit");
    let mut big = Vec::new();
    for i in 0..2 {
        let mut r = raw(&format!("textures/{i}.png"), b"x");
        r.deflated = Some(deflate(b"x"));
        r.declared = Some(u32::MAX - 1);
        big.push(r);
    }
    let mut entries = vec![raw("mimetype", MIME), raw("palettes.json", body.as_bytes())];
    entries.extend(big);
    let p = file(&d, "huge.animpal", &raw_zip(&entries));
    assert_eq!(reason(&h, &p), "sizeLimit");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn unsafe_names_and_texture_paths_outside_textures_are_refused() {
    let d = dir();
    let h = fixture();
    let body = main_manifest().to_string();
    for name in ["../evil.png", "/abs.png", "textures/../../x.png", "C:/x.png", "textures\\x.png"] {
        let p = file(
            &d,
            "unsafe.animpal",
            &raw_zip(&[raw("mimetype", MIME), raw("palettes.json", body.as_bytes()), raw(name, b"x")]),
        );
        assert_eq!(reason(&h, &p), "unsafeEntry", "{name}");
    }
    for image in ["../x.png", "other/x.png", "textures/../x.png", "/textures/x.png", "textures//x.png", "x.png"] {
        let p = d.join("path.animpal");
        archive(&p, &texture_manifest(image), &[]);
        let e = refused(&h, "colour.invalidFile", || import(&h, &p, json!({})));
        assert_eq!(e.details["pointer"], "/palettes/0/swatches/0/values/".to_owned() + &style_key(&p) + "/image");
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// The style id of the first palette of a palette file (the key of its values).
fn style_key(p: &std::path::Path) -> String {
    manifest_of(p)["palettes"][0]["styles"][0]["id"].as_str().unwrap().to_owned()
}

#[test]
fn a_texture_the_file_lacks_is_the_placeholder_not_a_refusal() {
    let d = dir();
    let h = fixture();
    let p = d.join("lacking.animpal");
    archive(&p, &texture_manifest("textures/gone.png"), &[]);
    let env = import(&h, &p, json!({}));
    let r = env.result.clone().unwrap();
    assert_eq!(r["missingTextures"], json!(["textures/gone.png"]));
    let warned: Vec<_> = env.warnings.iter().filter(|w| w.code == "colour.textureMissing").collect();
    assert_eq!(warned.len(), 1, "{:?}", env.warnings);
    let pal = ok(&h, "colour.palette.get", json!({ "paletteId": r["paletteIds"][0] }));
    let v = pal["swatches"][0]["values"].as_object().unwrap().values().next().unwrap().clone();
    assert_eq!((v["width"].clone(), v["height"].clone()), (json!(1), json!(1)), "the 1 x 1 placeholder");
    assert!(v["image"].as_str().unwrap().starts_with("textures/"));
    // Its pixel is mid-grey: the swatch's thumbnail is that grey everywhere the texture covers.
    let thumb = ok(
        &h,
        "colour.swatch.get",
        json!({ "colourId": pal["swatches"][0]["colourId"], "thumbnail": true, "thumbnailSize": 8 }),
    );
    let b64 = thumb["thumbnail"].as_str().or_else(|| thumb["swatch"]["thumbnail"].as_str()).unwrap();
    let bytes = tt_persist::b64::decode(b64).unwrap();
    let (_, _, px) = tt_render::decode_png(&bytes, 64).unwrap();
    assert_eq!(px.len(), 8 * 8 * 4, "an 8-square thumbnail");
    assert!(px.chunks(4).all(|c| c == [0x80, 0x80, 0x80, 0xFF]), "the placeholder is #808080FF");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_texture_entry_that_is_not_an_image_is_refused() {
    let d = dir();
    let h = fixture();
    let p = d.join("not-image.animpal");
    archive(&p, &texture_manifest("textures/a.png"), &[("textures/a.png", b"this is not a picture")]);
    refused(&h, "colour.imageLoadFailed", || import(&h, &p, json!({})));
    // A real image under a misleading name is read by its content.
    let p = d.join("jpeg-named-png.animpal");
    let jpg = tt_io::image::encode_still(tt_io::image::StillFormat::Jpeg, &[9, 9, 9, 255], 1, 1, 90).unwrap();
    archive(&p, &texture_manifest("textures/a.png"), &[("textures/a.png", &jpg)]);
    // One answer (finding SB-10): it is accepted, and its texture enters the store.
    #[cfg(feature = "test-hooks")]
    let blobs = h.blob_names().unwrap().len();
    ok(&h, "colour.palette.import", json!({ "path": s(&p) }));
    #[cfg(feature = "test-hooks")]
    assert_eq!(h.blob_names().unwrap().len(), blobs + 1);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn every_numeric_member_out_of_range_is_refused() {
    let d = dir();
    let h = fixture();
    let good = main_manifest();
    let p = d.join("n.animpal");
    let check = |m: &Value, code: &str, what: &str| {
        archive(&p, m, &[]);
        let e = refused(&h, code, || import(&h, &p, json!({})));
        assert!(!e.message.is_empty(), "{what}");
    };
    // formatVersion: not a whole number from 1, or past u64.
    for v in [json!(0), json!(-1), json!(1.5), json!("1"), json!(null), json!(1e300)] {
        let mut m = good.clone();
        m["formatVersion"] = v.clone();
        check(&m, "colour.invalidFile", &format!("formatVersion {v}"));
    }
    let raw_version = good.to_string().replace("\"formatVersion\":1", "\"formatVersion\":18446744073709551616");
    assert_ne!(raw_version, good.to_string());
    let q = file(&d, "big-version.json", raw_version.as_bytes());
    refused(&h, "colour.invalidFile", || import(&h, &q, json!({})));
    // A stop's position.
    let gradient =
        good["palettes"][0]["swatches"].as_array().unwrap().iter().position(|s| s["kind"] == "linearGradient").unwrap();
    for v in [json!(-0.01), json!(1.01), json!(1e300), json!("0.5"), json!(null)] {
        let mut m = good.clone();
        for val in m["palettes"][0]["swatches"][gradient]["values"].as_object_mut().unwrap().values_mut() {
            val["stops"][0]["position"] = v.clone();
        }
        check(&m, "colour.invalidValue", &format!("position {v}"));
    }
    // A texture's width and height.
    for key in ["width", "height"] {
        for v in [json!(0), json!(-1), json!(4097), json!(1e20), json!(2.5)] {
            let mut m = texture_manifest("textures/a.png");
            for val in m["palettes"][0]["swatches"][0]["values"].as_object_mut().unwrap().values_mut() {
                val[key] = v.clone();
            }
            check(&m, "colour.invalidValue", &format!("{key} {v}"));
        }
    }
    // At the bound the side is read (and then replaced by the stored image's own).
    let mut m = texture_manifest("textures/a.png");
    for val in m["palettes"][0]["swatches"][0]["values"].as_object_mut().unwrap().values_mut() {
        val["width"] = json!(4096);
        val["height"] = json!(4096);
    }
    archive(&p, &m, &[("textures/a.png", &png(3, 2, [1, 2, 3, 255]))]);
    let r = ok(&h, "colour.palette.import", json!({ "path": s(&p) }));
    let pal = ok(&h, "colour.palette.get", json!({ "paletteId": r["paletteIds"][0] }));
    let v = pal["swatches"][0]["values"].as_object().unwrap().values().next().unwrap().clone();
    assert_eq!((v["width"].clone(), v["height"].clone()), (json!(3), json!(2)));
    // A JSON number no reader can hold is not JSON for the manifest.
    let q = file(&d, "inf.json", good.to_string().replace("\"formatVersion\":1", "\"formatVersion\":1e400").as_bytes());
    refused(&h, "colour.invalidFile", || import(&h, &q, json!({})));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn ids_colliding_inside_the_file_are_refused() {
    let d = dir();
    let h = fixture();
    let p = d.join("ids.animpal");
    let mut m = main_manifest();
    let first = m["palettes"][0]["swatches"][0]["colourId"].clone();
    m["palettes"][0]["swatches"][1]["colourId"] = first;
    archive(&p, &m, &[]);
    // Inside one palette the value reader finds it first (the palette is not a valid value).
    let e = refused(&h, "colour.invalidValue", || import(&h, &p, json!({})));
    assert_eq!(
        (e.details["pointer"].clone(), e.details["rule"].clone()),
        (json!("/palettes/0/swatches/1"), json!("duplicate"))
    );
    // Two palettes of one id, and a colour id shared across two palettes of the file.
    let base = main_manifest();
    let mut two = base.clone();
    let mut second = base["palettes"][0].clone();
    second["name"] = json!("Again");
    for s in second["swatches"].as_array_mut().unwrap() {
        s.as_object_mut().unwrap().remove("colourId");
    }
    two["palettes"].as_array_mut().unwrap().push(second.clone());
    archive(&p, &two, &[]);
    let e = refused(&h, "colour.invalidFile", || import(&h, &p, json!({})));
    assert_eq!(e.details["pointer"], "/palettes/1/id");
    let mut across = base.clone();
    let mut other = base["palettes"][0].clone();
    other.as_object_mut().unwrap().remove("id");
    other["name"] = json!("Other");
    across["palettes"].as_array_mut().unwrap().push(other);
    archive(&p, &across, &[]);
    let e = refused(&h, "colour.invalidFile", || import(&h, &p, json!({})));
    assert_eq!(e.details["pointer"], "/palettes/1/swatches/0/colourId");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn the_counts_are_bounded_at_the_bound_and_one_past() {
    let d = dir();
    let p = d.join("count.animpal");
    let minimal = |i: usize| json!({ "name": format!("P{i}"), "styles": [{ "name": "S" }], "swatches": [] });
    let with = |n: usize| json!({ "format": "animpal", "formatVersion": 1, "palettes": (0..n).map(minimal).collect::<Vec<_>>() });
    // The file: at most 1,024 palettes.
    let h = fixture();
    archive(&p, &with(1025), &[]);
    let e = refused(&h, "colour.invalidValue", || import(&h, &p, json!({})));
    assert_eq!(e.details["pointer"], "/palettes", "{e:?}");
    // The project: at most 1,024 (the fixture has two).
    archive(&p, &with(1023), &[]);
    refused(&h, "colour.invalidValue", || import(&h, &p, json!({})));
    archive(&p, &with(1022), &[]);
    let r = ok(&h, "colour.palette.import", json!({ "path": s(&p) }));
    assert_eq!(r["paletteIds"].as_array().unwrap().len(), 1022);
    // Styles: at most 1,024 a palette.
    let styles = |n: usize| {
        json!({ "format": "animpal", "formatVersion": 1, "palettes": [{ "name": "Wide",
            "styles": (0..n).map(|i| json!({ "name": format!("S{i}") })).collect::<Vec<_>>(), "swatches": [] }] })
    };
    let h = fixture();
    archive(&p, &styles(1025), &[]);
    refused(&h, "colour.invalidValue", || import(&h, &p, json!({})));
    archive(&p, &styles(1024), &[]);
    ok(&h, "colour.palette.import", json!({ "path": s(&p) }));
    // Stops: at most 256 a gradient.
    let stops = |n: usize| {
        let st: Vec<Value> = (0..n).map(|i| json!({ "position": i as f64 / n as f64, "rgba": "#102030FF" })).collect();
        json!({ "format": "animpal", "formatVersion": 1, "palettes": [{ "name": "Stops", "styles": [{ "id": "sty_01K7XXXXXXXXXXXXXXXXXXXXX1", "name": "S" }],
            "swatches": [{ "name": "G", "kind": "linearGradient", "values": { "sty_01K7XXXXXXXXXXXXXXXXXXXXX1": { "stops": st } } }] }] })
    };
    archive(&p, &stops(257), &[]);
    refused(&h, "colour.invalidValue", || import(&h, &p, json!({})));
    archive(&p, &stops(256), &[]);
    ok(&h, "colour.palette.import", json!({ "path": s(&p) }));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn the_largest_palette_imports_and_one_swatch_more_is_refused() {
    let d = dir();
    let p = d.join("swatches.animpal");
    let make = |n: usize| {
        let sw: Vec<Value> = (0..n)
            .map(|i| json!({ "name": format!("C{i}"), "kind": "solid", "values": { "sty_01K7XXXXXXXXXXXXXXXXXXXXX1": { "rgba": "#336699FF" } } }))
            .collect();
        json!({ "format": "animpal", "formatVersion": 1, "palettes": [{ "name": "Big",
            "styles": [{ "id": "sty_01K7XXXXXXXXXXXXXXXXXXXXX1", "name": "S" }], "swatches": sw }] })
    };
    let h = fixture();
    archive(&p, &make(65_537), &[]);
    refused(&h, "colour.invalidValue", || import(&h, &p, json!({})));
    archive(&p, &make(65_536), &[]);
    let r = ok(&h, "colour.palette.import", json!({ "path": s(&p) }));
    let pal = ok(&h, "colour.palette.get", json!({ "paletteId": r["paletteIds"][0], "thumbnails": false }));
    assert_eq!(pal["swatches"].as_array().unwrap().len(), 65_536);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn truncated_and_corrupted_archives_never_stop_the_engine() {
    let d = dir();
    let src = fixture();
    let img = d.join("t.png");
    std::fs::write(&img, png(5, 5, [10, 200, 30, 255])).unwrap();
    ok(
        &src,
        "colour.swatch.create",
        json!({ "paletteId": crate::support::MAIN, "kind": "texture", "value": { "image": s(&img) } }),
    );
    let good = d.join("good.animpal");
    export(&src, &[crate::support::MAIN], &good);
    let bytes = std::fs::read(&good).unwrap();
    let h = fixture();
    let p = d.join("cut.animpal");
    let allowed = ["colour.invalidFile", "colour.invalidValue", "colour.unsupportedVersion", "colour.imageLoadFailed"];
    let step = (bytes.len() / 61).max(1);
    for cut in (0..bytes.len()).step_by(step) {
        std::fs::write(&p, &bytes[..cut]).unwrap();
        let before = snapshot(&h);
        let env = import(&h, &p, json!({}));
        let e = env.error.unwrap_or_else(|| panic!("a file cut at {cut} of {} was read", bytes.len()));
        assert!(allowed.contains(&e.code.as_str()), "cut at {cut}: {e:?}");
        assert_eq!(snapshot(&h), before);
    }
    for pos in (0..bytes.len()).step_by(step) {
        let mut b = bytes.clone();
        b[pos] ^= 0x5a;
        std::fs::write(&p, &b).unwrap();
        let env = import(&h, &p, json!({}));
        if let Some(e) = env.error {
            assert!(allowed.contains(&e.code.as_str()), "byte {pos} flipped: {e:?}");
        }
    }
    // The engine still answers.
    ok(&h, "colour.palette.list", json!({}));
    let _ = std::fs::remove_dir_all(&d);
}

/// Pads the central directory of a small archive (no comment, no ZIP64) with `extra` zero bytes and raises the size
/// its end record declares by as much.
fn pad_directory(bytes: &[u8], extra: usize) -> Vec<u8> {
    let eocd = bytes.len() - 22;
    assert_eq!(bytes[eocd..eocd + 4], 0x0605_4b50u32.to_le_bytes(), "an end record without a comment");
    let size = u32::from_le_bytes(bytes[eocd + 12..eocd + 16].try_into().unwrap());
    let mut out = bytes[..eocd].to_vec();
    out.resize(eocd + extra, 0);
    out.extend_from_slice(&bytes[eocd..]);
    let at = eocd + extra + 12;
    out[at..at + 4].copy_from_slice(&(size + extra as u32).to_le_bytes());
    out
}

/// Finding C71A-R1SB-01 (ruling G-16 item 1): the palette file's central directory is bounded before it is allocated,
/// by its records' largest size and by the palette reader's ceiling of 32 MiB, each at the bound and one past.
#[test]
fn the_central_directory_is_bounded_before_it_is_read() {
    let d = dir();
    let h = fixture();
    let manifest = main_manifest().to_string();
    // Enough records that the ceiling, not the records' bound, is the one reached: 200 x 196,651 bytes > 32 MiB.
    let mut entries = vec![raw("mimetype", MIME), raw("palettes.json", manifest.as_bytes())];
    for i in 0..200 {
        entries.push(raw(&format!("extra/{i}.bin"), b"x"));
    }
    let bytes = raw_zip(&entries);
    let eocd = bytes.len() - 22;
    let size = u32::from_le_bytes(bytes[eocd + 12..eocd + 16].try_into().unwrap()) as usize;
    let ceiling = 32usize << 20;
    let at = file(&d, "at.animpal", &pad_directory(&bytes, ceiling - size));
    let names = |h: &ExecutorHandle| ok(h, "colour.palette.list", json!({}))["palettes"].as_array().unwrap().len();
    let before = names(&h);
    ok(&h, "colour.palette.import", json!({ "path": s(&at) }));
    assert_eq!(names(&h), before + 1, "a directory of exactly the ceiling is read");
    let past = file(&d, "past.animpal", &pad_directory(&bytes, ceiling - size + 1));
    assert_eq!(reason(&h, &past), "sizeLimit");
    // Two records: a directory one byte larger than two of the largest records is refused as corrupt.
    let small = raw_zip(&[raw("mimetype", MIME), raw("palettes.json", manifest.as_bytes())]);
    let eocd = small.len() - 22;
    let size = u32::from_le_bytes(small[eocd + 12..eocd + 16].try_into().unwrap()) as usize;
    let lying = file(&d, "lying.animpal", &pad_directory(&small, 2 * (46 + 3 * 65_535) - size + 1));
    assert_eq!(reason(&h, &lying), "corrupt");
    let _ = std::fs::remove_dir_all(&d);
}

/// Findings SB-02 and SB-10 (ruling G-16 items 2 and 8): a valid texture before an invalid one in the same file leaves
/// no entry in the store when the import is refused; a batch whose later step fails keeps none of an accepted
/// import's textures; an accepted import's texture is in the store.
#[test]
#[cfg(feature = "test-hooks")]
fn a_refused_or_rolled_back_import_keeps_no_texture() {
    let d = dir();
    let h = fixture();
    let mut m = texture_manifest("textures/a.png");
    let styles: Vec<String> =
        m["palettes"][0]["styles"].as_array().unwrap().iter().map(|st| st["id"].as_str().unwrap().to_owned()).collect();
    let second: serde_json::Map<String, Value> =
        styles.iter().map(|st| (st.clone(), json!({ "image": "textures/b.png", "tile": true }))).collect();
    m["palettes"][0]["swatches"].as_array_mut().unwrap().push(json!({ "colourId": "col_01K7YYYYYYYYYYYYYYYYYYYYY2",
        "name": "Bad", "kind": "texture", "deformable": false, "values": second }));
    let mixed = d.join("mixed.animpal");
    let good_png = png(3, 3, [200, 10, 10, 255]);
    archive(&mixed, &m, &[("textures/a.png", &good_png), ("textures/b.png", b"not an image at all")]);
    let blobs = h.blob_names().unwrap();
    refused(&h, "colour.imageLoadFailed", || import(&h, &mixed, json!({})));
    assert_eq!(h.blob_names().unwrap(), blobs, "the valid first texture was not kept");
    // An accepted import, then a failing step: the batch rolls back and keeps no texture either.
    let good = d.join("good.animpal");
    archive(&good, &texture_manifest("textures/a.png"), &[("textures/a.png", &good_png)]);
    let before = snapshot(&h);
    let failed = batch(
        &h,
        json!({ "label": "rolled back", "steps": [{ "id": "colour.palette.import", "params": { "path": s(&good) } },
            { "id": "colour.swatch.move", "params": { "colourId": crate::support::sw("Skin"), "index": 99 } }] }),
    );
    assert!(!failed.is_ok(), "the batch must fail");
    assert_eq!(snapshot(&h), before, "nothing of the import is kept, its texture included");
    // Accepted: the texture enters the store with the call.
    ok(&h, "colour.palette.import", json!({ "path": s(&good) }));
    let after = h.blob_names().unwrap();
    assert_eq!(after.len(), blobs.len() + 1, "{after:?}");
    let _ = std::fs::remove_dir_all(&d);
}

/// Ruling G-16 item 4: the bare manifest is read through a bounded reader; 64 MiB is read, one byte more is refused
/// with the limit's name, maximum and actual size.
#[test]
fn the_bare_manifest_is_bounded_at_the_bound_and_one_past() {
    let d = dir();
    let h = fixture();
    let mut m = main_manifest();
    m["palettes"][0].as_object_mut().unwrap().remove("id");
    m["palettes"][0]["name"] = json!("Big");
    let body = m.to_string();
    let max = 64usize << 20;
    let mut at = body.clone().into_bytes();
    at.resize(max, b' ');
    let p = file(&d, "at.json", &at);
    ok(&h, "colour.palette.import", json!({ "path": s(&p) }));
    at.push(b' ');
    let p = file(&d, "past.json", &at);
    let e = refused(&h, "colour.invalidFile", || import(&h, &p, json!({})));
    assert_eq!(e.details["limit"], "manifestBytes", "{e:?}");
    assert_eq!(e.details["maximum"], json!(max), "{e:?}");
    assert_eq!(e.details["actual"], json!(max + 1), "{e:?}");
    let _ = std::fs::remove_dir_all(&d);
}

/// Ruling G-16 item 14: two entries whose names differ only in case are two entries (archive names are exact), each
/// read as the texture of the manifest path that names it; the textures stay distinct after the import.
#[test]
fn entries_differing_only_in_case_are_two_textures() {
    let d = dir();
    let h = fixture();
    let mut m = texture_manifest("textures/a.png");
    let styles: Vec<String> =
        m["palettes"][0]["styles"].as_array().unwrap().iter().map(|st| st["id"].as_str().unwrap().to_owned()).collect();
    let upper: serde_json::Map<String, Value> =
        styles.iter().map(|st| (st.clone(), json!({ "image": "textures/A.png", "tile": true }))).collect();
    m["palettes"][0]["swatches"].as_array_mut().unwrap().push(json!({ "colourId": "col_01K7YYYYYYYYYYYYYYYYYYYYY3",
        "name": "Upper", "kind": "texture", "deformable": false, "values": upper }));
    let f = d.join("case.animpal");
    let (red, blue) = (png(2, 2, [255, 0, 0, 255]), png(2, 2, [0, 0, 255, 255]));
    archive(&f, &m, &[("textures/a.png", &red), ("textures/A.png", &blue)]);
    let r = ok(&h, "colour.palette.import", json!({ "path": s(&f) }));
    assert_eq!(r["missingTextures"], json!([]), "{r}");
    let pal = crate::support::palette(&h, r["paletteIds"][0].as_str().unwrap());
    // The file's style ids are Main's (in use): the values are keyed by new ones; each swatch's first value is read.
    let image = |i: usize| pal["swatches"][i]["values"].as_object().unwrap().values().next().unwrap()["image"].clone();
    assert_ne!(image(0), image(1), "two textures: {pal}");
    let _ = std::fs::remove_dir_all(&d);
}
