//! What a partial copy leaves behind. A copy is partial when at least one
//! page of a source is not kept (extraction, deletion, a cut, a merge of
//! some pages): the file written must then hold nothing that belonged to
//! the pages left out, nor what describes the whole document without
//! being on a page.
//!
//! - the catalog is copied by a closed list ([`catalog`]): an entry that is
//!   not on it, known or not, is not written (ISO 32000-2, 7.7.2, table
//!   29);
//! - a form field none of whose widgets is on a kept page goes, with the
//!   ancestors it leaves empty, and so does `/XFA`, which holds the whole
//!   form in one piece (12.7);
//! - a structure element with no content on a kept page goes, with the
//!   ancestors it leaves empty (14.7);
//! - an outline item that led to a page left out, or whose items all went,
//!   goes with its title (12.3.3); one that stays keeps no script;
//! - a destination by name to a page left out goes, and what named it
//!   (a link, a bookmark) names it no longer (12.3.2.4);
//! - a kept page keeps, of the resources its source lists for it, those it
//!   uses ([`resources`]; ISO 32000-2, 7.8.3).
//!
//! Two things are done while the objects are copied (`Builder::build`): a
//! reference to the catalog of a source, to one of its article threads or
//! to an annotation of a page left out is `null` like a reference to that
//! page, and a kept page loses its article beads (`/B`), which chain to
//! those of the other pages, and its document part (`/DPart`, 14.12),
//! which does the same. The rest
//! is done here, on the objects of the output ([`prune`]).
//!
//! Every tree is read with one rule: an object is the child of the first
//! node that names it, and an array that is an object of its own is read
//! by its first reader. A tree that loops, that is as deep as the file is
//! long, or whose nodes all name the same list of children, costs its size
//! and no more; what is read aside is spent from the budget of the
//! operation. A kept page, what it is drawn with (`/Contents`,
//! `/Resources`, `/Group`, `/Thumb` and what they reach), its annotations,
//! the catalog and the page tree are never taken for a node of a tree: a
//! file that lists a page or a font among its form fields keeps them. What
//! a kept page names otherwise (an action, private data), and what an
//! annotation of a kept page holds (its action, its appearance), is not
//! spared that way. An entry of the catalog that cannot be read is read as
//! absent.

mod resources;

use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crate::document::Reading;
use crate::filters::DecodeLimits;
use crate::object::{Dict, Name, ObjRef, Object};
use crate::{Error, Result};

use super::Budget;

/// What a partial copy did not carry over, for the caller to say so.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Leftovers {
    /// Form fields that had no widget on a kept page. A field nested in
    /// another and merged with its only widget is not counted: at least
    /// this many went.
    pub fields: usize,
    /// Structure elements that had no content on a kept page.
    pub structure: usize,
    /// Outline items that lead to no kept page: to a page left out, to a
    /// script, or nowhere already in the source.
    pub bookmarks: usize,
    /// Whether the document carried files attached to it as a whole.
    pub attachments: bool,
    /// Whether the document carried scripts or actions of its own.
    pub scripts: bool,
    /// The other entries of the catalog, and of its `/Names`, `/AcroForm`
    /// and `/StructTreeRoot`, that were not written, as `/Key` or
    /// `/Names/Key`.
    pub entries: Vec<String>,
    /// Resources (images, fonts, forms, colour spaces) that the source
    /// lists for the kept pages and that nothing on them uses.
    pub resources: usize,
    /// Kept pages whose resources stay as the source lists them, those of
    /// other pages included when they share a list: something on the page
    /// could not be read to its end. As `(document, page)`, both 0-based,
    /// in the sources.
    pub unread: Vec<(usize, usize)>,
}

impl Leftovers {
    /// Whether everything was carried over, and nothing left in doubt.
    pub fn is_empty(&self) -> bool {
        *self == Leftovers::default()
    }
}

/// The entries of a catalog a partial copy writes (table 29). `/Names` and
/// `/OpenAction` are on it for a part of what they may hold ([`catalog`]);
/// `/AcroForm`, `/StructTreeRoot` and `/Outlines` are pruned once copied
/// ([`prune`]).
const KEPT: [&str; 21] = [
    "Type",
    "Version",
    "Extensions",
    "Pages",
    "PageLabels",
    "Names",
    "Dests",
    "ViewerPreferences",
    "PageLayout",
    "PageMode",
    "Outlines",
    "OpenAction",
    "URI",
    "AcroForm",
    "Metadata",
    "StructTreeRoot",
    "MarkInfo",
    "Lang",
    "OutputIntents",
    "OCProperties",
    "Requirements",
];

/// What an element with no content keeps when it stays for its place
/// alone (14.7.2, table 355): what it is, not what it says.
const HOLLOW: [&str; 6] = ["Type", "S", "P", "K", "ID", "Lang"];

/// Entries that attach files to the document as a whole (7.11.4, 12.3.5,
/// 14.13).
const ATTACHMENTS: [&str; 2] = ["Collection", "AF"];

fn name(key: &str) -> Name {
    Name::new(key)
}

/// The catalog of `doc` as a partial copy takes it, still in the numbering
/// of the source: the entries of [`KEPT`], `/Names` reduced to its
/// destinations, `/OpenAction` only when it goes to a page.
pub(super) fn catalog(doc: &Reading<'_, '_>, source: &Dict, left: &mut Leftovers) -> Result<Dict> {
    let mut out = Dict::new();
    for (key, value) in source {
        let text = key.as_str_lossy();
        if !KEPT.contains(&text.as_str()) {
            if ATTACHMENTS.contains(&text.as_str()) {
                left.attachments = true;
            } else if text == "AA" {
                left.scripts = true;
            } else {
                left.entries.push(format!("/{text}"));
            }
            continue;
        }
        match text.as_str() {
            "Names" => {
                let Some(Object::Dict(names)) = read(doc, value)? else {
                    continue;
                };
                let mut kept = Dict::new();
                for (sub, tree) in &names {
                    match sub.as_str_lossy().as_str() {
                        "Dests" => {
                            kept.insert(sub.clone(), tree.clone());
                        }
                        // A tree with no name in it is nothing left out.
                        "EmbeddedFiles" => left.attachments |= holds_names(doc, tree)?,
                        "JavaScript" => left.scripts |= holds_names(doc, tree)?,
                        other => left.entries.push(format!("/Names/{other}")),
                    }
                }
                if !kept.is_empty() {
                    out.insert(key.clone(), Object::Dict(kept));
                }
            }
            "OpenAction" => match read(doc, value)?.unwrap_or(Object::Null) {
                // A destination (12.3.2): removed later if its page is
                // left out.
                Object::Array(_) => {
                    out.insert(key.clone(), value.clone());
                }
                // An action that goes to one (12.6.4.2): written again
                // with its destination alone, without the actions that
                // may follow it (`/Next`).
                Object::Dict(action) if is_named(&action, "S", "GoTo") => {
                    left.scripts |= action.contains_key(&name("Next"));
                    if let Some(target) = action.get(&name("D")) {
                        let mut jump = Dict::new();
                        jump.insert(name("S"), Object::Name(name("GoTo")));
                        jump.insert(name("D"), target.clone());
                        out.insert(key.clone(), Object::Dict(jump));
                    }
                }
                // Any other action; what is no action at all is nothing.
                Object::Dict(_) => left.scripts = true,
                _ => {}
            },
            _ => {
                out.insert(key.clone(), value.clone());
            }
        }
    }
    Ok(out)
}

