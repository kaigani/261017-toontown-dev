//! The palette exchange file (03 §3.6, §12; M7 C7.1a, design note 1 §6): `colour.palette.export` and
//! `colour.palette.import`.
//!
//! The file is an archive in the project package's container form (`mimetype` first and stored, `palettes.json`
//! deflated, `textures/<name>.png` stored) or, on import only, a bare JSON manifest. The reader is the project
//! container's, with its limits and path rules; on top of it every hostile input of ruling G-9 is refused with a
//! declared code before anything is staged, so an import is never partial.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Cursor;
use std::path::{Path, PathBuf};

use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use tt_colour::value::{self as cv, PaletteIn};
use tt_model::document::EntryKey;
use tt_model::entities::palette::SwatchValue;
use tt_model::{Id, ObjectType};
use tt_persist::zip::{self as pz, Method};
use tt_registry::{CommandError, command};

use super::colour_model::{self as m, invalid_value, palette_ref};
use super::colour_swatch::{self as sw, set_current};
use super::draw::{err, op};
use crate::cx::Cx;

/// The archive's media type (03 §12.1).
pub(crate) const MIMETYPE: &str = "application/x-animpal+zip";
/// The manifest's `format`.
pub(crate) const FORMAT: &str = "animpal";
/// The newest `formatVersion` read and the one written.
pub(crate) const FORMAT_VERSION: u64 = 1;
/// The largest `palettes.json` read, in bytes.
pub(crate) const MAX_MANIFEST_BYTES: u64 = 64 << 20;
/// The most entries an archive may declare: the manifest, the mimetype and one texture per swatch value at most.
pub(crate) const MAX_ENTRIES: usize = 70_000;
/// The most bytes an archive's entries may declare in all (a decompression bound).
pub(crate) const MAX_TOTAL_BYTES: u64 = 4 << 30;
/// The largest central directory read, in bytes (finding SB-01, ruling G-16 item 1): 70,000 records of 480 bytes, far
/// above the export's names (`textures/` and a 64-character hash), and checked before the directory is allocated.
pub(crate) const MAX_DIRECTORY_BYTES: u64 = 32 << 20;
/// The value given a texture the file names but lacks (03 §3.6 item 3: "Deleted texture", mid-grey).
pub(crate) const PLACEHOLDER_GREY: [u8; 4] = [0x80, 0x80, 0x80, 0xFF];

fn invalid_file(message: impl Into<String>, details: Value) -> CommandError {
    err("colour.invalidFile", message, details)
}

/// A container refusal of the project reader, as `colour.invalidFile` with its reason.
fn container_error(path: &Path, e: &tt_model::error::ModelError) -> CommandError {
    invalid_file(
        format!("`{}` is not a readable palette file: {}", path.display(), e.message()),
        json!({ "path": path.to_string_lossy(), "reason": e.details().get("reason").cloned().unwrap_or(Value::Null),
                "entry": e.details().get("entry").cloned().unwrap_or(Value::Null) }),
    )
}

// ----- colour.palette.export ----------------------------------------------------------------------------------------

/// `colour.palette.export` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ExportParams {
    /// The palettes, in the order written.
    #[schemars(length(max = 1024))]
    palette_ids: Vec<String>,
    /// The file (`.animpal` is added when the name has no extension).
    #[schemars(length(min = 1, max = 4096))]
    path: String,
    /// Replace an existing file.
    #[serde(default)]
    overwrite: bool,
}

/// `{path, paletteCount, textureCount}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ExportResult {
    /// The file written.
    path: String,
    /// Palettes written.
    palette_count: u32,
    /// Texture images written.
    texture_count: u32,
}

/// A palette as the exchange object of 03 §12.3 (no stored-form members).
pub(crate) fn exchange_object(p: &tt_model::entities::palette::Palette) -> Value {
    let styles: Vec<Value> = p.styles().iter().map(|s| json!({ "id": s.id().as_str(), "name": s.name() })).collect();
    let swatches: Vec<Value> = p
        .swatches()
        .iter()
        .map(|s| {
            let values: Map<String, Value> =
                s.values().iter().map(|(k, v)| (k.as_str().to_owned(), cv::value_json(v))).collect();
            json!({ "colourId": s.colour_id().as_str(), "name": s.name(), "kind": cv::kind_name(*s.kind()),
                    "deformable": s.deformable(), "values": values })
        })
        .collect();
    json!({ "id": p.id().as_str(), "name": p.name(), "styles": styles, "swatches": swatches })
}

fn export_path(cx: &Cx, given: &str) -> Result<PathBuf, CommandError> {
    if given.trim().is_empty() {
        return Err(err("colour.invalidPath", "the export path is empty", json!({ "pointer": "/path" })));
    }
    // A relative or malformed path is 03's `colour.invalidPath` (finding SB-12, ruling G-16 item 11); a refusal of the
    // agent's roots keeps its own code.
    let mut p = crate::persistence::path_param(cx, given, "/path").map_err(|e| {
        if e.code == "fs.invalidPath" { CommandError { code: "colour.invalidPath".to_owned(), ..e } } else { e }
    })?;
    if p.extension().is_none() {
        p.set_extension("animpal");
    }
    let parent_ok = p.parent().is_some_and(Path::is_dir);
    if !parent_ok || p.file_name().is_none() || p.is_dir() {
        return Err(err(
            "colour.invalidPath",
            format!("`{}` is not a file in an existing folder", p.display()),
            json!({ "pointer": "/path", "path": p.to_string_lossy() }),
        ));
    }
    Ok(p)
}

