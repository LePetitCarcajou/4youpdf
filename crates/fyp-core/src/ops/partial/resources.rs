//! The resources of a partial copy (ISO 32000-2, 7.8.3): each kept page
//! keeps those its content names, and no other. Pages often share one
//! resource dictionary, inherited from the page tree or named by each: the
//! images, fonts and forms of the pages left out would follow it.
//!
//! What holds a resource dictionary is a *holder*: a page, a form XObject
//! (ISO 32000-2, 8.10), a tiling pattern (ISO 32000-2, 8.7.3), a Type 3
//! font (ISO 32000-2, 9.6.4), and for `/DR` the interactive form (ISO
//! 32000-2, 12.7.3). The files found in the wild add two: a glyph of a
//! Type 3 font with `/Resources`, a field or a widget with `/DR`. The work
//! is in four steps:
//!
//! 1. every holder reached from a kept page is read once ([`Reading`]):
//!    its content says which names it uses ([`crate::content`]), and each
//!    name is looked for in its own dictionary, then, for the holders that
//!    have none or an incomplete one, in those of what draws it;
//! 2. the dictionaries are written again with the names used only
//!    ([`Reading::reduced`]);
//! 3. what has such a dictionary and was not met in step 1 loses it: no
//!    kept page draws it;
//! 4. each holder gets its own. A dictionary that several holders share is
//!    never changed: the sweep of the operation drops it, with what only
//!    it named, once nobody refers to it.
//!
//! In doubt, everything stays: a holder whose content cannot be read to its
//! end keeps its whole dictionary, and the pages it draws on are reported.
//! When the reading as a whole meets a limit, no dictionary is reduced and
//! every page is reported.
//!
//! Nothing here recurses from object to object: holders wait in a list, and
//! all that is kept or read is spent from a budget.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use super::{dict_mut, dict_of, entry_num, fresh, name, own_object, reference, Out, NODE_SIZE};
use crate::content::{self, Kind, Uses};
use crate::filters::{self, DecodeLimits};
use crate::object::{dict_footprint, Dict, Name, Object};
use crate::ops::Budget;
use crate::{Error, Result};

/// Most references followed from one object to the next: an object that is
/// itself a reference is out of the ordinary (ISO 32000-2, 7.3.10).
const MAX_HOPS: usize = 8;

/// Memory a request takes: in the list of those to answer, among those
/// asked, among those missing and, found, among the names used.
const REQUEST_SIZE: usize = 4 * (size_of::<(usize, Request)>() + NODE_SIZE);

/// How deep colour spaces are followed for the names they hold: an indexed
/// space over a separation over a device space is 3 (ISO 32000-2, 8.6).
const MAX_COLOUR_DEPTH: usize = 6;

/// Colour spaces that replace the device ones without being named by the
/// content (ISO 32000-2, 8.6.5.6).
const DEFAULTS: [&[u8]; 3] = [b"DefaultGray", b"DefaultRGB", b"DefaultCMYK"];

/// What [`reduce`] did.
#[derive(Debug, Default)]
pub(super) struct Reduced {
    /// Resources that no holder kept.
    pub gone: usize,
    /// Kept pages, by position, that still have a whole dictionary because
    /// something they draw could not be read.
    pub whole: Vec<usize>,
}

