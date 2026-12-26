// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Which secrets of a value a changed destination binds.
//!
//! A field marked `x-destination` decides who receives the secrets of its
//! entry. An **entry** is the whole document, a list's element or an open
//! map's value; a record inside one, a tuple's position and a variant's arm
//! are part of it. A bare secret in a list or an open map
//! (`keys: ["..."]`) is no entry: it is a secret of the entry holding the
//! list.
//!
//! [`changes`] reads two values, the submitted one with its placeholders
//! already put back and the stored one, into two trees of entries
//! ([`Tree`]), pairs the entries, and asks of every secret which
//! destinations bind it in each. A destination binds:
//!
//! - the secrets of its own entry and of every entry below it;
//! - when its entry holds no secret, the secrets of the entries above, up
//!   to and including the nearest one that holds one.
//!
//! A destination that binds a secret in the submitted value and did not in
//! the stored one, or did with another value, is a change. So is one the
//! stored entry had and the submitted entry has not.

#![forbid(unsafe_code)]

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use super::read::{Destination, Kind, SchemaRef, is_nullable, peel_once, prefix_items};
use super::redact::{
    Part, Restored, chosen_arm, declared_part, destination_of, is_container, marks_flag,
    marks_secret, redact_node, restore, undeclared, variant_part,
};
use super::validate::{accepts, at_index, nested};
use super::vocab;
use crate::value::alloc::Alloc;
use crate::value::convert::{TryAsRef, bracketed};
use crate::value::error::{MAX_DEPTH, ValueError};
use crate::value::types::{Buffer, List, Map, Tag, Text, Value};
use crate::value::wire::to_bytes_exact;

/// A secret a changed destination binds, or one nothing is stored for.
///
/// Both are paths in `guatiao-intake`'s grammar (`relays[0].key`,
/// `by_name[main].url`), as a [`ValidationError`](super::ValidationError)
/// spells one. Neither ever holds a value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bound {
    /// Where the secret, or the name of one, is in the submitted value.
    pub key: String,
    /// The destination that changed: the first one in the document that
    /// binds the secret. A secret's name that changed under unchanged
    /// destinations is its own cause. `None` for a placeholder that pairs
    /// with nothing stored.
    pub by: Option<String>,
}

impl core::fmt::Display for Bound {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match &self.by {
            Some(by) => write!(f, "'{}' ('{by}' changed)", self.key),
            None => write!(f, "'{}' (nothing is stored for it)", self.key),
        }
    }
}

/// Every secret a changed destination binds, in the document's order.
///
/// `submitted` is what a form or a host is about to keep and `stored` what
/// is kept now; a secret holding the text `placeholder` stands for the
/// stored one. Listed are:
///
/// - each secret `submitted` holds, **typed new or left alone**, that a
///   changed destination binds, once, with that destination;
/// - each named secret (`x-secret-name`) a changed destination binds, and
///   each whose name changed, which is then its own cause;
/// - each placeholder nothing is stored for, with no destination.
///
/// So everything [`unredact`](super::unredact) would refuse is here, and
/// an empty list means it refuses nothing. This refuses nothing itself:
/// it is for a host that lets some people keep a secret on a change, that
/// restores secrets its own way, or that keeps them apart from the
/// settings. **Run [`inline_refs`](super::inline_refs) first**.
///
/// # Errors
///
/// [`ValueError::TooDeep`] for a value nested past `MAX_DEPTH`, and the
/// allocator's refusal.
pub fn destinations_changed(
    schema: SchemaRef<'_>,
    submitted: &Value,
    stored: &Value,
    placeholder: &str,
) -> Result<Vec<Bound>, ValueError> {
    let schema = schema.as_value();
    // The restored copy holds the stored secrets and is dropped here.
    let restored = restore(schema, submitted, stored, placeholder, Alloc::wiping())?;
    let found = changes(schema, &restored, stored)?;
    Ok(found.into_iter().map(|f| f.bound).collect())
}

