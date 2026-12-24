// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The flat projection, for a caller that cannot link Rust.
//!
//! Moved here with the projection itself: a schema describes a struct,
//! and naming a place inside one is this library's business.

use alloc::collections::BTreeMap;
use core::ptr;

use guatiao::schema::ValidationError;
use guatiao::schema::read::{FieldRef, SchemaRef};
use guatiao::value::alloc::{Alloc, Allocator};
use guatiao::value::convert::TryAsRef;
use guatiao::value::status::Status;
use guatiao::value::types::{List, Map, Str, Text, Value};

use super::exports::{entry, guard_with, out};

// --- the flat projection ------------------------------------------------
//
// A front end that only has `key -> text` — an INI file, a web form, a
// command line — is the consumer least likely to be written in Rust, so
// this is the half of the schema API that most needed a boundary.
//
// **The store is an ordinary map of strings.** Not a new type: a C caller
// builds one with `guatiao_map_set` and frees it with
// `guatiao_value_free`, like everything else it holds.

/// A map of `key -> text` as a `BTreeMap`, or `None` if any value is not
/// a string.
///
/// Strict about the kind rather than stringifying whatever it finds: a
/// flat store holds text by definition, and a caller that put a number in
/// one has made a mistake worth hearing about at the boundary instead of
/// two layers in.
fn store_of(v: &Value) -> Option<BTreeMap<String, String>> {
    let mut out = BTreeMap::new();
    for entry in TryAsRef::<Map>::try_as_ref(v).map(Map::entries)? {
        let Some(text) = TryAsRef::<str>::try_as_ref(entry.value()) else {
            // A store that is not one: the copies made so far go too.
            crate::flat::wipe(&mut out);
            return None;
        };
        out.insert(entry.key().to_string(), text.to_string());
    }
    Some(out)
}

/// The same, back into a value.
fn store_into(alloc: Alloc, store: &BTreeMap<String, String>) -> Option<Value> {
    let mut out = Map::new_in(alloc);
    for (k, v) in store {
        out.try_set(k, Text::new_in(alloc, v).map(Value::from).ok()?)
            .ok()?;
    }
    Some(out.into())
}

/// The field a key names, following one level of projection.
///
/// The three exports below all need it, and doing it once is what keeps
/// them agreeing about what `auth.password` means.
///
/// # Safety
///
/// `schema` is non-null and addresses a well-formed value, and `key` is a
/// readable view.
unsafe fn field_at<'a>(schema: *const Value, key: Str) -> Option<FieldRef<'a>> {
    // SAFETY: the caller's contract.
    let schema = SchemaRef::new(unsafe { &*schema })?;
    // SAFETY: as above.
    let key = core::str::from_utf8(key.into()).ok()?;
    crate::flat::resolve(schema, key)
}

/// The value at `path` inside `value`, or null.
///
/// `agent[1].name[home].host`: a dot is a member, a bracket is a list
/// position or a map key, and which one a bracket means is decided by
/// what it is applied to. A path that names nothing answers null, and so
/// does one that is not a path at all — the two are the same answer to a
/// C caller, which is why the grammar's byte offsets stay on the Rust
/// side.
///
/// **This walks a VALUE and asks no schema.** For what the schema says
/// about a path, use `guatiao_intake_resolve`.
///
/// The result **borrows from `value`** and is valid for as long as it is.
/// Nothing is allocated, so nothing is freed.
///
/// # Safety
///
/// `value` addresses a well-formed value, and `path` a readable view.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn guatiao_intake_path_get(value: *const Value, path: Str) -> *const Value {
    if value.is_null() {
        return ptr::null();
    }
    guard_with(ptr::null(), || {
        // SAFETY: as above.
        let Ok(text) = core::str::from_utf8(path.into()) else {
            return ptr::null();
        };
        let Ok(parsed) = crate::path::parse(text) else {
            return ptr::null();
        };
        // SAFETY: the caller's contract.
        match crate::path::get(unsafe { &*value }, parsed) {
            Some(found) => found as *const Value,
            None => ptr::null(),
        }
    })
}

