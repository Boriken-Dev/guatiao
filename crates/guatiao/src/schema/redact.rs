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
//! copy with each of them replaced.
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

#![forbid(unsafe_code)]

use super::read::{ArmRef, Destination, Kind, SchemaRef, peel_once, prefix_items};
use super::validate::accepts;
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
    Redactor { placeholder, alloc }.node(schema.as_value(), value, 0)
}

struct Redactor<'p> {
    placeholder: &'p str,
    alloc: Alloc,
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
/// are described, every other key is not.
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
    match arm.and_then(|a| a.fields().find(|f| f.key() == key)) {
        Some(field) => Part::Described(field.as_value()),
        None => Part::Hide,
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

impl Redactor<'_> {
    fn mask(&self) -> Result<Value, ValueError> {
        Ok(Text::new_in(self.alloc, self.placeholder)?.into())
    }

    fn keep(&self, value: &Value) -> Result<Value, ValueError> {
        value.to_value_in(self.alloc)
    }

    /// `value` as `schema` describes it, secrets replaced.
    fn node(&self, schema: &Value, value: &Value, depth: u32) -> Result<Value, ValueError> {
        if depth >= MAX_DEPTH {
            return Err(ValueError::TooDeep);
        }
        if marks_secret(schema, depth) {
            return self.mask();
        }
        let kind = Kind::read(Some(schema));
        match kind {
            Kind::List { items, .. } => {
                let Some(elements) = TryAsRef::<List>::try_as_ref(value) else {
                    return self.fallback(value);
                };
                let mut out = List::new_in(self.alloc);
                for element in elements.iter() {
                    out.push_in(self.node(items, element, depth + 1)?, self.alloc)?;
                }
                Ok(out.into())
            }
            Kind::Tuple(owner) => {
                let Some(elements) = TryAsRef::<List>::try_as_ref(value) else {
                    return self.fallback(value);
                };
                let positions = prefix_items(owner);
                let mut out = List::new_in(self.alloc);
                for (i, element) in elements.iter().enumerate() {
                    // An element past the positions is described by nothing.
                    let redacted = match positions.get(i) {
                        Some(position) => self.node(position, element, depth + 1)?,
                        None => self.fallback(element)?,
                    };
                    out.push_in(redacted, self.alloc)?;
                }
                Ok(out.into())
            }
            Kind::MapOf(owner) | Kind::Map(owner) => {
                let Some(map) = TryAsRef::<Map>::try_as_ref(value) else {
                    return self.fallback(value);
                };
                let extra = undeclared(owner);
                self.entries(map, depth, |key, _| declared_part(kind, extra, key))
            }
            Kind::Variant { tag, .. } => {
                let Some(map) = TryAsRef::<Map>::try_as_ref(value) else {
                    return self.fallback(value);
                };
                let arm = chosen_arm(kind, tag, map);
                self.entries(map, depth, |key, entry| variant_part(tag, arm, key, entry))
            }
            Kind::Union(any_of) => {
                let accepting: Vec<&Value> = TryAsRef::<List>::try_as_ref(any_of)
                    .map(|list| &list[..])
                    .unwrap_or(&[])
                    .iter()
                    .filter(|arm| accepts(arm, value))
                    .collect();
                let Some((first, rest)) = accepting.split_first() else {
                    return self.fallback(value);
                };
                if accepting.iter().any(|arm| marks_secret(arm, depth + 1)) {
                    return self.mask();
                }
                // Two arms accepting one value may describe it differently,
                // and the copy must hide what either would.
                let redacted = self.node(first, value, depth + 1)?;
                for arm in rest {
                    if self.node(arm, value, depth + 1)? != redacted {
                        return self.mask();
                    }
                }
                Ok(redacted)
            }
            // A reference not inlined: its definition may carry the mark,
            // so nothing under it is shown.
            Kind::Unknown(vocab::REF) => self.mask(),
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
            | Kind::Missing => self.fallback(value),
        }
    }

    /// What a value becomes when no part of the schema tells what is in
    /// it: a scalar is kept, a container is hidden.
    fn fallback(&self, value: &Value) -> Result<Value, ValueError> {
        if is_container(value) {
            self.mask()
        } else {
            self.keep(value)
        }
    }

    /// A map's entries, each treated as `part` says for its key and value.
    fn entries<'s>(
        &self,
        map: &Map,
        depth: u32,
        part: impl Fn(&str, &Value) -> Part<'s>,
    ) -> Result<Value, ValueError> {
        let mut out = Map::new_in(self.alloc);
        for entry in map {
            let child = match part(entry.key(), entry.value()) {
                Part::Keep => self.keep(entry.value())?,
                Part::Described(schema) => self.node(schema, entry.value(), depth + 1)?,
                Part::Hide => self.mask()?,
            };
            out.set_in(entry.key(), child, self.alloc)?;
        }
        Ok(out.into())
    }
}