/// `list` as a value: `[{key, by}]`, `by` left out where there is none.
pub(crate) fn bound_value(list: &[Bound], alloc: Alloc) -> Result<Value, ValueError> {
    let mut out = List::new_in(alloc);
    for bound in list {
        let mut entry = Map::new_in(alloc);
        entry.set_in("key", Text::new_in(alloc, &bound.key)?, alloc)?;
        if let Some(by) = &bound.by {
            entry.set_in("by", Text::new_in(alloc, by)?, alloc)?;
        }
        out.push_in(entry, alloc)?;
    }
    Ok(out.into())
}

/// One item of the answer, and whether the submitted value holds the
/// placeholder there.
pub(super) struct Found {
    pub(super) bound: Bound,
    pub(super) left: bool,
}

/// `at.key` for a field, quoted where the bare name would read as
/// something else.
pub(super) fn field_at(at: &str, key: &str) -> String {
    if !key.is_empty() && !key.contains(['.', '[', ']']) {
        return nested(at, key);
    }
    format!("{at}{}", bracketed(key))
}

/// `at[key]` for an entry of an open map.
pub(super) fn entry_at(at: &str, key: &str) -> String {
    format!("{at}{}", bracketed(key))
}

// --- naming a list's elements ---------------------------------------------

/// The keys marked `x-identity` on the elements `items` describes; for a
/// union or a variant, on any of its arms.
fn identity_keys<'s>(items: &'s Value, depth: u32, out: &mut Vec<&'s str>) {
    if depth >= MAX_DEPTH {
        return;
    }
    let kind = Kind::read(Some(items));
    let mut add = |key: &'s str, schema| {
        if marks_flag(schema, vocab::X_IDENTITY, depth) && !out.contains(&key) {
            out.push(key);
        }
    };
    match kind {
        Kind::Map(_) => kind.fields().for_each(|f| add(f.key(), f.as_value())),
        Kind::Variant { .. } => kind
            .arms()
            .flat_map(|arm| arm.fields())
            .for_each(|f| add(f.key(), f.as_value())),
        Kind::Union(any_of) => {
            for arm in arms_of(any_of) {
                identity_keys(arm, depth + 1, out);
            }
        }
        _ => {}
    }
}

/// The name of every element of `list` as bytes that are equal exactly when
/// the names are, `None` for an element with no name or with one another
/// element has too. `None` for the list when its elements do not name
/// themselves, and pair by index.
fn names(items: &Value, list: &[Value]) -> Result<Option<Vec<Option<Vec<u8>>>>, ValueError> {
    let mut keys = Vec::new();
    identity_keys(items, 0, &mut keys);
    if keys.is_empty() {
        return Ok(None);
    }
    // An object declares every key it is named by; an arm or a member of a
    // union may declare some.
    let every = matches!(Kind::read(Some(items)), Kind::Map(_));
    let name = |element: &Value| -> Result<Option<Vec<u8>>, ValueError> {
        let Some(map) = TryAsRef::<Map>::try_as_ref(element) else {
            return Ok(None);
        };
        let mut name = Vec::new();
        for (i, key) in keys.iter().enumerate() {
            match map.get(key).filter(|v| has_content(v)) {
                Some(value) => {
                    let bytes = to_bytes_exact(value)?;
                    name.extend_from_slice(&(i as u64).to_le_bytes());
                    name.extend_from_slice(&(bytes.len() as u64).to_le_bytes());
                    name.extend_from_slice(&bytes);
                }
                None if every => return Ok(None),
                None => {}
            }
        }
        Ok((!name.is_empty()).then_some(name))
    };
    let mut names = list.iter().map(name).collect::<Result<Vec<_>, _>>()?;
    let mut seen = BTreeSet::new();
    let twice: BTreeSet<Vec<u8>> = names
        .iter()
        .flatten()
        .filter(|name| !seen.insert(*name))
        .cloned()
        .collect();
    for name in &mut names {
        if name.as_ref().is_some_and(|n| twice.contains(n)) {
            *name = None;
        }
    }
    Ok(Some(names))
}

