//! Estimates of the memory values hold on the heap (M5 ruling E-73): what the undo history's memory bound and the
//! revision log's budget count, instead of a serialised length (a JSON value in memory held about 4.7 times its text in
//! the measurement of `crates/executor/tests/c52a_history_size.rs`).
//!
//! The estimates follow the layouts of the values: a `serde_json::Value` node's inline size counted by its container,
//! a string's capacity, an array's capacity in nodes, and an object as `serde_json` builds it with `preserve_order` (an
//! insertion-ordered map: a vector of entries, each a hash, a key and a value, and a hash table of entry indices). The
//! allocator's own bookkeeping is not counted (the counting allocator of the test measures requested bytes).

use std::mem::size_of;

use serde_json::{Map, Value};
use tt_model::change::PatchOp;
use tt_model::document::{Document, EntryCommit, EntryKey};

/// The capacity a vector reaches when it grows to `len` elements one at a time (doubling from 4); a vector built with
/// its final length has exactly `len`, so this is an upper estimate for those.
fn grown(len: usize) -> usize {
    if len == 0 { 0 } else { len.next_power_of_two().max(4) }
}

/// The heap an object holds besides its values' own heaps: the entry vector and the index table.
fn map_heap(m: &Map<String, Value>) -> usize {
    map_entries_heap(m.len())
}

/// [`map_heap`] for an object of `n` entries.
fn map_entries_heap(n: usize) -> usize {
    ordered_map(n, size_of::<String>() + size_of::<Value>())
}

/// The heap of an insertion-ordered map (a JSON object, or a model's `IndexMap`) of `n` entries of `kv` bytes inline.
fn ordered_map(n: usize, kv: usize) -> usize {
    if n == 0 {
        return 0;
    }
    // Entries: the hash, the key and the value inline.
    let entries = grown(n) * (size_of::<usize>() + kv);
    // The table: buckets of an index each and a control byte, at most 7/8 full, a power of two (at least 4).
    let buckets = (n * 8 / 7 + 1).next_power_of_two().max(4);
    let table = buckets * (size_of::<usize>() + 1) + 16;
    entries + table
}

/// The heap a value holds (its own inline size excluded: its container counts it).
#[must_use]
pub fn value(v: &Value) -> usize {
    match v {
        Value::Null | Value::Bool(_) | Value::Number(_) => 0,
        Value::String(s) => s.capacity(),
        Value::Array(a) => a.capacity() * size_of::<Value>() + a.iter().map(value).sum::<usize>(),
        Value::Object(m) => map_heap(m) + m.iter().map(|(k, x)| k.capacity() + value(x)).sum::<usize>(),
    }
}

/// A value held behind an `Option` in a struct (its inline size is the struct's).
fn optional(v: Option<&Value>) -> usize {
    v.map_or(0, value)
}

/// The heap one patch operation holds (its inline size excluded).
#[must_use]
pub fn op(o: &PatchOp) -> usize {
    o.path.capacity()
        + o.from.as_ref().map_or(0, String::capacity)
        + optional(o.value.as_ref())
        + optional(o.old_value.as_ref())
}

/// The memory a list of patch operations holds: the vector and every operation.
#[must_use]
pub fn ops(list: &[PatchOp], capacity: usize) -> usize {
    capacity * size_of::<PatchOp>() + list.iter().map(op).sum::<usize>()
}

/// The memory one entry's commit holds (inline and heap: it is an element of its step's vector).
#[must_use]
pub fn commit(c: &EntryCommit) -> usize {
    size_of::<EntryCommit>() + ops(&c.undo, c.undo.capacity()) + ops(&c.redo, c.redo.capacity())
}

/// The memory an entry of `doc` would hold were it held alone, estimated from its JSON form (the estimate before ruling
/// F-58; kept for the record: the measurement of `crates/executor/tests/c62a_typed_estimate.rs` gives both).
#[cfg(feature = "test-hooks")]
#[must_use]
pub fn entry_json(doc: &Document, key: &EntryKey) -> usize {
    size_of::<EntryKey>() + doc.entry_raw_json(key).map_or(0, |v| size_of::<Value>() + value(&v))
}

