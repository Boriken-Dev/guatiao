// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Hiding a value's secrets by what its schema says.
//!
//! A field marked `x-sensitive` (or JSON Schema's `writeOnly`) is one
//! nobody prints, and a value that is about to be logged, shown or sent to
//! a support request holds such fields at any depth: inside a nested
//! object, in every element of a list, in the payload of a variant's
//! selected arm. [`redact`] walks the value with its schema and returns a
//! copy with each of them replaced; [`secret_places`] says where they stand.
//!
//! **Where the schema stops describing the value, the value is hidden**,
//! because a secret may be there and nothing says it is not: a key the
//! schema does not declare, a container where the schema names a scalar, a
//! variant whose discriminant names no arm, a union no arm accepts, and
//! the contents of a kind this build does not read. A scalar of an
//! unreadable kind is kept, since only a mark makes a scalar secret.
//!
//! A form shows a value through [`redact`], and what comes back from it
//! holds the placeholder wherever the person left a secret alone.
//! [`unredact`] is the other half: it puts the stored secrets back before
//! the submitted value is checked and kept.
//!
//! **A stored secret does not follow a changed destination.** Somebody who
//! may edit a form but not read its password could otherwise change the
//! host beside it and have the password sent there. A field marked
//! `x-destination` binds the secrets of its entry, and [`unredact`] refuses
//! to put one back when it changed. What binds what is in
//! [`destinations`](super::destinations_changed)' module; what this does
//! not protect is the first thing [`unredact`] says.

#![forbid(unsafe_code)]

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use super::destinations::{Bound, arms_of, changes, entry_at, field_at, has_content, holds_place};
use super::pairing::pairs;
use super::read::{ArmRef, Destination, Kind, SchemaRef, peel_once, prefix_items};
use super::validate::{accepts, at_index};
use super::vocab;
use crate::value::alloc::Alloc;
use crate::value::convert::{ToValue, TryAsRef};
use crate::value::error::{MAX_DEPTH, ValueError};
use crate::value::read::bool_or;
use crate::value::types::{List, Map, Tag, Text, Value};

/// A copy of `value` with every secret replaced by `placeholder`.
///
/// A value is a secret when its field's schema sets `x-sensitive` or
/// `writeOnly`, at any depth -- inside a nested object, in every element
/// of a list, in the selected arm of a variant, on the schema an optional
/// wraps (`anyOf: [X, null]`) or on any member of an `allOf` -- whatever it
/// holds (a null included, so the copy does not say whether one was set).
/// A value a union accepts is a secret when **any** arm accepting it is
/// marked, and is hidden whole when the accepting arms would redact it
/// differently.
///
/// **Where the schema stops describing the value, the value is hidden**,
/// because a secret may be there and nothing says it is not: a key the
/// schema does not declare, a container where it names a scalar, a variant
/// whose discriminant names no arm or is not text, a union no arm accepts,
/// and the contents of a kind this build does not read. A scalar of an
/// unreadable kind is kept, since only a mark makes a scalar secret --
/// except under a `$ref`, where the mark may be on the definition: **run
/// [`inline_refs`](super::inline_refs) first**, or everything under a
/// reference is hidden.
///
/// Built with the crate's allocator; [`redact_in`] names one.
///
/// # Errors
///
/// [`ValueError::TooDeep`] for a value nested past `MAX_DEPTH`, and the
/// allocator's refusal.
pub fn redact(
    schema: SchemaRef<'_>,
    value: &Value,
    placeholder: &str,
) -> Result<Value, ValueError> {
    redact_in(schema, value, placeholder, Alloc::rust())
}

/// [`redact`], building the copy through `alloc`.
pub fn redact_in(
    schema: SchemaRef<'_>,
    value: &Value,
    placeholder: &str,
    alloc: Alloc,
) -> Result<Value, ValueError> {
    redact_node(schema.as_value(), value, placeholder, alloc)
}

/// One place of a value that [`redact`] hides, as [`secret_places`] answers
/// it. Its `Debug` leaves the value out.
#[derive(Clone)]
pub struct SecretPlace<'v> {
    /// Where it is, in `guatiao-intake`'s grammar (`relays[0].key`), as a
    /// [`ValidationError`](super::ValidationError) spells a path; empty for
    /// the whole value.
    pub key: String,
    /// What is there: a record or a list when the secret is one.
    pub value: &'v Value,
    /// Whether the schema marks it a secret. `false` where nothing describes
    /// it: a key not declared, a value no arm takes, a container where a
    /// scalar is named.
    pub declared: bool,
}

impl core::fmt::Debug for SecretPlace<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("SecretPlace")
            .field("key", &self.key)
            .field("declared", &self.declared)
            .finish_non_exhaustive()
    }
}