/// `submitted` with the secrets a form left untouched put back from `stored`.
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
/// Positions pair by object key, by list index and by the selected arm of
/// a variant: a variant whose discriminant the person changed pairs with
/// nothing. A secret holding anything but `placeholder` is kept, since the
/// person typed a new one; a secret missing from `submitted` stays missing.
/// What the schema says about a union is read from `stored`, the value the
/// form was made from, and from `submitted` where `stored` has nothing.
///
/// `redact` then `unredact` with the form unchanged returns `stored`
/// exactly. A `$ref` hides what it points to as it does for [`redact`]:
/// **run [`inline_refs`](super::inline_refs) first**, on the same schema.
///
/// Built with the crate's allocator; [`unredact_in`] names one.
///
/// # Errors
///
/// [`ValueError::Unpaired`] when `placeholder` stands at a secret position
/// `stored` has no value for (a key it lacks, a list it is too short for,
/// another arm of a variant): the person cannot have meant the placeholder
/// literally. The error does not name the position: a [`ValueError`] holds
/// no text.
/// [`ValueError::TooDeep`] for a value nested past `MAX_DEPTH`, and the
/// allocator's refusal.
pub fn unredact(
    schema: SchemaRef<'_>,
    submitted: &Value,
    stored: &Value,
    placeholder: &str,
) -> Result<Value, ValueError> {
    unredact_in(schema, submitted, stored, placeholder, Alloc::rust())
}

/// [`unredact`], building the copy through `alloc`.
pub fn unredact_in(
    schema: SchemaRef<'_>,
    submitted: &Value,
    stored: &Value,
    placeholder: &str,
    alloc: Alloc,
) -> Result<Value, ValueError> {
    Unredactor { placeholder, alloc }.node(schema.as_value(), submitted, Some(stored), 0)
}

struct Unredactor<'p> {
    placeholder: &'p str,
    alloc: Alloc,
}

