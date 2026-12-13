// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A schema you own and can edit.
//!
//! [`SchemaBuilder`](super::SchemaBuilder) only writes and
//! [`SchemaRef`] only borrows. A [`SchemaDoc`] holds a schema as a tree
//! of its own, so code that adjusts one -- drops a field before a model is
//! generated, marks a field `writeOnly`, adds an `x-` annotation, narrows
//! a tool's `input_schema` -- reads it in, edits it and writes it back,
//! without a bare [`Value`] in between.
//!
//! ```
//! use guatiao::Schema;
//! use guatiao::schema::{SchemaDoc, SchemaRef};
//!
//! #[derive(Schema)]
//! struct Login {
//!     user: String,
//!     token: String,
//!     note: Option<String>,
//! }
//!
//! let mut doc = SchemaDoc::of::<Login>()?;
//! doc.remove_property("note");
//! doc.property_mut("token").unwrap().set_sensitive(true);
//! doc.property_mut("user")
//!     .unwrap()
//!     .annotate("x-provides", "account")?;
//!
//! let edited = doc.to_value()?;
//! let schema = SchemaRef::new(&edited).unwrap();
//! assert!(schema.find("note").is_none());
//! assert!(schema.find("token").unwrap().is_sensitive());
//! assert!(schema.find("user").unwrap().is_required());
//! # Ok::<(), Box<dyn core::error::Error>>(())
//! ```
//!
//! # What is typed and what passes through
//!
//! The parts an editor works on are typed: `title`, `description`, the
//! flags (`writeOnly`, `readOnly`, `deprecated`, `x-sensitive`), the
//! `properties` and the `required` names that go with them, a list's
//! `items` and a union's `anyOf` arms. **Every other keyword is carried,
//! in the order it was read, as a named extra** ([`SchemaDoc::extra`],
//! [`SchemaDoc::extras`]): the type, the bounds, `enum`, `$ref`, `$defs`,
//! a vendor's `x-` keys. Reading and writing again changes none of them. A
//! keyword that holds subschemas but is not one of the typed ones
//! (`oneOf`, `prefixItems`, `$defs`) is an extra: its subschemas are not
//! edited through this type, and [`inline_refs`](super::inline_refs) opens
//! a `$ref` before editing what it points at.
//!
//! A part that does not have the typed shape (a `properties` that is not
//! a map of schemas, a `required` that is not a list of names, an
//! `items` list, an `anyOf` holding something that is not a schema) is
//! carried as it was.
//!
//! **Keys keep the order they were read in**, a newly added one going last,
//! so an unedited document writes back equal to the one read.

#![forbid(unsafe_code)]

use alloc::fmt;

use super::build::KindBuilder;
use super::describe::Schema;
use super::read::SchemaRef;
use super::vocab;
use crate::value::alloc::Alloc;
use crate::value::convert::TryAsRef;
use crate::value::error::ValueError;
use crate::value::types::{List, Map, Tag, Text, Value};

/// Why a schema document could not be read or edited.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum DocError {
    /// A schema is a map, or the boolean `true` or `false`; this is
    /// something else.
    NotASchema,
    /// The key belongs to a typed part of the document and is set through
    /// its own method: `title`, `description`, `writeOnly`, `readOnly`,
    /// `deprecated`, `x-sensitive`, `properties`, `required`, `items` or
    /// `anyOf`.
    Reserved {
        /// The key that was refused.
        key: String,
    },
    /// [`SchemaDoc::annotate`] takes a key that starts with `x-`.
    NotAnAnnotation {
        /// The key that was refused.
        key: String,
    },
    /// Building the value failed.
    Value(ValueError),
}

impl fmt::Display for DocError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DocError::NotASchema => f.write_str("a schema is a map or a boolean"),
            DocError::Reserved { key } => {
                write!(f, "'{key}' has a method of its own on a schema document")
            }
            DocError::NotAnAnnotation { key } => {
                write!(f, "an annotation's key starts with 'x-', not '{key}'")
            }
            DocError::Value(e) => write!(f, "{e}"),
        }
    }
}

impl core::error::Error for DocError {}

impl From<ValueError> for DocError {
    fn from(e: ValueError) -> DocError {
        DocError::Value(e)
    }
}