#[command(
    id = "colour.palette.export",
    kind = action,
    label = "Export Palette",
    scopes = [ui, files_write],
    needs_project,
    example(title = "Write Main to a palette file", params = r#"{"paletteIds": ["palette:\"Main\""], "path": "/tmp/main.animpal", "overwrite": true}"#),
    gui = "Colour panel menu: Export Palette… (M7 C7.1)",
)]
pub(crate) fn colour_palette_export(cx: &mut Cx, p: ExportParams) -> Result<ExportResult, CommandError> {
    if p.palette_ids.is_empty() {
        return Err(err("colour.nothingToExport", "give at least one palette", json!({ "pointer": "/paletteIds" })));
    }
    let mut ids: Vec<Id> = Vec::new();
    for (i, r) in p.palette_ids.iter().enumerate() {
        let id = palette_ref(cx, r, &format!("/paletteIds/{i}"))?;
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    let doc = cx.document()?.clone();
    let mut palettes = Vec::new();
    let mut textures: BTreeSet<String> = BTreeSet::new();
    for (i, id) in ids.iter().enumerate() {
        let pal = m::editable(&doc, id, &format!("/paletteIds/{i}"))?;
        for s in pal.swatches() {
            for v in s.values().values() {
                if let SwatchValue::Texture(t) = v {
                    textures.insert(t.image.clone());
                }
            }
        }
        palettes.push(exchange_object(pal));
    }
    let path = export_path(cx, &p.path)?;
    if path.exists() && !p.overwrite {
        return Err(err(
            "colour.fileExists",
            format!("`{}` exists", path.display()),
            json!({ "pointer": "/path", "path": path.to_string_lossy() }),
        )
        .hint("pass overwrite: true to replace it"));
    }
    let text = |k: &str| cx.pref(k).and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default();
    let manifest = json!({
        "format": FORMAT, "formatVersion": FORMAT_VERSION, "author": text("user.name"),
        "copyright": text("user.copyright"), "palettes": palettes,
    });
    let write_failed = |why: String| {
        err(
            "colour.writeFailed",
            format!("`{}` cannot be written: {why}", path.display()),
            json!({ "pointer": "/path" }),
        )
    };
    let mut z = pz::ZipWriter::new(Cursor::new(Vec::new()));
    z.add_bytes("mimetype", MIMETYPE.as_bytes(), Method::Stored).map_err(|e| write_failed(e.to_string()))?;
    let body = serde_json::to_vec_pretty(&manifest).map_err(|e| write_failed(e.to_string()))?;
    z.add_bytes("palettes.json", &body, Method::Deflate).map_err(|e| write_failed(e.to_string()))?;
    let mut written = 0u32;
    for t in &textures {
        // A texture the project lacks is left out; the reader gives it the placeholder (03 §3.6 item 3). One staged by
        // an earlier step of the same batch is the call's own and is written.
        if let Some(bytes) = cx.blob_bytes(t) {
            z.add_bytes(t, &bytes, Method::Stored).map_err(|e| write_failed(e.to_string()))?;
            written = written.saturating_add(1);
        }
    }
    let bytes = z.finish().map_err(|e| write_failed(e.to_string()))?.into_inner();
    tt_persist::fsx::write_atomic(&path, &bytes, |e, _, what| {
        tt_model::error::ModelError::new("colour.writeFailed", format!("{what}: {e}"))
    })
    .map_err(|e| write_failed(e.message().to_owned()))?;
    Ok(ExportResult {
        path: path.to_string_lossy().into_owned(),
        palette_count: u32::try_from(palettes.len()).unwrap_or(u32::MAX),
        texture_count: written,
    })
}

// ----- colour.palette.import ----------------------------------------------------------------------------------------

/// What happens to a palette whose id the project already has (03 §3.6 item 4).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum OnIdConflict {
    /// Import it as a copy with new ids.
    #[default]
    Copy,
    /// Replace the project's palette in place.
    Replace,
    /// Leave it out.
    Skip,
}

/// `colour.palette.import` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ImportParams {
    /// The palette file (archive or bare JSON).
    #[schemars(length(min = 1, max = 4096))]
    path: String,
    /// Id conflict policy.
    #[serde(default)]
    on_id_conflict: OnIdConflict,
    /// Only the palettes of these names.
    #[serde(default)]
    #[schemars(length(max = 1024))]
    palette_names: Option<Vec<String>>,
}

/// A palette renamed on import.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct Renamed {
    /// The name in the file.
    from: String,
    /// The name given.
    to: String,
}

/// `{paletteIds, renamed, reIdentified, missingTextures}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ImportResult {
    /// The palettes imported, in file order.
    palette_ids: Vec<String>,
    /// Palettes renamed to stay unique.
    renamed: Vec<Renamed>,
    /// The file's ids given new ids (palette, style and colour ids, in file order; ruling G-16 item 3).
    re_identified: Vec<String>,
    /// Texture paths the file names but lacks (each drawn with the placeholder).
    missing_textures: Vec<String>,
}