/// For every element of `submitted`, the index of its counterpart in
/// `stored`: the element of the same name, or the one at the same index
/// when the elements do not name themselves.
pub(super) fn pairs(
    items: &Value,
    submitted: &[Value],
    stored: &[Value],
) -> Result<Vec<Option<usize>>, ValueError> {
    let (Some(ours), Some(theirs)) = (names(items, submitted)?, names(items, stored)?) else {
        return Ok((0..submitted.len())
            .map(|i| (i < stored.len()).then_some(i))
            .collect());
    };
    let index: BTreeMap<&[u8], usize> = theirs
        .iter()
        .enumerate()
        .filter_map(|(i, name)| name.as_deref().map(|name| (name, i)))
        .collect();
    Ok(ours
        .iter()
        .map(|name| name.as_deref().and_then(|name| index.get(name).copied()))
        .collect())
}

// --- reading a value into entries -----------------------------------------

/// Whether a value is something: not null, and not empty.
pub(super) fn has_content(value: &Value) -> bool {
    if is_nothing(value) {
        return false;
    }
    let empty = TryAsRef::<str>::try_as_ref(value).is_some_and(str::is_empty)
        || TryAsRef::<List>::try_as_ref(value).is_some_and(|l| l.is_empty())
        || TryAsRef::<Map>::try_as_ref(value).is_some_and(Map::is_empty)
        || TryAsRef::<Buffer>::try_as_ref(value).is_some_and(|b| b.is_empty());
    !empty
}

/// Whether a value is text of blanks and control characters alone. A program
/// that trims a key reads none in it and falls back to the one above, so it
/// does not free that one; it is a secret all the same.
fn is_blank(value: &Value) -> bool {
    TryAsRef::<str>::try_as_ref(value)
        .is_some_and(|text| text.chars().all(|c| c.is_whitespace() || c.is_control()))
}

fn is_nothing(value: &Value) -> bool {
    matches!(value.tag(), Ok(Tag::GUATIAO_NULL | Tag::GUATIAO_ABSENT))
}

fn arms_of(any_of: &Value) -> &[Value] {
    TryAsRef::<List>::try_as_ref(any_of).map_or(&[], |list| &list[..])
}

/// The schema's `default`, by itself or on what an optional wraps.
fn default_of(schema: &Value) -> Option<&Value> {
    let mut k = Some(schema);
    while let Some(schema) = k {
        let own = TryAsRef::<Map>::try_as_ref(schema).and_then(|m| m.get(vocab::DEFAULT));
        if own.is_some() {
            return own;
        }
        k = peel_once(schema);
    }
    None
}

/// One step from an entry to a place in it. The arm of a variant is a step,
/// so a field of one arm is never the field of the same name in another.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Step {
    Key(String),
    Arm(String),
}

/// What an entry is known by among those of one list or map.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Id {
    Index(usize),
    Key(String),
    Name(Vec<u8>),
    /// An element of a list whose elements name themselves, without a name
    /// of its own: it pairs with nothing.
    Nameless(usize),
}

/// A place in the value being read.
struct Place {
    entry: usize,
    within: Vec<Step>,
    at: String,
}

impl Place {
    fn step(&self, step: Step, at: String) -> Place {
        let mut within = self.within.clone();
        within.push(step);
        Place {
            entry: self.entry,
            within,
            at,
        }
    }

    fn field(&self, key: &str) -> Place {
        self.step(Step::Key(key.to_string()), field_at(&self.at, key))
    }

    fn arm(&self, arm: &str) -> Place {
        self.step(Step::Arm(arm.to_string()), self.at.clone())
    }
}

/// What is taken from a part of the value.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reading {
    /// Everything.
    Whole,
    /// Destinations and named secrets: the part is inside a secret already
    /// listed, or is read a second time as another arm of a union.
    Marks,
    /// As `Marks`, from a schema's `default`: the value does not hold it.
    Default,
}

/// Why a place is a secret.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    Marked,
    /// The schema does not describe it. It is bound as a marked one is, but
    /// does not make its entry one that holds a secret: a key nobody
    /// declared would otherwise free the secret above.
    Undescribed,
    Named,
}