/// Whether the name tree `tree` of `doc` has a leaf or a node below it.
fn holds_names(doc: &Reading<'_, '_>, tree: &Object) -> Result<bool> {
    let Some(Object::Dict(node)) = read(doc, tree)? else {
        return Ok(false);
    };
    for key in ["Names", "Kids"] {
        if let Some(list) = node.get(&name(key)) {
            if matches!(read(doc, list)?, Some(Object::Array(items)) if !items.is_empty()) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// What `value` is in `doc`, read as the copy reads the objects: one that
/// cannot be read is as good as absent, and only a limit stops the copy.
fn read(doc: &Reading<'_, '_>, value: &Object) -> Result<Option<Object>> {
    match doc.resolve(value) {
        Err(e @ Error::LimitExceeded { .. }) => Err(e),
        found => Ok(found.ok()),
    }
}

fn is_named(dict: &Dict, key: &str, value: &str) -> bool {
    matches!(dict.get(&name(key)), Some(Object::Name(n)) if n.0 == value.as_bytes())
}

type Out = BTreeMap<u32, Object>;

/// The output of a partial copy, as the builder made it.
pub(super) struct Copied<'a> {
    pub catalog: u32,
    /// The one `/Pages` node.
    pub page_tree: u32,
    /// The kept pages.
    pub pages: &'a [u32],
    /// Where each comes from, as [`Leftovers::unread`] says it, and `None`
    /// for one whose source is kept whole.
    pub origins: &'a [Option<(usize, usize)>],
    /// For the contents to read.
    pub limits: DecodeLimits,
}

/// Memory a node of a tree takes while the tree is read.
const NODE_SIZE: usize = 64;

/// Remove from `out` what held only to the pages left out. To call once
/// everything is copied, before the destinations to the pages left out are
/// cleaned and before the sweep, which drops what nothing refers to any
/// more.
pub(super) fn prune(
    out: &mut Out,
    copied: &Copied<'_>,
    budget: &mut Budget,
    left: &mut Leftovers,
) -> Result<()> {
    // First, so that what only a shared list of resources named is not
    // taken for something a kept page draws with.
    let reduced = resources::reduce(out, copied.catalog, copied.pages, copied.limits, budget)?;
    left.resources = reduced.gone;
    let origin = |page: &usize| copied.origins.get(*page).copied().flatten();
    left.unread = reduced.whole.iter().filter_map(origin).collect();
    left.unread.sort_unstable();
    left.unread.dedup();
    let pages: HashSet<u32> = copied.pages.iter().copied().collect();
    let (annotations, anchors) = annotations(out, &pages);
    // What no tree may take for one of its nodes: the kept pages, what
    // they draw with, and what holds them.
    let mut spared = drawn(out, &pages, budget)?;
    spared.insert(copied.catalog);
    spared.insert(copied.page_tree);
    let mut dead = HashSet::new();
    let fields = Fields {
        catalog: copied.catalog,
        spared: &spared,
        annotations: &annotations,
        anchors: &anchors,
    }
    .prune(out, budget, &mut dead, left)?;
    spared.extend(fields);
    spared.extend(annotations.iter().copied());
    let elements = prune_structure(
        out,
        copied.catalog,
        &spared,
        &pages,
        &annotations,
        budget,
        &mut dead,
        left,
    )?;
    spared.extend(elements.iter().copied());
    let names = prune_destinations(out, copied.catalog, &pages, budget)?;
    let target = Target {
        pages: &pages,
        names: &names,
    };
    let opening_leads = dict_of(out, copied.catalog)
        .and_then(|catalog| catalog.get(&name("OpenAction")))
        .is_none_or(|opening| target.leads(out, opening) || target.action_leads(out, opening));
    if !opening_leads {
        if let Some(catalog) = dict_mut(out, copied.catalog) {
            catalog.remove(&name("OpenAction"));
        }
    }
    prune_outline(
        out,
        copied.catalog,
        &spared,
        &target,
        &elements,
        budget,
        &mut dead,
        left,
    )?;
    for object in out.values_mut() {
        unname(object, &names);
    }
    if !dead.is_empty() {
        // Whatever else referred to what went (an action on a field, a
        // back reference) refers to nothing, so that the sweep drops it.
        for object in out.values_mut() {
            forget(object, &dead);
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Reading the output
// ---------------------------------------------------------------------------

fn dict_of(out: &Out, num: u32) -> Option<&Dict> {
    match out.get(&num) {
        Some(Object::Dict(dict) | Object::Stream { dict, .. }) => Some(dict),
        _ => None,
    }
}

fn dict_mut(out: &mut Out, num: u32) -> Option<&mut Dict> {
    match out.get_mut(&num) {
        Some(Object::Dict(dict) | Object::Stream { dict, .. }) => Some(dict),
        _ => None,
    }
}

/// Whether object `num` can be a node of a tree: a dictionary, and none
/// of `spared`.
fn is_node(out: &Out, num: u32, spared: &HashSet<u32>) -> bool {
    matches!(out.get(&num), Some(Object::Dict(_))) && !spared.contains(&num)
}

/// The object behind `object`, one reference deep.
fn deref<'o>(out: &'o Out, object: &'o Object) -> Option<&'o Object> {
    match object {
        Object::Reference(r) => out.get(&r.num),
        other => Some(other),
    }
}

/// The dictionary at `key` of object `holder`, written there or an object
/// of its own.
fn entry_dict<'o>(out: &'o Out, holder: u32, key: &str) -> Option<&'o Dict> {
    match deref(out, dict_of(out, holder)?.get(&name(key))?)? {
        Object::Dict(dict) => Some(dict),
        _ => None,
    }
}

fn entry_dict_mut<'o>(out: &'o mut Out, holder: u32, key: &str) -> Option<&'o mut Dict> {
    let found = match entry_num(dict_of(out, holder)?, key) {
        Some(num) => out.get_mut(&num),
        None => dict_mut(out, holder)?.get_mut(&name(key)),
    };
    match found {
        Some(Object::Dict(dict)) => Some(dict),
        _ => None,
    }
}

fn reference(num: u32) -> Object {
    Object::Reference(ObjRef { num, gen: 0 })
}

fn entry_num(dict: &Dict, key: &str) -> Option<u32> {
    match dict.get(&name(key)) {
        Some(Object::Reference(r)) => Some(r.num),
        _ => None,
    }
}

/// A number no object of `out` has.
fn fresh(out: &Out) -> Option<u32> {
    out.keys().next_back().copied().unwrap_or(0).checked_add(1)
}

/// Make the dictionary at `key` of object `holder` an object of its own if
/// it is written in place, and give its number: the trees name objects.
fn own_object(out: &mut Out, holder: u32, key: &str) -> Option<u32> {
    let key = name(key);
    match dict_of(out, holder)?.get(&key)? {
        Object::Reference(r) => {
            let num = r.num;
            matches!(out.get(&num), Some(Object::Dict(_))).then_some(num)
        }
        Object::Dict(_) => {
            let num = fresh(out)?;
            let slot = dict_mut(out, holder)?.get_mut(&key)?;
            let direct = std::mem::replace(slot, reference(num));
            out.insert(num, direct);
            Some(num)
        }
        _ => None,
    }
}

/// Which node reads each array that is an object of its own.
type Arrays = HashMap<u32, u32>;

/// Where the array at `key` of object `holder` is: in the object itself,
/// or in an object of its own that `holder` is the first to read.
enum Place {
    Here,
    There(u32),
}

fn place(out: &Out, holder: u32, key: &str, arrays: &mut Arrays) -> Option<Place> {
    match dict_of(out, holder)?.get(&name(key))? {
        Object::Array(_) => Some(Place::Here),
        Object::Reference(r) if matches!(out.get(&r.num), Some(Object::Array(_))) => {
            match arrays.entry(r.num) {
                Entry::Vacant(slot) => {
                    slot.insert(holder);
                }
                Entry::Occupied(reader) if *reader.get() != holder => return None,
                Entry::Occupied(_) => {}
            }
            Some(Place::There(r.num))
        }
        _ => None,
    }
}

/// The items of the array at `key` of object `holder`; none when another
/// node read that array first.
fn items<'o>(out: &'o Out, holder: u32, key: &str, arrays: &mut Arrays) -> &'o [Object] {
    let found = match place(out, holder, key, arrays) {
        Some(Place::Here) => dict_of(out, holder).and_then(|dict| dict.get(&name(key))),
        Some(Place::There(num)) => out.get(&num),
        None => None,
    };
    match found {
        Some(Object::Array(items)) => items,
        _ => &[],
    }
}