/// Give every holder of `out` that the kept `pages` reach a resource
/// dictionary of its own, reduced to what it uses.
pub(super) fn reduce(
    out: &mut Out,
    catalog: u32,
    pages: &[u32],
    limits: DecodeLimits,
    budget: &mut Budget,
) -> Result<Reduced> {
    // A dictionary is changed by the number of what holds it.
    lift(out, budget)?;
    let form = own_object(out, catalog, "AcroForm");
    // What the reading keeps goes with it, so its share of the budget
    // comes back; what it reads through is counted apart.
    let before = budget.left;
    let mut reading = Reading {
        out,
        limits,
        budget,
        work: Budget::new(budget_cap(before, limits)),
        holders: Vec::new(),
        by_number: HashMap::new(),
        read: HashMap::new(),
        requests: Vec::new(),
    };
    let done = reading
        .follow_pages(pages, form)
        .and_then(|()| reading.reduced());
    let whole = reading.pages_left_whole(pages.len());
    let known: HashSet<(u32, &str)> = reading
        .holders
        .iter()
        .filter_map(|holder| Some((holder.num?, holder.key)))
        .collect();
    budget.left = before;
    let (changes, gone) = match done {
        Ok(done) => done,
        Err(Error::LimitExceeded { .. }) => {
            return Ok(Reduced {
                gone: 0,
                whole: (0..pages.len()).collect(),
            });
        }
        Err(e) => return Err(e),
    };
    // What no page draws (a note that only a reply names, the private data
    // of a program) shows nothing, and would bring a shared list back.
    let ends = Ends::of(out);
    for (num, object) in out.iter_mut() {
        if let Object::Dict(dict) | Object::Stream { dict, .. } = object {
            for key in HOLD {
                if ends.has_list(dict, key) && !known.contains(&(*num, key)) {
                    dict.remove(&name(key));
                }
            }
        }
    }
    // Two holders that shared a dictionary and use the same names share
    // the reduced one.
    let mut written: HashMap<(u32, &'static str, Rc<Names>), u32> = HashMap::new();
    for change in changes {
        let mut value = None;
        if let Some(shared) = change.shared {
            let key = (shared, change.key, change.names);
            let num = match written.get(&key) {
                Some(num) => Some(*num),
                None => fresh(out),
            };
            if let Some(num) = num {
                if let std::collections::btree_map::Entry::Vacant(slot) = out.entry(num) {
                    budget.spend(dict_footprint(&change.dict))?;
                    slot.insert(Object::Dict(change.dict.clone()));
                    written.insert(key, num);
                }
                value = Some(reference(num));
            }
        }
        let value = match value {
            Some(value) => value,
            None => {
                budget.spend(dict_footprint(&change.dict))?;
                Object::Dict(change.dict)
            }
        };
        if let Some(holder) = dict_mut(out, change.holder) {
            holder.insert(name(change.key), value);
        }
    }
    Ok(Reduced { gone, whole })
}

/// The entries that hold a resource dictionary.
const HOLD: [&str; 2] = ["Resources", "DR"];

/// Whether `dict` lists resources: it has one of their categories, a
/// dictionary. The `/Resources` of a 3D stream is a name tree and has none
/// (ISO 32000-2, 13.6.3). A resource may itself be named `/Resources` or
/// `/DR` and have an entry of the same name as a category: the
/// `/ColorSpace` of a shading and the `/Font` of a graphics state are no
/// dictionaries, and a shading pattern says what it is.
fn is_list(dict: &Dict, dicts: &HashSet<u32>) -> bool {
    !dict.contains_key(&name("PatternType"))
        && Kind::ALL
            .into_iter()
            .any(|kind| match dict.get(&name(kind.key())) {
                Some(Object::Dict(_)) => true,
                Some(Object::Reference(r)) => dicts.contains(&r.num),
                _ => false,
            })
}

/// What the entries of a dictionary lead to, known before any is changed.
struct Ends {
    /// The objects that are, or lead to, a dictionary.
    dicts: HashSet<u32>,
    /// Those of them that list resources.
    lists: HashSet<u32>,
}

impl Ends {
    fn of(out: &Out) -> Self {
        let found = || {
            out.iter()
                .filter_map(|(num, object)| Some((*num, dict_at(out, object)?)))
        };
        let dicts: HashSet<u32> = found().map(|(num, _)| num).collect();
        let lists = found()
            .filter(|(_, dict)| is_list(dict, &dicts))
            .map(|(num, _)| num)
            .collect();
        Ends { dicts, lists }
    }

    /// Whether the entry `key` of `dict` is a resource dictionary.
    fn has_list(&self, dict: &Dict, key: &str) -> bool {
        match dict.get(&name(key)) {
            Some(Object::Dict(found)) => is_list(found, &self.dicts),
            Some(Object::Reference(r)) => self.lists.contains(&r.num),
            _ => false,
        }
    }
}

/// Make every dictionary that holds resources and is written in place
/// inside another object (an annotation in `/Annots`, a font in `/Font`) an
/// object of its own: its resources can then be changed by its number.
fn lift(out: &mut Out, budget: &mut Budget) -> Result<()> {
    let ends = Ends::of(out);
    let Some(mut next) = fresh(out) else {
        return Ok(());
    };
    let mut lifted = Vec::new();
    for object in out.values_mut() {
        let mut take = |found: &mut Dict| -> Result<Option<Object>> {
            let Some(after) = next.checked_add(1) else {
                return Ok(None);
            };
            budget.spend(NODE_SIZE)?;
            lifted.push((next, Object::Dict(std::mem::take(found))));
            let num = std::mem::replace(&mut next, after);
            Ok(Some(reference(num)))
        };
        lift_within(object, &ends, &mut take)?;
    }
    out.extend(lifted);
    Ok(())
}

/// Hand to `take` each dictionary inside `object` that holds resources, the
/// deepest first, and put what it gives back in its place. Recurses as deep
/// as the parser let `object` be.
fn lift_within(
    object: &mut Object,
    ends: &Ends,
    take: &mut dyn FnMut(&mut Dict) -> Result<Option<Object>>,
) -> Result<()> {
    let mut visit = |inner: &mut Object| -> Result<()> {
        lift_within(inner, ends, take)?;
        if let Object::Dict(dict) = inner {
            if HOLD.into_iter().any(|key| ends.has_list(dict, key)) {
                if let Some(instead) = take(dict)? {
                    *inner = instead;
                }
            }
        }
        Ok(())
    };
    match object {
        Object::Array(items) => items.iter_mut().try_for_each(&mut visit),
        Object::Dict(dict) | Object::Stream { dict, .. } => {
            dict.values_mut().try_for_each(&mut visit)
        }
        _ => Ok(()),
    }
}

/// How many bytes of content may be read: as much as the operation may
/// keep, and always one stream of the largest size allowed.
fn budget_cap(left: usize, limits: DecodeLimits) -> usize {
    left.max(limits.max_output)
}

/// The object behind `object`, itself when it is not a reference.
fn follow<'o>(out: &'o Out, object: &'o Object) -> Option<&'o Object> {
    let mut at = object;
    for _ in 0..MAX_HOPS {
        match at {
            Object::Reference(r) => at = out.get(&r.num)?,
            found => return Some(found),
        }
    }
    None
}

fn dict_at<'o>(out: &'o Out, object: &'o Object) -> Option<&'o Dict> {
    match follow(out, object)? {
        Object::Dict(dict) => Some(dict),
        _ => None,
    }
}

fn is_image(out: &Out, dict: &Dict) -> bool {
    let subtype = dict.get(&name("Subtype")).and_then(|s| follow(out, s));
    matches!(subtype, Some(Object::Name(n)) if n.0 == b"Image")
}

/// The number of the object that `object` leads to.
fn number(out: &Out, object: &Object) -> Option<u32> {
    let mut found = None;
    let mut at = object;
    for _ in 0..MAX_HOPS {
        match at {
            Object::Reference(r) => {
                found = Some(r.num);
                at = out.get(&r.num)?;
            }
            _ => return found,
        }
    }
    None
}

/// The entries of one dictionary that stay.
type Names = BTreeSet<(Kind, Name)>;

/// A resource looked for: by the holder that uses it, in the dictionary of
/// another or its own.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Request {
    asked_by: usize,
    /// `None` when the content could not be read: any name may be used.
    wanted: Option<(Kind, Name)>,
    /// Looked for in every list above, found or not.
    everywhere: bool,
}

