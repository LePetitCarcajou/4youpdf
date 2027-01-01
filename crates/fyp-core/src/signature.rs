//! Whether a document carries an electronic signature (ISO 32000-2, 12.8).
//!
//! Only its presence is read: nothing here says whether a signature is
//! valid, nor what it covers. It is enough to warn before a rewrite: a
//! signature covers exact bytes of the file (`/ByteRange`, 12.8.1), which
//! no operation of this crate keeps.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::document::Document;
use crate::object::{Dict, Name, ObjRef, Object};
use crate::ops::Budget;
use crate::Error;

/// Most `/Parent` links followed from a widget to its field: the same cap
/// as the depth of the trees of `navigation.rs`.
const MAX_PARENTS: usize = 64;

/// Most bytes the search goes through ([`Document::text_read`]): a fixed
/// part, four times the longest object of an object stream, about a second
/// of parsing, and a share for the size of the file. A sound form is read
/// twice, compressed some 6 times.
///
/// Checked after each read: one read alone may go past it, by what decoding
/// one object stream takes.
const MAX_TEXT: usize = 32 << 20;
const TEXT_FACTOR: usize = 16;

impl Document<'_> {
    /// Whether the file carries at least one electronic signature: a
    /// signature field that has a value (ISO 32000-2, 12.7.5.5), listed by
    /// `/AcroForm` or only placed on a page, or a signature named by the
    /// `/Perms` of the catalog (12.8.6). An empty signature field, waiting
    /// to be signed, is not one.
    ///
    /// Tolerant: what cannot be read is passed over, and never an error.
    /// When a limit stops the search, or keeps one of the objects it needs
    /// from being read, the document's own word is taken, unless the limit
    /// hides the catalog or the form that gives it
    /// (`/SigFlags`, 12.7.3). The document keeps no more decoded than
    /// before. What other threads read from it meanwhile counts towards the
    /// limit.
    pub fn is_signed(&self) -> bool {
        let kept = self.decoded_kept();
        let signed = self.catalog().is_ok_and(|catalog| {
            let mut search = Search {
                doc: self,
                budget: Budget::new(self.expansion_cap()),
                text_left: self
                    .input_len()
                    .saturating_mul(TEXT_FACTOR)
                    .saturating_add(MAX_TEXT),
                other_fields: HashSet::new(),
                parents: HashMap::new(),
                limited: false,
            };
            search.run(&catalog).unwrap_or_else(|_| {
                search
                    .sig_flags(&catalog)
                    .is_some_and(|flags| flags & 0b11 != 0)
            })
        });
        self.shrink_decoded(kept);
        signed
    }
}

/// The search met a limit of the document: it cannot tell.
struct Stopped;

type Found = std::result::Result<bool, Stopped>;

struct Search<'d, 'a> {
    doc: &'d Document<'a>,
    /// Bounds what is kept in memory.
    budget: Budget,
    /// Bounds time: what may still be gone through ([`MAX_TEXT`]).
    text_left: usize,
    /// Fields the form lists whose own `/FT` is not `/Sig`: whatever they
    /// inherit, there is no need to read them again as widgets.
    other_fields: HashSet<ObjRef>,
    /// See [`Search::parent`].
    parents: HashMap<ObjRef, Option<Rc<Links>>>,
    /// An object was passed over because of a limit of the document, not
    /// because it is broken: a signature may be there.
    limited: bool,
}

/// What a widget has or hands down: whether its `/FT` is `/Sig`, its `/V`
/// and its `/Parent` as they are written.
struct Links {
    signature: Option<bool>,
    value: Option<Object>,
    parent: Option<Object>,
}

/// A field to read, with the `/FT` and `/V` its ancestors hand down
/// (12.7.4.1).
struct Field {
    node: Object,
    signature: bool,
    value: Option<Rc<Object>>,
}

impl Search<'_, '_> {
    fn run(&mut self, catalog: &Dict) -> Found {
        let found = self.permissions(catalog)? || self.fields(catalog)? || self.widgets(catalog)?;
        if !found && self.limited {
            return Err(Stopped);
        }
        Ok(found)
    }

