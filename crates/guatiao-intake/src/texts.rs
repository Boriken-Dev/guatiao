// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Checking a store of text against a schema.
//!
//! A front end that holds `key -> text` and nothing else -- a command
//! line, a query string, an INI file, a form's fields -- asks a different
//! question from one holding a value: every entry is text, so the check
//! is per key and the schema is what says which key means what.
//!
//! `guatiao::schema::validate_text` answers for ONE text against one
//! field, which needs no path and stays there. This one takes a store,
//! which means it takes the path language, which is why it is here.

#![forbid(unsafe_code)]

use alloc::collections::BTreeMap;

use guatiao::schema::read::{FieldRef, Kind, SchemaRef};
use guatiao::schema::validate::{read_text, validate_text_in};
use guatiao::schema::{Refusal, ValidationError, vocab};
use guatiao::value::alloc::Alloc;
use guatiao::value::types::{Text, Value};

use crate::flat::{alternatives, holds, is_array, is_object, resolve_in, root_path};

/// A refusal naming the field, what would have been accepted and the
/// keyword that refused.
///
/// The same shape `guatiao::schema::validate` builds, written here
/// because the variant's fields are public and the helper is not.
fn bad(key: &str, expected: impl Into<String>, refusal: Option<Refusal>) -> ValidationError {
    ValidationError::BadValue {
        key: key.to_string(),
        expected: expected.into(),
        refusal,
    }
}

/// Whether every entry of `values` is accepted by `schema`.
///
/// **A store is accepted exactly when `unflatten` reads it**: every entry
/// is declared, its text reads as its field's kind
/// ([`read_text`](guatiao::schema::validate::read_text)) and passes the
/// field's rules ([`validate_text`](guatiao::schema::validate::validate_text)). A container's own key holds only its
/// empty spelling, `[]` or `{}`; its entries are the keys below it. A
/// refusal names the **store key** (`agent[1].port`), never the text.
///
/// An undeclared key is an error rather than something to ignore. Silently
/// dropping a misspelled field is how somebody ends up convinced a
/// setting does nothing.
///
/// A dotted key is a tagged field's payload, checked against the arm the
/// store selects -- see [`crate::flat::resolve_in`]. The flat spelling
/// carries the discriminant only under the field's own key, so this is
/// the one place the text form can say what the nested form says: a
/// field belonging to an unselected arm is refused, not ignored.
///
/// A required field is satisfied by any entry at or under its key, since
/// a container never writes its own key when it has entries.
pub fn validate_texts(
    schema: SchemaRef<'_>,
    values: &BTreeMap<String, String>,
) -> Result<(), ValidationError> {
    validate_texts_in(schema, values, Alloc::rust())
}

/// [`validate_texts`], reading each text through `alloc`: the wiping
/// allocator for a store that holds a secret, so no copy of a text is left
/// behind to be freed unwiped.
pub fn validate_texts_in(
    schema: SchemaRef<'_>,
    values: &BTreeMap<String, String>,
    alloc: Alloc,
) -> Result<(), ValidationError> {
    validate_given_texts_in(schema, values, alloc)?;
    for field in schema.fields() {
        if field.is_required() && !holds(values, &root_path(field.key())) {
            let name = Text::new_in(Alloc::rust(), field.key()).map(Value::from);
            return Err(bad(
                field.key(),
                "a value — it is required",
                Some(Refusal::new(vocab::REQUIRED, name.ok())),
            ));
        }
    }
    Ok(())
}

/// [`validate_texts`] for a store holding a part of what the schema
/// declares, such as the options of an address or the flags of a command
/// line: every entry is judged and a required field that is absent is not
/// asked for. Whoever puts the parts together judges the whole.
pub fn validate_given_texts(
    schema: SchemaRef<'_>,
    values: &BTreeMap<String, String>,
) -> Result<(), ValidationError> {
    validate_given_texts_in(schema, values, Alloc::rust())
}

/// [`validate_given_texts`], reading each text through `alloc`, as
/// [`validate_texts_in`] does.
pub fn validate_given_texts_in(
    schema: SchemaRef<'_>,
    values: &BTreeMap<String, String>,
    alloc: Alloc,
) -> Result<(), ValidationError> {
    for (key, text) in values {
        let field = resolve_in(schema, key, |k| values.get(k).cloned())?;
        entry(field, text, alloc).map_err(|refusal| match refusal {
            ValidationError::BadValue {
                expected, refusal, ..
            } => bad(key, expected, refusal),
            other => other,
        })?;
    }
    Ok(())
}

/// One entry: the text at a field's own key.
fn entry(field: FieldRef<'_>, text: &str, alloc: Alloc) -> Result<(), ValidationError> {
    let kind = field.kind();
    let (object, array) = match kind {
        Kind::Map(_) | Kind::MapOf(_) => (true, false),
        Kind::List { .. } | Kind::Tuple(_) => (false, true),
        Kind::Union(any_of) => {
            let alternatives = alternatives(any_of);
            (
                alternatives.iter().any(|a| is_object(&a.kind())),
                alternatives.iter().any(|a| is_array(&a.kind())),
            )
        }
        _ => (false, false),
    };
    if (object && text == "{}") || (array && text == "[]") {
        return Ok(());
    }
    match kind {
        // The discriminant, checked against the arms.
        Kind::Variant { .. } => validate_text_in(field, text, alloc),
        Kind::Map(_) | Kind::MapOf(_) => Err(bad(
            field.key(),
            "an object written {} when empty (its members are keyed below it)",
            Refusal::of(field.as_value(), vocab::TYPE),
        )),
        Kind::List { .. } | Kind::Tuple(_) => Err(bad(
            field.key(),
            "a list written [] when empty (its items are keyed [0], [1], ...)",
            Refusal::of(field.as_value(), vocab::TYPE),
        )),
        _ => {
            read_text(field, text, alloc)?;
            validate_text_in(field, text, alloc)
        }
    }
}