/// The field governing a flat key, or null.
///
/// Follows one level of projection, so `auth.password` answers the arm
/// field's own field rather than the `auth` field. Every per-field flag
/// a caller wants — required, advanced, sensitive, the title — is read
/// off the value this hands back, so the boundary needs one lookup rather
/// than one export per flag.
///
/// The result **borrows from `schema`** and is valid for as long as it is.
///
/// # Safety
///
/// `schema` addresses a well-formed value, and `key` a readable view.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn guatiao_intake_resolve(schema: *const Value, key: Str) -> *const Value {
    if schema.is_null() {
        return ptr::null();
    }
    guard_with(ptr::null(), || {
        // SAFETY: the caller's contract.
        let Some(schema) = SchemaRef::new(unsafe { &*schema }) else {
            return ptr::null();
        };
        // SAFETY: as above.
        let Ok(key) = core::str::from_utf8(key.into()) else {
            return ptr::null();
        };
        match crate::flat::resolve(schema, key) {
            Some(field) => field.as_value() as *const Value,
            None => ptr::null(),
        }
    })
}

/// The flat keys one field projects onto, as a list of strings: its own,
/// then one per field of every arm, spelled the way `guatiao_intake_flatten`
/// writes them (a name holding a `.` or a bracket is `owner[a.b]`). A
/// member that is itself a container stores its leaves below its key
/// (`auth.inner.plain`, `agent[0]`), and those are not listed: everything
/// the field writes is at or under one of these keys.
///
/// Takes the schema and a key rather than a field, because **a field's
/// name is not inside the field**: it is the key it is filed under in
/// `properties`, so a bare pointer to a field's schema cannot say what it
/// is called. Same for the three below.
///
/// `out` is written the absent marker on entry, so a failed call leaves
/// it ABSENT. A null or unusable allocator is `GUATIAO_ERR_ALLOC`.
///
/// # Safety
///
/// `schema` addresses a well-formed value, `key` a readable view, and
/// `out` writable storage for one value.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn guatiao_intake_flat_keys(
    schema: *const Value,
    key: Str,
    alloc: *const Allocator,
    out: *mut Value,
) -> Status {
    out!(out);
    entry!(schema, out => {
        // SAFETY: the caller's contract.
        let Some(field) = (unsafe { field_at(schema, key) }) else {
            return Status::GUATIAO_ERR_WRONG_KIND;
        };
        // SAFETY: as above.
        let Ok(alloc) = (unsafe { Alloc::from_raw(alloc) }) else {
            return Status::GUATIAO_ERR_ALLOC;
        };
        let mut list = List::new_in(alloc);
        for key in crate::flat::keys(field) {
            let Ok(item) = Text::new_in(alloc, &key).map(Value::from) else {
                return Status::GUATIAO_ERR_ALLOC;
            };
            if list.try_push(item).is_err() {
                return Status::GUATIAO_ERR_ALLOC;
            }
        }
        // SAFETY: `out` is writable by contract, and the tree moves into
        // it rather than being copied.
        unsafe { ptr::write(out, list.into()) };
        Status::GUATIAO_OK
    })
}