/// The memory an entry of `doc` holds were it held alone (ruling F-58): the typed entry as the document keeps it, in
/// its own reference-counted allocation, with the entry's key. Every entry kind is weighed typed ([`typed`]); nothing
/// is serialised.
#[must_use]
pub fn entry(doc: &Document, key: &EntryKey) -> usize {
    let held = match key {
        EntryKey::Project => Some(typed(doc.project())),
        EntryKey::Library => Some(typed(doc.library())),
        EntryKey::Palette(id) => doc.palette(id).map(typed),
        EntryKey::Bank(id) => doc.bank(id).map(typed),
        EntryKey::Drawing(id) => doc.drawing(id).map(typed),
        EntryKey::Scene(id) => doc.scene(id).map(typed),
        EntryKey::Element(id) => doc.element(id).map(typed),
    };
    size_of::<EntryKey>() + held.unwrap_or(0)
}

/// What a typed value holds in its own `Arc` allocation: the two counts, the value inline and the heap its fields hold
/// ([`Walk`]).
fn typed<T: serde::Serialize>(v: &T) -> usize {
    let mut walk = Walk::default();
    // The walk itself never fails; a value whose `Serialize` refuses is weighed by what was walked before it.
    let _ = v.serialize(&mut walk);
    2 * size_of::<usize>() + size_of::<T>() + walk.heap
}

/// The heap a typed model value holds, walked through its `Serialize` implementation without building anything
/// (ruling F-58). The model's types serialise their fields as they hold them, so the walk sees each container with its
/// elements: a string holds its length (strings are built at their length: parsed, cloned or formatted); a sequence is
/// a vector of its elements inline ([`VEC_SLACK`] for the room growth leaves); a map is a B-tree of its keys and values
/// inline ([`btree`]), or an insertion-ordered map ([`ordered_map`]) when its values are JSON values or its field is
/// declared one.
///
/// An element's inline size: the standard containers pass their elements by reference, so the walk takes it from what
/// it sees (each field of a struct at its exact size, as the derived implementations pass them; a number at its width;
/// a string, a vector or a map at its header; tuples summed; a field the derived implementation skipped, an empty
/// option, map or metadata, at [`SKIPPED`]). An object ID's text is shared by the entry's versions (`Arc<str>`): the
/// walk counts its pointer, not its text, as the memory bounds count what a version holds alone beside the others. A
/// zero-sized value (a type tag) holds nothing, whatever it serialises. Two kinds of value serialise as text and are
/// held as numbers: a colour and a time stamp (`collect_str`, eight bytes inline, no heap).
#[derive(Default)]
struct Walk {
    heap: usize,
    /// The inline size of the value being walked, as far as walked.
    inline: usize,
    /// The declared type of the value being walked ([`std::any::type_name`]), read only where it matters: whether a
    /// map keeps insertion order rather than a B-tree, and whether a string is an object ID ([`tt_model::id::Id`],
    /// whose text every clone shares).
    name: &'static str,
}

impl Walk {
    /// The declared type without references and an option around it.
    fn bare(&self) -> &'static str {
        self.name.trim_start_matches('&').trim_start_matches("core::option::Option<")
    }

    /// Whether the string being walked is an object ID.
    fn is_id(&self) -> bool {
        self.bare().strip_prefix(std::any::type_name::<tt_model::id::Id>()).is_some_and(|r| r.is_empty() || r == ">")
    }

    /// Whether the map being walked keeps insertion order.
    fn is_ordered(&self) -> bool {
        self.bare().starts_with("indexmap::")
    }
}

/// A vector's room beyond its length, in quarters of the length: vectors built by parsing grow by doubling, cloned
/// ones are exact, and the key edits insert into clones (calibrated by `c62a_typed_estimate`).
const VEC_SLACK: usize = 1;