/// Something with a resource dictionary, or that should have one.
struct Holder<'o> {
    /// Its object; `None` for what has no dictionary to change: no form, or
    /// a font written in place without resources.
    num: Option<u32>,
    /// Where its resources are in it.
    key: &'static str,
    /// Those entries, when they are a dictionary.
    pool: Option<&'o Dict>,
    /// The names used of `pool`.
    used: Names,
    /// Whether all of `pool` stays, for want of knowing.
    whole: bool,
    /// The holders that draw this one.
    above: BTreeSet<usize>,
    /// For the `/DR` of a field: the pages the field is on.
    shown_on: BTreeSet<usize>,
    /// What was looked for here, so as to do it once.
    asked: HashSet<Request>,
    /// What of it must be looked for above too.
    missing: Vec<Request>,
}

/// A dictionary to write in `holder`.
struct Change {
    holder: u32,
    key: &'static str,
    /// The object the dictionary was, when it was one.
    shared: Option<u32>,
    names: Rc<Names>,
    dict: Dict,
}

struct Reading<'o> {
    out: &'o Out,
    limits: DecodeLimits,
    budget: &'o mut Budget,
    /// Bytes of content that may still be read: bounds time.
    work: Budget,
    /// The pages first, in order, then the others as they are met.
    holders: Vec<Holder<'o>>,
    by_number: HashMap<u32, usize>,
    /// What the contents already read name, by the streams that make them.
    read: HashMap<Vec<u32>, Rc<Uses>>,
    /// Requests to answer: the holder to look in, and what for.
    requests: Vec<(usize, Request)>,
}

