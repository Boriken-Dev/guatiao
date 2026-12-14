// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Where a configuration loosens something a default keeps tight.
//!
//! A field marked `x-weakens` names a protection that the value it is
//! given gives up: `{"text": "the Python source shares the host's
//! interpreter", "when": {"const": "inherit"}}`. [`weakened`] walks a
//! configuration with its schema and lists each marked field whose value
//! matches (`when` is a schema the value is checked against; without it
//! any given value matches). A field the configuration does not give is
//! not listed, whatever its default.
//!
//! The text is the schema author's and is reported as written; the value
//! is never quoted, so a field that is also a secret leaks nothing here.
//!
//! The walk goes where [`differences`](super::differences) goes: declared
//! fields, an open map's entries and the fields of a variant's selected
//! arm. A list's elements are not walked.

#![forbid(unsafe_code)]

use alloc::string::{String, ToString};
use alloc::vec::Vec;

use super::read::{Kind, SchemaRef, peel_once};
use super::redact::undeclared;
use super::validate::accepts;
use super::vocab;
use crate::value::alloc::Alloc;
use crate::value::convert::{ToValue, TryAsRef};
use crate::value::error::{MAX_DEPTH, ValueError};
use crate::value::merge::path::render;
use crate::value::types::{List, Map, Text, Value};

/// What a field gives up when it is set: the value of `x-weakens`.
///
/// Written with [`FieldBuilder::weakens`](super::FieldBuilder::weakens),
/// read with [`FieldRef::weakens`](super::FieldRef::weakens).
#[derive(Debug, Clone, PartialEq)]
pub struct Weakens {
    text: String,
    when: Option<Value>,
}

impl Weakens {
    /// A field that weakens whenever it is given. `text` says what it
    /// gives up, in the words a person reads.
    pub fn new(text: &str) -> Weakens {
        Weakens {
            text: text.to_string(),
            when: None,
        }
    }

    /// Only when the value equals `value`: `{"const": value}`.
    #[must_use]
    pub fn when_equals(self, value: impl Into<Value>) -> Weakens {
        self.when_keyword(vocab::CONST, value.into())
    }

    /// Only when the value is a number above `bound`:
    /// `{"type": "number", "exclusiveMinimum": bound}`.
    #[must_use]
    pub fn when_above(self, bound: impl Into<Value>) -> Weakens {
        self.when_number(vocab::EXCLUSIVE_MINIMUM, bound.into())
    }

    /// Only when the value is a number below `bound`:
    /// `{"type": "number", "exclusiveMaximum": bound}`.
    #[must_use]
    pub fn when_below(self, bound: impl Into<Value>) -> Weakens {
        self.when_number(vocab::EXCLUSIVE_MAXIMUM, bound.into())
    }

    /// Only when the value is accepted by `schema`, any schema.
    #[must_use]
    pub fn when(mut self, schema: Value) -> Weakens {
        self.when = Some(schema);
        self
    }

    // A bound alone says nothing of a value of another kind, which a schema
    // with no `type` accepts.
    fn when_number(self, key: &str, bound: Value) -> Weakens {
        let mut m = Map::new();
        m.set(vocab::TYPE, vocab::TYPE_NUMBER);
        m.set(key, bound);
        self.when(m.into())
    }

    fn when_keyword(self, key: &str, value: Value) -> Weakens {
        let mut m = Map::new();
        m.set(key, value);
        self.when(m.into())
    }
}

impl ToValue for Weakens {
    fn to_value_in(&self, alloc: Alloc) -> Result<Value, ValueError> {
        let mut m = Map::new_in(alloc);
        m.set_in("text", Text::new_in(alloc, &self.text)?, alloc)?;
        if let Some(when) = &self.when {
            m.set_in("when", when.to_value_in(alloc)?, alloc)?;
        }
        Ok(m.into())
    }
}

/// One setting that gives something up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Weakened {
    /// The key segments from the root, as in
    /// [`Difference::path`](super::Difference::path).
    pub path: Vec<String>,
    /// What the setting gives up, as its schema wrote it.
    pub text: String,
}

impl Weakened {
    /// The path as one line in `guatiao-intake`'s grammar.
    pub fn key(&self) -> String {
        render(&self.path)
    }
}

/// The settings `config` gives that `schema` marks `x-weakens`, in order
/// of their paths.
///
/// **Run [`inline_refs`](super::inline_refs) first**: a place under a
/// `$ref` that is still there is not walked.
///
/// # Errors
///
/// [`ValueError::TooDeep`] for a value nested past `MAX_DEPTH`.
pub fn weakened(schema: SchemaRef<'_>, config: &Value) -> Result<Vec<Weakened>, ValueError> {
    let mut out = Vec::new();
    walk(schema.as_value(), config, &mut Vec::new(), 0, &mut out)?;
    Ok(out)
}