/// The file's content: the manifest and, for an archive, the archive.
struct Source {
    manifest: Value,
    /// The manifest's size in bytes, as read.
    manifest_bytes: u64,
    archive: Option<pz::ZipArchive>,
}

fn read_source(path: &Path) -> Result<Source, CommandError> {
    let meta = std::fs::metadata(path).map_err(|e| {
        err(
            "colour.invalidPath",
            format!("`{}` cannot be read: {e}", path.display()),
            json!({ "pointer": "/path", "path": path.to_string_lossy() }),
        )
    })?;
    if !meta.is_file() {
        return Err(err(
            "colour.invalidPath",
            format!("`{}` is not a file", path.display()),
            json!({ "pointer": "/path", "path": path.to_string_lossy() }),
        ));
    }
    let parse = |bytes: &[u8]| -> Result<Value, CommandError> {
        serde_json::from_slice(bytes).map_err(|e| {
            invalid_file(format!("the manifest is not JSON: {e}"), json!({ "path": path.to_string_lossy() }))
        })
    };
    // The form is decided by the zip signature (finding SB-04, ruling G-16 item 4): a local header or an empty
    // archive's end record is the archive; anything else is read as the bare manifest, through a bounded reader, with
    // an optional UTF-8 byte-order mark and any JSON whitespace before its `{`.
    let unreadable = |e: std::io::Error| invalid_file(e.to_string(), json!({ "path": path.to_string_lossy() }));
    let mut file = std::fs::File::open(path).map_err(unreadable)?;
    let mut sig = Vec::with_capacity(4);
    {
        use std::io::Read;
        (&mut file).take(4).read_to_end(&mut sig).map_err(unreadable)?;
    }
    let is_zip = sig.as_slice() == b"PK\x03\x04" || sig.as_slice() == b"PK\x05\x06";
    if !is_zip {
        use std::io::{Read, Seek, SeekFrom};
        let too_large = |actual: u64| {
            invalid_file(
                format!("the manifest is larger than {MAX_MANIFEST_BYTES} bytes"),
                json!({ "limit": "manifestBytes", "maximum": MAX_MANIFEST_BYTES, "actual": actual }),
            )
        };
        if meta.len() > MAX_MANIFEST_BYTES {
            return Err(too_large(meta.len()));
        }
        file.seek(SeekFrom::Start(0)).map_err(unreadable)?;
        let mut bytes = Vec::new();
        file.take(MAX_MANIFEST_BYTES + 1).read_to_end(&mut bytes).map_err(unreadable)?;
        if bytes.len() as u64 > MAX_MANIFEST_BYTES {
            // The file grew after its size was read: still bounded.
            return Err(too_large(bytes.len() as u64));
        }
        let body = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
        if body.iter().copied().find(|b| !matches!(b, b' ' | b'\t' | b'\n' | b'\r')) != Some(b'{') {
            return Err(err(
                "colour.invalidFile",
                format!("`{}` is neither a palette archive nor a palette manifest", path.display()),
                json!({ "path": path.to_string_lossy(), "reason": "notZip" }),
            ));
        }
        return Ok(Source { manifest: parse(body)?, manifest_bytes: body.len() as u64, archive: None });
    }
    let limits =
        pz::Limits { max_entries: MAX_ENTRIES, max_total: MAX_TOTAL_BYTES, max_directory: MAX_DIRECTORY_BYTES };
    let z = pz::ZipArchive::open(path, Some(MIMETYPE), limits).map_err(|e| container_error(path, &e))?;
    if z.entry("palettes.json").is_none() {
        return Err(invalid_file("the archive has no palettes.json", json!({ "path": path.to_string_lossy() })));
    }
    let bytes = z.read("palettes.json", MAX_MANIFEST_BYTES).map_err(|e| container_error(path, &e))?;
    Ok(Source { manifest: parse(&bytes)?, manifest_bytes: bytes.len() as u64, archive: Some(z) })
}