impl<'o> Reading<'o> {
    /// Read the pages, their annotations and the fields above those, and
    /// everything they draw.
    fn follow_pages(&mut self, pages: &[u32], form: Option<u32>) -> Result<()> {
        let out = self.out;
        for page in pages {
            self.add(Some(*page), "Resources", dict_of(out, *page))?;
        }
        let form_dict = form.and_then(|form| dict_of(out, form));
        let defaults = self.add(form, "DR", form_dict)?;
        if let Some(form) = form {
            self.by_number.insert(form, defaults);
        }
        if let Some(form) = form_dict {
            self.default_appearance(form, defaults)?;
        }
        for (position, page) in pages.iter().enumerate() {
            let Some(dict) = dict_of(out, *page) else {
                continue;
            };
            self.page_contents(position, dict)?;
            self.group(position, dict)?;
            let Some(Object::Array(annotations)) =
                dict.get(&name("Annots")).and_then(|list| follow(out, list))
            else {
                continue;
            };
            for listed in annotations {
                self.work.spend(NODE_SIZE)?;
                let Some(annotation) = dict_at(out, listed) else {
                    continue;
                };
                self.field(number(out, listed), annotation, position, defaults)?;
            }
        }
        while let Some((holder, request)) = self.requests.pop() {
            self.answer(holder, request)?;
        }
        Ok(())
    }

    /// Record a holder, known or new.
    fn add(
        &mut self,
        num: Option<u32>,
        key: &'static str,
        dict: Option<&'o Dict>,
    ) -> Result<usize> {
        let pool = dict
            .and_then(|dict| dict.get(&name(key)))
            .and_then(|pool| dict_at(self.out, pool));
        self.budget.spend(size_of::<Holder>() + NODE_SIZE)?;
        let index = self.holders.len();
        self.holders.push(Holder {
            num,
            key,
            pool,
            used: Names::new(),
            whole: false,
            above: BTreeSet::new(),
            shown_on: BTreeSet::new(),
            asked: HashSet::new(),
            missing: Vec::new(),
        });
        Ok(index)
    }

    /// Ask `holder` for what the content it is drawn by names.
    fn ask(&mut self, holder: usize, request: Request) -> Result<()> {
        let size = request.wanted.as_ref().map_or(0, |(_, n)| n.0.capacity());
        self.budget
            .spend(REQUEST_SIZE.saturating_add(size.saturating_mul(4)))?;
        self.requests.push((holder, request));
        Ok(())
    }

    fn ask_uses(&mut self, holder: usize, uses: &Uses) -> Result<()> {
        for wanted in &uses.names {
            self.ask(
                holder,
                Request {
                    asked_by: holder,
                    wanted: Some(wanted.clone()),
                    everywhere: false,
                },
            )?;
        }
        if !uses.certain {
            self.ask_all(holder)?;
        }
        Ok(())
    }

    fn ask_all(&mut self, holder: usize) -> Result<()> {
        self.ask(
            holder,
            Request {
                asked_by: holder,
                wanted: None,
                everywhere: true,
            },
        )
    }

    /// Look for a resource in a holder. Found, it stays, and what it draws
    /// with is read in turn. Unless it is in the list of the very content
    /// that names it, it is looked for in every holder that draws this one:
    /// old files leave `/Resources` out of a form (ISO 32000-2, 7.8.3), and
    /// readers fall back on what draws it or straight on the page. Where
    /// both have the name, both stay.
    fn answer(&mut self, at: usize, request: Request) -> Result<()> {
        let holder = &mut self.holders[at];
        if !holder.asked.insert(request.clone()) {
            return Ok(());
        }
        let mut found = Vec::new();
        let out = self.out;
        let look_above = match &request.wanted {
            Some((kind, wanted)) => {
                let value = holder
                    .pool
                    .and_then(|pool| pool.get(&name(kind.key())))
                    .and_then(|entries| dict_at(out, entries))
                    .and_then(|entries| entries.get(wanted));
                match value {
                    Some(value) => {
                        holder.used.insert((*kind, wanted.clone()));
                        found.push((*kind, value));
                        request.everywhere || request.asked_by != at
                    }
                    None => true,
                }
            }
            None => {
                holder.whole = true;
                for kind in Kind::ALL {
                    let entries = holder
                        .pool
                        .and_then(|pool| pool.get(&name(kind.key())))
                        .and_then(|entries| dict_at(out, entries));
                    for value in entries.into_iter().flat_map(|entries| entries.values()) {
                        self.budget.spend(NODE_SIZE)?;
                        found.push((kind, value));
                    }
                }
                // Its own list may lack some: any name of those above may
                // be used too.
                request.everywhere
            }
        };
        let above: Vec<usize> = if look_above {
            holder.missing.push(request.clone());
            holder.above.iter().copied().collect()
        } else {
            Vec::new()
        };
        let by = request.asked_by;
        for (kind, value) in found {
            self.resource(kind, value, by)?;
        }
        for above in above {
            self.ask(above, request.clone())?;
        }
        Ok(())
    }

