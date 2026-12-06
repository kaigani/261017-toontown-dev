//! TTSK 1.0, a skin element's deformable geometry (`docs/canvas-format.md` §18; design note M6-design-skinning §2): the
//! TTRD colour table and records in the skeleton's rest space, then each vertex's bone weights. The encoder writes what
//! the kernel built once; the decoder validates under S1-S10 (and TTRD's V4-V9 for the records), as the window does.

use crate::canvas::{EncodeError, FormatError, Reader, Record, Slot, is_ulid, read_body, write_body};

/// The magic bytes.
pub const MAGIC: [u8; 4] = *b"TTSK";
/// The major version.
pub const MAJOR: u16 = 1;
/// The minor version.
pub const MINOR: u16 = 1;
/// The header length.
pub const HEADER_LEN: usize = 152;

/// One skin payload.
#[derive(Debug, Clone, PartialEq)]
pub struct SkinPayload {
    /// The engine generation (D-7b).
    pub generation: u64,
    /// The skin drawing's revision.
    pub rev: u64,
    /// The skin drawing's ULID (26 characters).
    pub drawing_id: String,
    /// The skin element's ULID.
    pub element_id: String,
    /// The skeleton's ULID.
    pub skeleton_id: String,
    /// 0 low, 1 medium, 2 high, 3 highest.
    pub quality: u8,
    /// The payload's key (design note 12 §3).
    pub stamp: [u8; 8],
    /// The bones, at least 1.
    pub bone_count: u32,
    /// The colour table.
    pub slots: Vec<Slot>,
    /// Records in painter order, rest-space skeleton drawing units.
    pub records: Vec<Record>,
    /// Each record's flags (§18.2, TTSK 1.1): bit 0 on a gradient record, the rigid fill (its swatch not deformable).
    pub record_flags: Vec<u16>,
    /// Bounds of every vertex and corner.
    pub bounds: [f32; 4],
    /// `vertex_count × bone_count` weights, vertex by vertex (§18.3).
    pub weights: Vec<f32>,
}

/// The vertices of `records` in weight order (§18.3): each mesh record's vertices, in record order. TTSK 1.0 holds no
/// bitmap reference (§18.2), so a kind 3 record contributes none.
#[must_use]
pub fn positions(records: &[Record]) -> Vec<[f32; 2]> {
    records
        .iter()
        .flat_map(|r| match r {
            Record::Solid { vertices, .. } | Record::Gradient { vertices, .. } => {
                vertices.iter().map(|v| [v.x, v.y]).collect::<Vec<_>>()
            }
            Record::Bitmap { .. } => Vec::new(),
        })
        .collect()
}