struct Secret {
    order: usize,
    at: String,
    within: Vec<Step>,
    /// Whether something is there.
    held: bool,
    /// Whether a placeholder stands there that pairs with nothing.
    unpaired: bool,
}

struct Marked<'v> {
    order: usize,
    at: String,
    value: &'v Value,
    counts: Destination,
}

#[derive(Default)]
struct Entry<'v> {
    parent: usize,
    link: Option<(Vec<Step>, Id)>,
    at: String,
    /// Whether it holds a secret, marked or named, outside the entries
    /// below it.
    holds: bool,
    secrets: Vec<Secret>,
    names: BTreeMap<Vec<Step>, &'v Value>,
    destinations: BTreeMap<Vec<Step>, Marked<'v>>,
    children: BTreeMap<(Vec<Step>, Id), usize>,
}

/// A value read into its entries, a parent before its children; the first
/// is the whole document.
struct Tree<'v> {
    entries: Vec<Entry<'v>>,
    /// The places already listed as secrets.
    listed: BTreeSet<String>,
    order: usize,
    /// The placeholders put back and those left unpaired, for the submitted
    /// value.
    restored: Option<&'v Restored>,
}

impl<'v> Tree<'v> {
    fn read(
        schema: &'v Value,
        value: &'v Value,
        restored: Option<&'v Restored>,
    ) -> Result<Tree<'v>, ValueError> {
        let mut tree = Tree {
            entries: Vec::from([Entry::default()]),
            listed: BTreeSet::new(),
            order: 0,
            restored,
        };
        let root = Place {
            entry: 0,
            within: Vec::new(),
            at: String::new(),
        };
        tree.node(schema, value, &root, Reading::Whole, 0)?;
        tree.missed();
        Ok(tree)
    }

    fn next(&mut self) -> usize {
        self.order += 1;
        self.order
    }

    /// Lists the placeholders the walk did not meet as secrets: the value
    /// may be read by another arm of a union once a neighbour changed, and
    /// what was put back is a secret under any.
    fn missed(&mut self) {
        let Some(restored) = self.restored else {
            return;
        };
        let missed: Vec<&'v String> = restored
            .left
            .keys()
            .chain(&restored.unpaired)
            .filter(|at| !self.listed.contains(*at))
            .collect();
        for at in missed {
            let entry = (0..self.entries.len())
                .filter(|&i| holds_place(&self.entries[i].at, at))
                .max_by_key(|&i| self.entries[i].at.len())
                .unwrap_or(0);
            let place = Place {
                entry,
                within: Vec::from([Step::Key(at.clone())]),
                at: at.clone(),
            };
            self.secret(&place, Class::Marked, None, true);
        }
    }

    fn secret(&mut self, place: &Place, class: Class, value: Option<&'v Value>, present: bool) {
        if !self.listed.insert(place.at.clone()) {
            return;
        }
        let unpaired = self
            .restored
            .is_some_and(|r| r.unpaired.contains(&place.at));
        let held = !unpaired
            && match (value, self.restored) {
                (Some(value), _) => has_content(value),
                (None, Some(restored)) => restored.left.get(&place.at) == Some(&true),
                (None, None) => false,
            };
        let order = self.next();
        let entry = &mut self.entries[place.entry];
        if let (Class::Named, Some(value)) = (class, value) {
            entry.names.insert(place.within.clone(), value);
        }
        entry.holds |=
            held && present && class != Class::Undescribed && !value.is_some_and(is_blank);
        entry.secrets.push(Secret {
            order,
            at: place.at.clone(),
            within: place.within.clone(),
            held,
            unpaired,
        });
    }

    fn undescribed(&mut self, place: &Place, value: &'v Value, reading: Reading) {
        if reading == Reading::Whole {
            self.secret(place, Class::Undescribed, Some(value), true);
        }
    }

    fn destination(&mut self, place: &Place, value: &'v Value, counts: Destination) {
        let order = self.next();
        self.entries[place.entry]
            .destinations
            .entry(place.within.clone())
            .and_modify(|d| {
                if counts == Destination::Any {
                    d.counts = counts;
                }
            })
            .or_insert_with(|| Marked {
                order,
                at: place.at.clone(),
                value,
                counts,
            });
    }

    /// The entry below `place` known by `id`.
    fn below(&mut self, place: &Place, id: Id, at: String) -> Place {
        let link = (place.within.clone(), id);
        let known = self.entries[place.entry].children.get(&link).copied();
        let entry = known.unwrap_or_else(|| {
            let index = self.entries.len();
            self.entries.push(Entry {
                parent: place.entry,
                link: Some(link.clone()),
                at: at.clone(),
                ..Entry::default()
            });
            self.entries[place.entry].children.insert(link, index);
            index
        });
        Place {
            entry,
            within: Vec::new(),
            at,
        }
    }

    /// Reads `value` as `schema` describes it.
    fn node(
        &mut self,
        schema: &'v Value,
        value: &'v Value,
        place: &Place,
        mut reading: Reading,
        depth: u32,
    ) -> Result<(), ValueError> {
        if depth >= MAX_DEPTH {
            return Err(ValueError::TooDeep);
        }
        if let Some(counts) = destination_of(schema, depth)
            && !is_nothing(value)
        {
            self.destination(place, value, counts);
        }
        // What was put back is a secret, whatever this arm says of it.
        let put_back = reading == Reading::Whole
            && self
                .restored
                .is_some_and(|r| r.left.contains_key(&place.at) || r.unpaired.contains(&place.at));
        if put_back || marks_secret(schema, depth) {
            if reading == Reading::Whole {
                self.secret(place, Class::Marked, Some(value), true);
                reading = Reading::Marks;
            }
        } else if marks_flag(schema, vocab::X_SECRET_NAME, depth) {
            let present = reading != Reading::Default;
            self.secret(place, Class::Named, Some(value), present);
        }
        let kind = Kind::read(Some(schema));
        match kind {
            Kind::List { items, .. } => {
                if let Some(list) = TryAsRef::<List>::try_as_ref(value) {
                    return self.elements(items, list, place, reading, depth);
                }
            }
            Kind::Tuple(owner) => {
                if let Some(list) = TryAsRef::<List>::try_as_ref(value) {
                    let positions = prefix_items(owner);
                    for (i, element) in list.iter().enumerate() {
                        let place = place.step(Step::Key(i.to_string()), at_index(&place.at, i));
                        match positions.get(i) {
                            Some(position) => {
                                self.node(position, element, &place, reading, depth + 1)?;
                            }
                            None if is_container(element) => {
                                self.undescribed(&place, element, reading);
                            }
                            None => {}
                        }
                    }
                    return Ok(());
                }
            }
            Kind::MapOf(owner) => {
                if let Some(map) = TryAsRef::<Map>::try_as_ref(value) {
                    for entry in map {
                        let (key, value) = (entry.key(), entry.value());
                        let at = entry_at(&place.at, key);
                        match undeclared(owner) {
                            Some(s) => self.keyed(s, key, value, place, at, reading, depth)?,
                            None => {
                                let place = place.step(Step::Key(key.to_string()), at);
                                self.undescribed(&place, value, reading);
                            }
                        }
                    }
                    return Ok(());
                }
            }
            Kind::Map(owner) => {
                if let Some(map) = TryAsRef::<Map>::try_as_ref(value) {
                    let extra = undeclared(owner);
                    for entry in map {
                        let (key, value) = (entry.key(), entry.value());
                        match declared_part(kind, None, key) {
                            Part::Described(field) => {
                                self.node(field, value, &place.field(key), reading, depth + 1)?;
                            }
                            _ => match extra {
                                Some(s) => {
                                    let at = field_at(&place.at, key);
                                    self.keyed(s, key, value, place, at, reading, depth)?;
                                }
                                None => self.undescribed(&place.field(key), value, reading),
                            },
                        }
                    }
                    for field in kind.fields().filter(|f| !map.contains_key(f.key())) {
                        let place = place.field(field.key());
                        self.absent(field.as_value(), &place, depth + 1)?;
                    }
                    return Ok(());
                }
            }
            Kind::Variant { tag, .. } => {
                if let Some(map) = TryAsRef::<Map>::try_as_ref(value) {
                    let arm = chosen_arm(kind, tag, map);
                    let inside = place.arm(arm.map_or("", |arm| arm.value()));
                    for entry in map {
                        let (key, value) = (entry.key(), entry.value());
                        let place = inside.field(key);
                        match variant_part(tag, arm, key, value) {
                            Part::Keep => {}
                            Part::Described(field) => {
                                self.node(field, value, &place, reading, depth + 1)?;
                            }
                            Part::Hide => self.undescribed(&place, value, reading),
                        }
                    }
                    for field in arm.into_iter().flat_map(|arm| arm.fields()) {
                        if !map.contains_key(field.key()) {
                            let place = inside.field(field.key());
                            self.absent(field.as_value(), &place, depth + 1)?;
                        }
                    }
                    return Ok(());
                }
            }
            Kind::Union(any_of) => {
                return self.union(arms_of(any_of), value, place, reading, depth);
            }
            // Its definition may carry any mark.
            Kind::Unknown(vocab::REF) => {
                self.undescribed(place, value, reading);
                return Ok(());
            }
            _ => {}
        }
        if is_container(value) {
            self.undescribed(place, value, reading);
        }
        Ok(())
    }

    /// A list's elements, each an entry unless it is a bare secret.
    fn elements(
        &mut self,
        items: &'v Value,
        list: &'v List,
        place: &Place,
        reading: Reading,
        depth: u32,
    ) -> Result<(), ValueError> {
        let bare = is_bare(items, depth);
        let mut names = names(items, &list[..])?;
        for (i, element) in list.iter().enumerate() {
            let at = at_index(&place.at, i);
            let place = if bare {
                place.step(Step::Key(i.to_string()), at)
            } else {
                let id = match &mut names {
                    None => Id::Index(i),
                    Some(names) => names[i].take().map_or(Id::Nameless(i), Id::Name),
                };
                self.below(place, id, at)
            };
            self.node(items, element, &place, reading, depth + 1)?;
        }
        Ok(())
    }

    /// The value under a key that is data, an entry unless it is a bare
    /// secret.
    #[allow(clippy::too_many_arguments)]
    fn keyed(
        &mut self,
        schema: &'v Value,
        key: &str,
        value: &'v Value,
        place: &Place,
        at: String,
        reading: Reading,
        depth: u32,
    ) -> Result<(), ValueError> {
        let place = if is_bare(schema, depth) {
            place.step(Step::Key(key.to_string()), at)
        } else {
            self.below(place, Id::Key(key.to_string()), at)
        };
        self.node(schema, value, &place, reading, depth + 1)
    }

    /// A value under several schemas. Its secrets are read as
    /// [`redact`](super::redact()) reads them, and its destinations from every
    /// arm accepting it; from every arm there is when none does, since
    /// nothing says which was meant.
    fn union(
        &mut self,
        arms: &'v [Value],
        value: &'v Value,
        place: &Place,
        reading: Reading,
        depth: u32,
    ) -> Result<(), ValueError> {
        let mut accepting: Vec<&'v Value> = arms.iter().filter(|a| accepts(a, value)).collect();
        let mut first = reading;
        if accepting.is_empty() {
            if is_container(value) {
                self.undescribed(place, value, reading);
            }
            accepting = arms.iter().collect();
            first = marks_only(reading);
        } else if reading == Reading::Whole {
            if accepting.iter().any(|arm| marks_secret(arm, depth + 1)) {
                self.secret(place, Class::Marked, Some(value), true);
                first = Reading::Marks;
            } else if !redacted_alike(&accepting, value)? {
                self.undescribed(place, value, reading);
                first = Reading::Marks;
            }
        }
        for (i, arm) in accepting.into_iter().enumerate() {
            let reading = if i == 0 { first } else { marks_only(reading) };
            self.node(arm, value, place, reading, depth + 1)?;
        }
        Ok(())
    }

    /// A field the value leaves out: what its schema's `default` says is
    /// there. An optional record left out is not there at all; one that is
    /// not optional reads as its fields' own defaults.
    fn absent(&mut self, schema: &'v Value, place: &Place, depth: u32) -> Result<(), ValueError> {
        if depth >= MAX_DEPTH {
            return Ok(());
        }
        if let Some(default) = default_of(schema) {
            return self.node(schema, default, place, Reading::Default, depth);
        }
        let kind = Kind::read(Some(schema));
        if matches!(kind, Kind::Map(_)) && !is_nullable(schema) {
            for field in kind.fields() {
                self.absent(field.as_value(), &place.field(field.key()), depth + 1)?;
            }
        }
        Ok(())
    }
}