/// The manifest's palettes, read and checked (format, version, bounds, ids unique in the file).
fn read_manifest(v: &Value) -> Result<Vec<PaletteIn>, CommandError> {
    let Some(o) = v.as_object() else {
        return Err(invalid_file("the manifest is not an object", json!({ "pointer": "" })));
    };
    if o.get("format").and_then(Value::as_str) != Some(FORMAT) {
        return Err(invalid_file(
            "this is not a palette file (format is not `animpal`)",
            json!({ "pointer": "/format" }),
        ));
    }
    let version = match o.get("formatVersion") {
        Some(Value::Number(n)) => n.as_u64().filter(|v| *v >= 1),
        _ => None,
    }
    .ok_or_else(|| {
        invalid_file("formatVersion is not a whole number from 1", json!({ "pointer": "/formatVersion" }))
    })?;
    if version > FORMAT_VERSION {
        return Err(err(
            "colour.unsupportedVersion",
            format!("the file's format version {version} is newer than {FORMAT_VERSION}"),
            json!({ "pointer": "/formatVersion", "formatVersion": version, "supported": FORMAT_VERSION }),
        ));
    }
    let list = o
        .get("palettes")
        .and_then(Value::as_array)
        .ok_or_else(|| invalid_file("palettes is not a list", json!({ "pointer": "/palettes" })))?;
    if list.len() > cv::MAX_PALETTES {
        let e = cv::Invalid::bound("/palettes", "palettes", cv::MAX_PALETTES as u64, list.len() as u64);
        return Err(invalid_value(&e, ""));
    }
    let mut out = Vec::with_capacity(list.len());
    let mut colours: BTreeSet<String> = BTreeSet::new();
    let mut palette_ids: BTreeSet<String> = BTreeSet::new();
    for (i, p) in list.iter().enumerate() {
        let ptr = format!("/palettes/{i}");
        let pal = cv::palette(p, &ptr).map_err(|e| invalid_value(&e, ""))?;
        if let Some(id) = &pal.id
            && !palette_ids.insert(id.clone())
        {
            return Err(invalid_file(
                format!("two palettes have the id `{id}`"),
                json!({ "pointer": format!("{ptr}/id") }),
            ));
        }
        for (j, s) in pal.swatches.iter().enumerate() {
            if let Some(c) = &s.colour_id
                && !colours.insert(c.clone())
            {
                return Err(invalid_file(
                    format!("two swatches have the colour id `{c}`"),
                    json!({ "pointer": format!("{ptr}/swatches/{j}/colourId"), "rule": "duplicate" }),
                ));
            }
            for (k, v) in &s.values {
                if let SwatchValue::Texture(t) = v
                    && !(t.image.starts_with("textures/") && pz::safe_name(&t.image))
                {
                    return Err(invalid_file(
                        format!("the texture path `{}` is outside textures/", t.image),
                        json!({ "pointer": format!("{ptr}/swatches/{j}/values/{}/image", tt_model::pointer::escape(k)) }),
                    ));
                }
            }
        }
        out.push(pal);
    }
    Ok(out)
}

/// A palette file's work that needs no document (ruling G-11): read, parsed and checked, and every texture the archive
/// holds decoded and encoded for the package (each texture's own outcome kept: a texture is refused only when the import
/// uses it).
#[derive(Debug)]
pub(crate) struct Prepared {
    palettes: Vec<PaletteIn>,
    textures: BTreeMap<String, Result<super::colour_texture::Encoded, CommandError>>,
    /// The manifest's size in bytes: the measure of the parsed palettes in [`Prepared::bytes`].
    manifest_bytes: u64,
    /// The preparation stopped at its byte bound (the caller's thread, [`PREPARED_BYTES`]): never kept; the handler
    /// prepares the file itself.
    stopped: bool,
}

impl Prepared {
    /// What a kept preparation counts against [`PREPARED_BYTES`]: its manifest's bytes and its encoded textures' bytes.
    fn bytes(&self) -> u64 {
        let textures: u64 = self.textures.values().filter_map(|t| t.as_ref().ok()).map(|e| e.png.len() as u64).sum();
        self.manifest_bytes.saturating_add(textures)
    }
}

/// What a kept preparation counts (a refused one: nothing; a stopped one: more than any bound).
fn kept_bytes(p: &Result<Prepared, CommandError>) -> u64 {
    p.as_ref().map_or(0, |x| if x.stopped { u64::MAX } else { x.bytes() })
}

/// Prepares the palette file at `path` (already resolved and allowed). With `bound`, the preparation stops once its
/// bytes pass it (marked stopped, never kept: ruling G-16 item 13), so a caller's thread holds at most the bound and one
/// texture more.
///
/// # Errors
/// The file's refusals: `colour.invalidPath`, `colour.invalidFile`, `colour.unsupportedVersion`,
/// `colour.invalidValue`.
pub(crate) fn prepare(path: &Path, bound: Option<u64>) -> Result<Prepared, CommandError> {
    #[cfg(feature = "test-hooks")]
    crate::hooks::import_gate(path);
    let src = read_source(path)?;
    let palettes = read_manifest(&src.manifest)?;
    let mut textures = BTreeMap::new();
    let mut held = src.manifest_bytes;
    let mut stopped = false;
    if let Some(z) = &src.archive {
        'palettes: for pal in &palettes {
            for s in &pal.swatches {
                for v in s.values.values() {
                    let SwatchValue::Texture(t) = v else { continue };
                    if textures.contains_key(&t.image) || z.entry(&t.image).is_none() {
                        continue;
                    }
                    let encoded = z
                        .read(&t.image, super::colour_texture::MAX_FILE_BYTES)
                        .map_err(|e| container_error(path, &e))
                        .and_then(|bytes| super::colour_texture::encode_bytes(&bytes, &t.image, "/path"));
                    held = held.saturating_add(encoded.as_ref().map_or(0, |e| e.png.len() as u64));
                    textures.insert(t.image.clone(), encoded);
                    if bound.is_some_and(|b| held > b) {
                        stopped = true;
                        break 'palettes;
                    }
                }
            }
        }
    }
    Ok(Prepared { palettes, textures, manifest_bytes: src.manifest_bytes, stopped })
}

/// One prepared file: its number, its path and the preparation's outcome.
type PreparedEntry = (u64, PathBuf, Result<Prepared, CommandError>);