/// The objects the array at `key` of object `holder` names, after making
/// an object of each dictionary written in place there that `lift`
/// accepts.
fn listed(
    out: &mut Out,
    holder: u32,
    key: &str,
    arrays: &mut Arrays,
    lift: impl Fn(&Dict) -> bool,
) -> Vec<u32> {
    let Some(place) = place(out, holder, key, arrays) else {
        return Vec::new();
    };
    fn slot<'o>(
        out: &'o mut Out,
        place: &Place,
        holder: u32,
        key: &str,
    ) -> Option<&'o mut Vec<Object>> {
        let found = match place {
            Place::Here => dict_mut(out, holder)?.get_mut(&name(key)),
            Place::There(num) => out.get_mut(num),
        };
        match found {
            Some(Object::Array(items)) => Some(items),
            _ => None,
        }
    }
    let Some(mut items) = slot(out, &place, holder, key).map(std::mem::take) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for item in &mut items {
        match item {
            Object::Reference(r) => found.push(r.num),
            Object::Dict(dict) if lift(dict) => {
                let Some(num) = fresh(out) else {
                    continue;
                };
                out.insert(num, Object::Dict(std::mem::take(dict)));
                *item = reference(num);
                found.push(num);
            }
            _ => {}
        }
    }
    if let Some(back) = slot(out, &place, holder, key) {
        *back = items;
    }
    found
}

/// The annotations of the kept pages, and the fields they name as their
/// `/Parent` (12.7.4.1): an annotation written in place in `/Annots` has no
/// number, but still has a field.
fn annotations(out: &Out, pages: &HashSet<u32>) -> (HashSet<u32>, BTreeSet<u32>) {
    let mut annotations = HashSet::new();
    let mut anchors = BTreeSet::new();
    let mut arrays = Arrays::new();
    for page in pages {
        for item in items(out, *page, "Annots", &mut arrays) {
            let dict = match item {
                Object::Reference(r) => {
                    annotations.insert(r.num);
                    dict_of(out, r.num)
                }
                Object::Dict(dict) => Some(dict),
                _ => None,
            };
            anchors.extend(dict.and_then(|dict| entry_num(dict, "Parent")));
        }
    }
    (annotations, anchors)
}

/// The entries of a page that lead to what it is drawn with. The others
/// (annotations, parent, actions, private data) may name what a tree of
/// the document must be free to remove.
fn is_drawn_with(key: &Name) -> bool {
    matches!(
        key.0.as_slice(),
        b"Contents" | b"Resources" | b"Group" | b"Thumb"
    )
}

/// The numbers `object` names, as deep as it is written in place.
fn named(object: &Object, into: &mut Vec<u32>) {
    match object {
        Object::Reference(r) => into.push(r.num),
        Object::Array(items) => items.iter().for_each(|item| named(item, into)),
        Object::Dict(dict) | Object::Stream { dict, .. } => {
            dict.values().for_each(|value| named(value, into));
        }
        _ => {}
    }
}

/// The kept pages and every object they are drawn with: contents,
/// resources, fonts, images. No tree of the document holds any of them.
/// What a page names otherwise (its actions, its private data) is not
/// followed: a field of another page that an action names must go.
fn drawn(out: &Out, pages: &HashSet<u32>, budget: &mut Budget) -> Result<HashSet<u32>> {
    let mut found = pages.clone();
    let mut stack = Vec::new();
    for page in pages {
        for (key, value) in dict_of(out, *page).into_iter().flatten() {
            if is_drawn_with(key) {
                named(value, &mut stack);
            }
        }
    }
    while let Some(num) = stack.pop() {
        if !found.insert(num) {
            continue;
        }
        budget.spend(NODE_SIZE)?;
        if let Some(object) = out.get(&num) {
            named(object, &mut stack);
        }
    }
    Ok(found)
}

/// A tree read from its roots.
struct Tree {
    /// Every node, each before the nodes below it.
    order: Vec<u32>,
    /// The nodes below each node that has some.
    kids: HashMap<u32, Vec<u32>>,
}