/// [`weakened`] as a value, for a caller that reads values and not Rust
/// types: a list of maps `{path: [segments], key: text, text: text}`.
pub fn weakened_value_in(
    schema: SchemaRef<'_>,
    config: &Value,
    alloc: Alloc,
) -> Result<Value, ValueError> {
    let mut list = List::new_in(alloc);
    for w in weakened(schema, config)? {
        let mut path = List::new_in(alloc);
        for segment in &w.path {
            path.push_in(Text::new_in(alloc, segment)?, alloc)?;
        }
        let mut entry = Map::new_in(alloc);
        entry.set_in("path", path, alloc)?;
        entry.set_in("key", Text::new_in(alloc, &w.key())?, alloc)?;
        entry.set_in("text", Text::new_in(alloc, &w.text)?, alloc)?;
        list.push_in(entry, alloc)?;
    }
    Ok(list.into())
}

/// A field's `x-weakens`, borrowed: [`FieldRef::weakens`](super::FieldRef::weakens).
#[derive(Debug, Clone, Copy)]
pub struct WeakensRef<'a> {
    text: &'a str,
    when: Option<&'a Value>,
}

impl<'a> WeakensRef<'a> {
    pub(super) fn read(schema: &'a Value) -> Option<WeakensRef<'a>> {
        let m = TryAsRef::<Map>::try_as_ref(schema)?
            .get(vocab::X_WEAKENS)
            .and_then(TryAsRef::<Map>::try_as_ref)?;
        Some(WeakensRef {
            text: m.get("text").and_then(TryAsRef::<str>::try_as_ref)?,
            when: m.get("when"),
        })
    }

    /// What the field gives up.
    pub fn text(&self) -> &'a str {
        self.text
    }

    /// The schema a given value must match for the mark to apply; `None`
    /// when any given value does.
    pub fn when(&self) -> Option<&'a Value> {
        self.when
    }
}

/// The text of `schema`'s `x-weakens` when `value` matches it, looking
/// through what an optional or a lone `allOf` wraps.
fn mark<'a>(schema: &'a Value, value: &Value) -> Option<&'a str> {
    let mut k = schema;
    loop {
        if let Some(m) = TryAsRef::<Map>::try_as_ref(k)
            .and_then(|m| m.get(vocab::X_WEAKENS))
            .and_then(TryAsRef::<Map>::try_as_ref)
        {
            let text = m.get("text").and_then(TryAsRef::<str>::try_as_ref)?;
            return match m.get("when") {
                Some(when) if !accepts(when, value) => None,
                _ => Some(text),
            };
        }
        k = peel_once(k)?;
    }
}

fn walk(
    schema: &Value,
    value: &Value,
    path: &mut Vec<String>,
    depth: u32,
    out: &mut Vec<Weakened>,
) -> Result<(), ValueError> {
    if depth >= MAX_DEPTH {
        return Err(ValueError::TooDeep);
    }
    if let Some(text) = mark(schema, value) {
        out.push(Weakened {
            path: path.clone(),
            text: text.to_string(),
        });
    }
    let Some(map) = TryAsRef::<Map>::try_as_ref(value) else {
        return Ok(());
    };
    let kind = Kind::read(Some(schema));
    // Entries in key order, so the result is in order of its paths.
    let mut keys: Vec<&str> = map.iter().map(|e| e.key()).collect();
    keys.sort_unstable();
    match kind {
        Kind::Map(owner) => {
            let extra = undeclared(owner);
            for key in keys {
                let part = kind
                    .fields()
                    .find(|f| f.key() == key)
                    .map(|f| f.as_value())
                    .or(extra);
                child(part, map, key, path, depth, out)?;
            }
        }
        Kind::MapOf(owner) => {
            let element = undeclared(owner);
            for key in keys {
                child(element, map, key, path, depth, out)?;
            }
        }
        Kind::Variant { tag, .. } => {
            let Some(arm) = map
                .get(tag)
                .and_then(TryAsRef::<str>::try_as_ref)
                .and_then(|c| kind.arms().find(|a| a.value() == c))
            else {
                return Ok(());
            };
            for key in keys.into_iter().filter(|k| *k != tag) {
                let part = arm.fields().find(|f| f.key() == key).map(|f| f.as_value());
                child(part, map, key, path, depth, out)?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn child(
    schema: Option<&Value>,
    map: &Map,
    key: &str,
    path: &mut Vec<String>,
    depth: u32,
    out: &mut Vec<Weakened>,
) -> Result<(), ValueError> {
    let (Some(schema), Some(value)) = (schema, map.get(key)) else {
        return Ok(());
    };
    path.push(key.to_string());
    let done = walk(schema, value, path, depth + 1, out);
    path.pop();
    done
}