fn marks_only(reading: Reading) -> Reading {
    match reading {
        Reading::Whole => Reading::Marks,
        other => other,
    }
}

/// Whether what `schema` describes is itself a secret or the name of one,
/// and so belongs to the entry holding it. One that is a destination as
/// well stays an entry: it decides for itself alone.
fn is_bare(schema: &Value, depth: u32) -> bool {
    (marks_secret(schema, depth) || marks_flag(schema, vocab::X_SECRET_NAME, depth))
        && destination_of(schema, depth).is_none()
}

/// Whether every arm hides the same parts of `value`.
fn redacted_alike(arms: &[&Value], value: &Value) -> Result<bool, ValueError> {
    let [first, rest @ ..] = arms else {
        return Ok(true);
    };
    if rest.is_empty() {
        return Ok(true);
    }
    let alloc = Alloc::wiping();
    let shown = redact_node(first, value, "", alloc)?;
    for arm in rest {
        if redact_node(arm, value, "", alloc)? != shown {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Whether the place `at` is `entry` or inside it.
fn holds_place(entry: &str, at: &str) -> bool {
    entry.is_empty()
        || at
            .strip_prefix(entry)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '[']))
}

// --- comparing two trees ---------------------------------------------------

/// A destination that changed. Those of the submitted value come first, in
/// its order, then those only the stored one had.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Cause {
    gone: bool,
    order: usize,
    at: String,
}