/// Palette files prepared on the caller's thread before the import reaches the document thread (ruling G-11). Each
/// belongs to the call that prepared it, by number: the document thread names the running call's number
/// ([`PreparedImports::select`]) and its handler takes that entry only, never another call's preparation of the same
/// path (ruling G-13 item 4). A handler that finds none prepares the file itself, on the document thread, with the same
/// result (a batch step, a dry run, an evicted entry). Nothing in an entry depends on the document: every check that
/// does runs in the handler, against the document as it is then.
#[derive(Debug, Default)]
pub struct PreparedImports {
    entries: std::sync::Mutex<Vec<PreparedEntry>>,
    next: std::sync::atomic::AtomicU64,
    /// The number of the call the document thread is running now, if it prepared a file.
    running: std::sync::Mutex<Option<u64>>,
}

/// Most prepared files kept at once: one per caller importing now. A ninth evicts the oldest; the evicted call's handler
/// then prepares its file on the document thread (the same result, the document held for the preparation), so an import
/// is never refused for this bound (ruling G-13 item 4).
pub(crate) const PREPARED_KEPT: usize = 8;

/// Most bytes of prepared files kept at once (ruling G-16 item 13): their manifests and encoded textures. A file past
/// it alone is not kept, and one that would pass it with the others evicts the oldest; either call's handler then
/// prepares its file on the document thread, with the same result.
pub(crate) const PREPARED_BYTES: u64 = 512 << 20;

impl PreparedImports {
    /// Keeps a prepared file; answers its number, which the call's request carries to the document thread and which
    /// [`PreparedImports::discard`] takes when the call returns.
    pub(crate) fn put(&self, path: PathBuf, prepared: Result<Prepared, CommandError>) -> u64 {
        let id = self.next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let size = kept_bytes(&prepared);
        if size > PREPARED_BYTES {
            // Not kept: the call's handler prepares the file itself.
            return id;
        }
        let mut all = self.entries.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let held = |all: &Vec<PreparedEntry>| all.iter().map(|(_, _, p)| kept_bytes(p)).sum::<u64>();
        while !all.is_empty() && (all.len() >= PREPARED_KEPT || held(&all).saturating_add(size) > PREPARED_BYTES) {
            drop(all.remove(0));
        }
        all.push((id, path, prepared));
        id
    }

    /// The document thread is about to run the call numbered `id` (`None`: a call that prepared nothing, a batch), or
    /// has run it (`None` again).
    pub(crate) fn select(&self, id: Option<u64>) {
        *self.running.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = id;
    }

    /// The running call's own prepared file of `path`, taken; `None` when it prepared none, or its entry was evicted.
    fn take(&self, path: &Path) -> Option<Result<Prepared, CommandError>> {
        let id = (*self.running.lock().unwrap_or_else(std::sync::PoisonError::into_inner))?;
        let mut all = self.entries.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let at = all.iter().position(|(i, p, _)| *i == id && p == path)?;
        Some(all.remove(at).2)
    }

    /// Drops a prepared file its import did not take (the call was refused before its handler ran).
    pub(crate) fn discard(&self, id: u64) {
        self.entries.lock().unwrap_or_else(std::sync::PoisonError::into_inner).retain(|(i, _, _)| *i != id);
    }

    /// How many prepared files are kept now.
    #[cfg(any(test, feature = "test-hooks"))]
    #[must_use]
    pub fn held(&self) -> usize {
        self.entries.lock().unwrap_or_else(std::sync::PoisonError::into_inner).len()
    }
}

/// An id from the file kept when it is valid for the model and unused, whatever its text (03 line 893: ids are opaque;
/// finding SB-03, ruling G-16 item 3), else a new one of `ty`.
fn keep_or_new(cx: &mut Cx, given: Option<&str>, used: &BTreeSet<String>, ty: ObjectType) -> Result<Id, CommandError> {
    if let Some(g) = given
        && !used.contains(g)
        && let Ok(id) = Id::parse(g)
    {
        return Ok(id);
    }
    m::new_id(cx, ty)
}

/// Lists a file id that was not kept in the result's `reIdentified`.
fn note_reidentified(result: &mut ImportResult, given: Option<&String>, id: &Id) {
    if let Some(g) = given
        && g != id.as_str()
    {
        result.re_identified.push(g.clone());
    }
}

