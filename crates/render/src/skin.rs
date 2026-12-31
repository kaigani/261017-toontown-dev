//! TTSK 2.0, a skin element's deformable geometry (`docs/canvas-format.md` §18; design note M6-design-skinning §2, §9):
//! the TTRD colour table and records in the skeleton's rest space, then each vertex's non-zero bone weights. The encoder
//! writes what the kernel built once; the decoder validates under S1-S12 (and TTRD's V4-V9 for the records), as the
//! window does.

use crate::canvas::{EncodeError, FormatError, Paints, Reader, Record, Slot, is_ulid, read_body, write_body};

/// The magic bytes.
pub const MAGIC: [u8; 4] = *b"TTSK";
/// The major version (2.0: sparse weights, ruling F-127).
pub const MAJOR: u16 = 2;
/// The minor version.
pub const MINOR: u16 = 0;
/// The most non-zero weights a skin's payload holds, over all its vertices (§18.6).
pub const MAX_WEIGHTS: usize = 8_388_608;

/// Each vertex's non-zero weights (§18.3): vertex `v`'s pairs are `bones[start[v]..start[v + 1]]` and
/// `values[start[v]..start[v + 1]]`, its bone indices increasing.
#[derive(Debug, Clone, PartialEq)]
pub struct SkinWeights {
    /// `vertex count + 1` offsets into `bones` and `values`, the first 0.
    pub start: Vec<u32>,
    /// Each pair's bone index, in the payload's bone order.
    pub bones: Vec<u32>,
    /// Each pair's weight, above 0 and at most 1.
    pub values: Vec<f32>,
}

impl Default for SkinWeights {
    fn default() -> Self {
        Self::new()
    }
}

impl SkinWeights {
    /// No vertex yet.
    #[must_use]
    pub fn new() -> Self {
        Self { start: vec![0], bones: Vec::new(), values: Vec::new() }
    }

    /// The vertices.
    #[must_use]
    pub fn vertex_count(&self) -> usize {
        self.start.len().saturating_sub(1)
    }

    /// The pairs, over all vertices.
    #[must_use]
    pub fn len(&self) -> usize {
        self.values.len()
    }

    /// Whether no vertex lists a weight.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    /// Adds a vertex from its `B` weights, keeping exactly those whose `f32` value is not zero (§18.3: no threshold).
    ///
    /// # Errors
    /// The pairs they would take the list to, past `limit`; nothing is added.
    pub fn push_vertex(&mut self, dense: &[f64], limit: usize) -> Result<(), usize> {
        let at = self.values.len();
        for (b, w) in dense.iter().enumerate() {
            let w = *w as f32;
            if w != 0.0 {
                self.bones.push(u32::try_from(b).unwrap_or(u32::MAX));
                self.values.push(w);
            }
        }
        let end = self.values.len();
        if end > limit {
            self.bones.truncate(at);
            self.values.truncate(at);
            return Err(end);
        }
        self.start.push(u32::try_from(end).unwrap_or(u32::MAX));
        Ok(())
    }

    /// Vertex `v`'s pairs (empty past the last vertex).
    #[must_use]
    pub fn vertex(&self, v: usize) -> (&[u32], &[f32]) {
        let (a, b) = match (self.start.get(v), self.start.get(v + 1)) {
            (Some(a), Some(b)) => (*a as usize, *b as usize),
            _ => (0, 0),
        };
        (self.bones.get(a..b).unwrap_or(&[]), self.values.get(a..b).unwrap_or(&[]))
    }

    /// Every vertex's `bone_count` weights, vertex by vertex, zeros included (for comparisons; never held in product
    /// code, §18.6).
    #[must_use]
    pub fn dense(&self, bone_count: usize) -> Vec<f32> {
        let mut out = vec![0.0; self.vertex_count() * bone_count];
        for v in 0..self.vertex_count() {
            let (bones, values) = self.vertex(v);
            for (b, w) in bones.iter().zip(values) {
                if let Some(slot) = out.get_mut(v * bone_count + *b as usize) {
                    *slot = *w;
                }
            }
        }
        out
    }
}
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
    /// Each record's flags (§18.2): bit 0 on a gradient record, the rigid fill (its swatch not deformable; TTSK 1.1);
    /// bits 1 to 15 its object's tag ([`crate::canvas::object_tag`], §4.6).
    pub record_flags: Vec<u16>,
    /// Bounds of every vertex and corner.
    pub bounds: [f32; 4],
    /// Each vertex's non-zero weights (§18.3).
    pub weights: SkinWeights,
}

/// The vertices of `records` in weight order (§18.3): each mesh record's vertices, in record order. TTSK holds no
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
/// [`EncodeError`] when an id is not 26 characters, a count does not fit, the bone count is 0, or the weights are not
/// one valid list per vertex (§18.3) within [`MAX_WEIGHTS`].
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
        return Err(EncodeError("TTSK holds no bitmap reference; a bitmap skin is a grid mesh (§18.2)".into()));
    }
    let n = positions(&p.records).len();
    check_weights(&p.weights, n, p.bone_count)?;
    let mut out = Vec::with_capacity(HEADER_LEN + n * 4 + p.weights.len() * 8);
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
    write_body(&mut out, &p.slots, &p.records, &Paints { flags: p.record_flags.clone(), textures: Vec::new() })?;
    for v in 0..n {
        let (bones, values) = p.weights.vertex(v);
        out.extend_from_slice(&fit(bones.len(), "a vertex's weights")?.to_le_bytes());
        for (b, w) in bones.iter().zip(values) {
            out.extend_from_slice(&b.to_le_bytes());
            out.extend_from_slice(&w.to_le_bytes());
        }
    }
    Ok(out)
}