impl Unredactor<'_> {
    fn keep(&self, value: &Value) -> Result<Value, ValueError> {
        value.to_value_in(self.alloc)
    }

    /// A secret position: the stored value when the person left the
    /// placeholder, what they typed otherwise.
    fn resolve(&self, submitted: &Value, stored: Option<&Value>) -> Result<Value, ValueError> {
        if TryAsRef::<str>::try_as_ref(submitted) != Some(self.placeholder) {
            return self.keep(submitted);
        }
        match stored {
            Some(stored) => self.keep(stored),
            None => Err(ValueError::Unpaired),
        }
    }

    /// Where no part of the schema tells what is in the value, [`redact`]
    /// kept a scalar and hid a container.
    fn fallback(&self, submitted: &Value, stored: Option<&Value>) -> Result<Value, ValueError> {
        if is_container(stored.unwrap_or(submitted)) {
            self.resolve(submitted, stored)
        } else {
            self.keep(submitted)
        }
    }

    /// `submitted` as `schema` describes it, secrets put back from
    /// `stored`, the value at the same position when it has one. What
    /// [`redact`] saw there decides what the schema meant: `stored`, or
    /// `submitted` for a position `stored` lacks.
    fn node(
        &self,
        schema: &Value,
        submitted: &Value,
        stored: Option<&Value>,
        depth: u32,
    ) -> Result<Value, ValueError> {
        if depth >= MAX_DEPTH {
            return Err(ValueError::TooDeep);
        }
        if marks_secret(schema, depth) {
            return self.resolve(submitted, stored);
        }
        let shape = stored.unwrap_or(submitted);
        let kind = Kind::read(Some(schema));
        match kind {
            Kind::List { items, .. } => {
                if TryAsRef::<List>::try_as_ref(shape).is_none() {
                    return self.fallback(submitted, stored);
                }
                let Some(elements) = TryAsRef::<List>::try_as_ref(submitted) else {
                    return self.keep(submitted);
                };
                let paired = stored.and_then(TryAsRef::<List>::try_as_ref);
                let mut out = List::new_in(self.alloc);
                for (i, element) in elements.iter().enumerate() {
                    let counterpart = paired.and_then(|l| l.get(i));
                    out.push_in(
                        self.node(items, element, counterpart, depth + 1)?,
                        self.alloc,
                    )?;
                }
                Ok(out.into())
            }
            Kind::Tuple(owner) => {
                if TryAsRef::<List>::try_as_ref(shape).is_none() {
                    return self.fallback(submitted, stored);
                }
                let Some(elements) = TryAsRef::<List>::try_as_ref(submitted) else {
                    return self.keep(submitted);
                };
                let positions = prefix_items(owner);
                let paired = stored.and_then(TryAsRef::<List>::try_as_ref);
                let mut out = List::new_in(self.alloc);
                for (i, element) in elements.iter().enumerate() {
                    let counterpart = paired.and_then(|l| l.get(i));
                    let restored = match positions.get(i) {
                        Some(position) => self.node(position, element, counterpart, depth + 1)?,
                        None => self.fallback(element, counterpart)?,
                    };
                    out.push_in(restored, self.alloc)?;
                }
                Ok(out.into())
            }
            Kind::MapOf(owner) | Kind::Map(owner) => {
                if TryAsRef::<Map>::try_as_ref(shape).is_none() {
                    return self.fallback(submitted, stored);
                }
                let Some(map) = TryAsRef::<Map>::try_as_ref(submitted) else {
                    return self.keep(submitted);
                };
                let extra = undeclared(owner);
                let paired = stored.and_then(TryAsRef::<Map>::try_as_ref);
                self.entries(map, paired, depth, |key, _| declared_part(kind, extra, key))
            }
            Kind::Variant { tag, .. } => {
                if TryAsRef::<Map>::try_as_ref(shape).is_none() {
                    return self.fallback(submitted, stored);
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
                self.entries(map, paired, depth, |key, entry| {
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
                let Some((first, rest)) = accepting.split_first() else {
                    return self.fallback(submitted, stored);
                };
                if accepting.iter().any(|arm| marks_secret(arm, depth + 1)) {
                    return self.resolve(submitted, stored);
                }
                // Arms that would redact `shape` differently hid it whole.
                let hidden = redact_node(first, shape, self.placeholder, self.alloc)?;
                for arm in rest {
                    if redact_node(arm, shape, self.placeholder, self.alloc)? != hidden {
                        return self.resolve(submitted, stored);
                    }
                }
                self.node(first, submitted, stored, depth + 1)
            }
            Kind::Unknown(vocab::REF) => self.resolve(submitted, stored),
            Kind::Null
            | Kind::Bool
            | Kind::Int { .. }
            | Kind::Float { .. }
            | Kind::Str { .. }
            | Kind::Bytes
            | Kind::Enum(_)
            | Kind::Unknown(_)
            | Kind::Missing => self.fallback(submitted, stored),
        }
    }

    /// A map's entries, each treated as `part` says for its key and value,
    /// and paired with the entry of `stored` under the same key.
    fn entries<'s>(
        &self,
        map: &Map,
        stored: Option<&Map>,
        depth: u32,
        part: impl Fn(&str, &Value) -> Part<'s>,
    ) -> Result<Value, ValueError> {
        let mut out = Map::new_in(self.alloc);
        for entry in map {
            let counterpart = stored.and_then(|m| m.get(entry.key()));
            let child = match part(entry.key(), entry.value()) {
                // Kept as text, but a stored value that was not text was
                // hidden in its place.
                Part::Keep => match counterpart {
                    Some(c) if TryAsRef::<str>::try_as_ref(c).is_none() => {
                        self.resolve(entry.value(), counterpart)?
                    }
                    _ => self.keep(entry.value())?,
                },
                Part::Described(schema) => {
                    self.node(schema, entry.value(), counterpart, depth + 1)?
                }
                Part::Hide => self.resolve(entry.value(), counterpart)?,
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
    Redactor { placeholder, alloc }.node(schema, value, 0)
}

/// The placeholder as a value.
pub(super) fn placeholder_value(placeholder: &str, alloc: Alloc) -> Result<Value, ValueError> {
    Redactor { placeholder, alloc }.mask()
}