/// The keys that have typed methods.
const TYPED: &[&str] = &[
    vocab::TITLE,
    vocab::DESCRIPTION,
    vocab::WRITE_ONLY,
    vocab::READ_ONLY,
    vocab::DEPRECATED,
    vocab::X_SENSITIVE,
    vocab::PROPERTIES,
    vocab::REQUIRED,
    vocab::ITEMS,
    vocab::ANY_OF,
];

/// One schema: a node of a document, owning everything below it.
#[derive(Debug, Clone, PartialEq)]
pub struct SchemaDoc {
    body: Body,
}

#[derive(Debug, Clone, PartialEq)]
enum Body {
    /// `true` accepts every value, `false` none.
    Boolean(bool),
    Object(Vec<Slot>),
}

#[derive(Debug, Clone, PartialEq)]
struct Slot {
    key: String,
    part: Part,
}

#[derive(Debug, Clone, PartialEq)]
enum Part {
    /// Any keyword with no typed shape of its own, and the typed text and
    /// flag keywords, which hold their value as written.
    Raw(Value),
    Properties(Vec<(String, SchemaDoc)>),
    Required(Vec<String>),
    Items(Box<SchemaDoc>),
    AnyOf(Vec<SchemaDoc>),
}

fn is_schema(v: &Value) -> bool {
    TryAsRef::<Map>::try_as_ref(v).is_some() || v.tag() == Ok(Tag::GUATIAO_BOOL)
}

impl SchemaDoc {
    /// An object schema with no keywords: it accepts every value.
    pub fn new() -> SchemaDoc {
        SchemaDoc {
            body: Body::Object(Vec::new()),
        }
    }

    /// The boolean schema: `true` accepts every value, `false` none.
    pub fn boolean(accepts: bool) -> SchemaDoc {
        SchemaDoc {
            body: Body::Boolean(accepts),
        }
    }

    /// The schema a derived type declares, as [`Schema::schema`] writes
    /// it, ready to edit.
    pub fn of<T: Schema>() -> Result<SchemaDoc, DocError> {
        SchemaDoc::from_value(&T::schema()?)
    }

    /// The schema a kind builder declares: a field's kind, a list's items.
    pub fn from_kind(kind: KindBuilder) -> Result<SchemaDoc, DocError> {
        SchemaDoc::from_value(&kind.finish()?)
    }

    /// Reads a schema value in. It is read whole: nothing in it is lost.
    pub fn from_value(value: &Value) -> Result<SchemaDoc, DocError> {
        if value.tag() == Ok(Tag::GUATIAO_BOOL) {
            return Ok(SchemaDoc::boolean(bool::try_from(value).unwrap_or(true)));
        }
        let map = TryAsRef::<Map>::try_as_ref(value).ok_or(DocError::NotASchema)?;
        let mut slots = Vec::with_capacity(map.len());
        for entry in map.entries() {
            let key = entry.key().to_string();
            let v = entry.value();
            let part = match key.as_str() {
                vocab::PROPERTIES => typed_properties(v).unwrap_or_else(|| Part::Raw(v.clone())),
                vocab::REQUIRED => typed_required(v).unwrap_or_else(|| Part::Raw(v.clone())),
                vocab::ITEMS if is_schema(v) => match SchemaDoc::from_value(v) {
                    Ok(items) => Part::Items(Box::new(items)),
                    Err(_) => Part::Raw(v.clone()),
                },
                vocab::ANY_OF => typed_any_of(v).unwrap_or_else(|| Part::Raw(v.clone())),
                _ => Part::Raw(v.clone()),
            };
            slots.push(Slot { key, part });
        }
        Ok(SchemaDoc {
            body: Body::Object(slots),
        })
    }

    /// The same, from a borrowed schema.
    pub fn from_ref(schema: SchemaRef<'_>) -> Result<SchemaDoc, DocError> {
        SchemaDoc::from_value(schema.as_value())
    }

    /// The document as a schema value, through the crate's allocator.
    pub fn to_value(&self) -> Result<Value, ValueError> {
        self.to_value_in(Alloc::rust())
    }