/// Read the trees under `roots`, one after the other. `children` gives
/// the objects a node names as its children, knowing which already have a
/// parent; each becomes the child of the first node that names it.
fn grow(
    out: &mut Out,
    roots: Vec<u32>,
    budget: &mut Budget,
    mut children: impl FnMut(&mut Out, u32, &HashSet<u32>) -> Vec<u32>,
) -> Result<Tree> {
    let mut claimed = HashSet::new();
    let mut tree = Tree {
        order: Vec::new(),
        kids: HashMap::new(),
    };
    // One root after the other: a root that an earlier one reaches is a
    // node of that one.
    for root in roots {
        if !claimed.insert(root) {
            continue;
        }
        let mut stack = vec![root];
        while let Some(num) = stack.pop() {
            budget.spend(NODE_SIZE)?;
            tree.order.push(num);
            let kids: Vec<u32> = children(out, num, &claimed)
                .into_iter()
                .filter(|kid| claimed.insert(*kid))
                .collect();
            if !kids.is_empty() {
                stack.extend(kids.iter().rev());
                tree.kids.insert(num, kids);
            }
        }
    }
    Ok(tree)
}

impl Tree {
    /// The nodes that hold to a kept page: by themselves, as `own` says,
    /// or by a node below.
    fn alive(&self, own: impl Fn(u32) -> bool) -> HashSet<u32> {
        let mut alive = HashSet::new();
        for num in self.order.iter().rev() {
            let below = self
                .kids
                .get(num)
                .is_some_and(|kids| kids.iter().any(|kid| alive.contains(kid)));
            if below || own(*num) {
                alive.insert(*num);
            }
        }
        alive
    }
}

/// `object` with every reference to an object of `dead` made `null`.
fn forget(object: &mut Object, dead: &HashSet<u32>) {
    match object {
        Object::Reference(r) if dead.contains(&r.num) => *object = Object::Null,
        Object::Array(items) => items.iter_mut().for_each(|item| forget(item, dead)),
        Object::Dict(dict) | Object::Stream { dict, .. } => {
            dict.values_mut().for_each(|value| forget(value, dead));
        }
        _ => {}
    }
}

/// Every pair of the name or number tree whose top is `top` (7.9.6,
/// 7.9.7), `leaf` being `Names` or `Nums`. A node or an array reached
/// twice is read once.
fn pairs(
    out: &Out,
    top: &Object,
    leaf: &str,
    budget: &mut Budget,
) -> Result<Vec<(Object, Object)>> {
    let mut found = Vec::new();
    let mut seen = HashSet::new();
    let mut stack: Vec<&Object> = vec![top];
    while let Some(node) = stack.pop() {
        budget.spend(NODE_SIZE)?;
        let dict = match node {
            Object::Reference(r) if seen.insert(r.num) => match out.get(&r.num) {
                Some(Object::Dict(dict)) => dict,
                _ => continue,
            },
            Object::Dict(dict) => dict,
            _ => continue,
        };
        let mut array = |key: &str| -> &[Object] {
            match dict.get(&name(key)) {
                Some(Object::Array(items)) => items,
                Some(Object::Reference(r)) if seen.insert(r.num) => match out.get(&r.num) {
                    Some(Object::Array(items)) => items,
                    _ => &[],
                },
                _ => &[],
            }
        };
        stack.extend(array("Kids").iter().rev());
        for pair in array(leaf).chunks(2) {
            if let [key, value] = pair {
                budget.spend(key.footprint().saturating_add(value.footprint()))?;
                found.push((key.clone(), value.clone()));
            }
        }
    }
    Ok(found)
}

// ---------------------------------------------------------------------------
// Form fields
// ---------------------------------------------------------------------------

/// The entries of `/AcroForm` a partial copy writes (12.7.3, table 224).
const FORM: [&str; 7] = [
    "Fields",
    "NeedAppearances",
    "SigFlags",
    "CO",
    "DR",
    "DA",
    "Q",
];

struct Fields<'a> {
    catalog: u32,
    spared: &'a HashSet<u32>,
    annotations: &'a HashSet<u32>,
    anchors: &'a BTreeSet<u32>,
}

impl Fields<'_> {
    /// The fields above the annotations of the kept pages, by `/Parent`:
    /// all of them, and the topmost of each line.
    fn above(&self, out: &Out) -> (HashSet<u32>, Vec<u32>) {
        let mut climbed = HashSet::new();
        let mut tops = Vec::new();
        for anchor in self.anchors {
            let mut line = HashSet::new();
            let mut at = *anchor;
            while is_node(out, at, self.spared) {
                if !climbed.insert(at) {
                    // Met on another line, which has its top; or on this
                    // one, which loops: any of its fields is a top.
                    if line.contains(&at) {
                        tops.push(at);
                    }
                    break;
                }
                line.insert(at);
                let parent = dict_of(out, at).and_then(|dict| entry_num(dict, "Parent"));
                match parent {
                    Some(parent) if is_node(out, parent, self.spared) => at = parent,
                    _ => {
                        tops.push(at);
                        break;
                    }
                }
            }
        }
        (climbed, tops)
    }

    /// Keep of `/AcroForm` the fields with a widget on a kept page
    /// (12.7.4.1): a field is its own widget, or has widgets and fields
    /// under `/Kids`, and a widget names its field as its `/Parent`. A
    /// field is looked for from `/Fields` and from the widgets of the kept
    /// pages, for the forms that list only a part of their fields. Returns
    /// the fields that stay.
    fn prune(
        &self,
        out: &mut Out,
        budget: &mut Budget,
        dead: &mut HashSet<u32>,
        left: &mut Leftovers,
    ) -> Result<HashSet<u32>> {
        let form =
            own_object(out, self.catalog, "AcroForm").filter(|form| !self.spared.contains(form));
        let mut arrays = Arrays::new();
        let mut roots = Vec::new();
        if let Some(form) = form {
            // A widget of a page left out that was its own field is `null`
            // by now.
            left.fields += items(out, form, "Fields", &mut arrays)
                .iter()
                .filter(|item| matches!(item, Object::Null))
                .count();
            roots = listed(out, form, "Fields", &mut arrays, |_| true);
        }
        let (above, tops) = self.above(out);
        roots.extend(tops);
        roots.retain(|root| is_node(out, *root, self.spared));
        let spared = self.spared;
        let tree = grow(out, roots, budget, |out, num, _| {
            let mut kids = listed(out, num, "Kids", &mut arrays, |_| true);
            kids.retain(|kid| is_node(out, *kid, spared));
            kids
        })?;
        let alive = tree.alive(|num| self.annotations.contains(&num) || above.contains(&num));
        let alive_of = |list: &[Object]| -> Vec<Object> {
            list.iter()
                .filter(|item| matches!(item, Object::Reference(r) if alive.contains(&r.num)))
                .cloned()
                .collect()
        };
        for num in &tree.order {
            if !alive.contains(num) {
                // A name of its own makes it a field, not a mere widget.
                if dict_of(out, *num).is_some_and(|dict| dict.contains_key(&name("T"))) {
                    left.fields += 1;
                }
                dead.insert(*num);
                continue;
            }
            if !dict_of(out, *num).is_some_and(|dict| dict.contains_key(&name("Kids"))) {
                continue;
            }
            let kids = alive_of(items(out, *num, "Kids", &mut arrays));
            if let Some(dict) = dict_mut(out, *num) {
                if kids.is_empty() {
                    dict.remove(&name("Kids"));
                } else {
                    dict.insert(name("Kids"), Object::Array(kids));
                }
            }
        }
        let Some(form) = form else {
            return Ok(alive);
        };
        if alive.is_empty() {
            if let Some(catalog) = dict_mut(out, self.catalog) {
                catalog.remove(&name("AcroForm"));
            }
            if dict_of(out, form).is_some_and(|dict| dict.contains_key(&name("XFA"))) {
                left.entries.push("/AcroForm/XFA".into());
            }
            return Ok(alive);
        }
        let fields = alive_of(items(out, form, "Fields", &mut arrays));
        let order = alive_of(items(out, form, "CO", &mut arrays));
        if let Some(dict) = dict_mut(out, form) {
            dict.retain(|key, _| {
                let text = key.as_str_lossy();
                let kept = FORM.contains(&text.as_str());
                if !kept {
                    left.entries.push(format!("/AcroForm/{text}"));
                }
                kept
            });
            dict.insert(name("Fields"), Object::Array(fields));
            if order.is_empty() {
                dict.remove(&name("CO"));
            } else {
                dict.insert(name("CO"), Object::Array(order));
            }
        }
        Ok(alive)
    }
}