#[command(
    id = "colour.palette.import",
    kind = action,
    label = "Import Palette",
    scopes = [edit, files_read],
    undo = "Import Palette",
    needs_project,
    example(title = "Import a palette file as copies", params = r#"{"path": "/tmp/main.animpal"}"#),
    gui = "Colour panel menu: Import Palette… (M7 C7.1)",
)]
pub(crate) fn colour_palette_import(cx: &mut Cx, p: ImportParams) -> Result<ImportResult, CommandError> {
    let path = crate::persistence::path_param(cx, &p.path, "/path")?;
    // Read, parsed, checked and its textures decoded before the call reached the document thread when it could be
    // (ruling G-11: a query is answered meanwhile), else here.
    let prepared = match cx.session().imports.take(&path) {
        Some(done) => done,
        None => prepare(&path, None),
    }?;
    let mut textures = prepared.textures;
    let mut palettes = prepared.palettes;
    if let Some(names) = &p.palette_names {
        palettes.retain(|x| x.name.as_ref().is_some_and(|n| names.contains(n)));
    }
    let doc = cx.document()?.clone();
    // Skipped palettes are left out before their textures are read, so they list no missing texture.
    if p.on_id_conflict == OnIdConflict::Skip {
        palettes
            .retain(|x| x.id.as_deref().and_then(|g| Id::parse(g).ok()).is_none_or(|id| doc.palette(&id).is_none()));
    }
    // Every id in use in the project, by kind.
    let mut used: BTreeSet<String> = BTreeSet::new();
    for pal in doc.palettes() {
        used.insert(pal.id().as_str().to_owned());
        used.extend(pal.styles().iter().map(|s| s.id().as_str().to_owned()));
        used.extend(pal.swatches().iter().map(|s| s.colour_id().as_str().to_owned()));
    }
    let mut names: BTreeSet<String> = m::palette_names(&doc).into_iter().collect();
    // Textures: decoded and checked before anything is staged (G-9: a non-image refuses the import).
    let mut stored: BTreeMap<String, (String, u32, u32)> = BTreeMap::new();
    let mut missing: Vec<String> = Vec::new();
    for pal in &palettes {
        for s in &pal.swatches {
            for v in s.values.values() {
                let SwatchValue::Texture(t) = v else { continue };
                if stored.contains_key(&t.image) || missing.contains(&t.image) {
                    continue;
                }
                match textures.remove(&t.image) {
                    Some(encoded) => {
                        let r = super::colour_texture::keep(cx, encoded?);
                        stored.insert(t.image.clone(), r);
                    }
                    None => missing.push(t.image.clone()),
                }
            }
        }
    }
    let placeholder = if missing.is_empty() {
        None
    } else {
        let img = tt_io::image::Rgba { width: 1, height: 1, pixels: PLACEHOLDER_GREY.to_vec() };
        Some(super::colour_texture::store(cx, &img, "/path")?)
    };
    let mut result = ImportResult {
        palette_ids: Vec::new(),
        renamed: Vec::new(),
        re_identified: Vec::new(),
        missing_textures: missing,
    };
    let mut changes: Vec<(EntryKey, Vec<tt_model::change::PatchOp>)> = Vec::new();
    let mut project_ops = Vec::new();
    let mut events: Vec<Id> = Vec::new();
    let mut first: Option<(Id, Option<Id>)> = None;
    for (pi, pal) in palettes.iter().enumerate() {
        let file_name = pal.name.clone().unwrap_or_else(|| format!("Palette {}", pi + 1));
        let conflict = pal.id.as_deref().and_then(|g| Id::parse(g).ok()).filter(|id| doc.palette(id).is_some());
        if conflict.is_some() && p.on_id_conflict == OnIdConflict::Skip {
            continue;
        }
        let replacing = conflict.clone().filter(|_| p.on_id_conflict == OnIdConflict::Replace);
        if let Some(r) = &replacing
            && doc.palette(r).is_some_and(|x| *x.hidden())
        {
            return Err(m::hidden(
                doc.palette(r).ok_or_else(|| m::not_found("palette", r.as_str(), "/path"))?,
                "/path",
            ));
        }
        // The ids of a replaced palette are its own again; everything else keeps the file's id when unused.
        let own: BTreeSet<String> = replacing
            .as_ref()
            .and_then(|r| doc.palette(r))
            .map(|x| {
                std::iter::once(x.id().as_str().to_owned())
                    .chain(x.styles().iter().map(|s| s.id().as_str().to_owned()))
                    .chain(x.swatches().iter().map(|s| s.colour_id().as_str().to_owned()))
                    .collect()
            })
            .unwrap_or_default();
        let free: BTreeSet<String> = used.difference(&own).cloned().collect();
        let copy = conflict.is_some() && p.on_id_conflict == OnIdConflict::Copy;
        let pid = match &replacing {
            Some(r) => r.clone(),
            None if copy => m::new_id(cx, ObjectType::Palette)?,
            None => keep_or_new(cx, pal.id.as_deref(), &free, ObjectType::Palette)?,
        };
        note_reidentified(&mut result, pal.id.as_ref(), &pid);
        used.insert(pid.as_str().to_owned());
        // Name: unique among the other palettes.
        if let Some(r) = &replacing
            && let Some(x) = doc.palette(r)
        {
            names.remove(x.name());
        }
        let base = m::name(&file_name, ObjectType::Palette, &format!("/palettes/{pi}/name"))?;
        let name = m::unique(names.iter().map(String::as_str), &base);
        if name != file_name {
            result.renamed.push(Renamed { from: file_name.clone(), to: name.clone() });
        }
        names.insert(name.clone());
        // Styles.
        let mut style_key: BTreeMap<String, Id> = BTreeMap::new();
        let mut styles = Vec::new();
        for s in &pal.styles {
            let id = if copy {
                m::new_id(cx, ObjectType::PaletteStyle)?
            } else {
                keep_or_new(cx, s.id.as_deref(), &free, ObjectType::PaletteStyle)?
            };
            note_reidentified(&mut result, s.id.as_ref(), &id);
            used.insert(id.as_str().to_owned());
            let n = m::name(&s.name, ObjectType::PaletteStyle, &format!("/palettes/{pi}/styles"))?;
            styles.push(json!({ "id": id.as_str(), "type": "paletteStyle", "rev": 0, "name": n }));
            style_key.insert(s.id.clone().unwrap_or_else(|| s.name.clone()), id);
        }
        // Swatches.
        let mut swatches = Vec::new();
        let mut new_names = super::colour_palette::NewNames::default();
        new_names.used.extend(pal.swatches.iter().filter_map(|s| s.name.clone()));
        let mut first_colour = None;
        for s in &pal.swatches {
            // Every id of the file that is not kept is listed: all of a copy's, and each one in use elsewhere.
            let id = if copy {
                m::new_id(cx, ObjectType::Swatch)?
            } else {
                keep_or_new(cx, s.colour_id.as_deref(), &free, ObjectType::Swatch)?
            };
            note_reidentified(&mut result, s.colour_id.as_ref(), &id);
            used.insert(id.as_str().to_owned());
            let mut values: IndexMap<Id, SwatchValue> = IndexMap::new();
            for (k, v) in &s.values {
                let Some(sid) = style_key.get(k) else { continue };
                let mut v = v.clone();
                if let SwatchValue::Texture(t) = &mut v {
                    let (entry, w, h) = stored
                        .get(&t.image)
                        .cloned()
                        .or_else(|| placeholder.clone())
                        .ok_or_else(|| invalid_file("a texture could not be read", json!({ "image": t.image })))?;
                    t.image = entry;
                    t.width = Some(w);
                    t.height = Some(h);
                }
                values.insert(sid.clone(), v);
            }
            let name = match &s.name {
                Some(n) => m::name(n, ObjectType::Swatch, &format!("/palettes/{pi}/swatches"))?,
                None => new_names.next("New"),
            };
            if first_colour.is_none() {
                first_colour = Some(id.clone());
            }
            swatches.push(sw::new_swatch_json(&id, &name, s.kind, s.deformable.unwrap_or(false), &values));
        }
        let obj = json!({ "id": pid.as_str(), "type": "palette", "rev": 0, "name": name, "styles": styles,
                          "swatches": swatches, "hidden": false });
        let first_style =
            style_key.values().next().cloned().ok_or_else(|| {
                invalid_file("a palette has no style", json!({ "pointer": format!("/palettes/{pi}") }))
            })?;
        let first_style = pal
            .styles
            .first()
            .and_then(|s| style_key.get(&s.id.clone().unwrap_or_else(|| s.name.clone())))
            .cloned()
            .unwrap_or(first_style);
        match &replacing {
            Some(r) => {
                changes.push((EntryKey::Palette(r.clone()), vec![op("replace", "", Some(obj))]));
                // Scenes whose style is gone take the first style.
                let kept: BTreeSet<&Id> = style_key.values().collect();
                changes.extend(m::scene_maps(&doc, |sc| match sc.palette_styles().get(r) {
                    Some(st) if !kept.contains(st) => {
                        vec![op("replace", &m::map_pointer(r), Some(json!(first_style.as_str())))]
                    }
                    _ => Vec::new(),
                }));
            }
            None => {
                project_ops.push(op("add", "/palettes/-", Some(json!({ "id": pid.as_str(), "type": "palette" }))));
                changes.push((EntryKey::Palette(pid.clone()), vec![op("add", "", Some(obj))]));
                changes.extend(m::scene_maps(&doc, |_| {
                    vec![op("add", &m::map_pointer(&pid), Some(json!(first_style.as_str())))]
                }));
            }
        }
        if first.is_none() {
            first = Some((pid.clone(), first_colour));
        }
        result.palette_ids.push(pid.as_str().to_owned());
        events.push(pid);
    }
    if doc.palettes().count() + project_ops.len() > cv::MAX_PALETTES {
        let e = cv::Invalid::bound(
            "/palettes",
            "palettes",
            cv::MAX_PALETTES as u64,
            (doc.palettes().count() + project_ops.len()) as u64,
        );
        return Err(invalid_value(&e, ""));
    }
    if !project_ops.is_empty() {
        changes.insert(0, (EntryKey::Project, project_ops));
    }
    if changes.is_empty() {
        return Ok(result);
    }
    cx.patch_entries(merge(changes))?;
    cx.set_label("Import Palette");
    for id in &events {
        m::palette_changed(cx, id, "imported");
    }
    for t in &result.missing_textures {
        cx.warn(
            "colour.textureMissing",
            format!("the file names `{t}` but lacks it; a grey placeholder is used"),
            vec![],
        );
    }
    if let Some((pid, colour)) = first {
        set_current(cx, &pid, colour.as_ref().map(|c| (c, 0)));
    }
    Ok(result)
}