/// Writes a value into a flat store of `key -> text`: a tagged field keeps
/// its discriminant under its own key and its payload under `key.member`, a
/// nested object dots, a list indexes (`agent[0].name`) and an open map
/// brackets (`env[PATH]`).
///
/// **A leaf is the text its field spells it as** (`docs/encodings.md`, "A
/// value in a flat store"): a number as it was written, a boolean as `true`
/// or `false`, bytes as padded standard base64, an open value (a field no
/// schema describes) as one entry of compact JSON. **A container with
/// entries never writes its own key; an empty one writes `[]` (a list or
/// tuple) or `{}` (an object or open map)** there, so an empty list and an
/// absent one differ. Null is not written. A union keeps the shape of the
/// arm its value is of: a scalar is its text at the field's key, a map its
/// members or keys below it, a list its positions below it.
///
/// **A secret leaves no copy of its own.** When `alloc` is the wiping
/// allocator, or the value holds anything that lives there, the store the
/// call builds is overwritten before it is freed, and the texts written for
/// bytes and open values are sized before they are written. `unflatten` and
/// `validate_texts` do the same for a store that holds a secret.
///
/// `GUATIAO_ERR_WRONG_KIND` when the key names no field, or the value's
/// shape contradicts the field's kind at the top (a list where an object
/// is declared, a tag naming no arm, a scalar field given a container, a
/// value that would go in an alternative that is itself a variant or a
/// union), or it nests 128 or more containers deep; all of which are the
/// same "it does not apply" the Rust side reports as `false`.
///
/// `out` is written the absent marker on entry, so a failed call leaves
/// it ABSENT. A null or unusable allocator is `GUATIAO_ERR_ALLOC`.
///
/// # Safety
///
/// Every non-null pointer addresses what its type says, `key` is a
/// readable view, and `out` addresses writable storage for one value.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn guatiao_intake_flatten(
    schema: *const Value,
    key: Str,
    value: *const Value,
    alloc: *const Allocator,
    out: *mut Value,
) -> Status {
    out!(out);
    entry!(schema, value, out => {
        // SAFETY: the caller's contract.
        let value = unsafe { &*value };
        // SAFETY: as above.
        let Some(field) = (unsafe { field_at(schema, key) }) else {
            return Status::GUATIAO_ERR_WRONG_KIND;
        };
        // SAFETY: as above.
        let Ok(alloc) = (unsafe { Alloc::from_raw(alloc) }) else {
            return Status::GUATIAO_ERR_ALLOC;
        };

        let mut store = BTreeMap::new();
        let fits = crate::flat::flatten(field, value, &mut store);
        let flat = if fits { store_into(alloc, &store) } else { None };
        // The store holds a copy of every leaf: overwritten when the value
        // or the caller's allocator is a secret.
        if alloc.is_wiping() || value.is_sensitive() {
            crate::flat::wipe(&mut store);
        }
        if !fits {
            return Status::GUATIAO_ERR_WRONG_KIND;
        }
        let Some(flat) = flat else {
            return Status::GUATIAO_ERR_ALLOC;
        };
        // SAFETY: `out` is writable by contract.
        unsafe { ptr::write(out, flat) };
        Status::GUATIAO_OK
    })
}

/// Rebuilds a value from a flat store: a tagged field, an object, a list
/// or an open map.
///
/// The reverse of [`guatiao_intake_flatten`], and the round trip is what
/// makes the projection usable: a front end reads text, hands it back, and
/// gets the value the schema describes.
///
/// **Reading is typed**: each leaf is read by its field's kind, so an
/// integer or real is a number (keeping its text), a boolean a boolean,
/// bytes are decoded from base64, and an open value is read as JSON (a text
/// that is not JSON is the string as written). A text that does not read
/// as its field's kind is left out, as an undeclared entry is;
/// `guatiao_intake_validate_texts` is the check that names it. `[]` and `{}`
/// at a container's own key are the empty list and the empty object. A
/// union reads named children as its object alternative, positions as its
/// array alternative, and other text at its own key by its scalar
/// alternatives in declared order.
///
/// `GUATIAO_ERR_WRONG_KIND` when the key names no field, `flat` is not a
/// map of strings, **nothing is stored under the field**, or the stored
/// shape cannot be this kind (a tagged field whose discriminant is
/// missing or names no arm). An entry the schema does not declare is
/// dropped.
///
/// `out` is written the absent marker on entry, so a failed call leaves
/// it ABSENT. A null or unusable allocator is `GUATIAO_ERR_ALLOC`.
///
/// # Safety
///
/// As for [`guatiao_intake_flatten`]. `flat` is a map whose values are all
/// strings; one that is not answers `GUATIAO_ERR_WRONG_KIND`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn guatiao_intake_unflatten(
    schema: *const Value,
    key: Str,
    flat: *const Value,
    alloc: *const Allocator,
    out: *mut Value,
) -> Status {
    out!(out);
    entry!(schema, flat, out => {
        // SAFETY: the caller's contract.
        let flat = unsafe { &*flat };
        // SAFETY: as above.
        let Some(field) = (unsafe { field_at(schema, key) }) else {
            return Status::GUATIAO_ERR_WRONG_KIND;
        };
        let Some(mut store) = store_of(flat) else {
            return Status::GUATIAO_ERR_WRONG_KIND;
        };
        // SAFETY: as above.
        let Ok(alloc) = (unsafe { Alloc::from_raw(alloc) }) else {
            crate::flat::wipe_if(flat.is_sensitive(), &mut store);
            return Status::GUATIAO_ERR_ALLOC;
        };
        let built = crate::flat::unflatten(alloc, field, &store);
        crate::flat::wipe_if(alloc.is_wiping() || flat.is_sensitive(), &mut store);
        let Some(built) = built else {
            return Status::GUATIAO_ERR_WRONG_KIND;
        };
        // SAFETY: `out` is writable by contract.
        unsafe { ptr::write(out, built) };
        Status::GUATIAO_OK
    })
}