// ---------------------------------------------------------------------------
// Logical structure
// ---------------------------------------------------------------------------

/// The entries of `/StructTreeRoot` a partial copy writes (14.7.2, table
/// 354).
const STRUCTURE: [&str; 8] = [
    "Type",
    "K",
    "IDTree",
    "ParentTree",
    "ParentTreeNextKey",
    "RoleMap",
    "ClassMap",
    "Namespaces",
];

/// Where the content of a structure element is, as its `/Pg` says.
#[derive(Clone, Copy, PartialEq)]
enum Side {
    /// On a kept page.
    Kept,
    /// On a page left out: `/Pg` is there and names no kept page.
    Left,
    /// Not said.
    Unsaid,
}

/// What an entry of the `/K` of a structure element is (14.7.5).
enum Kid {
    /// Another structure element.
    Element(u32),
    /// A content item: marked content, or an object of a page; whether it
    /// is on a kept page.
    Content(bool),
    /// Nothing the standard names.
    Other,
}

/// A marked-content reference (table 357), with or without its `/Type`.
fn is_content_reference(dict: &Dict) -> bool {
    is_named(dict, "Type", "MCR") || dict.contains_key(&name("MCID"))
}

/// An object reference (table 358), with or without its `/Type`.
fn is_object_reference(dict: &Dict) -> bool {
    is_named(dict, "Type", "OBJR") || dict.contains_key(&name("Obj"))
}

fn is_element(dict: &Dict) -> bool {
    !is_content_reference(dict) && !is_object_reference(dict)
}

/// Reads the structure elements.
struct Structure<'a> {
    spared: &'a HashSet<u32>,
    pages: &'a HashSet<u32>,
    annotations: &'a HashSet<u32>,
}

impl Structure<'_> {
    fn side(&self, dict: &Dict) -> Side {
        match dict.get(&name("Pg")) {
            Some(Object::Reference(r)) if self.pages.contains(&r.num) => Side::Kept,
            Some(_) => Side::Left,
            None => Side::Unsaid,
        }
    }

    /// The entries of the `/K` of element `num`: one object, or an array.
    fn entries<'o>(&self, out: &'o Out, num: u32, arrays: &mut Arrays) -> &'o [Object] {
        let Some(entry) = dict_of(out, num).and_then(|dict| dict.get(&name("K"))) else {
            return &[];
        };
        match deref(out, entry) {
            Some(Object::Array(_)) => items(out, num, "K", arrays),
            _ => std::slice::from_ref(entry),
        }
    }

    /// What `kid` is, an entry of the `/K` of an element whose content is
    /// on `side`. Marked content named by its number alone is on the page
    /// of the element; a reference dictionary may name its own page, which
    /// then wins (tables 357 and 358).
    fn kid(&self, out: &Out, side: Side, kid: &Object) -> Kid {
        let dict = match kid {
            Object::Integer(_) => return Kid::Content(side == Side::Kept),
            Object::Dict(dict) => dict,
            Object::Reference(r) => match out.get(&r.num) {
                Some(Object::Integer(_)) => return Kid::Content(side == Side::Kept),
                Some(Object::Dict(dict)) if is_element(dict) => {
                    return if is_node(out, r.num, self.spared) {
                        Kid::Element(r.num)
                    } else {
                        Kid::Other
                    };
                }
                Some(Object::Dict(dict)) => dict,
                _ => return Kid::Other,
            },
            _ => return Kid::Other,
        };
        let own = match self.side(dict) {
            Side::Unsaid => side,
            own => own,
        };
        if is_content_reference(dict) {
            return Kid::Content(own == Side::Kept);
        }
        if is_object_reference(dict) {
            return Kid::Content(match dict.get(&name("Obj")) {
                // An annotation is on the page that lists it.
                Some(Object::Reference(r)) if self.annotations.contains(&r.num) => true,
                Some(Object::Reference(_)) => own == Side::Kept,
                _ => false,
            });
        }
        Kid::Other
    }
}