    /// The document as a schema value, built through `alloc`.
    pub fn to_value_in(&self, alloc: Alloc) -> Result<Value, ValueError> {
        let slots = match &self.body {
            Body::Boolean(b) => return Ok(Value::from(*b)),
            Body::Object(slots) => slots,
        };
        let mut out = Map::new_in(alloc);
        for slot in slots {
            let value = match &slot.part {
                Part::Raw(v) => v.clone_in(alloc)?,
                Part::Properties(list) => {
                    let mut props = Map::new_in(alloc);
                    for (key, doc) in list {
                        props.try_set(key, doc.to_value_in(alloc)?)?;
                    }
                    props.into()
                }
                Part::Required(names) => {
                    let mut list = List::new_in(alloc);
                    for name in names {
                        list.try_push(Text::new_in(alloc, name).map(Value::from)?)?;
                    }
                    list.into()
                }
                Part::Items(items) => items.to_value_in(alloc)?,
                Part::AnyOf(arms) => {
                    let mut list = List::new_in(alloc);
                    for arm in arms {
                        list.try_push(arm.to_value_in(alloc)?)?;
                    }
                    list.into()
                }
            };
            out.try_set(&slot.key, value)?;
        }
        Ok(out.into())
    }

    fn slots(&self) -> &[Slot] {
        match &self.body {
            Body::Object(slots) => slots,
            Body::Boolean(_) => &[],
        }
    }

    /// The slots of an object, or `None` for a boolean schema, which has
    /// no keywords to edit.
    fn slots_mut(&mut self) -> Option<&mut Vec<Slot>> {
        match &mut self.body {
            Body::Object(slots) => Some(slots),
            Body::Boolean(_) => None,
        }
    }

    fn raw(&self, key: &str) -> Option<&Value> {
        self.slots()
            .iter()
            .find_map(|s| match (&s.part, s.key == key) {
                (Part::Raw(v), true) => Some(v),
                _ => None,
            })
    }

    /// Sets a raw keyword, in place when it is there and last when it is
    /// not. A boolean schema has no keywords: it is made an object
    /// schema first, which `true` says nothing against.
    fn put_raw(&mut self, key: &str, value: Value) {
        if let Body::Boolean(_) = self.body {
            self.body = Body::Object(Vec::new());
        }
        let slots = self.slots_mut().expect("an object by now");
        match slots.iter_mut().find(|s| s.key == key) {
            Some(slot) => slot.part = Part::Raw(value),
            None => slots.push(Slot {
                key: key.to_string(),
                part: Part::Raw(value),
            }),
        }
    }

    fn drop_key(&mut self, key: &str) -> Option<Part> {
        let slots = self.slots_mut()?;
        let i = slots.iter().position(|s| s.key == key)?;
        Some(slots.remove(i).part)
    }

    fn flag(&self, key: &str) -> bool {
        self.raw(key)
            .and_then(|v| bool::try_from(v).ok())
            .unwrap_or(false)
    }

    fn set_flag(&mut self, key: &str, on: bool) {
        if on {
            self.put_raw(key, Value::from(true));
        } else {
            self.drop_key(key);
        }
    }

    // --- the typed keywords -------------------------------------------

    /// `title`, when there is one.
    pub fn title(&self) -> Option<&str> {
        self.raw(vocab::TITLE).and_then(TryAsRef::<str>::try_as_ref)
    }

    /// Sets `title`, or removes it with `None`.
    pub fn set_title(&mut self, title: Option<&str>) {
        self.set_text(vocab::TITLE, title);
    }

    /// `description`, when there is one.
    pub fn description(&self) -> Option<&str> {
        self.raw(vocab::DESCRIPTION)
            .and_then(TryAsRef::<str>::try_as_ref)
    }

    /// Sets `description`, or removes it with `None`.
    pub fn set_description(&mut self, description: Option<&str>) {
        self.set_text(vocab::DESCRIPTION, description);
    }

    fn set_text(&mut self, key: &str, text: Option<&str>) {
        match text {
            Some(text) => self.put_raw(key, Value::from(Text::new(text))),
            None => {
                self.drop_key(key);
            }
        }
    }

    /// Whether `writeOnly` is set: accepted, never handed back.
    pub fn write_only(&self) -> bool {
        self.flag(vocab::WRITE_ONLY)
    }

    /// Sets or clears `writeOnly` alone.
    pub fn set_write_only(&mut self, on: bool) {
        self.set_flag(vocab::WRITE_ONLY, on);
    }

    /// Whether `x-sensitive` is set: a secret, never printed.
    pub fn sensitive(&self) -> bool {
        self.flag(vocab::X_SENSITIVE)
    }

    /// Sets or clears the two marks
    /// [`FieldBuilder::sensitive`](super::FieldBuilder::sensitive) writes,
    /// `x-sensitive` and `writeOnly`.
    pub fn set_sensitive(&mut self, on: bool) {
        self.set_flag(vocab::X_SENSITIVE, on);
        self.set_flag(vocab::WRITE_ONLY, on);
    }

