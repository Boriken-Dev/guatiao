// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Which stored element of a list each submitted element is.
//!
//! [`unredact`](super::unredact) and
//! [`destinations_changed`](super::destinations_changed) answer from this
//! one pairing.
//!
//! **A list whose elements mark a field `x-identity`** pairs by that name.
//!
//! **Any other list** pairs by *content*: what [`redact`](super::redact())
//! shows of an element, leaving out what says nothing. A key the schema does
//! not declare is no part of it, and a declared key that is left out, holds
//! nothing or holds its default is one and the same. No secret is part of
//! it, so no answer tells whether two secrets are equal.
//!
//! 1. A content that one stored and one submitted element have pairs those
//!    two, wherever they stand. A content that several have pairs each with
//!    the element at its own place, only when those places are the same in
//!    both lists. When they are not, the submitted ones that hold no
//!    placeholder are left out, as they ask for nothing stored; when that
//!    does not make the places the same, none of them pairs.
//! 2. Then, when exactly one stored and one submitted element are left and
//!    both stand at one place, they pair.
//! 3. Everything else pairs with nothing.

#![forbid(unsafe_code)]

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec;
use alloc::vec::Vec;

use super::destinations::{arms_of, default_of, has_content};
use super::read::{Kind, prefix_items};
use super::redact::{chosen_arm, marks_flag, marks_secret, redact_node, undeclared};
use super::validate::accepts;
use super::vocab;
use crate::value::alloc::Alloc;
use crate::value::convert::{ToValue, TryAsRef};
use crate::value::error::{MAX_DEPTH, ValueError};
use crate::value::types::{List, Map, Value};
use crate::value::wipe::Wipe;
use crate::value::wire::to_bytes_exact;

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
/// themselves.
pub(super) fn names(
    items: &Value,
    list: &[Value],
) -> Result<Option<Vec<Option<Vec<u8>>>>, ValueError> {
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
/// `stored`, as the module says.
pub(super) fn pairs(
    items: &Value,
    submitted: &[Value],
    stored: &[Value],
    placeholder: &str,
) -> Result<Vec<Option<usize>>, ValueError> {
    let (Some(ours), Some(theirs)) = (names(items, submitted)?, names(items, stored)?) else {
        return by_content(items, submitted, stored, placeholder);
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

/// The places of the elements of one content, stored and submitted.
#[derive(Default)]
struct Group {
    stored: Vec<usize>,
    submitted: Vec<usize>,
    /// Those of `submitted` that hold a placeholder.
    asking: Vec<usize>,
}

impl Group {
    /// The submitted elements that pair, in order, with those stored.
    fn pairing(&self) -> &[usize] {
        [&self.submitted, &self.asking]
            .into_iter()
            .find(|ours| **ours == self.stored || (ours.len() == 1 && self.stored.len() == 1))
            .map_or(&[], Vec::as_slice)
    }
}

/// Whether `placeholder` stands anywhere in `value`; a value too deep to
/// look through is taken to hold one.
fn asks(value: &Value, placeholder: &str, depth: u32) -> bool {
    if depth >= MAX_DEPTH {
        return true;
    }
    if let Some(map) = TryAsRef::<Map>::try_as_ref(value) {
        return map
            .iter()
            .any(|entry| asks(entry.value(), placeholder, depth + 1));
    }
    if let Some(list) = TryAsRef::<List>::try_as_ref(value) {
        return list
            .iter()
            .any(|element| asks(element, placeholder, depth + 1));
    }
    TryAsRef::<str>::try_as_ref(value) == Some(placeholder)
}

/// [`pairs`] for a list whose elements do not name themselves.
fn by_content(
    items: &Value,
    submitted: &[Value],
    stored: &[Value],
    placeholder: &str,
) -> Result<Vec<Option<usize>>, ValueError> {
    let content = Content {
        placeholder,
        alloc: Alloc::wiping(),
    };
    let shown = |element| redact_node(items, element, placeholder, content.alloc);
    let mut groups: BTreeMap<Vec<u8>, Group> = BTreeMap::new();
    for (i, element) in stored.iter().enumerate() {
        let shown = shown(element)?;
        let key = content.bytes(items, &shown, &shown)?;
        groups.entry(key).or_default().stored.push(i);
    }
    for (i, element) in submitted.iter().enumerate() {
        // An element sent back as it was shown has the content it was shown
        // with, even where the schema reads a placeholder another way than
        // the secret it stands for. These bytes may hold a secret typed new.
        let mut key = content.bytes(items, element, element)?;
        if !groups.contains_key(&key) {
            key.wipe();
            key = content.bytes(items, &shown(element)?, element)?;
        }
        if let Some(group) = groups.get_mut(&key) {
            group.submitted.push(i);
            if asks(element, placeholder, 0) {
                group.asking.push(i);
            }
        }
        key.wipe();
    }

    let mut pair = vec![None; submitted.len()];
    let mut taken = vec![false; stored.len()];
    for group in groups.values() {
        for (&ours, &theirs) in group.pairing().iter().zip(&group.stored) {
            pair[ours] = Some(theirs);
            taken[theirs] = true;
        }
    }
    let mut ours = (0..submitted.len()).filter(|&i| pair[i].is_none());
    let mut theirs = (0..stored.len()).filter(|&i| !taken[i]);
    let left = (ours.next(), ours.next(), theirs.next(), theirs.next());
    if let (Some(i), None, Some(j), None) = left
        && i == j
    {
        pair[i] = Some(j);
    }
    Ok(pair)
}

/// What becomes of one key of a map in a content.
enum Entry<'s> {
    /// A declared field, left out when it says nothing.
    Field(&'s Value),
    /// The value under a key that is data.
    Data(&'s Value),
    /// A variant's discriminant.
    Tag,
    /// Not declared: no part of the content.
    Undeclared,
}

/// Builds what an element is compared by.
///
/// Every step reads two values: `shown`, what the content is made of, and
/// `given`, the same place as its holder wrote it, which says whether
/// anything is there. `redact` shows a placeholder for a secret written as
/// empty text, so the two differ for a submitted element.
struct Content<'p> {
    placeholder: &'p str,
    alloc: Alloc,
}

impl Content<'_> {
    fn bytes(&self, schema: &Value, shown: &Value, given: &Value) -> Result<Vec<u8>, ValueError> {
        to_bytes_exact(&self.node(schema, shown, given, 0)?)
    }

    fn node(
        &self,
        schema: &Value,
        shown: &Value,
        given: &Value,
        depth: u32,
    ) -> Result<Value, ValueError> {
        if depth >= MAX_DEPTH {
            return Err(ValueError::TooDeep);
        }
        if marks_secret(schema, depth) {
            return self.sorted(shown, depth);
        }
        let kind = Kind::read(Some(schema));
        match kind {
            Kind::List { items, .. } => self.list(shown, given, |_| Some(items), depth),
            Kind::Tuple(owner) => {
                let positions = prefix_items(owner);
                self.list(shown, given, |i| positions.get(i), depth)
            }
            Kind::MapOf(owner) | Kind::Map(owner) => {
                let extra = undeclared(owner);
                self.map(shown, given, depth, |key| {
                    match kind.fields().find(|f| f.key() == key) {
                        Some(field) => Entry::Field(field.as_value()),
                        None => extra.map_or(Entry::Undeclared, Entry::Data),
                    }
                })
            }
            Kind::Variant { tag, .. } => {
                let arm =
                    TryAsRef::<Map>::try_as_ref(shown).and_then(|map| chosen_arm(kind, tag, map));
                self.map(shown, given, depth, |key| {
                    if key == tag {
                        return Entry::Tag;
                    }
                    let Some(arm) = arm else {
                        return Entry::Undeclared;
                    };
                    match arm.fields().find(|f| f.key() == key) {
                        Some(field) => Entry::Field(field.as_value()),
                        None => undeclared(arm.schema()).map_or(Entry::Undeclared, Entry::Data),
                    }
                })
            }
            Kind::Union(any_of) => match arms_of(any_of).iter().find(|a| accepts(a, shown)) {
                Some(arm) => self.node(arm, shown, given, depth + 1),
                None => self.sorted(shown, depth),
            },
            _ => self.sorted(shown, depth),
        }
    }

    /// Whether a declared field holding `given` is the same as one left out.
    fn says_nothing(&self, schema: &Value, given: &Value, depth: u32) -> Result<bool, ValueError> {
        if TryAsRef::<str>::try_as_ref(given) == Some(self.placeholder) {
            return Ok(false);
        }
        if !has_content(given) {
            return Ok(true);
        }
        let Some(default) = default_of(schema) else {
            return Ok(false);
        };
        Ok(
            self.node(schema, given, given, depth)?
                == self.node(schema, default, default, depth)?,
        )
    }

    fn list<'s>(
        &self,
        shown: &Value,
        given: &Value,
        items: impl Fn(usize) -> Option<&'s Value>,
        depth: u32,
    ) -> Result<Value, ValueError> {
        let (Some(list), Some(written)) = (
            TryAsRef::<List>::try_as_ref(shown),
            TryAsRef::<List>::try_as_ref(given),
        ) else {
            return self.sorted(shown, depth);
        };
        let mut out = List::new_in(self.alloc);
        for (i, element) in list.iter().enumerate() {
            let written = written.get(i).unwrap_or(element);
            let element = match items(i) {
                Some(schema) => self.node(schema, element, written, depth + 1)?,
                None => self.sorted(element, depth + 1)?,
            };
            out.push_in(element, self.alloc)?;
        }
        Ok(out.into())
    }

    fn map<'s>(
        &self,
        shown: &Value,
        given: &Value,
        depth: u32,
        entry: impl Fn(&str) -> Entry<'s>,
    ) -> Result<Value, ValueError> {
        let (Some(map), Some(written)) = (
            TryAsRef::<Map>::try_as_ref(shown),
            TryAsRef::<Map>::try_as_ref(given),
        ) else {
            return self.sorted(shown, depth);
        };
        let mut keys: Vec<(&str, &Value)> = map.iter().map(|e| (e.key(), e.value())).collect();
        keys.sort_unstable_by_key(|&(key, _)| key);
        let mut out = Map::new_in(self.alloc);
        for (key, value) in keys {
            let written = written.get(key).unwrap_or(value);
            let child = match entry(key) {
                Entry::Undeclared => continue,
                Entry::Tag => self.sorted(value, depth + 1)?,
                Entry::Data(schema) => self.node(schema, value, written, depth + 1)?,
                Entry::Field(schema) => {
                    if self.says_nothing(schema, written, depth + 1)? {
                        continue;
                    }
                    let child = self.node(schema, value, written, depth + 1)?;
                    // A record of nothing but defaults is one left out.
                    if TryAsRef::<Map>::try_as_ref(&child).is_some_and(Map::is_empty) {
                        continue;
                    }
                    child
                }
            };
            out.set_in(key, child, self.alloc)?;
        }
        Ok(out.into())
    }

    /// A copy with every map's keys in order: two maps of the same pairs are
    /// one content.
    fn sorted(&self, value: &Value, depth: u32) -> Result<Value, ValueError> {
        if depth >= MAX_DEPTH {
            return Err(ValueError::TooDeep);
        }
        if let Some(map) = TryAsRef::<Map>::try_as_ref(value) {
            let mut keys: Vec<(&str, &Value)> = map.iter().map(|e| (e.key(), e.value())).collect();
            keys.sort_unstable_by_key(|&(key, _)| key);
            let mut out = Map::new_in(self.alloc);
            for (key, value) in keys {
                out.set_in(key, self.sorted(value, depth + 1)?, self.alloc)?;
            }
            return Ok(out.into());
        }
        if let Some(list) = TryAsRef::<List>::try_as_ref(value) {
            let mut out = List::new_in(self.alloc);
            for element in list.iter() {
                out.push_in(self.sorted(element, depth + 1)?, self.alloc)?;
            }
            return Ok(out.into());
        }
        value.to_value_in(self.alloc)
    }
}