/// Keep of `/StructTreeRoot` the elements with content on a kept page, and
/// their ancestors; an element with no content at all stays when its `/Pg`
/// is a kept page (an empty cell of a table). An element that does not say
/// its page is on the page of the element above. Returns the elements that
/// stay.
#[allow(clippy::too_many_arguments)]
fn prune_structure(
    out: &mut Out,
    catalog: u32,
    spared: &HashSet<u32>,
    pages: &HashSet<u32>,
    annotations: &HashSet<u32>,
    budget: &mut Budget,
    dead: &mut HashSet<u32>,
    left: &mut Leftovers,
) -> Result<HashSet<u32>> {
    let Some(root) = own_object(out, catalog, "StructTreeRoot") else {
        return Ok(HashSet::new());
    };
    if spared.contains(&root) {
        return Ok(HashSet::new());
    }
    let reader = Structure {
        spared,
        pages,
        annotations,
    };
    let mut arrays = Arrays::new();
    let mut sides: HashMap<u32, Side> = HashMap::new();
    sides.insert(root, Side::Unsaid);
    let tree = grow(out, vec![root], budget, |out, num, _| {
        let side = match dict_of(out, num).map(|dict| reader.side(dict)) {
            Some(Side::Unsaid) | None => sides.get(&num).copied().unwrap_or(Side::Unsaid),
            Some(own) => own,
        };
        sides.insert(num, side);
        let single = match dict_of(out, num).and_then(|dict| dict.get(&name("K"))) {
            Some(Object::Dict(direct)) if is_element(direct) => own_object(out, num, "K"),
            Some(Object::Reference(r)) if !matches!(out.get(&r.num), Some(Object::Array(_))) => {
                Some(r.num)
            }
            _ => None,
        };
        let mut kids = match single {
            Some(kid) => vec![kid],
            None => listed(out, num, "K", &mut arrays, is_element),
        };
        kids.retain(|kid| is_node(out, *kid, spared) && dict_of(out, *kid).is_some_and(is_element));
        for kid in &kids {
            sides.entry(*kid).or_insert(side);
        }
        kids
    })?;
    let side_of = |num: u32| sides.get(&num).copied().unwrap_or(Side::Unsaid);
    let mut own = HashSet::new();
    // The elements that name no content.
    let mut empty = HashSet::new();
    for num in &tree.order {
        if *num == root {
            // The root holds no content of its own (table 354).
            continue;
        }
        let side = side_of(*num);
        let mut content = false;
        let mut kept = false;
        let mut elements = false;
        for kid in reader.entries(out, *num, &mut arrays) {
            match reader.kid(out, side, kid) {
                Kid::Content(on_kept_page) => {
                    content = true;
                    kept |= on_kept_page;
                }
                Kid::Element(_) => elements = true,
                Kid::Other => {}
            }
        }
        if kept || (!content && !elements && side == Side::Kept) {
            own.insert(*num);
        }
        if !content {
            empty.insert(*num);
        }
    }
    let mut alive = tree.alive(|num| own.contains(&num));
    // An element with no content anywhere below it, and no page said for
    // it, is on no page that can be told: it stays under an element that
    // stays (an empty cell keeps its place in its row), reduced to what it
    // is: neither its text nor its attributes.
    let mut hollow = HashSet::new();
    for num in tree.order.iter().rev() {
        let below = tree.kids.get(num).into_iter().flatten();
        if empty.contains(num) && below.into_iter().all(|kid| hollow.contains(kid)) {
            hollow.insert(*num);
        }
    }
    for num in &tree.order {
        if !alive.contains(num) {
            continue;
        }
        for kid in tree.kids.get(num).into_iter().flatten() {
            if !alive.contains(kid) && hollow.contains(kid) && side_of(*kid) == Side::Unsaid {
                alive.insert(*kid);
                if let Some(dict) = dict_mut(out, *kid) {
                    dict.retain(|key, _| HOLLOW.contains(&key.as_str_lossy().as_str()));
                }
            }
        }
    }
    for num in &tree.order {
        if !alive.contains(num) {
            if *num != root {
                left.structure += 1;
                dead.insert(*num);
            }
            continue;
        }
        let side = side_of(*num);
        let kids: Vec<Object> = reader
            .entries(out, *num, &mut arrays)
            .iter()
            .filter(|kid| match reader.kid(out, side, kid) {
                Kid::Element(kid) => alive.contains(&kid),
                Kid::Content(on_kept_page) => on_kept_page,
                Kid::Other => false,
            })
            .cloned()
            .collect();
        let Some(dict) = dict_mut(out, *num) else {
            continue;
        };
        if kids.is_empty() {
            dict.remove(&name("K"));
        } else {
            dict.insert(name("K"), Object::Array(kids));
        }
        // An element is under the element that lists it, or under nothing.
        if *num != root && !entry_num(dict, "P").is_some_and(|above| alive.contains(&above)) {
            dict.remove(&name("P"));
        }
    }
    if !alive.contains(&root) {
        // No element is left: no tree, and nothing says the document is
        // tagged.
        if let Some(catalog) = dict_mut(out, catalog) {
            catalog.remove(&name("StructTreeRoot"));
            catalog.remove(&name("MarkInfo"));
        }
        return Ok(alive);
    }
    let parents = parent_tree(out, root, &alive, budget)?;
    let identifiers = identifier_tree(out, root, &alive, budget)?;
    if let Some(dict) = dict_mut(out, root) {
        dict.retain(|key, _| {
            let text = key.as_str_lossy();
            let kept = STRUCTURE.contains(&text.as_str());
            if !kept && text == "AF" {
                left.attachments = true;
            } else if !kept {
                left.entries.push(format!("/StructTreeRoot/{text}"));
            }
            kept
        });
        for (key, leaf, tree) in [
            ("ParentTree", "Nums", parents),
            ("IDTree", "Names", identifiers),
        ] {
            match tree {
                Some(pairs) if !pairs.is_empty() => {
                    let mut node = Dict::new();
                    node.insert(name(leaf), Object::Array(pairs));
                    dict.insert(name(key), Object::Dict(node));
                }
                Some(_) => {
                    dict.remove(&name(key));
                }
                None => {}
            }
        }
    }
    Ok(alive)
}

/// The `/ParentTree` of the structure root `root` (14.7.5.4) as one leaf:
/// for each page or object, the elements that stay, a `null` in the place
/// of one that went (the places are indexed by the marked content).
/// `None` when the root has no such tree.
fn parent_tree(
    out: &mut Out,
    root: u32,
    alive: &HashSet<u32>,
    budget: &mut Budget,
) -> Result<Option<Vec<Object>>> {
    let Some(top) = dict_of(out, root).and_then(|dict| dict.get(&name("ParentTree"))) else {
        return Ok(None);
    };
    let found = pairs(out, top, "Nums", budget)?;
    // Keep the elements of `list` that stay; whether any does.
    let keep = |list: &mut Vec<Object>| -> bool {
        let mut any = false;
        for item in list.iter_mut() {
            if matches!(item, Object::Reference(r) if alive.contains(&r.num)) {
                any = true;
            } else {
                *item = Object::Null;
            }
        }
        any
    };
    let mut lists: HashMap<u32, bool> = HashMap::new();
    let mut numbers: BTreeMap<i64, Object> = BTreeMap::new();
    for (key, mut value) in found {
        let Object::Integer(key) = key else {
            continue;
        };
        if numbers.contains_key(&key) {
            continue;
        }
        let stays = match &mut value {
            Object::Reference(r) if alive.contains(&r.num) => true,
            Object::Reference(r) => match lists.get(&r.num) {
                Some(any) => *any,
                None => {
                    let any = match out.get_mut(&r.num) {
                        Some(Object::Array(list)) => keep(list),
                        _ => false,
                    };
                    lists.insert(r.num, any);
                    any
                }
            },
            Object::Array(list) => keep(list),
            _ => false,
        };
        if stays {
            numbers.insert(key, value);
        }
    }
    Ok(Some(
        numbers
            .into_iter()
            .flat_map(|(key, value)| [Object::Integer(key), value])
            .collect(),
    ))
}