    /// Whether `readOnly` is set.
    pub fn read_only(&self) -> bool {
        self.flag(vocab::READ_ONLY)
    }

    /// Sets or clears `readOnly`.
    pub fn set_read_only(&mut self, on: bool) {
        self.set_flag(vocab::READ_ONLY, on);
    }

    /// Whether `deprecated` is set.
    pub fn deprecated(&self) -> bool {
        self.flag(vocab::DEPRECATED)
    }

    /// Sets or clears `deprecated`.
    pub fn set_deprecated(&mut self, on: bool) {
        self.set_flag(vocab::DEPRECATED, on);
    }

    // --- properties and required --------------------------------------

    fn properties_list(&self) -> &[(String, SchemaDoc)] {
        self.slots()
            .iter()
            .find_map(|s| match &s.part {
                Part::Properties(list) => Some(list.as_slice()),
                _ => None,
            })
            .unwrap_or(&[])
    }

    fn properties_mut(&mut self) -> Option<&mut Vec<(String, SchemaDoc)>> {
        self.slots_mut()?
            .iter_mut()
            .find_map(|s| match &mut s.part {
                Part::Properties(list) => Some(list),
                _ => None,
            })
    }

    /// Whether the document has a `properties` keyword of the typed shape,
    /// so `{"type": "object", "properties": {}}` (a table that declares no
    /// field) is told from `{"type": "object"}` (one that says nothing).
    pub fn declares_properties(&self) -> bool {
        self.slots()
            .iter()
            .any(|s| matches!(s.part, Part::Properties(_)))
    }

    /// The declared properties with their schemas, in declaration order.
    pub fn properties(&self) -> impl Iterator<Item = (&str, &SchemaDoc)> {
        self.properties_list().iter().map(|(k, d)| (k.as_str(), d))
    }

    /// The schema of one property.
    pub fn property(&self, key: &str) -> Option<&SchemaDoc> {
        self.properties_list()
            .iter()
            .find_map(|(k, d)| (k == key).then_some(d))
    }

    /// The schema of one property, to edit in place: a nested object's
    /// own `property_mut` reaches a field below it.
    pub fn property_mut(&mut self, key: &str) -> Option<&mut SchemaDoc> {
        self.properties_mut()?
            .iter_mut()
            .find_map(|(k, d)| (k == key).then_some(d))
    }

    /// Declares a property, replacing the one of that name (which keeps
    /// its place) and making it required or not.
    pub fn insert_property(&mut self, key: &str, schema: SchemaDoc, required: bool) {
        if let Body::Boolean(_) = self.body {
            self.body = Body::Object(Vec::new());
        }
        if let Some(list) = self.properties_mut() {
            match list.iter_mut().find(|(k, _)| k == key) {
                Some((_, doc)) => *doc = schema,
                None => list.push((key.to_string(), schema)),
            }
        } else {
            self.slots_mut().expect("an object by now").push(Slot {
                key: vocab::PROPERTIES.to_string(),
                part: Part::Properties(vec![(key.to_string(), schema)]),
            });
        }
        self.set_required(key, required);
    }

    /// Removes a property, and its name from `required`. The schema it
    /// had is handed back.
    pub fn remove_property(&mut self, key: &str) -> Option<SchemaDoc> {
        let list = self.properties_mut()?;
        let i = list.iter().position(|(k, _)| k == key)?;
        let (_, doc) = list.remove(i);
        self.set_required(key, false);
        Some(doc)
    }

    /// The names `required` lists, in order.
    pub fn required(&self) -> &[String] {
        self.slots()
            .iter()
            .find_map(|s| match &s.part {
                Part::Required(names) => Some(names.as_slice()),
                _ => None,
            })
            .unwrap_or(&[])
    }

    /// Whether `key` is listed as required.
    pub fn is_required(&self, key: &str) -> bool {
        self.required().iter().any(|n| n == key)
    }