/// The encoder's side of §18.4 step 7: one list per vertex, its bones increasing and in range, its weights above 0 and
/// at most 1, within [`MAX_WEIGHTS`].
fn check_weights(w: &SkinWeights, n: usize, bone_count: u32) -> Result<(), EncodeError> {
    let fail = |m: String| Err(EncodeError(m));
    if w.vertex_count() != n || w.start.first() != Some(&0) || w.bones.len() != w.values.len() {
        return fail(format!("weights for {} vertices; the records hold {n}", w.vertex_count()));
    }
    if w.start.last().map(|e| *e as usize) != Some(w.values.len()) || w.start.windows(2).any(|s| s[0] > s[1]) {
        return fail("the weights' offsets do not cover their pairs in order".into());
    }
    if w.len() > MAX_WEIGHTS {
        return fail(format!("{} weights, over the bound of {MAX_WEIGHTS} (§18.6)", w.len()));
    }
    for v in 0..n {
        let (bones, values) = w.vertex(v);
        if bones.windows(2).any(|b| b[0] >= b[1]) || bones.iter().any(|b| *b >= bone_count) {
            return fail(format!("vertex {v}'s bone indices are out of range or not increasing"));
        }
        if values.iter().any(|x| !(x.is_finite() && *x > 0.0 && *x <= 1.0)) {
            return fail(format!("vertex {v} lists a weight that is not above 0 and at most 1"));
        }
    }
    Ok(())
}

fn bad(rule: &'static str, message: impl Into<String>) -> FormatError {
    FormatError { rule, message: message.into() }
}

/// Decodes and validates one skin payload (§18.4), refusing with the first rule it breaks.
///
/// # Errors
/// [`FormatError`] naming the rule (S1-S12, or TTRD's V4-V9 inside the records).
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
        return Err(bad("S3", format!("header length {header_len}; TTSK headers are {HEADER_LEN} bytes")));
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
    let (slots, records, paints) = read_body(&mut r, slot_count, record_count, false)?;
    let record_flags = paints.flags;
    if records.iter().any(|r| matches!(r, Record::Bitmap { .. })) {
        return Err(bad("S7", "a bitmap reference, which TTSK does not hold"));
    }
    let n = positions(&records).len();
    if n != vertex_count as usize {
        return Err(bad("S4", format!("a vertex count of {vertex_count}; the records hold {n}")));
    }
    let weights = read_weights(b, r.at, n, bone_count)?;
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

/// §18.4 step 7: the weights of `n` vertices from `at`, vertex by vertex. The bound is checked on each count before its
/// pairs are read, so the decoder never holds more than [`MAX_WEIGHTS`] pairs.
fn read_weights(b: &[u8], mut at: usize, n: usize, bone_count: u32) -> Result<SkinWeights, FormatError> {
    let u32_at = |o: usize| b.get(o..o + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]));
    let mut w = SkinWeights::new();
    for v in 0..n {
        let Some(count) = u32_at(at) else {
            return Err(bad("S5", format!("the weights end inside vertex {v}'s count")));
        };
        at += 4;
        if count > bone_count {
            return Err(bad("S11", format!("vertex {v} lists {count} weights for {bone_count} bones")));
        }
        let total = w.len() + count as usize;
        if total > MAX_WEIGHTS {
            return Err(bad("S12", format!("{total} weights by vertex {v}, over the bound of {MAX_WEIGHTS}")));
        }
        let pairs = count as usize * 8;
        if b.len().saturating_sub(at) < pairs {
            return Err(bad("S5", format!("the weights end inside vertex {v}'s pairs")));
        }
        let mut sum = 0f32;
        let mut last: Option<u32> = None;
        for k in 0..count as usize {
            let (Some(bone), Some(bits)) = (u32_at(at + k * 8), u32_at(at + k * 8 + 4)) else {
                return Err(bad("S5", format!("the weights end inside vertex {v}'s pairs")));
            };
            if bone >= bone_count || last.is_some_and(|l| bone <= l) {
                return Err(bad("S11", format!("vertex {v} lists bone {bone} out of range or out of order")));
            }
            let value = f32::from_bits(bits);
            if !(value.is_finite() && value > 0.0 && value <= 1.0) {
                return Err(bad("S9", format!("vertex {v} lists a weight of {value}")));
            }
            last = Some(bone);
            sum += value;
            w.bones.push(bone);
            w.values.push(value);
        }
        at += pairs;
        if count > 0 && (sum - 1.0).abs() > 1e-5 {
            return Err(bad("S6", format!("vertex {v}'s weights sum to {sum}")));
        }
        w.start.push(u32::try_from(w.len()).unwrap_or(u32::MAX));
    }
    if at != b.len() {
        return Err(bad("S5", format!("{} bytes after the last vertex's weights", b.len() - at)));
    }
    Ok(w)
}