/// Where the secrets of `value` stand: each place [`redact`] replaces, in
/// the document's order, whatever it holds, a null included.
///
/// For a host that keeps secrets apart from the settings, taking each out
/// when they are saved and putting it back when they are used. A secret that
/// is a record or a list is one place. A value that several arms of a union
/// accept and would hide differently is one place too, `declared` when any of
/// them marks a secret in it. **Run [`inline_refs`](super::inline_refs)
/// first**: everything under a reference is a place not declared.
///
/// # Errors
///
/// [`ValueError::TooDeep`] for a value nested past `MAX_DEPTH`.
pub fn secret_places<'v>(
    schema: SchemaRef<'_>,
    value: &'v Value,
) -> Result<Vec<SecretPlace<'v>>, ValueError> {
    hidden(schema.as_value(), value, Some(""))
}

/// `places` as a value: `[{key, declared}]`.
pub(crate) fn places_value(places: &[SecretPlace<'_>], alloc: Alloc) -> Result<Value, ValueError> {
    let mut out = List::new_in(alloc);
    for place in places {
        let mut entry = Map::new_in(alloc);
        entry.set_in("key", Text::new_in(alloc, &place.key)?, alloc)?;
        entry.set_in("declared", place.declared, alloc)?;
        out.push_in(entry, alloc)?;
    }
    Ok(out.into())
}

/// What is hidden of `value` as the schema node `schema` describes it, each
/// place with its path below `at` when that is given.
fn hidden<'v>(
    schema: &Value,
    value: &'v Value,
    at: Option<&str>,
) -> Result<Vec<SecretPlace<'v>>, ValueError> {
    let mut finder = Finder { places: Vec::new() };
    finder.node(schema, value, at, 0)?;
    Ok(finder.places)
}

struct Finder<'v> {
    places: Vec<SecretPlace<'v>>,
}

/// What becomes of one entry of a map.
pub(super) enum Part<'s> {
    /// It is not data (a variant's discriminant): copied as it is.
    Keep,
    /// It is described by this schema.
    Described(&'s Value),
    /// Nothing describes it.
    Hide,
}

/// Whether a schema sets `key` to `true`, by itself.
fn flag(schema: &Value, key: &str) -> bool {
    bool_or(
        TryAsRef::<Map>::try_as_ref(schema).and_then(|m| m.get(key)),
        false,
    )
}

/// The text a schema holds under `key`, by itself.
fn keyword<'s>(schema: &'s Value, key: &str) -> Option<&'s str> {
    TryAsRef::<Map>::try_as_ref(schema)
        .and_then(|m| m.get(key))
        .and_then(TryAsRef::<str>::try_as_ref)
}

/// Whether a schema marks its value as a secret, as [`marked`] finds one.
pub(super) fn marks_secret(schema: &Value, depth: u32) -> bool {
    marked(schema, depth, &|k| {
        flag(k, vocab::X_SENSITIVE) || flag(k, vocab::WRITE_ONLY)
    })
}

/// Whether a schema sets `key` to `true`, as [`marked`] finds a mark.
pub(super) fn marks_flag(schema: &Value, key: &str, depth: u32) -> bool {
    marked(schema, depth, &|k| flag(k, key))
}

/// The `x-destination` of a schema, as [`marked`] finds a mark; the
/// stricter of two.
pub(super) fn destination_of(schema: &Value, depth: u32) -> Option<Destination> {
    if marks_flag(schema, vocab::X_DESTINATION, depth) {
        return Some(Destination::Any);
    }
    let says = |key, text| marked(schema, depth, &|k| keyword(k, key) == Some(text));
    says(vocab::X_DESTINATION, vocab::DESTINATION_ORIGIN).then(|| {
        if says(vocab::FORMAT, "uri") {
            Destination::Origin
        } else {
            Destination::Any
        }
    })
}

/// Whether a schema carries a mark: by itself, on any member of an `allOf`
/// (every member describes the whole value), or on what an optional or a
/// lone `allOf` wraps. Past the depth bound, assumed so.
fn marked(schema: &Value, depth: u32, mark: &dyn Fn(&Value) -> bool) -> bool {
    if depth >= MAX_DEPTH {
        return true;
    }
    let mut k = schema;
    loop {
        if mark(k) {
            return true;
        }
        let members = TryAsRef::<Map>::try_as_ref(k)
            .and_then(|m| m.get(vocab::ALL_OF))
            .and_then(TryAsRef::<List>::try_as_ref)
            .map(|list| &list[..])
            .unwrap_or(&[]);
        if members.iter().any(|m| marked(m, depth + 1, mark)) {
            return true;
        }
        match peel_once(k) {
            Some(inner) => k = inner,
            None => return false,
        }
    }
}