    /// Lists `key` as required, or takes it off the list. An emptied
    /// list is removed, as a schema with nothing required omits it.
    pub fn set_required(&mut self, key: &str, required: bool) {
        if required {
            if self.is_required(key) {
                return;
            }
            let Some(slots) = self.slots_mut() else {
                return;
            };
            match slots.iter_mut().find_map(|s| match &mut s.part {
                Part::Required(names) => Some(names),
                _ => None,
            }) {
                Some(names) => names.push(key.to_string()),
                None => slots.push(Slot {
                    key: vocab::REQUIRED.to_string(),
                    part: Part::Required(vec![key.to_string()]),
                }),
            }
        } else if let Some(slots) = self.slots_mut()
            && let Some(i) = slots
                .iter()
                .position(|s| matches!(&s.part, Part::Required(n) if n.iter().any(|n| n == key)))
        {
            let empty = match &mut slots[i].part {
                Part::Required(names) => {
                    names.retain(|n| n != key);
                    names.is_empty()
                }
                _ => false,
            };
            if empty {
                slots.remove(i);
            }
        }
    }

    // --- items ---------------------------------------------------------

    /// A list's `items` schema.
    pub fn items(&self) -> Option<&SchemaDoc> {
        self.slots().iter().find_map(|s| match &s.part {
            Part::Items(doc) => Some(&**doc),
            _ => None,
        })
    }

    /// A list's `items` schema, to edit in place.
    pub fn items_mut(&mut self) -> Option<&mut SchemaDoc> {
        self.slots_mut()?
            .iter_mut()
            .find_map(|s| match &mut s.part {
                Part::Items(doc) => Some(&mut **doc),
                _ => None,
            })
    }

    /// Sets a list's `items` schema.
    pub fn set_items(&mut self, items: SchemaDoc) {
        if let Body::Boolean(_) = self.body {
            self.body = Body::Object(Vec::new());
        }
        let slots = self.slots_mut().expect("an object by now");
        match slots.iter_mut().find(|s| s.key == vocab::ITEMS) {
            Some(slot) => slot.part = Part::Items(Box::new(items)),
            None => slots.push(Slot {
                key: vocab::ITEMS.to_string(),
                part: Part::Items(Box::new(items)),
            }),
        }
    }

    // --- anyOf ---------------------------------------------------------

    /// A union's arms, the schemas `anyOf` lists, when it is a list of
    /// schemas.
    pub fn any_of(&self) -> Option<&[SchemaDoc]> {
        self.slots().iter().find_map(|s| match &s.part {
            Part::AnyOf(arms) => Some(arms.as_slice()),
            _ => None,
        })
    }

    /// A union's arms, to edit in place.
    pub fn any_of_mut(&mut self) -> Option<&mut Vec<SchemaDoc>> {
        self.slots_mut()?
            .iter_mut()
            .find_map(|s| match &mut s.part {
                Part::AnyOf(arms) => Some(arms),
                _ => None,
            })
    }

    /// Sets a union's arms, in place when `anyOf` is there and last when it
    /// is not.
    pub fn set_any_of(&mut self, arms: Vec<SchemaDoc>) {
        if let Body::Boolean(_) = self.body {
            self.body = Body::Object(Vec::new());
        }
        let slots = self.slots_mut().expect("an object by now");
        match slots.iter_mut().find(|s| s.key == vocab::ANY_OF) {
            Some(slot) => slot.part = Part::AnyOf(arms),
            None => slots.push(Slot {
                key: vocab::ANY_OF.to_string(),
                part: Part::AnyOf(arms),
            }),
        }
    }

    /// Removes `anyOf`, handing back its arms when it was a list of
    /// schemas.
    pub fn remove_any_of(&mut self) -> Option<Vec<SchemaDoc>> {
        match self.drop_key(vocab::ANY_OF)? {
            Part::AnyOf(arms) => Some(arms),
            _ => None,
        }
    }

    // --- extras --------------------------------------------------------

    /// A keyword this type has no typed view of, as it was read.
    pub fn extra(&self, key: &str) -> Option<&Value> {
        if TYPED.contains(&key) {
            return None;
        }
        self.raw(key)
    }

    /// Every such keyword, in the order it was read or added: `type`,
    /// the bounds, `enum`, `$ref`, a vendor's `x-` keys.
    pub fn extras(&self) -> impl Iterator<Item = (&str, &Value)> {
        self.slots().iter().filter_map(|s| match &s.part {
            Part::Raw(v) if !TYPED.contains(&s.key.as_str()) => Some((s.key.as_str(), v)),
            _ => None,
        })
    }

