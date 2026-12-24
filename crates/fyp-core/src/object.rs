//! The PDF object model (ISO 32000-2:2020, clause 7.3).

use std::collections::BTreeMap;

/// A PDF name object, e.g. `/Type`. Stored without the leading slash and
/// with `#xx` escapes already decoded.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Name(
    /// Raw bytes of the name, without the leading `/`.
    pub Vec<u8>,
);

impl Name {
    /// Build a name from a string slice.
    pub fn new(s: &str) -> Self {
        Name(s.as_bytes().to_vec())
    }

    /// Lossy UTF-8 view, for display and debugging.
    pub fn as_str_lossy(&self) -> String {
        String::from_utf8_lossy(&self.0).into_owned()
    }
}

/// Reference to an indirect object: `12 0 R`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ObjRef {
    /// Object number.
    pub num: u32,
    /// Generation number.
    pub gen: u16,
}

/// A PDF dictionary. Keys are names; order is not significant in PDF, so a
/// `BTreeMap` gives deterministic output when writing.
pub type Dict = BTreeMap<Name, Object>;

/// Any direct PDF object.
#[derive(Debug, Clone, PartialEq)]
pub enum Object {
    /// The `null` object.
    Null,
    /// `true` / `false`.
    Bool(bool),
    /// Integer number.
    Integer(i64),
    /// Real number.
    Real(f64),
    /// Literal `(...)` or hexadecimal `<...>` string, raw bytes after unescaping.
    String(Vec<u8>),
    /// Name object.
    Name(Name),
    /// Array of objects.
    Array(Vec<Object>),
    /// Dictionary.
    Dict(Dict),
    /// Stream: dictionary plus raw (still encoded) data.
    Stream {
        /// Stream dictionary (`/Length`, `/Filter`, ...).
        dict: Dict,
        /// Raw bytes as found in the file, filters not yet applied.
        data: Vec<u8>,
    },
    /// Indirect reference.
    Reference(ObjRef),
}

impl Object {
    /// Return the dictionary if this object is a dictionary or a stream.
    pub fn as_dict(&self) -> Option<&Dict> {
        match self {
            Object::Dict(d) | Object::Stream { dict: d, .. } => Some(d),
            _ => None,
        }
    }

    /// Bytes this object takes in memory, contents and spare room included.
    /// An estimate, for the caps that keep a hostile file from exhausting
    /// it: the allocator's own overhead is not counted.
    pub(crate) fn footprint(&self) -> usize {
        size_of::<Object>().saturating_add(match self {
            Object::Null
            | Object::Bool(_)
            | Object::Integer(_)
            | Object::Real(_)
            | Object::Reference(_) => 0,
            Object::String(bytes) | Object::Name(Name(bytes)) => bytes.capacity(),
            Object::Array(items) => {
                let spare = items.capacity().saturating_sub(items.len());
                items.iter().map(Object::footprint).fold(
                    spare.saturating_mul(size_of::<Object>()),
                    usize::saturating_add,
                )
            }
            Object::Dict(dict) => dict_footprint(dict),
            Object::Stream { dict, data } => dict_footprint(dict).saturating_add(data.capacity()),
        })
    }

    /// Return the integer value, if any.
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Object::Integer(i) => Some(*i),
            _ => None,
        }
    }

    /// Return the name, if any.
    pub fn as_name(&self) -> Option<&Name> {
        match self {
            Object::Name(n) => Some(n),
            _ => None,
        }
    }
}

/// Entries a `BTreeMap` node has room for: a dictionary of one entry takes
/// a whole node, some 900 bytes for the 6 of `<<//>>`.
const NODE_SLOTS: usize = 11;

/// Bytes the contents of `dict` take in memory, see [`Object::footprint`].
/// Nodes are counted as half full, the least the tree lets them be.
pub(crate) fn dict_footprint(dict: &Dict) -> usize {
    let slots = dict
        .len()
        .div_ceil(NODE_SLOTS / 2)
        .saturating_mul(NODE_SLOTS);
    let spare = slots
        .saturating_sub(dict.len())
        .saturating_mul(size_of::<Object>())
        .saturating_add(slots.saturating_mul(size_of::<Name>()));
    dict.iter()
        .map(|(key, value)| key.0.capacity().saturating_add(value.footprint()))
        .fold(spare, usize::saturating_add)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_footprint_of_small_containers_counts_their_spare_room() {
        let one_entry = Dict::from([(Name::new(""), Object::Null)]);
        let node = NODE_SLOTS * (size_of::<Name>() + size_of::<Object>());
        assert_eq!(dict_footprint(&one_entry), node);
        assert_eq!(dict_footprint(&Dict::new()), 0);
        let mut items = Vec::with_capacity(4);
        items.push(Object::String(vec![0; 100]));
        assert_eq!(
            Object::Array(items).footprint(),
            5 * size_of::<Object>() + 100
        );
    }
}
