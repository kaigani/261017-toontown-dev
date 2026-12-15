#![allow(clippy::unwrap_used, missing_docs, reason = "review")]
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tt_executor::{ExecutorConfig, ExecutorHandle, Invocation};
#[test]
fn case11_directory_bound() {
    let d = Dir::new();
    let h = fixture();
    let mut bytes = zip(&[("pad", vec![], None)]);
    let eocd = bytes.split_off(bytes.len() - 22);
    let offset = u32::from_le_bytes(eocd[16..20].try_into().unwrap()) as usize;
    bytes.resize(offset + 96 * 1024 * 1024, 0);
    let mut eocd = eocd;
    eocd[12..16].copy_from_slice(&(96u32 * 1024 * 1024).to_le_bytes());
    bytes.extend(eocd);
    let file = d.file("huge.animpal", &bytes);
    let t = Instant::now();
    reject(&h, "colour.palette.import", json!({"path":file}), &["colour.invalidFile"]);
    assert!(t.elapsed() < Duration::from_secs(5));
    println!("case11 palette {:?}", t.elapsed());
    let file = d.file("huge.animpkg", &bytes);
    let t = Instant::now();
    let other = ExecutorHandle::spawn(ExecutorConfig { budget: Duration::from_secs(60) }).unwrap();
    let e = invoke(&other, "project.open", json!({"path":file}));
    if let Some(result) = e.result.as_ref().filter(|r| r["jobId"].is_string()) {
        let rec = ok(&other, "job.wait", json!({"jobId":result["jobId"],"timeoutMs":5000}));
        let rec = rec.get("record").unwrap_or(&rec);
        assert_eq!(rec["state"], "failed", "{rec}");
        println!("case11 project error {}", rec["error"]);
    } else {
        assert!(e.error.is_some(), "{e:?}");
    }
    assert!(t.elapsed() < Duration::from_secs(5));
    println!("case11 project {:?}: {:?}", t.elapsed(), e.error);
}
fn no_unreferenced_textures(h: &ExecutorHandle, d: &Dir, name: &str) {
    let path = d.0.join(format!("{name}.animpkg"));
    ok(h, "project.saveAs", json!({"path":path}));
    let entries = read_export(&path);
    let mut referenced = std::collections::BTreeSet::new();
    for (name, body) in &entries {
        if name.ends_with(".json") {
            let v: Value = serde_json::from_slice(body).unwrap();
            collect_images(&v, &mut referenced);
        }
    }
    for name in entries.keys().filter(|n| n.starts_with("textures/")) {
        assert!(referenced.contains(name), "unreferenced texture {name}");
    }
}
fn collect_images(v: &Value, found: &mut std::collections::BTreeSet<String>) {
    match v {
        Value::Object(m) => {
            for (k, v) in m {
                if k == "image" {
                    if let Some(s) = v.as_str() {
                        found.insert(s.to_owned());
                    }
                } else {
                    collect_images(v, found);
                }
            }
        }
        Value::Array(a) => {
            for v in a {
                collect_images(v, found);
            }
        }
        _ => {}
    }
}
#[test]
fn case12_no_blob_after_refusal_or_rollback() {
    let d = Dir::new();
    let h = fixture();
    let mut m = texture_manifest(12, "textures/a.png");
    let mut second = m["palettes"][0]["swatches"][0].clone();
    second["colourId"] = json!("bad_colour");
    second["name"] = json!("Bad");
    let sid = m["palettes"][0]["styles"][0]["id"].as_str().unwrap().to_owned();
    second["values"][&sid]["image"] = json!("textures/b.png");
    m["palettes"][0]["swatches"].as_array_mut().unwrap().push(second);
    let f = d.file(
        "mixed.animpal",
        &archive(&m, &[("textures/a.png", png(2, 1, [17, 51, 85, 255])), ("textures/b.png", b"text".to_vec())]),
    );
    let blobs = h.blob_names().unwrap();
    reject(&h, "colour.palette.import", json!({"path":f}), &["colour.imageLoadFailed"]);
    assert_eq!(h.blob_names().unwrap(), blobs);
    no_unreferenced_textures(&h, &d, "refused");
    let blobs = h.blob_names().unwrap();
    let m = texture_manifest(13, "textures/a.png");
    let f = d.file("good.animpal", &archive(&m, &[("textures/a.png", png(2, 1, [17, 51, 85, 255]))]));
    let e=h.batch(serde_json::from_value(json!({"atomic":true,"label":"Rollback","steps":[{"id":"colour.palette.import","params":{"path":f}},{"id":"colour.swatch.move","params":{"colourId":"palette:\"Main\"/swatch:\"Skin\"","index":999}}]})).unwrap(),tt_executor::Origin::User);
    assert!(!e.is_ok(), "{e:?}");
    assert_eq!(h.blob_names().unwrap(), blobs);
    no_unreferenced_textures(&h, &d, "rollback");
}
#[test]
fn case13_opaque_ids_and_conflicts() {
    let h = fixture();
    let d = Dir::new();
    let m = json!({"format":"animpal","formatVersion":1,"author":"","copyright":"","palettes":[{"id":"P1","name":"Opaque","styles":[{"id":"S1","name":"One"}],"swatches":[{"colourId":"C1","name":"Colour","kind":"solid","deformable":false,"values":{"S1":{"rgba":"#193D6185"}}}]}]});
    let f = d.file("opaque.animpal", m.to_string().as_bytes());
    let r = ok(&h, "colour.palette.import", json!({"path":f}));
    assert_eq!(r["paletteIds"], json!(["P1"]));
    let p = pal(&h, &json!("P1"));
    assert_eq!(p["styles"][0]["id"], "S1");
    assert_eq!(p["swatches"][0]["colourId"], "C1");
    let r = ok(&h, "colour.palette.import", json!({"path":f,"onIdConflict":"copy"}));
    assert_eq!(r["reIdentified"], json!(["P1", "S1", "C1"]));
}
#[test]
fn case14_bare_forms() {
    let d = Dir::new();
    for prefix in [b" \n".repeat(50000), vec![0xef, 0xbb, 0xbf]] {
        let h = fixture();
        let mut bytes = prefix;
        bytes.extend(manifest(14).to_string().as_bytes());
        let f = d.file("bare.animpal", &bytes);
        ok(&h, "colour.palette.import", json!({"path":f}));
    }
    let h = fixture();
    let f = d.file("empty.animpal", &vec![b' '; 100000]);
    reject(&h, "colour.palette.import", json!({"path":f}), &["colour.invalidFile"]);
}
#[test]
fn case15_psd_transparency() {
    let mut bytes = b"8BPS".to_vec();
    bytes.extend(1u16.to_be_bytes());
    bytes.extend([0; 6]);
    bytes.extend(4u16.to_be_bytes());
    bytes.extend(1u32.to_be_bytes());
    bytes.extend(2u32.to_be_bytes());
    bytes.extend(8u16.to_be_bytes());
    bytes.extend(3u16.to_be_bytes());
    bytes.extend([0; 8]);
    bytes.extend(6u32.to_be_bytes());
    bytes.extend(2u32.to_be_bytes());
    bytes.extend((-1i16).to_be_bytes());
    bytes.extend(0u16.to_be_bytes());
    bytes.extend([200, 200, 60, 60, 20, 20, 255, 0]);
    let d = Dir::new();
    let h = fixture();
    let file = d.file("alpha.psd", &bytes);
    let r = ok(&h, "colour.swatch.create", json!({"kind":"texture","value":{"image":file}}));
    let path = d.0.join("alpha.animpal");
    export(&h, json!([r["paletteId"]]), &path);
    let e = read_export(&path);
    let m: Value = serde_json::from_slice(&e["palettes.json"]).unwrap();
    let sw = m["palettes"][0]["swatches"].as_array().unwrap().iter().find(|s| s["colourId"] == r["colourId"]).unwrap();
    let image = sw["values"].as_object().unwrap().values().next().unwrap()["image"].as_str().unwrap();
    let (w, h, pixels) = tt_render::decode_png(&e[image], 4096).unwrap();
    assert_eq!((w, h), (2, 1));
    assert_eq!([pixels[3], pixels[7]], [255, 0]);
}
#[test]
fn case16_texture_headers() {
    let h = fixture();
    let d = Dir::new();
    let mut p = png(1, 1, [1, 2, 3, 255]);
    p[16..20].copy_from_slice(&8192u32.to_be_bytes());
    p[20..24].copy_from_slice(&8192u32.to_be_bytes());
    let c = crc(&p[12..29]);
    p[29..33].copy_from_slice(&c.to_be_bytes());
    let mut b = vec![0u8; 54];
    b[..2].copy_from_slice(b"BM");
    b[2..6].copy_from_slice(&54u32.to_le_bytes());
    b[10..14].copy_from_slice(&54u32.to_le_bytes());
    b[14..18].copy_from_slice(&40u32.to_le_bytes());
    b[18..22].copy_from_slice(&8192i32.to_le_bytes());
    b[22..26].copy_from_slice(&8192i32.to_le_bytes());
    b[26..28].copy_from_slice(&1u16.to_le_bytes());
    b[28..30].copy_from_slice(&24u16.to_le_bytes());
    for (name, bytes) in [("huge.png", p), ("huge.bmp", b)] {
        let file = d.file(name, &bytes);
        let e = invoke(&h, "colour.swatch.create", json!({"kind":"texture","value":{"image":file}})).error.unwrap();
        assert_eq!(e.code, "colour.invalidValue", "{e:?}");
        assert_eq!(e.details["limit"], "textureSide");
        assert_eq!(e.details["actual"], 8192);
        assert_eq!(e.details["maximum"], 4096);
    }
}
#[test]
fn case17_export_paths() {
    let h = fixture();
    for path in ["relative.animpal", "C:/bad\0name.animpal"] {
        reject(
            &h,
            "colour.palette.export",
            json!({"paletteIds":["palette:\"Effects\""],"path":path}),
            &["colour.invalidPath"],
        );
    }
}
#[test]
fn case18_case_distinct_texture_names() {
    let h = fixture();
    let d = Dir::new();
    let mut m = texture_manifest(18, "textures/a.png");
    let mut second = m["palettes"][0]["swatches"][0].clone();
    second["colourId"] = json!("second_colour");
    second["name"] = json!("Second");
    let sid = m["palettes"][0]["styles"][0]["id"].as_str().unwrap().to_owned();
    second["values"][&sid]["image"] = json!("textures/A.png");
    m["palettes"][0]["swatches"].as_array_mut().unwrap().push(second);
    let f = d.file(
        "case.animpal",
        &archive(
            &m,
            &[("textures/a.png", png(1, 1, [255, 0, 0, 255])), ("textures/A.png", png(1, 1, [0, 0, 255, 255]))],
        ),
    );
    let r = ok(&h, "colour.palette.import", json!({"path":f}));
    let path = d.0.join("read.animpal");
    export(&h, r["paletteIds"].clone(), &path);
    let e = read_export(&path);
    let m: Value = serde_json::from_slice(&e["palettes.json"]).unwrap();
    for (sw, pixel) in m["palettes"][0]["swatches"].as_array().unwrap().iter().zip([[255, 0, 0, 255], [0, 0, 255, 255]])
    {
        let image = sw["values"].as_object().unwrap().values().next().unwrap()["image"].as_str().unwrap();
        assert_eq!(tt_render::decode_png(&e[image], 4096).unwrap().2, pixel);
    }
}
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
    let r = e.result.unwrap();
    if c != "job.wait" && r["jobId"].is_string() {
        let rec = ok(h, "job.wait", json!({"jobId":r["jobId"],"timeoutMs":60000}));
        let rec = rec.get("record").unwrap_or(&rec);
        assert_eq!(rec["state"], "succeeded", "{c}: {rec}");
        rec["result"].clone()
    } else {
        r
    }
}
fn pal(h: &ExecutorHandle, id: &Value) -> Value {
    ok(h, "colour.palette.get", json!({"paletteId":id}))
}
struct Dir(PathBuf);
impl Dir {
    fn new() -> Self {
        let d = std::env::temp_dir().join(format!("c71a-r2-{}", tt_persist::fsx::random_token(8)));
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