/// The first two causes: the second answers for a secret that is its own
/// destination.
#[derive(Clone, Default)]
struct Causes(Vec<Cause>);

impl Causes {
    fn add(&mut self, more: &Causes) {
        self.0.extend(more.0.iter().cloned());
        self.0.sort();
        self.0.dedup();
        self.0.truncate(2);
    }

    fn of(&self, secret: &str) -> Option<&Cause> {
        self.0.iter().find(|cause| cause.at != secret)
    }
}

/// The destinations of `entry` that differ from those of its counterpart
/// `was`, all of them when it has none.
fn differing(entry: &Entry<'_>, was: Option<&Entry<'_>>) -> Causes {
    let mut out = Vec::new();
    for (within, now) in &entry.destinations {
        let same = was
            .and_then(|w| w.destinations.get(within))
            .is_some_and(|w| unchanged(now.counts, now.value, w.value));
        if !same {
            out.push(Cause {
                gone: false,
                order: now.order,
                at: now.at.clone(),
            });
        }
    }
    for (within, old) in was.into_iter().flat_map(|w| &w.destinations) {
        if !entry.destinations.contains_key(within) {
            let at = within.iter().fold(entry.at.clone(), |at, step| match step {
                Step::Key(key) => field_at(&at, key),
                Step::Arm(_) => at,
            });
            out.push(Cause {
                gone: true,
                order: old.order,
                at,
            });
        }
    }
    let mut causes = Causes::default();
    causes.add(&Causes(out));
    causes
}