/// Encodes one skin payload.
///
/// # Errors
/// [`EncodeError`] when an id is not 26 characters, a count does not fit, the bone count is 0 or the weights do not
/// number `vertices × bones`.
pub fn encode_skin(p: &SkinPayload) -> Result<Vec<u8>, EncodeError> {
    let fit = |n: usize, what: &str| u32::try_from(n).map_err(|_| EncodeError(format!("{what}: {n}")));
    for (what, id) in [("drawing", &p.drawing_id), ("element", &p.element_id), ("skeleton", &p.skeleton_id)] {
        if id.len() != 26 {
            return Err(EncodeError(format!("{what} id of {} bytes", id.len())));
        }
    }
    if p.bone_count == 0 {
        return Err(EncodeError("a skin payload needs at least one bone".into()));
    }
    if p.records.iter().any(|r| matches!(r, Record::Bitmap { .. })) {
        return Err(EncodeError("TTSK 1.0 holds no bitmap reference; a bitmap skin is a grid mesh (§18.2)".into()));
    }
    let n = positions(&p.records).len();
    if n.checked_mul(p.bone_count as usize) != Some(p.weights.len()) {
        return Err(EncodeError(format!("{} weights for {n} vertices and {} bones", p.weights.len(), p.bone_count)));
    }
    let mut out = Vec::with_capacity(HEADER_LEN + p.weights.len() * 4);
    out.extend_from_slice(&MAGIC);
    out.extend_from_slice(&MAJOR.to_le_bytes());
    out.extend_from_slice(&MINOR.to_le_bytes());
    out.extend_from_slice(&(HEADER_LEN as u16).to_le_bytes());
    out.push(p.quality);
    out.push(0);
    out.extend_from_slice(&fit(p.slots.len(), "colour slots")?.to_le_bytes());
    out.extend_from_slice(&p.generation.to_le_bytes());
    out.extend_from_slice(&p.rev.to_le_bytes());
    out.extend_from_slice(p.drawing_id.as_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&fit(p.records.len(), "records")?.to_le_bytes());
    out.extend_from_slice(&p.bone_count.to_le_bytes());
    out.extend_from_slice(&fit(n, "vertices")?.to_le_bytes());
    for v in p.bounds {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(p.element_id.as_bytes());
    out.extend_from_slice(&[0, 0]);
    out.extend_from_slice(p.skeleton_id.as_bytes());
    out.extend_from_slice(&[0, 0]);
    out.extend_from_slice(&p.stamp);
    debug_assert_eq!(out.len(), HEADER_LEN);
    if p.record_flags.len() != p.records.len() {
        return Err(EncodeError(format!("{} record flags for {} records", p.record_flags.len(), p.records.len())));
    }
    write_body(&mut out, &p.slots, &p.records, &p.record_flags)?;
    for w in &p.weights {
        out.extend_from_slice(&w.to_le_bytes());
    }
    Ok(out)
}

fn bad(rule: &'static str, message: impl Into<String>) -> FormatError {
    FormatError { rule, message: message.into() }
}

/// Decodes and validates one skin payload (§18.4), refusing with the first rule it breaks.
///
/// # Errors
/// [`FormatError`] naming the rule (S1-S10, or TTRD's V4-V9 inside the records).
pub fn decode_skin(b: &[u8]) -> Result<SkinPayload, FormatError> {
    if b.len() < 4 || b[..4] != MAGIC {
        return Err(bad("S1", "not a TTSK payload (magic)"));
    }
    if b.len() < 8 {
        return Err(bad("S3", format!("a payload of {} bytes is shorter than the header", b.len())));
    }
    let major = u16::from_le_bytes([b[4], b[5]]);
    if major != MAJOR {
        return Err(bad("S2", format!("major version {major}; this decoder reads {MAJOR}")));
    }
    if b.len() < HEADER_LEN {
        return Err(bad("S3", format!("a payload of {} bytes is shorter than the {HEADER_LEN}-byte header", b.len())));
    }
    let header_len = u16::from_le_bytes([b[8], b[9]]);
    if usize::from(header_len) != HEADER_LEN {
        return Err(bad("S3", format!("header length {header_len}; 1.x headers are {HEADER_LEN} bytes")));
    }
    // The header (its length is checked, so these reads stay inside it).
    let u32_at = |o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
    let u64_at = |o: usize| {
        let mut a = [0u8; 8];
        a.copy_from_slice(&b[o..o + 8]);
        u64::from_le_bytes(a)
    };
    let quality = b[10];
    let slot_count = u32_at(12);
    let generation = u64_at(16);
    let rev = u64_at(24);
    let record_count = u32_at(60);
    let bone_count = u32_at(64);
    let vertex_count = u32_at(68);
    for (what, at) in [("drawing", 32), ("element", 88), ("skeleton", 116)] {
        if !is_ulid(&b[at..at + 26]) {
            return Err(bad("S10", format!("the {what} id is not 26 Crockford base-32 characters")));
        }
    }
    if quality > 3 {
        return Err(bad("S8", format!("vector quality {quality}")));
    }
    if bone_count == 0 {
        return Err(bad("S4", "a bone count of 0"));
    }
    let mut bounds = [0f32; 4];
    for (i, v) in bounds.iter_mut().enumerate() {
        *v = f32::from_bits(u32_at(72 + 4 * i));
        if !v.is_finite() {
            return Err(bad("S9", "a bounds value is not finite"));
        }
    }
    let text = |at: usize| String::from_utf8_lossy(&b[at..at + 26]).into_owned();
    let mut stamp = [0u8; 8];
    stamp.copy_from_slice(&b[144..152]);
    let mut r = Reader { b, at: HEADER_LEN, end: b.len(), overrun: "V5" };
    let (slots, records, record_flags) = read_body(&mut r, slot_count, record_count)?;
    if records.iter().any(|r| matches!(r, Record::Bitmap { .. })) {
        return Err(bad("S7", "a bitmap reference, which TTSK 1.0 does not hold"));
    }
    let n = positions(&records).len();
    if n != vertex_count as usize {
        return Err(bad("S4", format!("a vertex count of {vertex_count}; the records hold {n}")));
    }
    let bones = bone_count as usize;
    let need = n.checked_mul(bones).and_then(|w| w.checked_mul(4));
    if need != Some(b.len() - r.at) {
        return Err(bad("S5", format!("{} bytes of weights for {n} vertices and {bones} bones", b.len() - r.at)));
    }
    let mut weights = Vec::with_capacity(n * bones);
    for chunk in b[r.at..].as_chunks::<4>().0 {
        let w = f32::from_le_bytes(*chunk);
        if !w.is_finite() || !(0.0..=1.0).contains(&w) {
            return Err(bad("S9", format!("a weight of {w}")));
        }
        weights.push(w);
    }
    for (i, v) in weights.chunks_exact(bones).enumerate() {
        let sum: f32 = v.iter().sum();
        if !(v.iter().all(|w| *w == 0.0) || (sum - 1.0).abs() <= 1e-5) {
            return Err(bad("S6", format!("vertex {i}'s weights sum to {sum}")));
        }
    }
    Ok(SkinPayload {
        generation,
        rev,
        drawing_id: text(32),
        element_id: text(88),
        skeleton_id: text(116),
        quality,
        stamp,
        bone_count,
        slots,
        records,
        record_flags,
        bounds,
        weights,
    })
}