    /// The signatures of `/Perms` (12.8.6): `/DocMDP`, `/UR3`, and
    /// `/UR`, which came before it.
    fn permissions(&mut self, catalog: &Dict) -> Found {
        let Some(Object::Dict(perms)) = self.entry(catalog, "Perms")? else {
            return Ok(false);
        };
        for key in ["DocMDP", "UR3", "UR"] {
            if let Some(value) = perms.get(&Name::new(key)) {
                if self.is_signature(value)? {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// The tree of fields of `/AcroForm` (12.7.3).
    fn fields(&mut self, catalog: &Dict) -> Found {
        let Some(Object::Dict(form)) = self.entry(catalog, "AcroForm")? else {
            return Ok(false);
        };
        let Some(Object::Array(roots)) = self.entry(&form, "Fields")? else {
            return Ok(false);
        };
        let mut stack: Vec<Field> = roots
            .into_iter()
            .rev()
            .map(|node| Field {
                node,
                signature: false,
                value: None,
            })
            .collect();
        // A child may be listed before its parent, or without it: a field is
        // read again when more is handed down to it, three times at most.
        // Loops end there.
        let mut visited = HashSet::new();
        while let Some(field) = stack.pop() {
            if let Object::Reference(r) = field.node {
                if !visited.insert((r, field.signature, field.value.is_some())) {
                    continue;
                }
            }
            let Some(Object::Dict(mut dict)) = self.read(&field.node)? else {
                continue;
            };
            let own = self.entry(&dict, "FT")?.as_ref().map(is_sig);
            if let (Some(false), Object::Reference(r)) = (own, &field.node) {
                self.other_fields.insert(*r);
            }
            let signature = own.unwrap_or(field.signature);
            let value = self.value(&mut dict)?.map(Rc::new).or(field.value);
            if let Some(value) = value.as_deref().filter(|_| signature) {
                if self.is_signature(value)? {
                    return Ok(true);
                }
            }
            if let Some(Object::Array(kids)) = self.entry(&dict, "Kids")? {
                stack.extend(kids.into_iter().rev().map(|node| Field {
                    node,
                    signature,
                    value: value.clone(),
                }));
            }
        }
        Ok(false)
    }

    /// The widgets of the pages (12.5.6.19) that `/AcroForm` does not list:
    /// other readers show them all the same. The tree of pages (7.7.3) is
    /// walked here rather than by `ops::pages`: what it costs is counted,
    /// and a page that cannot be read does not hide the others.
    fn widgets(&mut self, catalog: &Dict) -> Found {
        // Pages, and widgets: shared by pages, one is read once. That
        // `/Fields` listed it says nothing, unless it has a type of its own:
        // maybe without the parent it inherits from.
        let mut visited = HashSet::new();
        let mut nodes: Vec<Object> = catalog
            .get(&Name::new("Pages"))
            .cloned()
            .into_iter()
            .collect();
        while let Some(node) = nodes.pop() {
            if let Object::Reference(r) = node {
                if !visited.insert(r) {
                    continue;
                }
            }
            let Some(Object::Dict(node)) = self.read(&node)? else {
                continue;
            };
            if let Some(Object::Array(kids)) = self.entry(&node, "Kids")? {
                nodes.extend(kids.into_iter().rev());
            }
            let Some(Object::Array(annotations)) = self.entry(&node, "Annots")? else {
                continue;
            };
            for annotation in &annotations {
                if let Object::Reference(r) = annotation {
                    if self.other_fields.contains(r) || !visited.insert(*r) {
                        continue;
                    }
                }
                if self.widget(annotation)? {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// Whether the widget `annotation` belongs to a signature field that
    /// has a value: `/FT` and `/V` are its own or those of the nearest
    /// ancestor that has them.
    fn widget(&mut self, annotation: &Object) -> Found {
        let mut signature = None;
        let mut signed = None;
        let mut links = self.links(annotation)?.map(Rc::new);
        for _ in 0..MAX_PARENTS {
            let Some(node) = links else {
                break;
            };
            signature = signature.or(node.signature);
            if signature == Some(false) {
                return Ok(false);
            }
            if let (None, Some(value)) = (signed, &node.value) {
                signed = match self.read(value)? {
                    Some(Object::Null) => None,
                    found => Some(counts_as_signature(found.as_ref())),
                };
            }
            if let (Some(_), Some(signed)) = (signature, signed) {
                return Ok(signed);
            }
            links = match &node.parent {
                Some(parent) => self.parent(parent)?,
                None => None,
            };
        }
        Ok(false)
    }

    /// The entries of the ancestor `parent`, read from the file once: a
    /// field repeated on every page is the parent of as many widgets, and
    /// lists them all in its `/Kids`.
    fn parent(&mut self, parent: &Object) -> std::result::Result<Option<Rc<Links>>, Stopped> {
        let Object::Reference(r) = parent else {
            return Ok(self.links(parent)?.map(Rc::new));
        };
        if let Some(known) = self.parents.get(r) {
            return Ok(known.clone());
        }
        let links = self.links(parent)?.map(Rc::new);
        self.parents.insert(*r, links.clone());
        Ok(links)
    }

    /// The entries of the field or widget `node` that [`Search::widget`]
    /// looks at; `None` when it is not a dictionary.
    fn links(&mut self, node: &Object) -> std::result::Result<Option<Links>, Stopped> {
        let Some(Object::Dict(mut dict)) = self.read(node)? else {
            return Ok(None);
        };
        Ok(Some(Links {
            signature: self.entry(&dict, "FT")?.as_ref().map(is_sig),
            value: dict.remove(&Name::new("V")),
            parent: dict.remove(&Name::new("Parent")),
        }))
    }

    fn is_signature(&mut self, value: &Object) -> Found {
        Ok(counts_as_signature(self.read(value)?.as_ref()))
    }

    /// The `/V` of `dict`, as it is written; `None` when it is null, which
    /// is the same as no entry (7.3.9).
    fn value(&mut self, dict: &mut Dict) -> std::result::Result<Option<Object>, Stopped> {
        let Some(own) = dict.remove(&Name::new("V")) else {
            return Ok(None);
        };
        let null = matches!(self.read(&own)?, Some(Object::Null));
        Ok((!null).then_some(own))
    }

    fn sig_flags(&self, catalog: &Dict) -> Option<i64> {
        let form = self
            .doc
            .resolve(catalog.get(&Name::new("AcroForm"))?)
            .ok()?;
        let Object::Dict(form) = form else {
            return None;
        };
        let flags = form.get(&Name::new("SigFlags"))?;
        self.doc.resolve(flags).ok()?.as_i64()
    }

    /// The value of `key` in `dict`, references followed; `None` when it is
    /// null, which is the same as no entry (7.3.9), or cannot be read.
    fn entry(&mut self, dict: &Dict, key: &str) -> std::result::Result<Option<Object>, Stopped> {
        match dict.get(&Name::new(key)) {
            Some(value) => Ok(self.read(value)?.filter(|found| *found != Object::Null)),
            None => Ok(None),
        }
    }

    /// `obj`, references followed; `None` when it cannot be read.
    fn read(&mut self, obj: &Object) -> std::result::Result<Option<Object>, Stopped> {
        let before = self.doc.text_read();
        let found = self.doc.resolve(obj);
        self.limited |= matches!(found, Err(Error::LimitExceeded { .. }));
        let found = found.ok();
        let text = self.doc.text_read().wrapping_sub(before);
        self.text_left = self.text_left.checked_sub(text).ok_or(Stopped)?;
        if let Some(found) = &found {
            self.budget.spend(found.footprint()).map_err(|_| Stopped)?;
        }
        Ok(found)
    }
}

/// A signature is a dictionary (12.8.1, table 255). One that is there but
/// cannot be read (`None`) counts: better one warning too many.
fn counts_as_signature(value: Option<&Object>) -> bool {
    matches!(value, None | Some(Object::Dict(_)))
}

fn is_sig(kind: &Object) -> bool {
    matches!(kind, Object::Name(name) if name.0 == b"Sig")
}

#[cfg(test)]
#[allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    /// A merge keeps every source open: the search must not leave each of
    /// them with its object streams decoded.
    #[test]
    fn the_search_keeps_nothing_more_decoded() {
        let file: &[u8] = include_bytes!("../../../tests/fixtures/objstm.pdf");
        let doc = Document::open(file).expect("open");
        let before = doc.text_read();
        assert_eq!(doc.decoded_kept(), 0);
        assert!(!doc.is_signed());
        assert_eq!(doc.decoded_kept(), 0);
        assert_ne!(doc.text_read(), before);
        crate::ops::pages(&doc).expect("pages");
        let kept = doc.decoded_kept();
        assert!(kept > 0, "the search did decode something");
        assert!(!doc.is_signed());
        assert_eq!(doc.decoded_kept(), kept);
    }
}