/// The `/IDTree` of the structure root `root` (table 354) as one leaf: the
/// identifiers of the elements that stay. `None` when the root has no such
/// tree.
fn identifier_tree(
    out: &Out,
    root: u32,
    alive: &HashSet<u32>,
    budget: &mut Budget,
) -> Result<Option<Vec<Object>>> {
    let Some(top) = dict_of(out, root).and_then(|dict| dict.get(&name("IDTree"))) else {
        return Ok(None);
    };
    let mut identifiers: BTreeMap<Vec<u8>, Object> = BTreeMap::new();
    for (key, value) in pairs(out, top, "Names", budget)? {
        if let (Object::String(key), Object::Reference(r)) = (key, &value) {
            if alive.contains(&r.num) {
                identifiers.entry(key).or_insert(value);
            }
        }
    }
    Ok(Some(
        identifiers
            .into_iter()
            .flat_map(|(key, value)| [Object::String(key), value])
            .collect(),
    ))
}

// ---------------------------------------------------------------------------
// Destinations
// ---------------------------------------------------------------------------

/// Tells where a destination leads.
struct Target<'a> {
    pages: &'a HashSet<u32>,
    /// The names of the destinations that lead to a kept page.
    names: &'a HashSet<Vec<u8>>,
}

/// Whether the explicit destination `value` (12.3.2.2), or the dictionary
/// that holds one under `/D` (12.3.2.4), names a kept page.
fn names_kept_page(out: &Out, pages: &HashSet<u32>, value: &Object) -> bool {
    let array = match deref(out, value) {
        Some(Object::Dict(dict)) => dict.get(&name("D")).and_then(|d| deref(out, d)),
        other => other,
    };
    match array {
        Some(Object::Array(items)) => {
            matches!(items.first(), Some(Object::Reference(r)) if pages.contains(&r.num))
        }
        _ => false,
    }
}

impl Target<'_> {
    /// Whether the destination `value`, explicit or by name, leads to a
    /// kept page.
    fn leads(&self, out: &Out, value: &Object) -> bool {
        match deref(out, value) {
            Some(Object::String(key)) => self.names.contains(key),
            Some(Object::Name(key)) => self.names.contains(&key.0),
            Some(Object::Array(_)) => names_kept_page(out, self.pages, value),
            _ => false,
        }
    }

    /// Whether the action `value` leads somewhere: to a kept page for a
    /// jump in the document (12.6.4.2), always for any other action.
    fn action_leads(&self, out: &Out, value: &Object) -> bool {
        match deref(out, value) {
            Some(Object::Dict(action)) if is_named(action, "S", "GoTo") => action
                .get(&name("D"))
                .is_some_and(|target| self.leads(out, target)),
            Some(Object::Dict(_)) => true,
            _ => false,
        }
    }
}

/// Keep of the named destinations (12.3.2.4) those that lead to a kept
/// page: the `/Names /Dests` tree is written again as one leaf, without
/// the names that went, its `/Limits` included, and the old `/Dests`
/// dictionary loses its entries that went. Returns the names that stay.
fn prune_destinations(
    out: &mut Out,
    catalog: u32,
    pages: &HashSet<u32>,
    budget: &mut Budget,
) -> Result<HashSet<Vec<u8>>> {
    let mut names = HashSet::new();
    if let Some(old) = entry_dict(out, catalog, "Dests") {
        names.extend(
            old.iter()
                .filter(|(_, value)| names_kept_page(out, pages, value))
                .map(|(key, _)| key.0.clone()),
        );
    }
    if let Some(old) = entry_dict_mut(out, catalog, "Dests") {
        old.retain(|key, _| names.contains(&key.0));
    }
    let Some(top) = entry_dict(out, catalog, "Names").and_then(|dict| dict.get(&name("Dests")))
    else {
        return Ok(names);
    };
    let mut kept: BTreeMap<Vec<u8>, Object> = BTreeMap::new();
    for (key, value) in pairs(out, top, "Names", budget)? {
        if let Object::String(key) = key {
            if names_kept_page(out, pages, &value) {
                kept.entry(key).or_insert(value);
            }
        }
    }
    names.extend(kept.keys().cloned());
    let empty = kept.is_empty();
    let leaf: Vec<Object> = kept
        .into_iter()
        .flat_map(|(key, value)| [Object::String(key), value])
        .collect();
    let mut none_left = false;
    if let Some(dict) = entry_dict_mut(out, catalog, "Names") {
        if empty {
            dict.remove(&name("Dests"));
        } else {
            let mut node = Dict::new();
            node.insert(name("Names"), Object::Array(leaf));
            dict.insert(name("Dests"), Object::Dict(node));
        }
        none_left = dict.is_empty();
    }
    if none_left {
        if let Some(dict) = dict_mut(out, catalog) {
            dict.remove(&name("Names"));
        }
    }
    Ok(names)
}

/// Whether `value` is a destination by a name that leads nowhere.
fn is_lost_name(value: &Object, names: &HashSet<Vec<u8>>) -> bool {
    match value {
        Object::String(key) => !names.contains(key),
        Object::Name(key) => !names.contains(&key.0),
        _ => false,
    }
}

