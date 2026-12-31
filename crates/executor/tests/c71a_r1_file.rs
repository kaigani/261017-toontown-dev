#![allow(clippy::unwrap_used, missing_docs, reason = "review")]
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tt_executor::{ExecutorConfig, ExecutorHandle, Invocation};
fn fixture() -> ExecutorHandle {
    let h = ExecutorHandle::spawn(ExecutorConfig { budget: Duration::from_secs(60) }).unwrap();
    assert!(h.open_document(tt_model::fixture::sample_document(1).unwrap(), None, false).is_ok());
    h
}
fn invoke(h: &ExecutorHandle, c: &str, p: Value) -> tt_executor::Envelope {
    let t = Instant::now();
    let e = h.invoke(Invocation::user(c, p));
    assert!(t.elapsed() < Duration::from_secs(60), "hang: {c}");
    e
}
fn ok(h: &ExecutorHandle, c: &str, p: Value) -> Value {
    let e = invoke(h, c, p);
    assert!(e.is_ok(), "{c}: {e:?}");
    e.result.unwrap()
}
fn pal(h: &ExecutorHandle, id: &Value) -> Value {
    ok(h, "colour.palette.get", json!({"paletteId":id}))
}
struct Dir(PathBuf);
impl Dir {
    fn new() -> Self {
        let d = std::env::temp_dir().join(format!("c71a-r1-{}", tt_persist::fsx::random_token(8)));
        std::fs::create_dir(&d).unwrap();
        Self(d)
    }
    fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let p = self.0.join(name);
        std::fs::write(&p, bytes).unwrap();
        p
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn strip(v: &mut Value) {
    match v {
        Value::Object(m) => {
            m.remove("rev");
            for v in m.values_mut() {
                strip(v);
            }
        }
        Value::Array(a) => a.iter_mut().for_each(strip),
        _ => {}
    }
}
fn state(h: &ExecutorHandle) -> Value {
    let l = ok(h, "colour.palette.list", json!({"includeHidden":true}));
    let p: Vec<_> = l["palettes"].as_array().unwrap().iter().map(|p| pal(h, &p["id"])).collect();
    let scenes = ok(h, "doc.object.find", json!({"type":"scene","limit":100}));
    let maps: Vec<_> = scenes["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| ok(h, "colour.sceneStyles.get", json!({"sceneId":s["id"]})))
        .collect();
    let mut v = json!({"palettes":p,"maps":maps});
    strip(&mut v);
    v
}
fn reject(h: &ExecutorHandle, c: &str, p: Value, allowed: &[&str]) {
    let before = state(h);
    let hist = ok(h, "edit.history.get", json!({}));
    let rev = h.snapshot().unwrap().unwrap().document_rev();
    let rx = h.subscribe();
    let e = invoke(h, c, p);
    assert_eq!(state(h), before);
    assert_eq!(h.snapshot().unwrap().unwrap().document_rev(), rev);
    assert_eq!(ok(h, "edit.history.get", json!({})), hist);
    assert!(!rx.try_iter().any(|e| e.name.starts_with("colour.")));
    assert!(e.error.as_ref().is_some_and(|e| allowed.contains(&e.code.as_str())), "{e:?}");
}
fn manifest(i: usize) -> Value {
    let pid = format!("pal_01K7YYYYYYYYYYYYYYYY{:06}", i);
    let sid = format!("sty_01K7YYYYYYYYYYYYYYYY{:06}", i);
    let cid = format!("col_01K7YYYYYYYYYYYYYYYY{:06}", i);
    json!({"format":"animpal","formatVersion":1,"author":"Review","copyright":"","palettes":[{"id":pid,"name":format!("Import {i}"),"styles":[{"id":sid,"name":"Default"}],"swatches":[{"colourId":cid,"name":"Ink","kind":"solid","deformable":false,"values":{sid:{"rgba":"#193D6185"}}}]}]})
}
fn texture_manifest(i: usize, path: &str) -> Value {
    let mut m = manifest(i);
    let s = m["palettes"][0]["styles"][0]["id"].as_str().unwrap().to_owned();
    m["palettes"][0]["swatches"][0]["kind"] = json!("texture");
    m["palettes"][0]["swatches"][0]["values"][s] = json!({"image":path,"tile":true});
    m
}
fn crc(data: &[u8]) -> u32 {
    let mut c = !0u32;
    for b in data {
        c ^= u32::from(*b);
        for _ in 0..8 {
            c = (c >> 1) ^ if c & 1 == 1 { 0xEDB88320 } else { 0 };
        }
    }
    !c
}
// Independent stored ZIP encoder; `declared` deliberately lies about uncompressed size.
fn zip(entries: &[(&str, Vec<u8>, Option<u32>)]) -> Vec<u8> {
    let mut out = vec![];
    let mut cd = vec![];
    for (name, data, declared) in entries {
        let offset = out.len() as u32;
        let size = data.len() as u32;
        let n = name.len() as u16;
        out.extend(0x04034b50u32.to_le_bytes());
        out.extend(20u16.to_le_bytes());
        out.extend([0u8; 8]);
        out.extend(crc(data).to_le_bytes());
        out.extend(size.to_le_bytes());
        out.extend(declared.unwrap_or(size).to_le_bytes());
        out.extend(n.to_le_bytes());
        out.extend(0u16.to_le_bytes());
        out.extend(name.as_bytes());
        out.extend(data);
        cd.extend(0x02014b50u32.to_le_bytes());
        cd.extend(20u16.to_le_bytes());
        cd.extend(20u16.to_le_bytes());
        cd.extend([0u8; 8]);
        cd.extend(crc(data).to_le_bytes());
        cd.extend(size.to_le_bytes());
        cd.extend(declared.unwrap_or(size).to_le_bytes());
        cd.extend(n.to_le_bytes());
        cd.extend([0u8; 12]);
        cd.extend(offset.to_le_bytes());
        cd.extend(name.as_bytes());
    }
    let off = out.len() as u32;
    out.extend(&cd);
    out.extend(0x06054b50u32.to_le_bytes());
    out.extend([0u8; 4]);
    out.extend((entries.len() as u16).to_le_bytes());
    out.extend((entries.len() as u16).to_le_bytes());
    out.extend((cd.len() as u32).to_le_bytes());
    out.extend(off.to_le_bytes());
    out.extend(0u16.to_le_bytes());
    out
}
fn archive(m: &Value, textures: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut entries = vec![
        ("mimetype", b"application/x-animpal+zip".to_vec(), None),
        ("palettes.json", m.to_string().into_bytes(), None),
    ];
    entries.extend(textures.iter().map(|(n, b)| (*n, b.clone(), None)));
    zip(&entries)
}
fn chunk(out: &mut Vec<u8>, name: &[u8; 4], data: &[u8]) {
    out.extend((data.len() as u32).to_be_bytes());
    out.extend(name);
    out.extend(data);
    let mut body = name.to_vec();
    body.extend(data);
    out.extend(crc(&body).to_be_bytes());
}
// PNG RGBA8, filter 0, zlib stored blocks, with independent Adler-32 and CRC-32.
fn png(w: u32, h: u32, pixel: [u8; 4]) -> Vec<u8> {
    let mut raw = vec![];
    for _ in 0..h {
        raw.extend([0]);
        for _ in 0..w {
            raw.extend(pixel);
        }
    }
    let mut z = vec![0x78, 0x01];
    let chunks = raw.chunks(65535);
    let count = chunks.len();
    for (i, b) in chunks.enumerate() {
        z.push(u8::from(i + 1 == count));
        let n = b.len() as u16;
        z.extend(n.to_le_bytes());
        z.extend((!n).to_le_bytes());
        z.extend(b);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for n in raw {
        a = (a + u32::from(n)) % 65521;
        b = (b + a) % 65521;
    }
    z.extend(((b << 16) | a).to_be_bytes());
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut header = vec![];
    header.extend(w.to_be_bytes());
    header.extend(h.to_be_bytes());
    header.extend([8, 6, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &header);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}
fn export(h: &ExecutorHandle, ids: Value, p: &Path) {
    ok(h, "colour.palette.export", json!({"paletteIds":ids,"path":p,"overwrite":true}));
}

struct Bits<'a> {
    bytes: &'a [u8],
    bit: usize,
}
impl Bits<'_> {
    fn read(&mut self, n: usize) -> usize {
        let mut v = 0;
        for i in 0..n {
            v |= usize::from((self.bytes[self.bit / 8] >> (self.bit % 8)) & 1) << i;
            self.bit += 1;
        }
        v
    }
}
struct Huff(Vec<(usize, usize, usize)>);
impl Huff {
    fn new(lengths: &[usize]) -> Self {
        let mut counts = [0usize; 16];
        for &n in lengths {
            if n > 0 {
                counts[n] += 1;
            }
        }
        let mut next = [0usize; 16];
        let mut code = 0;
        for n in 1..16 {
            code = (code + counts[n - 1]) << 1;
            next[n] = code;
        }
        let mut entries = vec![];
        for (symbol, &n) in lengths.iter().enumerate() {
            if n > 0 {
                let code = next[n];
                next[n] += 1;
                let mut reversed = 0;
                for i in 0..n {
                    reversed = (reversed << 1) | ((code >> i) & 1);
                }
                entries.push((n, reversed, symbol));
            }
        }
        Self(entries)
    }
    #[allow(clippy::panic, reason = "oracle rejects malformed Huffman code")]
    fn symbol(&self, b: &mut Bits<'_>) -> usize {
        let mut code = 0;
        for n in 1..=15 {
            code |= b.read(1) << (n - 1);
            if let Some(e) = self.0.iter().find(|e| e.0 == n && e.1 == code) {
                return e.2;
            }
        }
        panic!("invalid Huffman code")
    }
}
// RFC 1951, independent of the product's ZIP/inflate readers. Only used on our export.
#[allow(clippy::panic, reason = "oracle rejects malformed deflate stream")]
fn inflate(bytes: &[u8]) -> Vec<u8> {
    let mut b = Bits { bytes, bit: 0 };
    let mut out = vec![];
    loop {
        let last = b.read(1);
        let kind = b.read(2);
        if kind == 0 {
            b.bit = b.bit.div_ceil(8) * 8;
            let n = b.read(16);
            assert_eq!(b.read(16), (!n) & 65535);
            for _ in 0..n {
                out.push(b.read(8) as u8);
            }
        } else {
            let (lit, dist) = if kind == 1 {
                let mut l = vec![8; 288];
                l[144..256].fill(9);
                l[256..280].fill(7);
                (Huff::new(&l), Huff::new(&[5; 32]))
            } else {
                assert_eq!(kind, 2);
                let nl = b.read(5) + 257;
                let nd = b.read(5) + 1;
                let nc = b.read(4) + 4;
                let order = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
                let mut cl = [0usize; 19];
                for i in 0..nc {
                    cl[order[i]] = b.read(3);
                }
                let tree = Huff::new(&cl);
                let mut ls = vec![];
                while ls.len() < nl + nd {
                    let n = tree.symbol(&mut b);
                    match n {
                        0..=15 => ls.push(n),
                        16 => {
                            let v = *ls.last().unwrap();
                            let repeat = b.read(2) + 3;
                            ls.extend(std::iter::repeat_n(v, repeat));
                        }
                        17 => {
                            let repeat = b.read(3) + 3;
                            ls.extend(std::iter::repeat_n(0, repeat));
                        }
                        18 => {
                            let repeat = b.read(7) + 11;
                            ls.extend(std::iter::repeat_n(0, repeat));
                        }
                        _ => panic!("invalid code length"),
                    }
                }
                assert_eq!(ls.len(), nl + nd);
                (Huff::new(&ls[..nl]), Huff::new(&ls[nl..]))
            };
            loop {
                let n = lit.symbol(&mut b);
                match n {
                    0..=255 => out.push(n as u8),
                    256 => break,
                    257..=285 => {
                        const LB: [usize; 29] = [
                            3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115,
                            131, 163, 195, 227, 258,
                        ];
                        const LE: [usize; 29] =
                            [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
                        const DB: [usize; 30] = [
                            1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
                            2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
                        ];
                        const DE: [usize; 30] = [
                            0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12,
                            13, 13,
                        ];
                        let length = LB[n - 257] + b.read(LE[n - 257]);
                        let d = dist.symbol(&mut b);
                        let distance = DB[d] + b.read(DE[d]);
                        for _ in 0..length {
                            out.push(out[out.len() - distance]);
                        }
                    }
                    _ => panic!("invalid literal"),
                };
                assert!(out.len() < 1 << 20);
            }
        }
        if last == 1 {
            break;
        }
    }
    out
}
fn read_export(path: &Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    let bytes = std::fs::read(path).unwrap();
    let mut pos = 0;
    let mut out = std::collections::BTreeMap::new();
    while bytes.get(pos..pos + 4) == Some(&0x04034b50u32.to_le_bytes()) {
        let u16at = |i| u16::from_le_bytes(bytes[i..i + 2].try_into().unwrap()) as usize;
        let u32at = |i| u32::from_le_bytes(bytes[i..i + 4].try_into().unwrap());
        let n = u16at(pos + 26);
        let extra = u16at(pos + 28);
        let size = u32at(pos + 18) as usize;
        let name = std::str::from_utf8(&bytes[pos + 30..pos + 30 + n]).unwrap().to_owned();
        let start = pos + 30 + n + extra;
        let payload = &bytes[start..start + size];
        let decoded = match u16at(pos + 8) {
            0 => payload.to_vec(),
            8 => inflate(payload),
            n => {
                assert_eq!(n, 0, "unsupported method");
                vec![]
            }
        };
        assert_eq!(decoded.len(), u32at(pos + 22) as usize);
        assert_eq!(crc(&decoded), u32at(pos + 14));
        assert!(out.insert(name, decoded).is_none());
        pos = start + size;
    }
    assert!(!out.is_empty());
    out
}

#[test]
fn case19_round_trip_four_kinds_two_styles() {
    let d = Dir::new();
    let src = fixture();
    let a = d.file("a.png", &png(3, 2, [90, 150, 210, 85]));
    let b = d.file("b.png", &png(2, 3, [210, 90, 150, 170]));
    let mut originals = vec![];
    for name in ["Export A", "Export B"] {
        let id=ok(&src,"colour.palette.create",json!({"name":name,"styles":["Day","Night"],"swatches":[{"value":{"rgba":"#12345678"}},{"kind":"linearGradient","value":{"stops":[{"position":0,"rgba":"#13579BDF"},{"position":1,"rgba":"#2468ACE0"}]}},{"kind":"radialGradient","value":{"stops":[{"position":0,"rgba":"#01020304"},{"position":1,"rgba":"#F1E2D3C4"}]}},{"kind":"texture","value":{"image":a}}]}))["paletteId"].clone();
        let p = pal(&src, &id);
        ok(
            &src,
            "colour.swatch.set",
            json!({"colourId":p["swatches"][3]["colourId"],"styleId":p["styles"][1]["id"],"image":b}),
        );
        originals.push(pal(&src, &id));
    }
    let ids: Vec<_> = originals.iter().map(|p| p["id"].clone()).collect();
    let file = d.0.join("round.animpal");
    export(&src, json!(ids), &file);
    let dst = ExecutorHandle::spawn(ExecutorConfig { budget: Duration::from_secs(60) }).unwrap();
    ok(&dst, "project.create", json!({"name":"Round trip target"}));
    let r = ok(&dst, "colour.palette.import", json!({"path":file}));
    assert_eq!(r["paletteIds"], json!(ids));
    for p in &originals {
        let mut a = pal(&dst, &p["id"]);
        let mut b = p.clone();
        strip(&mut a);
        strip(&mut b);
        assert_eq!(a, b);
    }
    let entries = read_export(&file);
    assert!(entries.contains_key("palettes.json"));
    assert!(entries.keys().filter(|n| n.ends_with(".png")).all(|n| n.starts_with("textures/")));
    let m: Value = serde_json::from_slice(&entries["palettes.json"]).unwrap();
    for k in ["format", "formatVersion", "author", "copyright", "palettes"] {
        assert!(m.get(k).is_some());
    }
    for p in m["palettes"].as_array().unwrap() {
        for sw in p["swatches"].as_array().unwrap() {
            assert_eq!(sw["values"].as_object().unwrap().len(), 2);
            for (st, v) in sw["values"].as_object().unwrap() {
                assert!(p["styles"].as_array().unwrap().iter().any(|s| s["id"] == *st));
                if let Some(path) = v["image"].as_str() {
                    let (w, h, px) = tt_render::decode_png(&entries[path], 4096).unwrap();
                    let night = p["styles"][1]["id"] == *st;
                    assert_eq!((w, h), if night { (2, 3) } else { (3, 2) });
                    let expected = if night { [210, 90, 150, 170] } else { [90, 150, 210, 85] };
                    assert!(px.as_chunks::<4>().0.iter().all(|p| *p == expected), "decoded {px:?}");
                } else if sw["kind"] == "solid" {
                    assert_eq!(v["rgba"].as_str().unwrap().len(), 9);
                } else {
                    for stop in v["stops"].as_array().unwrap() {
                        assert_eq!(stop["rgba"].as_str().unwrap().len(), 9);
                    }
                }
            }
        }
    }
}
#[test]
fn case20_bare_json_unknown_fields() {
    let d = Dir::new();
    let h = fixture();
    let mut m = manifest(20);
    m["future"] = json!({"anything":[1,2,3]});
    m["palettes"][0]["swatches"][0]["future"] = json!(true);
    let f = d.file("bare.animpal", m.to_string().as_bytes());
    let r = ok(&h, "colour.palette.import", json!({"path":f}));
    let mut got = pal(&h, &r["paletteIds"][0]);
    strip(&mut got);
    let mut expected = m["palettes"][0].clone();
    expected["swatches"][0].as_object_mut().unwrap().remove("future");
    assert_eq!(got["swatches"][0]["values"], expected["swatches"][0]["values"]);
    assert_eq!(got["id"], expected["id"]);
}
#[test]
fn case21_id_conflicts() {
    let d = Dir::new();
    let m = manifest(21);
    let f = d.file("policy.animpal", m.to_string().as_bytes());
    for policy in ["copy", "replace", "skip"] {
        let h = fixture();
        ok(&h, "colour.palette.import", json!({"path":f}));
        let before = state(&h);
        let hist = ok(&h, "edit.history.get", json!({}));
        if policy == "replace" {
            ok(
                &h,
                "colour.swatch.set",
                json!({"colourId":m["palettes"][0]["swatches"][0]["colourId"],"rgba":"#FFFFFFFF"}),
            );
        }
        let r = ok(&h, "colour.palette.import", json!({"path":f,"onIdConflict":policy}));
        if policy == "skip" {
            assert_eq!(r["paletteIds"], json!([]));
            assert_eq!(state(&h), before);
            assert_eq!(ok(&h, "edit.history.get", json!({})), hist);
        } else {
            assert_eq!(ok(&h, "colour.current.get", json!({}))["paletteId"], r["paletteIds"][0]);
            if policy == "copy" {
                let p = pal(&h, &r["paletteIds"][0]);
                assert_ne!(p["id"], m["palettes"][0]["id"]);
                assert_ne!(p["styles"][0]["id"], m["palettes"][0]["styles"][0]["id"]);
                assert_ne!(p["swatches"][0]["colourId"], m["palettes"][0]["swatches"][0]["colourId"]);
                assert_eq!(p["name"], "Import 21 2");
                ok(&h, "edit.undo", json!({}));
                assert_eq!(state(&h), before);
            } else {
                assert_eq!(r["paletteIds"][0], m["palettes"][0]["id"]);
                assert_eq!(
                    pal(&h, &r["paletteIds"][0])["swatches"][0]["values"],
                    m["palettes"][0]["swatches"][0]["values"]
                );
            }
        }
    }
    let h = fixture();
    let main = pal(&h, &json!("palette:\"Main\""));
    let mut m = manifest(22);
    m["palettes"][0]["swatches"][0]["colourId"] = main["swatches"][0]["colourId"].clone();
    let f = d.file("colour-conflict.animpal", m.to_string().as_bytes());
    let r = ok(&h, "colour.palette.import", json!({"path":f}));
    assert_ne!(pal(&h, &r["paletteIds"][0])["swatches"][0]["colourId"], main["swatches"][0]["colourId"]);
    assert!(r["reIdentified"].as_array().unwrap().contains(&main["swatches"][0]["colourId"]));
}
#[test]
fn case22_import_export_refusals() {
    let d = Dir::new();
    let h = fixture();
    for (name, m, code) in [
        ("format", json!({"format":"wrong","formatVersion":1,"palettes":[]}), "colour.invalidFile"),
        ("version", json!({"format":"animpal","formatVersion":2,"palettes":[]}), "colour.unsupportedVersion"),
    ] {
        let f = d.file(name, m.to_string().as_bytes());
        reject(&h, "colour.palette.import", json!({"path":f}), &[code]);
    }
    let f = d.file("not.animpal", b"unrelated bytes");
    reject(&h, "colour.palette.import", json!({"path":f}), &["colour.invalidFile"]);
    for (path, ids, code) in [
        (
            d.0.join("missing/output.animpal").to_string_lossy().into_owned(),
            json!(["palette:\"Main\""]),
            "colour.invalidPath",
        ),
        (d.0.join("none.animpal").to_string_lossy().into_owned(), json!([]), "colour.nothingToExport"),
    ] {
        let before: Vec<_> = std::fs::read_dir(&d.0).unwrap().map(|e| e.unwrap().file_name()).collect();
        reject(&h, "colour.palette.export", json!({"path":path,"paletteIds":ids}), &[code]);
        let after: Vec<_> = std::fs::read_dir(&d.0).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(before, after);
    }
    let f = d.file("exists.animpal", b"keep me");
    reject(&h, "colour.palette.export", json!({"path":f,"paletteIds":["palette:\"Effects\""]}), &["colour.fileExists"]);
    assert_eq!(std::fs::read(&f).unwrap(), b"keep me");
    export(&h, json!(["palette:\"Effects\""]), &f);
    assert_ne!(std::fs::read(&f).unwrap(), b"keep me");
    let f = d.0.join("extension");
    export(&h, json!(["palette:\"Effects\""]), &f);
    assert!(f.with_extension("animpal").exists());
}
#[test]
fn case22_empty_export_path_code() {
    let h = fixture();
    reject(
        &h,
        "colour.palette.export",
        json!({"path":"","paletteIds":["palette:\"Effects\""]}),
        // Ruling G-18 item 6 (authorised edit): the argument layer refuses the empty string first.
        &["arg.invalid"],
    );
}
#[test]
fn case23_missing_texture_per_style() {
    let d = Dir::new();
    let h = fixture();
    let mut m = texture_manifest(23, "textures/present.png");
    m["palettes"][0]["styles"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"sty_01K7YYYYYYYYYYYYYYYY000024","name":"Other"}));
    m["palettes"][0]["swatches"][0]["values"]["sty_01K7YYYYYYYYYYYYYYYY000024"] =
        json!({"image":"textures/missing.png","tile":false});
    let f = d.file("missing.animpal", &archive(&m, &[("textures/present.png", png(3, 2, [30, 60, 90, 255]))]));
    let e = invoke(&h, "colour.palette.import", json!({"path":f}));
    assert!(e.is_ok(), "{e:?}");
    assert!(e.warnings.iter().any(|w| w.code == "colour.textureMissing"));
    let r = e.result.unwrap();
    assert_eq!(r["missingTextures"], json!(["textures/missing.png"]));
    let p = pal(&h, &r["paletteIds"][0]);
    let vs = p["swatches"][0]["values"].as_object().unwrap();
    assert_eq!(vs["sty_01K7YYYYYYYYYYYYYYYY000024"]["width"], 1);
    assert_eq!(vs["sty_01K7YYYYYYYYYYYYYYYY000023"]["width"], 3);
}
fn hostile(bytes: Vec<u8>, allowed: &[&str]) {
    let d = Dir::new();
    let h = fixture();
    let f = d.file("hostile.animpal", &bytes);
    reject(&h, "colour.palette.import", json!({"path":f}), allowed);
}
#[test]
fn case24_duplicate_manifest() {
    let m = manifest(24).to_string().into_bytes();
    hostile(zip(&[("palettes.json", m.clone(), None), ("palettes.json", m, None)]), &["colour.invalidFile"]);
}
#[test]
fn case24_size_lie() {
    hostile(zip(&[("palettes.json", manifest(24).to_string().into_bytes(), Some(12))]), &["colour.invalidFile"]);
}
#[test]
fn case24_unsafe_texture_paths() {
    for path in ["textures/../../x.png", "outside/x.png"] {
        hostile(archive(&texture_manifest(24, path), &[]), &["colour.invalidFile"]);
    }
}
#[test]
fn case24_text_image() {
    hostile(
        archive(&texture_manifest(24, "textures/a.png"), &[("textures/a.png", b"not an image".to_vec())]),
        &["colour.invalidFile", "colour.imageLoadFailed"],
    );
}
#[test]
fn case24_version_overflow() {
    let mut m = manifest(24);
    m["formatVersion"] = json!(1e99);
    hostile(m.to_string().into_bytes(), &["colour.invalidFile"]);
}
#[test]
fn case24_stop_position() {
    let mut m = manifest(24);
    let sw = &mut m["palettes"][0]["swatches"][0];
    sw["kind"] = json!("linearGradient");
    for v in sw["values"].as_object_mut().unwrap().values_mut() {
        *v = json!({"stops":[{"position":0,"rgba":"#000000FF"},{"position":2,"rgba":"#FFFFFFFF"}]});
    }
    hostile(archive(&m, &[]), &["colour.invalidFile", "colour.invalidValue"]);
}
#[test]
fn case24_duplicate_colour_id() {
    let mut m = manifest(24);
    let sw = m["palettes"][0]["swatches"][0].clone();
    m["palettes"][0]["swatches"].as_array_mut().unwrap().push(sw);
    hostile(archive(&m, &[]), &["colour.invalidFile", "colour.invalidValue"]);
}
#[test]
fn case24_deep_json() {
    let mut b = b"{\"format\":\"animpal\",\"formatVersion\":1,\"palettes\":".to_vec();
    b.extend(std::iter::repeat_n(b'[', 100000));
    b.push(b'0');
    b.extend(std::iter::repeat_n(b']', 100000));
    b.push(b'}');
    hostile(b, &["colour.invalidFile"]);
}
#[test]
fn case24_truncated_zip() {
    let mut b = archive(&manifest(24), &[]);
    b.truncate(b.len() - 13);
    hostile(b, &["colour.invalidFile"]);
}
#[test]
fn case24_huge_png_header() {
    let mut b = png(1, 1, [1, 2, 3, 255]);
    b[16..20].copy_from_slice(&60000u32.to_be_bytes());
    b[20..24].copy_from_slice(&60000u32.to_be_bytes());
    let c = crc(&b[12..29]);
    b[29..33].copy_from_slice(&c.to_be_bytes());
    hostile(
        archive(&texture_manifest(24, "textures/huge.png"), &[("textures/huge.png", b)]),
        &["colour.invalidFile", "colour.invalidValue"],
    );
}
#[test]
fn case25_texture_defaults_alpha_and_style_replace() {
    let d = Dir::new();
    let h = fixture();
    let a = d.file("alpha.png", &png(2, 3, [90, 150, 210, 85]));
    let b = d.file("other.png", &png(3, 2, [210, 90, 150, 170]));
    let main = pal(&h, &json!("palette:\"Main\""));
    let hs = ok(&h, "edit.history.get", json!({}));
    let rx = h.subscribe();
    let r = ok(&h, "colour.swatch.create", json!({"paletteId":main["id"],"kind":"texture","value":{"image":a}}));
    let history = ok(&h, "edit.history.get", json!({}));
    assert_eq!(history["position"], hs["position"].as_u64().unwrap() + 1);
    assert_eq!(history["entries"].as_array().unwrap().last().unwrap()["label"], "Add Texture");
    let events: Vec<_> = rx.try_iter().filter(|e| e.name == "colour.swatch.changed").map(|e| e.payload).collect();
    assert_eq!(events, vec![json!({"paletteId":main["id"],"colourId":r["colourId"],"change":"created"})]);
    let p = pal(&h, &main["id"]);
    let sw = p["swatches"].as_array().unwrap().iter().find(|s| s["colourId"] == r["colourId"]).unwrap();
    assert_eq!(sw["name"], "Texture");
    assert_eq!(sw["deformable"], false);
    for v in sw["values"].as_object().unwrap().values() {
        assert_eq!(v["tile"], true);
        assert_eq!((v["width"].clone(), v["height"].clone()), (json!(2), json!(3)));
    }
    let active = ok(&h, "colour.current.get", json!({}))["styleId"].clone();
    let hs = ok(&h, "edit.history.get", json!({}));
    let rx = h.subscribe();
    ok(&h, "colour.swatch.set", json!({"colourId":r["colourId"],"image":b}));
    let history = ok(&h, "edit.history.get", json!({}));
    assert_eq!(history["position"], hs["position"].as_u64().unwrap() + 1);
    assert_eq!(history["entries"].as_array().unwrap().last().unwrap()["label"], "Edit Texture");
    let events: Vec<_> = rx.try_iter().filter(|e| e.name == "colour.swatch.changed").map(|e| e.payload).collect();
    assert_eq!(
        events,
        vec![json!({"paletteId":main["id"],"colourId":r["colourId"],"styleId":active,"change":"edited"})]
    );
    let after = pal(&h, &main["id"]);
    let now = after["swatches"].as_array().unwrap().iter().find(|s| s["colourId"] == r["colourId"]).unwrap();
    for (s, v) in sw["values"].as_object().unwrap() {
        if *s == active {
            assert_eq!(now["values"][s]["width"], 3);
        } else {
            assert_eq!(now["values"][s], *v);
        }
    }
    let bad = d.file("bad.png", b"unreadable");
    reject(&h, "colour.swatch.create", json!({"kind":"texture","value":{"image":bad}}), &["colour.imageLoadFailed"]);
    let edge = d.file("edge.png", &png(4096, 1, [1, 2, 3, 255]));
    ok(&h, "colour.swatch.create", json!({"kind":"texture","value":{"image":edge}}));
    let past = d.file("past.png", &png(4097, 1, [1, 2, 3, 255]));
    reject(
        &h,
        "colour.swatch.create",
        json!({"kind":"texture","value":{"image":past}}),
        &["colour.invalidValue", "colour.imageLoadFailed"],
    );
}
#[test]
fn case26_same_path_and_document_conflict() {
    let d = Dir::new();
    let h = fixture();
    let m = manifest(26);
    let f = d.file("same.animpal", m.to_string().as_bytes());
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(3));
    let mut threads = vec![];
    for _ in 0..2 {
        let (h, f, b) = (h.clone(), f.clone(), barrier.clone());
        threads.push(std::thread::spawn(move || {
            b.wait();
            invoke(&h, "colour.palette.import", json!({"path":f}))
        }));
    }
    barrier.wait();
    for t in threads {
        let e = t.join().unwrap();
        assert!(e.is_ok(), "{e:?}");
    }
    let state = state(&h);
    let names: Vec<_> = state["palettes"].as_array().unwrap().iter().filter_map(|p| p["name"].as_str()).collect();
    assert!(names.contains(&"Import 26") && names.contains(&"Import 26 2"));
    let before = state.clone();
    let r = ok(&h, "colour.palette.import", json!({"path":f,"onIdConflict":"skip"}));
    assert_eq!(r["paletteIds"], json!([]));
    assert_eq!(self::state(&h), before);
}
#[test]
fn case26_twelve_concurrent_distinct_imports_each_undoable() {
    let d = Dir::new();
    let h = fixture();
    let before = state(&h);
    let hs = ok(&h, "edit.history.get", json!({}));
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(13));
    let mut threads = vec![];
    for i in 100..112 {
        let m = manifest(i);
        let f = d.file(&format!("parallel-{i}.animpal"), m.to_string().as_bytes());
        let (h, b) = (h.clone(), barrier.clone());
        threads.push(std::thread::spawn(move || {
            b.wait();
            let e = invoke(&h, "colour.palette.import", json!({"path":f}));
            assert!(e.is_ok(), "import {i}: {e:?}");
        }));
    }
    barrier.wait();
    for t in threads {
        t.join().unwrap();
    }
    let now = state(&h);
    for i in 100..112 {
        let expected = manifest(i)["palettes"][0].clone();
        let p = now["palettes"].as_array().unwrap().iter().find(|p| p["id"] == expected["id"]).unwrap();
        assert_eq!(p["swatches"][0]["values"], expected["swatches"][0]["values"]);
    }
    let history = ok(&h, "edit.history.get", json!({}));
    assert_eq!(history["position"], hs["position"].as_u64().unwrap() + 12);
    assert!(history["entries"].as_array().unwrap().iter().rev().take(12).all(|e| e["label"] == "Import Palette"));
    for _ in 0..12 {
        let n = state(&h)["palettes"].as_array().unwrap().len();
        ok(&h, "edit.undo", json!({}));
        assert_eq!(state(&h)["palettes"].as_array().unwrap().len(), n - 1);
    }
    assert_eq!(state(&h), before);
}