    /// Sets a keyword that has no typed method, in place when it is there
    /// and last when it is not. A key that has one is refused with
    /// [`DocError::Reserved`].
    pub fn set_extra(&mut self, key: &str, value: impl Into<Value>) -> Result<(), DocError> {
        if TYPED.contains(&key) {
            return Err(DocError::Reserved {
                key: key.to_string(),
            });
        }
        self.put_raw(key, value.into());
        Ok(())
    }

    /// Removes such a keyword, handing back what it held.
    pub fn remove_extra(&mut self, key: &str) -> Option<Value> {
        if TYPED.contains(&key) {
            return None;
        }
        match self.drop_key(key)? {
            Part::Raw(v) => Some(v),
            _ => None,
        }
    }

    /// Sets an `x-` annotation: [`set_extra`](SchemaDoc::set_extra)
    /// for a key that says it is one.
    pub fn annotate(&mut self, key: &str, value: impl Into<Value>) -> Result<(), DocError> {
        if !key.starts_with("x-") {
            return Err(DocError::NotAnAnnotation {
                key: key.to_string(),
            });
        }
        self.set_extra(key, value)
    }
}

impl Default for SchemaDoc {
    fn default() -> SchemaDoc {
        SchemaDoc::new()
    }
}

impl TryFrom<&Value> for SchemaDoc {
    type Error = DocError;

    fn try_from(value: &Value) -> Result<SchemaDoc, DocError> {
        SchemaDoc::from_value(value)
    }
}

impl TryFrom<&SchemaDoc> for Value {
    type Error = ValueError;

    fn try_from(doc: &SchemaDoc) -> Result<Value, ValueError> {
        doc.to_value()
    }
}

/// A `properties` map whose every value is a schema, or `None`.
fn typed_properties(v: &Value) -> Option<Part> {
    let map = TryAsRef::<Map>::try_as_ref(v)?;
    let mut out = Vec::with_capacity(map.len());
    for entry in map.entries() {
        out.push((
            entry.key().to_string(),
            SchemaDoc::from_value(entry.value()).ok()?,
        ));
    }
    Some(Part::Properties(out))
}

/// An `anyOf` list whose every member is a schema, or `None`.
fn typed_any_of(v: &Value) -> Option<Part> {
    let list = TryAsRef::<List>::try_as_ref(v)?;
    list.iter()
        .map(|arm| SchemaDoc::from_value(arm).ok())
        .collect::<Option<Vec<_>>>()
        .map(Part::AnyOf)
}