/// `object` without its destinations by a name that is not in `names`:
/// the `/Dest` of a link or of a bookmark, the `/D` of a jump in the
/// document (12.3.2.4, 12.6.4.2). The name of a destination is often the
/// title of a section. What is left with no destination is cleaned with
/// the destinations to the pages left out.
fn unname(object: &mut Object, names: &HashSet<Vec<u8>>) {
    match object {
        Object::Array(items) => items.iter_mut().for_each(|item| unname(item, names)),
        Object::Dict(dict) | Object::Stream { dict, .. } => {
            if dict
                .get(&name("Dest"))
                .is_some_and(|dest| is_lost_name(dest, names))
            {
                dict.remove(&name("Dest"));
            }
            if is_named(dict, "S", "GoTo")
                && dict
                    .get(&name("D"))
                    .is_some_and(|dest| is_lost_name(dest, names))
            {
                dict.remove(&name("D"));
            }
            dict.values_mut().for_each(|value| unname(value, names));
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// Outline
// ---------------------------------------------------------------------------

/// Leave to the action of the outline item `num` what a bookmark is for:
/// no script (`/JS`, 12.6.4.17 and 12.6.4.14), and nothing after it
/// (`/Next`, 12.6.2). An outline is on no page: its scripts are the
/// document's. The action may be an object that a link of a kept page
/// uses too: the item gets its own, and the object is left as it is.
/// Returns whether something went.
fn disarm(out: &mut Out, num: u32, nodes: &HashSet<u32>, budget: &mut Budget) -> Result<bool> {
    // What is no action (another item of the outline, an object that says
    // no kind of action) is not copied into the item: it may be on its
    // way out, and the reference to it goes with it.
    let item = dict_of(out, num);
    if item
        .and_then(|item| entry_num(item, "A"))
        .is_some_and(|action| nodes.contains(&action))
    {
        return Ok(false);
    }
    let Some(action) = entry_dict(out, num, "A") else {
        return Ok(false);
    };
    if !matches!(action.get(&name("S")), Some(Object::Name(_))) {
        return Ok(false);
    }
    let script = is_named(action, "S", "JavaScript");
    if !script && !action.contains_key(&name("Next")) && !action.contains_key(&name("JS")) {
        return Ok(false);
    }
    let mut own = Dict::new();
    if !script {
        for (key, value) in action {
            if key.0 != b"Next" && key.0 != b"JS" {
                budget.spend_pair(&key.0, value)?;
                own.insert(key.clone(), value.clone());
            }
        }
    }
    if let Some(item) = dict_mut(out, num) {
        if script {
            item.remove(&name("A"));
            // It led to its script alone: it goes unless it holds items.
            item.insert(name("Dest"), Object::Null);
        } else {
            item.insert(name("A"), Object::Dict(own));
        }
    }
    Ok(true)
}

/// The items under the outline node `num`, in order: `/First`, then each
/// `/Next` (12.3.3), up to one that is already under a node.
fn chain(out: &Out, num: u32, spared: &HashSet<u32>, claimed: &HashSet<u32>) -> Vec<u32> {
    let mut found = Vec::new();
    let mut seen = HashSet::new();
    let mut next = dict_of(out, num).and_then(|dict| entry_num(dict, "First"));
    while let Some(item) = next {
        if claimed.contains(&item) || !is_node(out, item, spared) || !seen.insert(item) {
            break;
        }
        found.push(item);
        next = dict_of(out, item).and_then(|dict| entry_num(dict, "Next"));
    }
    found
}

/// Keep of the outline the items that still lead somewhere, those that
/// never did nor held any item, and their ancestors; link again those that
/// stay, and count them again.
#[allow(clippy::too_many_arguments)]
fn prune_outline(
    out: &mut Out,
    catalog: u32,
    spared: &HashSet<u32>,
    target: &Target<'_>,
    elements: &HashSet<u32>,
    budget: &mut Budget,
    dead: &mut HashSet<u32>,
    left: &mut Leftovers,
) -> Result<()> {
    let Some(root) = own_object(out, catalog, "Outlines") else {
        return Ok(());
    };
    if spared.contains(&root) {
        return Ok(());
    }
    let tree = grow(out, vec![root], budget, |out, num, claimed| {
        chain(out, num, spared, claimed)
    })?;
    let nodes: HashSet<u32> = tree.order.iter().copied().collect();
    for num in &tree.order {
        left.scripts |= disarm(out, *num, &nodes, budget)?;
    }
    // What of each item still leads somewhere: its destination, its
    // action, its structure element (table 151).
    let mut leading: HashMap<u32, [bool; 3]> = HashMap::new();
    let mut own = HashSet::new();
    for num in &tree.order {
        let Some(dict) = dict_of(out, *num) else {
            continue;
        };
        let leads = [
            dict.get(&name("Dest"))
                .is_some_and(|dest| target.leads(out, dest)),
            dict.get(&name("A"))
                .is_some_and(|action| target.action_leads(out, action)),
            entry_num(dict, "SE").is_some_and(|element| elements.contains(&element)),
        ];
        let tied = ["Dest", "A", "SE", "First"]
            .iter()
            .any(|key| dict.contains_key(&name(key)));
        if *num != root && (leads.contains(&true) || !tied) {
            own.insert(*num);
        }
        leading.insert(*num, leads);
    }
    let alive = tree.alive(|num| own.contains(&num));
    if !alive.contains(&root) {
        left.bookmarks += tree.order.len().saturating_sub(1);
        dead.extend(tree.order.iter().filter(|num| **num != root));
        if let Some(catalog) = dict_mut(out, catalog) {
            catalog.remove(&name("Outlines"));
        }
        return Ok(());
    }
    // `/Count`: the items shown under a node when it is open, counted
    // through its open items; negative for a closed item (table 151).
    let mut shown: HashMap<u32, i64> = HashMap::new();
    for num in tree.order.iter().rev() {
        if !alive.contains(num) {
            left.bookmarks += 1;
            dead.insert(*num);
            continue;
        }
        let kids: Vec<u32> = tree
            .kids
            .get(num)
            .into_iter()
            .flatten()
            .copied()
            .filter(|kid| alive.contains(kid))
            .collect();
        let open = *num == root
            || matches!(dict_of(out, *num).and_then(|d| d.get(&name("Count"))), Some(Object::Integer(n)) if *n > 0);
        let under: i64 = kids
            .iter()
            .map(|kid| 1 + shown.get(kid).copied().unwrap_or(0).max(0))
            .sum();
        let count = if open { under } else { -under };
        shown.insert(*num, count);
        let leads = leading.get(num).copied().unwrap_or([true; 3]);
        if let Some(dict) = dict_mut(out, *num) {
            for (key, leads) in ["Dest", "A", "SE"].iter().zip(leads) {
                if !leads {
                    dict.remove(&name(key));
                }
            }
            match (kids.first(), kids.last()) {
                (Some(first), Some(last)) => {
                    dict.insert(name("First"), reference(*first));
                    dict.insert(name("Last"), reference(*last));
                    dict.insert(name("Count"), Object::Integer(count));
                }
                _ => {
                    for key in ["First", "Last", "Count"] {
                        dict.remove(&name(key));
                    }
                }
            }
            if *num == root {
                for key in ["Parent", "Prev", "Next"] {
                    dict.remove(&name(key));
                }
            }
        }
        for (at, kid) in kids.iter().enumerate() {
            let Some(dict) = dict_mut(out, *kid) else {
                continue;
            };
            dict.insert(name("Parent"), reference(*num));
            match at.checked_sub(1).and_then(|prev| kids.get(prev)) {
                Some(prev) => dict.insert(name("Prev"), reference(*prev)),
                None => dict.remove(&name("Prev")),
            };
            match kids.get(at + 1) {
                Some(next) => dict.insert(name("Next"), reference(*next)),
                None => dict.remove(&name("Next")),
            };
        }
    }
    Ok(())
}