/// How an object's entry is described: by the field of that name, else by
/// what the object gives undeclared keys (`extra`), else by nothing.
pub(super) fn declared_part<'s>(kind: Kind<'s>, extra: Option<&'s Value>, key: &str) -> Part<'s> {
    match kind.fields().find(|f| f.key() == key) {
        Some(field) => Part::Described(field.as_value()),
        None => extra.map_or(Part::Hide, Part::Described),
    }
}

/// The arm of a variant that `map`'s discriminant names. Only a
/// discriminant that is text names an arm.
pub(super) fn chosen_arm<'s>(kind: Kind<'s>, tag: &str, map: &Map) -> Option<ArmRef<'s>> {
    let chosen = map.get(tag).and_then(TryAsRef::<str>::try_as_ref)?;
    kind.arms().find(|a| a.value() == chosen)
}

/// How an entry of a variant's map is described, given the arm its
/// discriminant chose: the discriminant is kept when it is text (anything
/// else under the tag's key is data nothing describes), the arm's fields
/// are described, and every other key by what the arm gives undeclared
/// keys, if anything.
pub(super) fn variant_part<'s>(
    tag: &str,
    arm: Option<ArmRef<'s>>,
    key: &str,
    entry: &Value,
) -> Part<'s> {
    if key == tag {
        return if TryAsRef::<str>::try_as_ref(entry).is_some() {
            Part::Keep
        } else {
            Part::Hide
        };
    }
    let Some(arm) = arm else {
        return Part::Hide;
    };
    match arm.fields().find(|f| f.key() == key) {
        Some(field) => Part::Described(field.as_value()),
        None => undeclared(arm.schema()).map_or(Part::Hide, Part::Described),
    }
}

pub(super) fn is_container(value: &Value) -> bool {
    matches!(value.tag(), Ok(Tag::GUATIAO_MAP | Tag::GUATIAO_LIST))
}

/// The schema an object gives a key it does not declare: its
/// `additionalProperties`, when that is a schema.
pub(super) fn undeclared(owner: &Value) -> Option<&Value> {
    TryAsRef::<Map>::try_as_ref(owner)
        .and_then(|m| m.get(vocab::ADDITIONAL_PROPERTIES))
        .filter(|v| TryAsRef::<Map>::try_as_ref(*v).is_some())
}

impl<'v> Finder<'v> {
    fn hide(&mut self, value: &'v Value, at: Option<&str>, declared: bool) {
        self.places.push(SecretPlace {
            key: at.unwrap_or_default().to_string(),
            value,
            declared,
        });
    }

    /// Finds what is hidden of `value` as `schema` describes it. `at` is
    /// where it is, when the places are to say so.
    fn node(
        &mut self,
        schema: &Value,
        value: &'v Value,
        at: Option<&str>,
        depth: u32,
    ) -> Result<(), ValueError> {
        if depth >= MAX_DEPTH {
            return Err(ValueError::TooDeep);
        }
        if marks_secret(schema, depth) {
            self.hide(value, at, true);
            return Ok(());
        }
        let kind = Kind::read(Some(schema));
        match kind {
            Kind::List { items, .. } => {
                if let Some(elements) = TryAsRef::<List>::try_as_ref(value) {
                    for (i, element) in elements.iter().enumerate() {
                        let at = at.map(|at| at_index(at, i));
                        self.node(items, element, at.as_deref(), depth + 1)?;
                    }
                    return Ok(());
                }
            }
            Kind::Tuple(owner) => {
                if let Some(elements) = TryAsRef::<List>::try_as_ref(value) {
                    let positions = prefix_items(owner);
                    for (i, element) in elements.iter().enumerate() {
                        let at = at.map(|at| at_index(at, i));
                        match positions.get(i) {
                            Some(position) => {
                                self.node(position, element, at.as_deref(), depth + 1)?;
                            }
                            // An element past the positions is described by
                            // nothing.
                            None => self.fallback(element, at.as_deref()),
                        }
                    }
                    return Ok(());
                }
            }
            Kind::MapOf(owner) | Kind::Map(owner) => {
                if let Some(map) = TryAsRef::<Map>::try_as_ref(value) {
                    let extra = undeclared(owner);
                    let part = |key: &str, _: &Value| declared_part(kind, extra, key);
                    return self.entries(map, at, key_spelling(kind), depth, part);
                }
            }
            Kind::Variant { tag, .. } => {
                if let Some(map) = TryAsRef::<Map>::try_as_ref(value) {
                    let arm = chosen_arm(kind, tag, map);
                    let part = |key: &str, entry: &Value| variant_part(tag, arm, key, entry);
                    return self.entries(map, at, field_at, depth, part);
                }
            }
            Kind::Union(any_of) => return self.union(arms_of(any_of), value, at, depth),
            // A reference not inlined: its definition may carry the mark,
            // so nothing under it is shown.
            Kind::Unknown(vocab::REF) => {
                self.hide(value, at, false);
                return Ok(());
            }
            // A scalar with no mark is not a secret, and a container
            // where the schema names a scalar is not what it described.
            Kind::Null
            | Kind::Bool
            | Kind::Int { .. }
            | Kind::Float { .. }
            | Kind::Str { .. }
            | Kind::Bytes
            | Kind::Enum(_)
            | Kind::Unknown(_)
            | Kind::Missing => {}
        }
        self.fallback(value, at);
        Ok(())
    }