/// Every secret of the submitted value (as restored) that a changed
/// destination binds, in the document's order. See
/// [`destinations_changed`].
pub(super) fn changes(
    schema: &Value,
    restored: &Restored,
    stored: &Value,
) -> Result<Vec<Found>, ValueError> {
    let now = Tree::read(schema, &restored.value, Some(restored))?;
    let was = Tree::read(schema, stored, None)?;
    let (now, was) = (&now.entries, &was.entries);

    // Each entry's counterpart: below its parent's, under the same key,
    // name or index.
    let mut pair: Vec<Option<usize>> = Vec::with_capacity(now.len());
    for entry in now {
        pair.push(match &entry.link {
            None => Some(0),
            Some((_, Id::Nameless(_))) => None,
            Some(link) => pair[entry.parent].and_then(|p| was[p].children.get(link).copied()),
        });
    }
    let stored_of = |i: usize| pair[i].map(|p| &was[p]);

    // What binds each entry's secrets: its own destinations and those
    // above, then those below that fall back to it.
    let mut binding: Vec<Causes> = Vec::with_capacity(now.len());
    for (i, entry) in now.iter().enumerate() {
        let mut causes = differing(entry, stored_of(i));
        if entry.link.is_some() {
            causes.add(&binding[entry.parent]);
        }
        binding.push(causes);
    }
    for (i, entry) in now.iter().enumerate() {
        if entry.holds || entry.link.is_none() {
            continue;
        }
        let moved = differing(entry, stored_of(i));
        let new = differing(entry, None);
        // Whether the stored entry fell back this far too.
        let mut reached = stored_of(i).is_some_and(|w| !w.holds);
        let mut above = entry.parent;
        loop {
            binding[above].add(if reached { &moved } else { &new });
            if now[above].holds || now[above].link.is_none() {
                break;
            }
            reached &= stored_of(above).is_some_and(|w| !w.holds);
            above = now[above].parent;
        }
    }

    let mut found: Vec<(usize, Found)> = Vec::new();
    for (i, entry) in now.iter().enumerate() {
        for secret in &entry.secrets {
            let by = if secret.unpaired {
                None
            } else if !secret.held {
                continue;
            } else if let Some(cause) = binding[i].of(&secret.at) {
                Some(cause.at.clone())
            } else if entry.names.get(&secret.within)
                != stored_of(i).and_then(|w| w.names.get(&secret.within))
            {
                // Neither has a name for a held secret, so only a named one
                // differs.
                Some(secret.at.clone())
            } else {
                continue;
            };
            let left = secret.unpaired || restored.left.contains_key(&secret.at);
            let key = secret.at.clone();
            let bound = Bound { key, by };
            found.push((secret.order, Found { bound, left }));
        }
    }
    found.sort_by_key(|(order, _)| *order);
    Ok(found.into_iter().map(|(_, found)| found).collect())
}