/// Checks a flat store of text the way [`guatiao_intake_unflatten`] reads
/// it: every key is declared, its text reads as the field's kind, and the
/// reading passes the field's own constraints.
///
/// `GUATIAO_OK` when the store is accepted. `GUATIAO_ERR_BAD_VALUE` when
/// an entry or a required field is refused, with `out_error` (which may
/// be null) holding the map `guatiao_schema_validate` writes: `key` the
/// store key (`agent[1].port`), then `known` (the names the schema
/// declares) for an undeclared key or `expected`, `keyword` and `limit`
/// for a refused text, and `message`. `keyword` and `limit` are the JSON
/// Schema keyword that refused and its value in the schema, as
/// `guatiao_schema_validate` names them (a payload under no chosen arm is
/// `x-variant-tag`, a member its arm does not declare
/// `additionalProperties`). `expected` names the spelling wanted and
/// never quotes the text. `GUATIAO_ERR_WRONG_KIND` when `schema` is not a schema or `flat`
/// is not a map of strings.
///
/// `out_error` is written the absent marker on entry. A null or unusable
/// allocator leaves it ABSENT; the status is still `GUATIAO_ERR_BAD_VALUE`.
///
/// # Safety
///
/// Every non-null pointer addresses what its type says, and `out_error`
/// addresses writable storage for one value.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn guatiao_intake_validate_texts(
    schema: *const Value,
    flat: *const Value,
    alloc: *const Allocator,
    out_error: *mut Value,
) -> Status {
    out!(out_error);
    entry!(schema, flat => {
        // SAFETY: the caller's contract.
        let (schema, flat) = unsafe { (&*schema, &*flat) };
        let Some(schema) = SchemaRef::new(schema) else {
            return Status::GUATIAO_ERR_WRONG_KIND;
        };
        let Some(mut store) = store_of(flat) else {
            return Status::GUATIAO_ERR_WRONG_KIND;
        };
        let secret = flat.is_sensitive();
        let reading = if secret { Alloc::wiping() } else { Alloc::rust() };
        let checked = crate::texts::validate_texts_in(schema, &store, reading);
        crate::flat::wipe_if(flat.is_sensitive(), &mut store);
        let Err(error) = checked else {
            return Status::GUATIAO_OK;
        };
        if !out_error.is_null()
            // SAFETY: the caller's contract.
            && let Ok(alloc) = (unsafe { Alloc::from_raw(alloc) })
            && let Some(detail) = describe_validation(&error, alloc)
        {
            // SAFETY: `out_error` is writable by contract.
            unsafe { ptr::write(out_error, detail) };
        }
        Status::GUATIAO_ERR_BAD_VALUE
    })
}

/// The refusal as a map in the shape `guatiao_schema_validate` writes.
fn describe_validation(error: &ValidationError, alloc: Alloc) -> Option<Value> {
    let text = |s: &str| Text::new_in(alloc, s).map(Value::from).ok();
    let mut out = Map::new_in(alloc);
    match error {
        ValidationError::UnknownOption { key, known } => {
            out.try_set("key", text(key)?).ok()?;
            let mut list = List::new_in(alloc);
            for name in known {
                list.try_push(text(name)?).ok()?;
            }
            out.try_set("known", list).ok()?;
        }
        ValidationError::BadValue {
            key,
            expected,
            refusal,
        } => {
            out.try_set("key", text(key)?).ok()?;
            out.try_set("expected", text(expected)?).ok()?;
            if let Some(refusal) = refusal {
                out.try_set("keyword", text(refusal.keyword())?).ok()?;
                if let Some(limit) = refusal.limit() {
                    out.try_set("limit", limit.clone_in(alloc).ok()?).ok()?;
                }
            }
        }
        _ => {}
    }
    out.try_set("message", text(&error.to_string())?).ok()?;
    Some(out.into())
}