/// Joins the ops of one entry into one change (several imported palettes patch each scene), keeping first-seen order.
fn merge(changes: Vec<(EntryKey, Vec<tt_model::change::PatchOp>)>) -> Vec<(EntryKey, Vec<tt_model::change::PatchOp>)> {
    let mut out: IndexMap<EntryKey, Vec<tt_model::change::PatchOp>> = IndexMap::new();
    for (k, ops) in changes {
        out.entry(k).or_default().extend(ops);
    }
    out.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(n: usize) -> Result<Prepared, CommandError> {
        let palettes = (0..n).map(|_| PaletteIn { id: None, name: None, styles: Vec::new(), swatches: Vec::new() });
        Ok(Prepared { palettes: palettes.collect(), textures: BTreeMap::new(), manifest_bytes: 0, stopped: false })
    }

    /// A prepared file of one palette counting `bytes` (its manifest's size).
    fn sized(bytes: u64) -> Result<Prepared, CommandError> {
        let palettes = vec![PaletteIn { id: None, name: None, styles: Vec::new(), swatches: Vec::new() }];
        Ok(Prepared { palettes, textures: BTreeMap::new(), manifest_bytes: bytes, stopped: false })
    }

    fn count(p: Option<Result<Prepared, CommandError>>) -> Option<usize> {
        p.map(|r| r.map(|x| x.palettes.len()).unwrap_or(usize::MAX))
    }

    /// Ruling G-13 item 4: a call takes the file it prepared, never another call's preparation of the same path, and a
    /// call that prepared nothing (a batch step, a dry run) takes none.
    #[test]
    fn a_call_takes_only_the_file_it_prepared() {
        let kept = PreparedImports::default();
        let path = PathBuf::from("/p/main.animpal");
        // Two calls of the same path, prepared with different contents (the file changed between them).
        let first = kept.put(path.clone(), file(1));
        let second = kept.put(path.clone(), file(2));
        // The second reaches the document thread first: it takes its own file, not the older one.
        kept.select(Some(second));
        assert_eq!(count(kept.take(&path)), Some(2));
        assert_eq!(count(kept.take(&path)), None, "taken once");
        kept.select(None);
        // A call that prepared nothing takes nothing, though a file of its path is kept.
        assert_eq!(count(kept.take(&path)), None);
        kept.select(Some(first));
        assert_eq!(count(kept.take(Path::new("/p/other.animpal"))), None, "its own number, another path: none");
        assert_eq!(count(kept.take(&path)), Some(1));
        kept.select(None);
        assert_eq!(kept.held(), 0);
        // A call refused before its handler ran discards its own file and no other.
        let a = kept.put(path.clone(), file(1));
        let b = kept.put(path.clone(), file(3));
        kept.discard(a);
        assert_eq!(kept.held(), 1);
        kept.select(Some(b));
        assert_eq!(count(kept.take(&path)), Some(3));
    }

    /// Ruling G-13 item 4: at most PREPARED_KEPT files are kept; one more evicts the oldest, whose call then finds none
    /// (its handler prepares the file on the document thread); no call is refused for the bound.
    #[test]
    fn a_ninth_prepared_file_evicts_the_oldest() {
        let kept = PreparedImports::default();
        let ids: Vec<u64> =
            (0..=PREPARED_KEPT).map(|i| kept.put(PathBuf::from(format!("/p/{i}.animpal")), file(i))).collect();
        assert_eq!(kept.held(), PREPARED_KEPT, "at the bound, one past it evicted one");
        kept.select(ids.first().copied());
        assert_eq!(count(kept.take(Path::new("/p/0.animpal"))), None, "the oldest was evicted");
        for (i, id) in ids.iter().enumerate().skip(1) {
            kept.select(Some(*id));
            assert_eq!(count(kept.take(&PathBuf::from(format!("/p/{i}.animpal")))), Some(i), "kept: {i}");
        }
        assert_eq!(kept.held(), 0);
    }

    /// Ruling G-16 item 13: the kept files' bytes are bounded. A file of exactly PREPARED_BYTES is kept; one byte more
    /// is not (its call prepares on the document thread); a file that would pass the bound with the kept ones evicts
    /// the oldest first.
    #[test]
    fn the_kept_bytes_are_bounded_at_the_bound_and_one_past() {
        let kept = PreparedImports::default();
        let at = kept.put(PathBuf::from("/p/at.animpal"), sized(PREPARED_BYTES));
        assert_eq!(kept.held(), 1, "at the bound: kept");
        kept.select(Some(at));
        assert_eq!(count(kept.take(Path::new("/p/at.animpal"))), Some(1));
        kept.select(None);
        let past = kept.put(PathBuf::from("/p/past.animpal"), sized(PREPARED_BYTES + 1));
        assert_eq!(kept.held(), 0, "one past: not kept");
        kept.select(Some(past));
        assert_eq!(count(kept.take(Path::new("/p/past.animpal"))), None, "its handler prepares it");
        kept.select(None);
        // Two halves fill the bound; a third file of one byte evicts the oldest half.
        let half = PREPARED_BYTES / 2;
        let a = kept.put(PathBuf::from("/p/a.animpal"), sized(half));
        let b = kept.put(PathBuf::from("/p/b.animpal"), sized(PREPARED_BYTES - half));
        assert_eq!(kept.held(), 2);
        let c = kept.put(PathBuf::from("/p/c.animpal"), sized(1));
        assert_eq!(kept.held(), 2, "the oldest was evicted");
        for (id, path, want) in [(a, "/p/a.animpal", None), (b, "/p/b.animpal", Some(1)), (c, "/p/c.animpal", Some(1))]
        {
            kept.select(Some(id));
            assert_eq!(count(kept.take(Path::new(path))), want, "{path}");
        }
        // A preparation stopped at its bound is never kept, however small what it holds.
        let mut stopped = sized(1);
        if let Ok(p) = stopped.as_mut() {
            p.stopped = true;
        }
        kept.put(PathBuf::from("/p/stopped.animpal"), stopped);
        assert_eq!(kept.held(), 0);
    }
}