    /// Say that `above` draws `holder`: what `holder` lacks is looked for
    /// there from now on.
    fn drawn_by(&mut self, holder: usize, above: usize) -> Result<()> {
        if holder == above || self.holders[holder].above.contains(&above) {
            return Ok(());
        }
        self.budget.spend(NODE_SIZE)?;
        self.holders[holder].above.insert(above);
        // Counted before they are copied: many may draw one that lacks
        // much.
        let count = self.holders[holder].missing.len();
        self.budget.spend(count.saturating_mul(REQUEST_SIZE))?;
        let missing = self.holders[holder].missing.clone();
        for request in missing {
            self.ask(above, request)?;
        }
        Ok(())
    }

    /// Read what the resource `value`, used by holder `by`, draws with.
    fn resource(&mut self, kind: Kind, value: &'o Object, by: usize) -> Result<()> {
        let out = self.out;
        match kind {
            Kind::XObject => match follow(out, value) {
                Some(Object::Stream { dict, .. }) if is_image(out, dict) => {
                    // The standard wants a device space or an array there;
                    // readers accept a name all the same.
                    self.colours(dict.get(&name("ColorSpace")), by)
                }
                Some(_) => self.drawing(value, by),
                None => Ok(()),
            },
            Kind::Pattern => match follow(out, value) {
                Some(Object::Dict(dict)) => {
                    if let Some(shading) = dict.get(&name("Shading")) {
                        self.resource(Kind::Shading, shading, by)?;
                    }
                    match dict.get(&name("ExtGState")) {
                        Some(state) => self.graphics_state(state, by),
                        None => Ok(()),
                    }
                }
                _ => self.drawing(value, by),
            },
            Kind::ExtGState => self.graphics_state(value, by),
            Kind::Font => self.font(value, by),
            Kind::Shading => {
                let dict = match follow(out, value) {
                    Some(Object::Dict(dict) | Object::Stream { dict, .. }) => dict,
                    _ => return Ok(()),
                };
                self.colours(dict.get(&name("ColorSpace")), by)
            }
            Kind::ColorSpace => self.colours(Some(value), by),
            Kind::Properties => Ok(()),
        }
    }

    /// The font and the soft mask a graphics state sets (ISO 32000-2, 8.4.5, 11.6.5.2).
    fn graphics_state(&mut self, state: &'o Object, by: usize) -> Result<()> {
        let out = self.out;
        let Some(state) = dict_at(out, state) else {
            return Ok(());
        };
        if let Some(Object::Array(font)) = state.get(&name("Font")).and_then(|f| follow(out, f)) {
            if let Some(font) = font.first() {
                self.font(font, by)?;
            }
        }
        let group = state
            .get(&name("SMask"))
            .and_then(|mask| dict_at(out, mask))
            .and_then(|mask| mask.get(&name("G")));
        match group {
            Some(group) => self.drawing(group, by),
            None => Ok(()),
        }
    }

    /// The glyphs of a Type 3 font are contents (ISO 32000-2, 9.6.4); no other font has
    /// any.
    fn font(&mut self, font: &'o Object, by: usize) -> Result<()> {
        let out = self.out;
        let Some(dict) = dict_at(out, font) else {
            return Ok(());
        };
        let Some(glyphs) = dict.get(&name("CharProcs")) else {
            return Ok(());
        };
        let num = number(out, font);
        if let Some(known) = num.and_then(|num| self.by_number.get(&num)) {
            return self.drawn_by(*known, by);
        }
        // Written in place, it has no resources of its own (`lift`).
        let holder = self.add(num, "Resources", Some(dict))?;
        self.drawn_by(holder, by)?;
        if let Some(num) = num {
            self.by_number.insert(num, holder);
        }
        for glyph in dict_at(out, glyphs).into_iter().flat_map(Dict::values) {
            // Readers take the resources a glyph has over those of the font.
            if matches!(follow(out, glyph), Some(Object::Stream { dict, .. })
                if dict.contains_key(&name("Resources")))
            {
                self.drawing(glyph, holder)?;
                continue;
            }
            let uses = self.contents(&[glyph])?;
            self.ask_uses(holder, &uses)?;
        }
        Ok(())
    }