    /// Two arms accepting one value may describe it differently, and what
    /// either would hide is hidden: the whole value.
    fn union(
        &mut self,
        arms: &[Value],
        value: &'v Value,
        at: Option<&str>,
        depth: u32,
    ) -> Result<(), ValueError> {
        let accepting: Vec<&Value> = arms.iter().filter(|arm| accepts(arm, value)).collect();
        let Some((first, rest)) = accepting.split_first() else {
            self.fallback(value, at);
            return Ok(());
        };
        if accepting.iter().any(|arm| marks_secret(arm, depth + 1)) {
            self.hide(value, at, true);
            return Ok(());
        }
        let start = self.places.len();
        self.node(first, value, at, depth + 1)?;
        let mut alike = true;
        for arm in rest {
            let end = self.places.len();
            self.node(arm, value, None, depth + 1)?;
            let theirs = self.places.split_off(end);
            let ours = &mut self.places[start..];
            alike &= same_places(ours, &theirs);
            if alike {
                for (ours, theirs) in ours.iter_mut().zip(&theirs) {
                    ours.declared |= theirs.declared;
                }
            } else {
                // One place in the end, declared when any of these is.
                self.places.extend(theirs);
            }
        }
        if !alike {
            let declared = self.places.drain(start..).any(|place| place.declared);
            self.hide(value, at, declared);
        }
        Ok(())
    }

    /// When no part of the schema tells what is in a value, a scalar is
    /// shown and a container is hidden.
    fn fallback(&mut self, value: &'v Value, at: Option<&str>) {
        if is_container(value) {
            self.hide(value, at, false);
        }
    }

    /// A map's entries, each treated as `part` says for its key and value.
    fn entries<'s>(
        &mut self,
        map: &'v Map,
        at: Option<&str>,
        spell: fn(&str, &str) -> String,
        depth: u32,
        part: impl Fn(&str, &Value) -> Part<'s>,
    ) -> Result<(), ValueError> {
        for entry in map {
            let at = at.map(|at| spell(at, entry.key()));
            match part(entry.key(), entry.value()) {
                Part::Keep => {}
                Part::Described(schema) => {
                    self.node(schema, entry.value(), at.as_deref(), depth + 1)?;
                }
                Part::Hide => self.hide(entry.value(), at.as_deref(), false),
            }
        }
        Ok(())
    }
}

/// How a key is written after its map, as an error spells it: `at.key` in an
/// object that declares fields, `at[key]` in one whose keys are data.
fn key_spelling(kind: Kind<'_>) -> fn(&str, &str) -> String {
    match kind {
        Kind::MapOf(_) => entry_at,
        _ => field_at,
    }
}

fn same_places(ours: &[SecretPlace<'_>], theirs: &[SecretPlace<'_>]) -> bool {
    ours.len() == theirs.len()
        && ours
            .iter()
            .zip(theirs)
            .all(|(ours, theirs)| core::ptr::eq(ours.value, theirs.value))
}

/// Whether every arm hides the same parts of `value`.
pub(super) fn hidden_alike(arms: &[&Value], value: &Value) -> Result<bool, ValueError> {
    let [first, rest @ ..] = arms else {
        return Ok(true);
    };
    if rest.is_empty() {
        return Ok(true);
    }
    let places = hidden(first, value, None)?;
    for arm in rest {
        if !same_places(&places, &hidden(arm, value, None)?) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Copies a value with the places found in it replaced.
struct Redactor<'p> {
    /// Those not met yet, in the order the copy meets them.
    places: &'p [SecretPlace<'p>],
    placeholder: &'p str,
    alloc: Alloc,
}

impl Redactor<'_> {
    /// Recurses only into what the schema describes: every other container is
    /// a place.
    fn copy(&mut self, value: &Value) -> Result<Value, ValueError> {
        if let [next, rest @ ..] = self.places
            && core::ptr::eq(next.value, value)
        {
            self.places = rest;
            return placeholder_value(self.placeholder, self.alloc);
        }
        if let Some(map) = TryAsRef::<Map>::try_as_ref(value) {
            let mut out = Map::new_in(self.alloc);
            for entry in map {
                out.set_in(entry.key(), self.copy(entry.value())?, self.alloc)?;
            }
            return Ok(out.into());
        }
        if let Some(list) = TryAsRef::<List>::try_as_ref(value) {
            let mut out = List::new_in(self.alloc);
            for element in list.iter() {
                out.push_in(self.copy(element)?, self.alloc)?;
            }
            return Ok(out.into());
        }
        value.to_value_in(self.alloc)
    }
}