// --- comparing two destinations --------------------------------------------

fn unchanged(counts: Destination, now: &Value, was: &Value) -> bool {
    // A page or a format may hand a map back with its keys in another order.
    if now.same_pairs(was) {
        return true;
    }
    if counts == Destination::Any {
        return false;
    }
    let origin = |v| TryAsRef::<str>::try_as_ref(v).and_then(origin);
    matches!((origin(now), origin(was)), (Some(now), Some(was)) if now == was)
}

/// The scheme, the user part, and the host with its port of an absolute
/// URL. The scheme and the host are lowercase, everything else is as
/// written: a default port written out differs from none.
///
/// `None` for anything another reader could take for a different address:
/// no `scheme://`, an empty host, a character RFC 3986 does not allow
/// (a space, a control character, a backslash), a second `@`.
fn origin(url: &str) -> Option<(String, Option<&str>, String)> {
    let allowed = |b: u8| b.is_ascii_graphic() && !b"\"<>\\^`{|}".contains(&b);
    if !url.bytes().all(allowed) {
        return None;
    }
    let (scheme, rest) = url.split_once("://")?;
    let named = scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"+-.".contains(&b));
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..end];
    let (user, host) = match authority.split_once('@') {
        Some((user, host)) => (Some(user), host),
        None => (None, authority),
    };
    let reads = named && !host.contains('@') && !host.is_empty() && !host.starts_with(':');
    reads.then(|| (scheme.to_ascii_lowercase(), user, host.to_ascii_lowercase()))
}