/// The inline size taken for a field the derived implementation skipped (`skip_serializing_if`: an empty option,
/// metadata or extension map), between an option of a number and a map's header (calibrated by `c62a_typed_estimate`).
const SKIPPED: usize = 40;

/// The inline size of a string, a vector or a B-tree map: a pointer and two words.
const HEADER: usize = 3 * size_of::<usize>();

/// The inline size of a JSON object (`preserve_order`: the entry vector, the index table and its hasher's keys).
const OBJECT: usize = size_of::<Map<String, Value>>();

/// The heap of a `BTreeMap` of `n` entries of `kv` bytes inline: leaf nodes of eleven slots (a parent link, an index and
/// a length besides them), filled to about seven entries by ordered insertion once the map has more than one node, and
/// internal nodes with twelve child links more.
fn btree(n: usize, kv: usize) -> usize {
    const SLOTS: usize = 11;
    const FILL: usize = 7;
    let leaf = 16 + SLOTS * kv;
    if n == 0 {
        0
    } else if n <= SLOTS {
        leaf
    } else {
        let leaves = n.div_ceil(FILL);
        let internal = leaves.div_ceil(FILL + 1);
        leaves * leaf + internal * (leaf + (SLOTS + 1) * size_of::<usize>())
    }
}

/// Walks `v` and returns its inline size: exact when `v` is not a reference (a derived field), else as walked.
fn sized<T: ?Sized + serde::Serialize>(walk: &mut Walk, v: &T) -> Result<usize, WalkError> {
    let name = std::any::type_name::<T>();
    let outer = std::mem::take(&mut walk.inline);
    let heap = walk.heap;
    walk.name = name;
    let walked = v.serialize(&mut *walk);
    let seen = std::mem::replace(&mut walk.inline, outer);
    walked?;
    let reference = name.starts_with('&');
    let exact = std::mem::size_of_val(v);
    if !reference && exact == 0 {
        walk.heap = heap;
    }
    Ok(if name.trim_start_matches('&') == std::any::type_name::<Value>() {
        size_of::<Value>()
    } else if reference {
        seen
    } else {
        exact.max(seen)
    })
}

/// The walk's error: never raised by the walk itself, only carried when a value's `Serialize` refuses.
#[derive(Debug)]
struct WalkError;

impl std::fmt::Display for WalkError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the value refused to be walked")
    }
}

impl std::error::Error for WalkError {}

impl serde::ser::Error for WalkError {
    fn custom<T: std::fmt::Display>(_: T) -> Self {
        WalkError
    }
}

type Walked = Result<(), WalkError>;

/// A sequence being walked: a vector of `len` elements of `size` bytes inline.
struct Seq<'a> {
    walk: &'a mut Walk,
    len: usize,
    size: usize,
}

/// A tuple, a struct or an enum's fields being walked: inline in their container, `size` summed (`tag` for a variant).
struct Inline<'a> {
    walk: &'a mut Walk,
    size: usize,
}

impl<'a> Inline<'a> {
    fn new(walk: &'a mut Walk, tag: usize) -> Self {
        Self { walk, size: tag }
    }
    fn field<T: ?Sized + serde::Serialize>(&mut self, v: &T) -> Walked {
        self.size += sized(self.walk, v)?;
        Ok(())
    }
    fn end(self) -> Walked {
        self.walk.inline += self.size;
        Ok(())
    }
}

/// A map being walked: `len` entries of `kv` bytes inline, `json` when its values are JSON values, `ordered` when its
/// declared type keeps insertion order.
struct Table<'a> {
    walk: &'a mut Walk,
    len: usize,
    kv: usize,
    key: usize,
    json: bool,
    ordered: bool,
}

impl Walk {
    fn scalar(&mut self, size: usize) -> Walked {
        self.inline += size;
        Ok(())
    }
}