/// `submitted` with the secrets a form left untouched put back from `stored`,
/// unless a destination that binds one changed.
///
/// **What this does not protect.** It sees one schema, two values, and
/// only what the schema marks:
///
/// - **A schema with no `x-destination` protects nothing.** Whoever may
///   submit the form sends the stored password to a host of their choosing.
/// - **Another provider.** When the configuration belongs to a provider the
///   form can change, give a null for `stored` once it did, which refuses
///   every placeholder at a secret position. The new schema need not call
///   the key a secret: refuse one left in the result yourself.
/// - **A secret kept apart from the settings**, in a store or behind a
///   reference shown as it is, leaves no placeholder to refuse. Ask
///   [`destinations_changed`](super::destinations_changed), marking a name
///   kept in the settings `x-secret-name`.
/// - **What a path names.** A certificate authority's file replaced in place
///   is no change here.
/// - **Who is asking.** It refuses for everybody. A host that lets somebody
///   who may read the secret keep it on a change asks
///   [`destinations_changed`](super::destinations_changed) and decides.
///
/// The write-back half of [`redact`]. A form shows `stored` through
/// [`redact`], the person edits it, and every secret they did not retype
/// comes back as `placeholder`. This returns a copy of `submitted` in which
/// each **secret position** holding the text `placeholder` takes the value
/// at the same position in `stored`; the result can then be validated and
/// stored.
///
/// A secret position is exactly one [`redact`] replaces, found by the same
/// rules: a field marked `x-sensitive` or `writeOnly` at any depth (in a
/// nested object, every element of a list, the selected arm of a variant,
/// the schema an optional wraps or any member of an `allOf`), and every
/// place where the schema stops describing the value and [`redact`] hides
/// it whole (a key the schema does not declare, a container where it names
/// a scalar, a variant naming no arm, a union no arm accepts or whose
/// accepting arms would redact differently, the contents of a kind this
/// build does not read). A placeholder at such a position takes back the
/// whole stored subtree. Every other position, a placeholder-looking text
/// included, is kept as submitted.
///
/// # What pairs with what
///
/// Positions pair by object key, by the selected arm of a variant (one
/// whose discriminant the person changed pairs with nothing) and, in a
/// list, by the field its elements mark `x-identity`: an element that moved
/// keeps its secrets, and one with no name, with a name another element of
/// either list has too, or with a new name pairs with nothing.
///
/// **A list whose elements mark no such field pairs by content**: what
/// [`redact`] shows of an element, without the keys the schema does not
/// declare, and with a declared key that is left out, holds nothing or holds
/// its default read as one and the same. No secret is part of it.
///
/// - A content one stored and one submitted element have pairs those two,
///   wherever they stand.
/// - A content several have pairs each with the element at its own place,
///   only when those places are the same in both lists, not counting an
///   added one that holds no placeholder. A list of bare secrets is one
///   such content.
/// - Then, when exactly one stored and one submitted element are left and
///   both stand at one place, they pair: an entry edited where it is.
/// - Anything else pairs with nothing, so its placeholders are refused:
///   among others, two entries edited in one call, and one both moved and
///   edited.
///
/// An entry of a list inside another pairs within the pair of the outer one.
/// A map or a list given where `stored` holds something else, a `null`
/// included, pairs with nothing inside, so a `null` for `stored` is nothing
/// stored at all.
/// Two cases cannot be told: two elements shown alike that changed places,
/// and an element replaced at its place by another that kept the
/// placeholder, which a destination mark refuses.
///
/// A secret holding anything but `placeholder` is kept, since the person
/// typed a new one; a secret missing from `submitted` stays missing. What
/// the schema says about a union is read from `stored`, the value the form
/// was made from, and from `submitted` where `stored` has nothing. A secret
/// goes back only where [`redact`] hides it in the result: one that an edit
/// moved into an arm that does not mark it is refused.
///
/// # When a destination changed
///
/// A field marked `x-destination` binds the secrets of its entry (the whole
/// document, a list's element or an open map's value), at any depth, and
/// those of the entries below; an entry that holds no secret of its own
/// binds the nearest entry above that holds one. A placeholder bound by a
/// destination that changed, appeared or was taken out is refused: the
/// secret is typed again, or the destination put back. A destination left
/// out is its schema's `default`. A record or a list marked so is compared
/// without the secrets in it, a default written back being no change.
/// `docs/encodings.md` states the rule for every language.
///
/// `redact` then `unredact` with the form unchanged returns `stored`
/// exactly. A `$ref` hides what it points to as it does for [`redact`]:
/// **run [`inline_refs`](super::inline_refs) first**, on the same schema.
///
/// Built with the crate's allocator; [`unredact_in`] names one.
///
/// # Errors
///
/// [`UnredactError::Refused`] with **every** placeholder that cannot be put
/// back, each with the destination that changed, or with none where
/// `stored` has nothing at its position or the submitted value would show
/// the secret there.
/// [`UnredactError::Value`] holding [`ValueError::TooDeep`] for a value
/// nested past `MAX_DEPTH`, and the allocator's refusal.
pub fn unredact(
    schema: SchemaRef<'_>,
    submitted: &Value,
    stored: &Value,
    placeholder: &str,
) -> Result<Value, UnredactError> {
    unredact_in(schema, submitted, stored, placeholder, Alloc::rust())
}