    /// A stream that draws: a form XObject, a tiling pattern, the look of
    /// an annotation. What is there and is no stream draws nothing.
    fn drawing(&mut self, drawing: &'o Object, by: usize) -> Result<()> {
        let out = self.out;
        let Some(num) = number(out, drawing) else {
            return Ok(());
        };
        if let Some(known) = self.by_number.get(&num) {
            return self.drawn_by(*known, by);
        }
        let Some(Object::Stream { dict, .. }) = out.get(&num) else {
            return Ok(());
        };
        let holder = self.add(Some(num), "Resources", Some(dict))?;
        self.by_number.insert(num, holder);
        self.drawn_by(holder, by)?;
        self.group(holder, dict)?;
        let uses = self.contents(&[&reference(num)])?;
        self.ask_uses(holder, &uses)
    }

    /// The colour space of a transparency group (ISO 32000-2, 11.6.6).
    fn group(&mut self, holder: usize, dict: &Dict) -> Result<()> {
        let group = dict.get(&name("Group")).and_then(|g| dict_at(self.out, g));
        self.colours(group.and_then(|group| group.get(&name("CS"))), holder)
    }

    /// Ask for the colour spaces that `space` names: an array may hold the
    /// name of a base or alternate space (ISO 32000-2, 8.6.6). No content
    /// writes that name: some readers look for it in the list of the page,
    /// some in that of the form being drawn. Both stay.
    fn colours(&mut self, space: Option<&Object>, by: usize) -> Result<()> {
        let mut stack: Vec<(&Object, usize)> = space.into_iter().map(|s| (s, 0)).collect();
        while let Some((space, depth)) = stack.pop() {
            self.work.spend(size_of::<Object>())?;
            match follow(self.out, space) {
                Some(Object::Name(found)) => self.ask(
                    by,
                    Request {
                        asked_by: by,
                        wanted: Some((Kind::ColorSpace, found.clone())),
                        everywhere: true,
                    },
                )?,
                Some(Object::Array(items)) if depth < MAX_COLOUR_DEPTH => {
                    // Only the first few entries of a colour space may be
                    // one: `/DeviceN` names are colorants.
                    stack.extend(items.iter().take(4).map(|item| (item, depth + 1)));
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// An annotation of page `page`, and the fields above it: each may
    /// have a `/DA`, and a `/DR` of its own that old programs write there.
    fn field(
        &mut self,
        num: Option<u32>,
        annotation: &'o Dict,
        page: usize,
        defaults: usize,
    ) -> Result<()> {
        let mut line: Vec<&'o Dict> = Vec::new();
        let mut lists = vec![page, defaults];
        let mut seen = HashSet::new();
        let mut at = Some((num, annotation));
        while let Some((num, field)) = at {
            self.work.spend(NODE_SIZE)?;
            line.push(field);
            if field.contains_key(&name("DR")) {
                if let Some(num) = num {
                    let list = match self.by_number.get(&num) {
                        Some(known) => *known,
                        None => self.add(Some(num), "DR", Some(field))?,
                    };
                    self.by_number.insert(num, list);
                    if self.holders[list].shown_on.insert(page) {
                        self.budget.spend(NODE_SIZE)?;
                    }
                    lists.push(list);
                }
            }
            at = entry_num(field, "Parent")
                .filter(|parent| seen.insert(*parent))
                .and_then(|parent| Some((Some(parent), dict_of(self.out, parent)?)));
        }
        for field in line {
            self.work.spend(lists.len().saturating_mul(NODE_SIZE))?;
            for drawing in self.drawings(field)? {
                self.work.spend(lists.len().saturating_mul(NODE_SIZE))?;
                for list in &lists {
                    self.drawing(drawing, *list)?;
                }
            }
            for list in lists.iter().skip(1) {
                self.default_appearance(field, *list)?;
            }
        }
        Ok(())
    }

    /// The appearance of an annotation (ISO 32000-2, 12.5.5), the icons of a
    /// button (ISO 32000-2, 12.5.6.19) and what covers a redacted area (ISO
    /// 32000-2, 12.5.6.23).
    fn drawings(&mut self, annotation: &'o Dict) -> Result<Vec<&'o Object>> {
        let out = self.out;
        let mut drawings: Vec<&Object> = annotation.get(&name("RO")).into_iter().collect();
        let icons = annotation.get(&name("MK")).and_then(|mk| dict_at(out, mk));
        for key in ["I", "RI", "IX"] {
            drawings.extend(icons.and_then(|icons| icons.get(&name(key))));
        }
        let looks = annotation.get(&name("AP")).and_then(|ap| dict_at(out, ap));
        for look in looks.into_iter().flat_map(Dict::values) {
            // One appearance, or one for each state.
            match follow(out, look) {
                Some(Object::Dict(states)) => {
                    self.work.spend(states.len().saturating_mul(NODE_SIZE))?;
                    drawings.extend(states.values());
                }
                _ => drawings.push(look),
            }
        }
        Ok(drawings)
    }

    /// The font `/DA` names is one of `/DR` (ISO 32000-2, 12.7.4.3).
    fn default_appearance(&mut self, field: &Dict, list: usize) -> Result<()> {
        let text = field.get(&name("DA")).and_then(|da| follow(self.out, da));
        let Some(Object::String(text)) = text else {
            return Ok(());
        };
        self.work.spend(text.len())?;
        let uses = content::uses(text, self.most_names());
        self.ask_uses(list, &uses)
    }

    /// The content of a page: a stream, or several that make one (ISO 32000-2, 7.8.2).
    fn page_contents(&mut self, position: usize, page: &Dict) -> Result<()> {
        let contents = match page.get(&name("Contents")) {
            None | Some(Object::Null) => return Ok(()),
            Some(contents) => contents,
        };
        let uses = match follow(self.out, contents) {
            Some(Object::Array(parts)) => self.contents(&parts.iter().collect::<Vec<_>>())?,
            _ => self.contents(&[contents])?,
        };
        self.ask_uses(position, &uses)
    }

    /// What the streams `parts`, read one after the other, name. A part
    /// that is no stream, or that its filters cannot decode to its end,
    /// makes the whole uncertain.
    fn contents(&mut self, parts: &[&Object]) -> Result<Rc<Uses>> {
        self.budget.spend(NODE_SIZE)?;
        self.work.spend(parts.len().saturating_mul(NODE_SIZE))?;
        let numbers: Option<Vec<u32>> = parts.iter().map(|p| number(self.out, p)).collect();
        let Some(numbers) = numbers else {
            return Ok(Rc::new(Uses::default()));
        };
        if let Some(known) = self.read.get(&numbers) {
            return Ok(known.clone());
        }
        let uses = Rc::new(self.read_contents(&numbers)?);
        let names = uses.names.iter().map(|(_, n)| NODE_SIZE + n.0.capacity());
        self.budget
            .spend(names.sum::<usize>() + numbers.len().saturating_mul(size_of::<u32>()))?;
        self.read.insert(numbers, uses.clone());
        Ok(uses)
    }

    fn read_contents(&mut self, numbers: &[u32]) -> Result<Uses> {
        let mut joined: Vec<u8> = Vec::new();
        // Where a token may run from one part into the next.
        let mut seams = Vec::new();
        for num in numbers {
            let Some(Object::Stream { dict, data }) = self.out.get(num) else {
                return Ok(Uses::default());
            };
            let resolve = |object: &Object| -> Result<Object> {
                Ok(follow(self.out, object).cloned().unwrap_or(Object::Null))
            };
            let decoded = match filters::decode_stream_whole(dict, data, resolve, self.limits) {
                Ok(decoded) => decoded,
                Err(e) => {
                    let most = data.len().saturating_mul(filters::MOST_INFLATION);
                    self.work.spend(match e {
                        Error::Unsupported { .. } => data.len(),
                        _ => most.min(self.limits.max_output),
                    })?;
                    return Ok(Uses::default());
                }
            };
            self.work.spend(decoded.len().saturating_add(data.len()))?;
            if !matches!(joined.last(), None | Some(b'\n' | b'\r')) {
                seams.push(joined.len());
            }
            joined.extend_from_slice(&decoded);
        }
        let most = self.most_names();
        let mut uses = content::uses(&joined, most);
        if !seams.is_empty() {
            // The standard cuts between tokens only. Where it is not sure
            // to be so, readers differ: some join the parts as they are,
            // some put a white space between them. What either reads stays.
            self.work.spend(joined.len())?;
            let mut apart = Vec::with_capacity(joined.len() + seams.len());
            let mut from = 0;
            for seam in seams {
                apart.extend_from_slice(joined.get(from..seam).unwrap_or_default());
                apart.push(b'\n');
                from = seam;
            }
            apart.extend_from_slice(joined.get(from..).unwrap_or_default());
            let other = content::uses(&apart, most);
            uses.certain &= other.certain;
            uses.names.extend(other.names);
        }
        Ok(uses)
    }

    /// Different names one content may bring without passing the budget.
    fn most_names(&self) -> usize {
        self.budget.left / NODE_SIZE
    }

    /// The pages where something that keeps a whole dictionary is drawn;
    /// all of them when it is `/DR`, which belongs to none.
    fn pages_left_whole(&self, pages: usize) -> Vec<usize> {
        let keeps_all =
            |holder: &Holder<'_>| holder.whole && holder.pool.is_some_and(|pool| !pool.is_empty());
        if self.holders.get(pages).is_some_and(keeps_all) {
            return (0..pages).collect();
        }
        let mut reached = HashSet::new();
        let mut stack: Vec<usize> = (0..self.holders.len())
            .filter(|i| keeps_all(&self.holders[*i]))
            .collect();
        while let Some(holder) = stack.pop() {
            if reached.insert(holder) {
                stack.extend(&self.holders[holder].above);
                stack.extend(&self.holders[holder].shown_on);
            }
        }
        (0..pages.min(self.holders.len()))
            .filter(|page| reached.contains(page))
            .collect()
    }

    /// The dictionaries to write, for the holders that lose something, and
    /// how many resources none of them keeps. A dictionary that many
    /// holders share is gone through once; each of them costs what it uses.
    fn reduced(&mut self) -> Result<(Vec<Change>, usize)> {
        let mut changes = Vec::new();
        let mut kept: HashSet<Identity<'o>> = HashSet::new();
        let mut all: HashSet<Identity<'o>> = HashSet::new();
        // By address: `out` does not move while it is read.
        let mut seen: HashSet<*const Dict> = HashSet::new();
        let out = self.out;
        for holder in &self.holders {
            let Some(pool) = holder.pool else {
                continue;
            };
            let mut dict = Dict::new();
            let mut changed = false;
            for (key, value) in pool {
                let kind = Kind::ALL
                    .into_iter()
                    .find(|kind| kind.key().as_bytes() == key.0);
                let entries = kind.and_then(|kind| Some((kind, dict_at(out, value)?)));
                let Some((kind, entries)) = entries else {
                    // No operator reads it. `/ProcSet` is obsolete and
                    // holds no data (ISO 32000-2, 14.2); old forms have their encodings
                    // in `/DR`.
                    let known = matches!(key.0.as_slice(), b"ProcSet" | b"Type")
                        || (holder.key == "DR" && key.0 == b"Encoding");
                    if holder.whole || known {
                        dict.insert(key.clone(), value.clone());
                    } else {
                        changed = true;
                    }
                    continue;
                };
                if seen.insert(std::ptr::from_ref(entries)) {
                    self.budget
                        .spend(entries.len().saturating_mul(2 * NODE_SIZE))?;
                    all.extend(entries.iter().map(|entry| identity(out, entries, entry)));
                }
                if holder.whole {
                    kept.extend(entries.iter().map(|entry| identity(out, entries, entry)));
                    continue;
                }
                let first = (kind, Name(Vec::new()));
                let used = holder
                    .used
                    .range(first..)
                    .take_while(|(of, _)| *of == kind)
                    .map(|(_, used)| used.clone());
                let defaults = DEFAULTS
                    .into_iter()
                    .filter(|_| kind == Kind::ColorSpace)
                    .map(|default| Name(default.to_vec()));
                let mut stay = Dict::new();
                for entry in used.chain(defaults) {
                    if let Some((entry, resource)) = entries.get_key_value(&entry) {
                        kept.insert(identity(out, entries, (entry, resource)));
                        stay.insert(entry.clone(), resource.clone());
                    }
                }
                if stay.len() == entries.len() {
                    dict.insert(key.clone(), value.clone());
                } else {
                    changed = true;
                    // Even empty: readers may look above for a category
                    // that is not there, and not for a name.
                    dict.insert(key.clone(), Object::Dict(stay));
                }
            }
            let (Some(num), true) = (holder.num, changed) else {
                continue;
            };
            self.budget
                .spend(size_of::<Change>() + 2 * dict_footprint(&dict))?;
            changes.push(Change {
                holder: num,
                key: holder.key,
                shared: dict_of(out, num)
                    .and_then(|dict| dict.get(&name(holder.key)))
                    .and_then(|pool| number(out, pool)),
                names: Rc::new(holder.used.clone()),
                dict,
            });
        }
        Ok((changes, all.difference(&kept).count()))
    }
}

/// What tells a resource from another: its object or, written in place, the
/// dictionary it is in (by its address) and its name there.
#[derive(Debug, PartialEq, Eq, Hash)]
enum Identity<'o> {
    Object(u32),
    Entry(*const Dict, &'o Name),
}

fn identity<'o>(out: &Out, within: &Dict, (key, value): (&'o Name, &Object)) -> Identity<'o> {
    match number(out, value) {
        Some(num) => Identity::Object(num),
        None => Identity::Entry(std::ptr::from_ref(within), key),
    }
}