impl<'a> serde::Serializer for &'a mut Walk {
    type Ok = ();
    type Error = WalkError;
    type SerializeSeq = Seq<'a>;
    type SerializeTuple = Inline<'a>;
    type SerializeTupleStruct = Inline<'a>;
    type SerializeTupleVariant = Inline<'a>;
    type SerializeMap = Table<'a>;
    type SerializeStruct = Inline<'a>;
    type SerializeStructVariant = Inline<'a>;

    fn serialize_bool(self, _: bool) -> Walked {
        self.scalar(1)
    }
    fn serialize_i8(self, _: i8) -> Walked {
        self.scalar(1)
    }
    fn serialize_i16(self, _: i16) -> Walked {
        self.scalar(2)
    }
    fn serialize_i32(self, _: i32) -> Walked {
        self.scalar(4)
    }
    fn serialize_i64(self, _: i64) -> Walked {
        self.scalar(8)
    }
    fn serialize_i128(self, _: i128) -> Walked {
        self.scalar(16)
    }
    fn serialize_u8(self, _: u8) -> Walked {
        self.scalar(1)
    }
    fn serialize_u16(self, _: u16) -> Walked {
        self.scalar(2)
    }
    fn serialize_u32(self, _: u32) -> Walked {
        self.scalar(4)
    }
    fn serialize_u64(self, _: u64) -> Walked {
        self.scalar(8)
    }
    fn serialize_u128(self, _: u128) -> Walked {
        self.scalar(16)
    }
    fn serialize_f32(self, _: f32) -> Walked {
        self.scalar(4)
    }
    fn serialize_f64(self, _: f64) -> Walked {
        self.scalar(8)
    }
    fn serialize_char(self, _: char) -> Walked {
        self.scalar(4)
    }
    fn serialize_str(self, v: &str) -> Walked {
        if self.is_id() {
            return self.scalar(size_of::<tt_model::id::Id>());
        }
        self.heap += v.len();
        self.scalar(HEADER)
    }
    fn serialize_bytes(self, v: &[u8]) -> Walked {
        self.heap += v.len();
        self.scalar(HEADER)
    }
    fn serialize_none(self) -> Walked {
        self.scalar(size_of::<usize>())
    }
    fn serialize_some<T: ?Sized + serde::Serialize>(self, v: &T) -> Walked {
        v.serialize(self)
    }
    fn serialize_unit(self) -> Walked {
        Ok(())
    }
    fn serialize_unit_struct(self, _: &'static str) -> Walked {
        Ok(())
    }
    fn serialize_unit_variant(self, _: &'static str, _: u32, _: &'static str) -> Walked {
        self.scalar(1)
    }
    fn serialize_newtype_struct<T: ?Sized + serde::Serialize>(self, _: &'static str, v: &T) -> Walked {
        v.serialize(self)
    }
    fn serialize_newtype_variant<T: ?Sized + serde::Serialize>(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        v: &T,
    ) -> Walked {
        self.inline += size_of::<usize>();
        v.serialize(self)
    }
    fn serialize_seq(self, _: Option<usize>) -> Result<Seq<'a>, WalkError> {
        Ok(Seq { walk: self, len: 0, size: 0 })
    }
    fn serialize_tuple(self, _: usize) -> Result<Inline<'a>, WalkError> {
        Ok(Inline::new(self, 0))
    }
    fn serialize_tuple_struct(self, _: &'static str, _: usize) -> Result<Inline<'a>, WalkError> {
        Ok(Inline::new(self, 0))
    }
    fn serialize_tuple_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Inline<'a>, WalkError> {
        Ok(Inline::new(self, size_of::<usize>()))
    }
    fn serialize_map(self, _: Option<usize>) -> Result<Table<'a>, WalkError> {
        let ordered = self.is_ordered();
        Ok(Table { walk: self, len: 0, kv: 0, key: 0, json: false, ordered })
    }
    fn serialize_struct(self, _: &'static str, _: usize) -> Result<Inline<'a>, WalkError> {
        Ok(Inline::new(self, 0))
    }
    fn serialize_struct_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Inline<'a>, WalkError> {
        Ok(Inline::new(self, size_of::<usize>()))
    }
    fn collect_str<T: ?Sized + std::fmt::Display>(self, _: &T) -> Walked {
        self.scalar(size_of::<u64>())
    }
}