/// [`unredact`], building the copy through `alloc`.
pub fn unredact_in(
    schema: SchemaRef<'_>,
    submitted: &Value,
    stored: &Value,
    placeholder: &str,
    alloc: Alloc,
) -> Result<Value, UnredactError> {
    let schema = schema.as_value();
    let restored = restore(schema, submitted, stored, placeholder, alloc)?;
    if restored.left.is_empty() && restored.unpaired.is_empty() {
        return Ok(restored.value);
    }
    let refused: Vec<Bound> = changes(schema, &restored, stored)?
        .into_iter()
        .filter(|found| found.left)
        .map(|found| found.bound)
        .collect();
    if refused.is_empty() {
        Ok(restored.value)
    } else {
        Err(UnredactError::Refused(refused))
    }
}

/// Why [`unredact`] gave nothing back.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum UnredactError {
    /// The secrets to type again, all of them, in the document's order and
    /// never empty. Paths only, no value.
    Refused(Vec<Bound>),
    /// The walk or the building failed.
    Value(ValueError),
}

impl From<ValueError> for UnredactError {
    fn from(e: ValueError) -> UnredactError {
        UnredactError::Value(e)
    }
}

impl core::fmt::Display for UnredactError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            UnredactError::Refused(list) => {
                f.write_str("these secrets have to be typed again: ")?;
                for (i, bound) in list.iter().enumerate() {
                    let comma = if i == 0 { "" } else { ", " };
                    write!(f, "{comma}{bound}")?;
                }
                Ok(())
            }
            UnredactError::Value(e) => write!(f, "{e}"),
        }
    }
}

impl core::error::Error for UnredactError {}

/// The submitted value with every placeholder that pairs put back, and
/// where the placeholders were, spelled as an error spells a path.
pub(super) struct Restored {
    pub(super) value: Value,
    /// Each one put back, and whether what `stored` holds there is
    /// something.
    pub(super) left: BTreeMap<String, bool>,
    /// Those of `left` that [`redact`] would show in `value`: an edit moved
    /// them into an arm of a union that does not mark them.
    pub(super) shown: BTreeSet<String>,
    /// Each one nothing is stored for, still in `value`.
    pub(super) unpaired: BTreeSet<String>,
    /// For each list walked, by its path, the stored element each submitted
    /// one pairs with.
    pub(super) pairs: BTreeMap<String, Vec<Option<usize>>>,
}

/// Puts back every placeholder that pairs, whatever changed around it.
pub(super) fn restore(
    schema: &Value,
    submitted: &Value,
    stored: &Value,
    placeholder: &str,
    alloc: Alloc,
) -> Result<Restored, ValueError> {
    let mut walk = Unredactor::new(placeholder, alloc);
    let value = walk.node(schema, submitted, Some(stored), "", 0)?;
    let shown = walk.shown(schema, &value)?;
    Ok(Restored {
        shown,
        value,
        left: walk.left,
        unpaired: walk.unpaired,
        pairs: walk.pairs,
    })
}

struct Unredactor<'p> {
    placeholder: &'p str,
    alloc: Alloc,
    left: BTreeMap<String, bool>,
    unpaired: BTreeSet<String>,
    pairs: BTreeMap<String, Vec<Option<usize>>>,
}