/// A `required` list of names, or `None`.
fn typed_required(v: &Value) -> Option<Part> {
    let list = TryAsRef::<List>::try_as_ref(v)?;
    list.iter()
        .map(|n| TryAsRef::<str>::try_as_ref(n).map(str::to_string))
        .collect::<Option<Vec<_>>>()
        .map(Part::Required)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::{FieldBuilder, SchemaBuilder};

    fn sample() -> Value {
        SchemaBuilder::new()
            .title("Login")
            .field(FieldBuilder::new("user", KindBuilder::string()).required())
            .field(FieldBuilder::new("token", KindBuilder::string()).sensitive())
            .field(FieldBuilder::new(
                "tags",
                KindBuilder::list(KindBuilder::string()),
            ))
            .field(
                FieldBuilder::new(
                    "tls",
                    KindBuilder::map(vec![
                        FieldBuilder::new("verify", KindBuilder::bool()).required(),
                    ]),
                )
                .required(),
            )
            .finish()
            .unwrap()
    }

    #[test]
    fn an_unedited_document_writes_back_equal() {
        let v = sample();
        assert_eq!(SchemaDoc::from_value(&v).unwrap().to_value().unwrap(), v);
    }

    #[test]
    fn a_property_is_removed_with_its_requiredness() {
        let mut doc = SchemaDoc::from_value(&sample()).unwrap();
        assert!(doc.is_required("user"));
        assert!(doc.remove_property("user").is_some());
        assert!(doc.property("user").is_none() && !doc.is_required("user"));
        assert!(doc.remove_property("user").is_none());
        let v = doc.to_value().unwrap();
        assert!(SchemaRef::new(&v).unwrap().find("user").is_none());
    }

    #[test]
    fn required_is_set_and_cleared_and_an_empty_list_is_dropped() {
        let mut doc = SchemaDoc::from_value(&sample()).unwrap();
        doc.set_required("tags", true);
        assert_eq!(doc.required(), ["user", "tls", "tags"]);
        doc.set_required("user", false);
        doc.set_required("tls", false);
        doc.set_required("tags", false);
        assert!(doc.required().is_empty());
        assert!(doc.to_value().unwrap().tag().is_ok());
        let v = doc.to_value().unwrap();
        let map: &Map = (&v).try_into().unwrap();
        assert!(map.get(vocab::REQUIRED).is_none());
    }

    #[test]
    fn marks_and_annotations_are_set_and_cleared() {
        let mut doc = SchemaDoc::from_value(&sample()).unwrap();
        let user = doc.property_mut("user").unwrap();
        user.set_write_only(true);
        user.annotate("x-provides", "account").unwrap();
        user.set_title(Some("User"));
        assert!(user.write_only() && !user.sensitive());
        assert_eq!(user.title(), Some("User"));
        let token = doc.property_mut("token").unwrap();
        assert!(token.sensitive() && token.write_only());
        token.set_sensitive(false);
        assert!(!token.sensitive() && !token.write_only());

        let v = doc.to_value().unwrap();
        let s = SchemaRef::new(&v).unwrap();
        let user = s.find("user").unwrap();
        assert_eq!(
            user.extra("x-provides")
                .and_then(TryAsRef::<str>::try_as_ref),
            Some("account")
        );
        assert!(!s.find("token").unwrap().is_sensitive());
    }

    #[test]
    fn a_nested_property_is_edited_in_place() {
        let mut doc = SchemaDoc::from_value(&sample()).unwrap();
        doc.property_mut("tls")
            .unwrap()
            .property_mut("verify")
            .unwrap()
            .set_description(Some("check the certificate"));
        let v = doc.to_value().unwrap();
        let tls = SchemaRef::new(&v).unwrap().find("tls").unwrap();
        let verify = tls.kind().fields().next().unwrap();
        assert_eq!(verify.description(), "check the certificate");
    }

    #[test]
    fn a_property_is_added_and_a_list_item_schema_edited() {
        let mut doc = SchemaDoc::from_value(&sample()).unwrap();
        doc.insert_property(
            "retries",
            SchemaDoc::from_kind(KindBuilder::int()).unwrap(),
            true,
        );
        assert!(doc.is_required("retries"));
        doc.property_mut("tags")
            .unwrap()
            .items_mut()
            .unwrap()
            .set_description(Some("one tag"));
        let v = doc.to_value().unwrap();
        let s = SchemaRef::new(&v).unwrap();
        assert!(s.find("retries").unwrap().is_required());
    }

    #[test]
    fn every_other_keyword_passes_through_in_order() {
        let mut inner = Map::new();
        inner.set("type", "string");
        inner.set("minLength", 2);
        inner.set("x-vendor", "kept");
        inner.set("pattern", "^a");
        let doc = SchemaDoc::from_value(&Value::from(inner)).unwrap();
        let keys: Vec<&str> = doc.extras().map(|(k, _)| k).collect();
        assert_eq!(keys, ["type", "minLength", "x-vendor", "pattern"]);
        assert!(doc.extra("x-vendor").is_some());
    }

    #[test]
    fn a_part_without_the_typed_shape_stays_as_it_was() {
        let mut m = Map::new();
        m.set("properties", 5);
        m.set("required", "user");
        let v = Value::from(m);
        let doc = SchemaDoc::from_value(&v).unwrap();
        assert_eq!(doc.properties().count(), 0);
        assert_eq!(doc.to_value().unwrap(), v);
    }

    #[test]
    fn typed_keys_are_refused_as_extras_and_annotations_need_x() {
        let mut doc = SchemaDoc::new();
        assert!(matches!(
            doc.set_extra("required", 1),
            Err(DocError::Reserved { .. })
        ));
        assert!(matches!(
            doc.annotate("provides", 1),
            Err(DocError::NotAnAnnotation { .. })
        ));
        doc.set_extra("type", "object").unwrap();
        assert!(doc.remove_extra("type").is_some());
    }

    #[test]
    fn boolean_schemas_and_non_schemas() {
        let t = SchemaDoc::from_value(&Value::from(true)).unwrap();
        assert_eq!(t.to_value().unwrap(), Value::from(true));
        assert_eq!(
            SchemaDoc::from_value(&Value::from(5)),
            Err(DocError::NotASchema)
        );
        let mut t = t;
        t.set_title(Some("x"));
        assert_eq!(t.title(), Some("x"));
    }
}