impl serde::ser::SerializeSeq for Seq<'_> {
    type Ok = ();
    type Error = WalkError;
    fn serialize_element<T: ?Sized + serde::Serialize>(&mut self, v: &T) -> Walked {
        self.len += 1;
        self.size = self.size.max(sized(self.walk, v)?);
        Ok(())
    }
    fn end(self) -> Walked {
        self.walk.heap += (self.len + self.len * VEC_SLACK / 4) * self.size;
        self.walk.scalar(HEADER)
    }
}

impl serde::ser::SerializeTuple for Inline<'_> {
    type Ok = ();
    type Error = WalkError;
    fn serialize_element<T: ?Sized + serde::Serialize>(&mut self, v: &T) -> Walked {
        self.field(v)
    }
    fn end(self) -> Walked {
        Inline::end(self)
    }
}

impl serde::ser::SerializeTupleStruct for Inline<'_> {
    type Ok = ();
    type Error = WalkError;
    fn serialize_field<T: ?Sized + serde::Serialize>(&mut self, v: &T) -> Walked {
        self.field(v)
    }
    fn end(self) -> Walked {
        Inline::end(self)
    }
}

impl serde::ser::SerializeTupleVariant for Inline<'_> {
    type Ok = ();
    type Error = WalkError;
    fn serialize_field<T: ?Sized + serde::Serialize>(&mut self, v: &T) -> Walked {
        self.field(v)
    }
    fn end(self) -> Walked {
        Inline::end(self)
    }
}

impl serde::ser::SerializeStruct for Inline<'_> {
    type Ok = ();
    type Error = WalkError;
    fn serialize_field<T: ?Sized + serde::Serialize>(&mut self, _: &'static str, v: &T) -> Walked {
        self.field(v)
    }
    fn skip_field(&mut self, _: &'static str) -> Walked {
        self.size += SKIPPED;
        Ok(())
    }
    fn end(self) -> Walked {
        Inline::end(self)
    }
}

impl serde::ser::SerializeStructVariant for Inline<'_> {
    type Ok = ();
    type Error = WalkError;
    fn serialize_field<T: ?Sized + serde::Serialize>(&mut self, _: &'static str, v: &T) -> Walked {
        self.field(v)
    }
    fn skip_field(&mut self, _: &'static str) -> Walked {
        self.size += SKIPPED;
        Ok(())
    }
    fn end(self) -> Walked {
        Inline::end(self)
    }
}

impl serde::ser::SerializeMap for Table<'_> {
    type Ok = ();
    type Error = WalkError;
    fn serialize_key<T: ?Sized + serde::Serialize>(&mut self, k: &T) -> Walked {
        self.key = sized(self.walk, k)?;
        Ok(())
    }
    fn serialize_value<T: ?Sized + serde::Serialize>(&mut self, v: &T) -> Walked {
        self.len += 1;
        self.json |= std::any::type_name::<T>().trim_start_matches('&') == std::any::type_name::<Value>();
        let value = sized(self.walk, v)?;
        self.kv = self.kv.max(self.key + value);
        Ok(())
    }
    fn end(self) -> Walked {
        if self.json {
            self.walk.heap += map_entries_heap(self.len);
            self.walk.scalar(OBJECT)
        } else if self.ordered {
            self.walk.heap += ordered_map(self.len, self.kv);
            self.walk.scalar(OBJECT)
        } else {
            self.walk.heap += btree(self.len, self.kv);
            self.walk.scalar(HEADER)
        }
    }
}