impl<'p> Unredactor<'p> {
    fn new(placeholder: &'p str, alloc: Alloc) -> Unredactor<'p> {
        Unredactor {
            placeholder,
            alloc,
            left: BTreeMap::new(),
            unpaired: BTreeSet::new(),
            pairs: BTreeMap::new(),
        }
    }

    /// The secrets put back where [`redact`] would show them in `value`,
    /// the restored value.
    fn shown(&self, schema: &Value, value: &Value) -> Result<BTreeSet<String>, ValueError> {
        if !self.left.values().any(|held| *held) {
            return Ok(BTreeSet::new());
        }
        // Holds whatever is shown, so it is wiped when dropped.
        let alloc = Alloc::wiping();
        let form = redact_node(schema, value, self.placeholder, alloc)?;
        let mut again = Unredactor::new(self.placeholder, alloc);
        drop(again.node(schema, &form, Some(value), "", 0)?);
        let hidden = |at: &str| {
            let mut places = again.left.keys().chain(&again.unpaired);
            places.any(|place| holds_place(place, at))
        };
        let held = self.left.iter().filter(|(_, held)| **held);
        Ok(held
            .map(|(at, _)| at)
            .filter(|at| !hidden(at))
            .cloned()
            .collect())
    }

    fn keep(&self, value: &Value) -> Result<Value, ValueError> {
        value.to_value_in(self.alloc)
    }

    /// A secret position: the stored value when the person left the
    /// placeholder, what they typed otherwise.
    fn resolve(
        &mut self,
        submitted: &Value,
        stored: Option<&Value>,
        at: &str,
    ) -> Result<Value, ValueError> {
        if TryAsRef::<str>::try_as_ref(submitted) != Some(self.placeholder) {
            return self.keep(submitted);
        }
        match stored {
            Some(stored) => {
                self.left.insert(at.to_string(), has_content(stored));
                self.keep(stored)
            }
            None => {
                self.unpaired.insert(at.to_string());
                self.keep(submitted)
            }
        }
    }

    /// Where no part of the schema tells what is in the value, [`redact`]
    /// kept a scalar and hid a container. With nothing stored, a placeholder
    /// is a container's, unless `schema` describes a text that may be it:
    /// kept, it would stand where the container's data was.
    fn fallback(
        &mut self,
        schema: Option<&Value>,
        submitted: &Value,
        stored: Option<&Value>,
        at: &str,
    ) -> Result<Value, ValueError> {
        let hidden = match stored {
            Some(stored) => is_container(stored),
            None => !schema.is_some_and(|schema| {
                !matches!(Kind::read(Some(schema)), Kind::Unknown(_) | Kind::Missing)
                    && accepts(schema, submitted)
            }),
        };
        if hidden {
            self.resolve(submitted, stored, at)
        } else {
            self.keep(submitted)
        }
    }

    /// `submitted` as `schema` describes it, secrets put back from
    /// `stored`, the value at the same position when it has one. What
    /// [`redact`] saw there decides what the schema meant: `stored`, or
    /// `submitted` for a position `stored` lacks.
    fn node(
        &mut self,
        schema: &Value,
        submitted: &Value,
        stored: Option<&Value>,
        at: &str,
        depth: u32,
    ) -> Result<Value, ValueError> {
        if depth >= MAX_DEPTH {
            return Err(ValueError::TooDeep);
        }
        if marks_secret(schema, depth) {
            return self.resolve(submitted, stored, at);
        }
        // A map or a list where `stored` holds none is the person's own:
        // [`redact`] showed none here, so nothing stored pairs inside it.
        let stored = stored
            .filter(|stored| !is_container(submitted) || stored.tag().ok() == submitted.tag().ok());
        let shape = stored.unwrap_or(submitted);
        let kind = Kind::read(Some(schema));
        match kind {
            Kind::List { items, .. } => {
                if TryAsRef::<List>::try_as_ref(shape).is_none() {
                    return self.fallback(Some(schema), submitted, stored, at);
                }
                let Some(elements) = TryAsRef::<List>::try_as_ref(submitted) else {
                    return self.keep(submitted);
                };
                let paired = stored
                    .and_then(TryAsRef::<List>::try_as_ref)
                    .map_or(&[][..], |list| &list[..]);
                let mut out = List::new_in(self.alloc);
                let pairs = pairs(items, &elements[..], paired, self.placeholder)?;
                for (i, (element, pair)) in elements.iter().zip(&pairs).enumerate() {
                    let counterpart = pair.map(|p| &paired[p]);
                    let at = at_index(at, i);
                    out.push_in(
                        self.node(items, element, counterpart, &at, depth + 1)?,
                        self.alloc,
                    )?;
                }
                self.pairs.insert(at.to_string(), pairs);
                Ok(out.into())
            }
            Kind::Tuple(owner) => {
                if TryAsRef::<List>::try_as_ref(shape).is_none() {
                    return self.fallback(Some(schema), submitted, stored, at);
                }
                let Some(elements) = TryAsRef::<List>::try_as_ref(submitted) else {
                    return self.keep(submitted);
                };
                let positions = prefix_items(owner);
                let paired = stored.and_then(TryAsRef::<List>::try_as_ref);
                let mut out = List::new_in(self.alloc);
                for (i, element) in elements.iter().enumerate() {
                    let counterpart = paired.and_then(|l| l.get(i));
                    let at = at_index(at, i);
                    let restored = match positions.get(i) {
                        Some(position) => {
                            self.node(position, element, counterpart, &at, depth + 1)?
                        }
                        None => self.fallback(None, element, counterpart, &at)?,
                    };
                    out.push_in(restored, self.alloc)?;
                }
                Ok(out.into())
            }
            Kind::MapOf(owner) | Kind::Map(owner) => {
                if TryAsRef::<Map>::try_as_ref(shape).is_none() {
                    return self.fallback(Some(schema), submitted, stored, at);
                }
                let Some(map) = TryAsRef::<Map>::try_as_ref(submitted) else {
                    return self.keep(submitted);
                };
                let extra = undeclared(owner);
                let paired = stored.and_then(TryAsRef::<Map>::try_as_ref);
                self.entries(map, paired, at, key_spelling(kind), depth, |key, _| {
                    declared_part(kind, extra, key)
                })
            }
            Kind::Variant { tag, .. } => {
                if TryAsRef::<Map>::try_as_ref(shape).is_none() {
                    return self.fallback(Some(schema), submitted, stored, at);
                }
                let Some(map) = TryAsRef::<Map>::try_as_ref(submitted) else {
                    return self.keep(submitted);
                };
                // Entries pair only inside the arm the person left selected.
                // A discriminant that was not text is shown as the
                // placeholder, and given back as it is the same arm.
                let paired = stored.and_then(TryAsRef::<Map>::try_as_ref).filter(|m| {
                    let shown = map.get(tag);
                    let was = m.get(tag);
                    was == shown
                        || (was.is_some_and(|w| TryAsRef::<str>::try_as_ref(w).is_none())
                            && shown.and_then(TryAsRef::<str>::try_as_ref)
                                == Some(self.placeholder))
                });
                let arm = chosen_arm(kind, tag, map);
                self.entries(map, paired, at, field_at, depth, |key, entry| {
                    variant_part(tag, arm, key, entry)
                })
            }
            Kind::Union(any_of) => {
                let accepting: Vec<&Value> = TryAsRef::<List>::try_as_ref(any_of)
                    .map(|list| &list[..])
                    .unwrap_or(&[])
                    .iter()
                    .filter(|arm| accepts(arm, shape))
                    .collect();
                let Some(first) = accepting.first() else {
                    return self.fallback(Some(schema), submitted, stored, at);
                };
                if accepting.iter().any(|arm| marks_secret(arm, depth + 1)) {
                    return self.resolve(submitted, stored, at);
                }
                // Arms that would redact it differently hid it whole. With
                // nothing stored nothing was hidden, and a placeholder inside
                // stands for nothing.
                if let Some(stored) = stored
                    && !hidden_alike(&accepting, stored)?
                {
                    return self.resolve(submitted, Some(stored), at);
                }
                self.node(first, submitted, stored, at, depth + 1)
            }
            Kind::Unknown(vocab::REF) => self.resolve(submitted, stored, at),
            Kind::Null
            | Kind::Bool
            | Kind::Int { .. }
            | Kind::Float { .. }
            | Kind::Str { .. }
            | Kind::Bytes
            | Kind::Enum(_)
            | Kind::Unknown(_)
            | Kind::Missing => self.fallback(Some(schema), submitted, stored, at),
        }
    }

    /// A map's entries, each treated as `part` says for its key and value,
    /// and paired with the entry of `stored` under the same key.
    fn entries<'s>(
        &mut self,
        map: &Map,
        stored: Option<&Map>,
        at: &str,
        spell: fn(&str, &str) -> String,
        depth: u32,
        part: impl Fn(&str, &Value) -> Part<'s>,
    ) -> Result<Value, ValueError> {
        let mut out = Map::new_in(self.alloc);
        for entry in map {
            let counterpart = stored.and_then(|m| m.get(entry.key()));
            let at = spell(at, entry.key());
            let child = match part(entry.key(), entry.value()) {
                // Kept as text, but a stored value that was not text was
                // hidden in its place.
                Part::Keep => match counterpart {
                    Some(c) if TryAsRef::<str>::try_as_ref(c).is_none() => {
                        self.resolve(entry.value(), counterpart, &at)?
                    }
                    _ => self.keep(entry.value())?,
                },
                Part::Described(schema) => {
                    self.node(schema, entry.value(), counterpart, &at, depth + 1)?
                }
                Part::Hide => self.resolve(entry.value(), counterpart, &at)?,
            };
            out.set_in(entry.key(), child, self.alloc)?;
        }
        Ok(out.into())
    }
}

/// `value` as the schema node `schema` describes it, secrets replaced:
/// [`redact_in`] for a node inside a larger schema.
pub(super) fn redact_node(
    schema: &Value,
    value: &Value,
    placeholder: &str,
    alloc: Alloc,
) -> Result<Value, ValueError> {
    let places = hidden(schema, value, None)?;
    Redactor {
        places: &places,
        placeholder,
        alloc,
    }
    .copy(value)
}

/// The placeholder as a value.
pub(super) fn placeholder_value(placeholder: &str, alloc: Alloc) -> Result<Value, ValueError> {
    Ok(Text::new_in(alloc, placeholder)?.into())
}
