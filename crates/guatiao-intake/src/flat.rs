// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Projecting a tagged value onto flat `key -> text` storage.
//!
//! The discriminant goes under the field's own key and each payload field
//! under `<key>.<field>`. That is also the URI spelling —
//! `?auth=userpass&auth.username=alice` — which is what lets a command
//! line select an arm at all.
//!
//! # The deletion is first, and unconditional
//!
//! [`flatten`] clears every `<key>.*` entry before it writes, and
//! [`unflatten`] drops any it finds that the selected arm does not
//! declare. That is what makes "an arm with no fields stores nothing" a
//! property of the code rather than a convention somebody has to remember.
//!
//! Move the deletion after the writes, or make it conditional on the new
//! arm, and a field that two arms happen to share keeps the old arm's
//! value. Same bug, longer fuse.

#![forbid(unsafe_code)]

use alloc::borrow::Cow;
use alloc::collections::{BTreeMap, BTreeSet};
use core::ops::Bound;
use guatiao::value::convert::TryAsRef;

use crate::path::{self, Segment};
use guatiao::schema::read::{FieldRef, Kind, SchemaRef};
use guatiao::schema::validate::{read_text, text_for, text_of};
use guatiao::schema::vocab as schema_vocab;
use guatiao::schema::{Refusal, ValidationError};
use guatiao::value::alloc::Alloc;
use guatiao::value::error::MAX_DEPTH;
use guatiao::value::error::ValueError;
use guatiao::value::read::str_or;
use guatiao::value::types::{List, Map, Tag, Text, Value};

/// Between a field's key and one of its payload fields.
pub const SEPARATOR: char = '.';

/// Overwrites every key and text of `store` with zeros and empties it, for
/// a store that held a secret.
///
/// The strings are overwritten where they stand, so what a store holds
/// is wiped; one that grew left earlier blocks behind, which is why the
/// projections here size each text before they write it.
pub fn wipe(store: &mut BTreeMap<String, String>) {
    for (mut key, mut text) in core::mem::take(store) {
        guatiao::Wipe::wipe(&mut key);
        guatiao::Wipe::wipe(&mut text);
    }
}

/// [`wipe`], when `secret`.
pub(crate) fn wipe_if(secret: bool, store: &mut BTreeMap<String, String>) {
    if secret {
        wipe(store);
    }
}

/// Writes a value into flat storage, one entry per leaf.
///
/// `{"agent": [{"name": "one"}]}` stores `agent[0].name`. A nested
/// object, a list and an open map are each walked; a tagged field keeps
/// its discriminant under its **own** key, because that is the thing a
/// command line selects (`?auth=userpass&auth.username=alice`).
///
/// A leaf is the text its field spells it as
/// (`guatiao::schema::validate::text_for`): a number as it was
/// written, bytes as padded standard base64, an open value as compact JSON.
/// [`unflatten`] reads each back by the same field's kind.
///
/// Answers whether the value fits the field: `false` when the shape
/// contradicts the kind at the top — a list where an object is declared,
/// a discriminant naming no arm — and the store is left cleared but
/// otherwise untouched. **Deeper mismatches are skipped, not refused**:
/// a member that cannot be spelled as text is not written, the way it
/// never was. A value with [`MAX_DEPTH`] or more containers nested one
/// inside the next also answers `false`, and what lies at or past the
/// bound is not written.
///
/// # An empty container is `[]` or `{}`
///
/// A list or tuple holding nothing writes `[]` at its own key, an object
/// or open map holding nothing writes `{}`; a container with entries never
/// writes its own key. So an empty list and an absent one differ, which
/// `Option<Vec<T>>` needs. Null is not written: an optional is a key that
/// is not there.
///
/// # A union keeps its arm's shape
///
/// A string, number, boolean or bytes value is its text at the field's own
/// key. A map value is stored as the union's object alternative
/// (`owner.member`, `owner[key]`) and a list as its array alternative
/// (`owner[0]`); the store's shape names the arm, as the value's kind does.
/// A value that would go in an alternative that is itself a variant or a
/// union, or whose kind no alternative has, answers `false`; so does a
/// text exactly `{}` or `[]` where the union has an object or array
/// alternative, which would read back as that alternative's empty value.
///
/// # The deletion is first, and unconditional
///
/// Everything at or under the field's key goes before anything is
/// written ([`clear_under`]). See the module note: make it conditional
/// and a field two arms happen to share keeps the old arm's value.
pub fn flatten(field: FieldRef<'_>, value: &Value, store: &mut BTreeMap<String, String>) -> bool {
    let root = root_path(field.key());
    clear_under(store, &root);
    let mut stack = Vec::new();
    // The top frame decides the answer; everything it pushes is walked
    // for what it can offer.
    let mut fits = visit(store, &mut stack, root, field, value, 0);
    while let Some((path, field, value, depth)) = stack.pop() {
        if depth >= MAX_DEPTH {
            // Bounded like `unflatten`: a value is somebody else's input.
            fits = false;
            continue;
        }
        let _ = visit(store, &mut stack, path, field, value, depth);
    }
    fits
}

/// A frame still to be walked: where it is stored, the field that governs
/// it, its value, and how many containers are open above it.
type Frame<'a> = (String, FieldRef<'a>, &'a Value, u32);

/// Removes every entry **at or under** `path`.
///
/// `auth` takes `auth`, `auth.username` and `auth[0].x` with it, and
/// leaves `authority` alone — a prefix is only a prefix when what
/// follows it starts a segment.
pub fn clear_under(store: &mut BTreeMap<String, String>, path: &str) {
    store.retain(|key, _| !at_or_under(key, path));
}

/// Whether `key` is `path` itself or something inside it.
fn at_or_under(key: &str, path: &str) -> bool {
    if key == path {
        return true;
    }
    key.strip_prefix(path)
        .is_some_and(|rest| rest.starts_with(SEPARATOR) || rest.starts_with('['))
}

/// One node: writes a leaf, or pushes what it contains. Answers whether
/// the value fits the field's kind at all.
fn visit<'a>(
    store: &mut BTreeMap<String, String>,
    stack: &mut Vec<Frame<'a>>,
    path: String,
    field: FieldRef<'a>,
    value: &'a Value,
    depth: u32,
) -> bool {
    let below = depth + 1;
    let kind = field.kind();
    match kind {
        Kind::Variant { tag, .. } => {
            let Some(map) = TryAsRef::<Map>::try_as_ref(value) else {
                return false;
            };
            let chosen = str_or(map.get(tag), "");
            let Some(arm) = kind.arms().find(|a| a.value() == chosen) else {
                return false;
            };
            // The discriminant under the field's OWN key, which is what
            // makes `?auth=userpass` a thing a person can type.
            store.insert(path.clone(), chosen.to_string());
            for member in arm.fields() {
                if let Some(v) = map.get(member.key()) {
                    stack.push((named(&path, member.key()), member, v, below));
                }
            }
            true
        }
        Kind::Map(_) => {
            let Some(map) = TryAsRef::<Map>::try_as_ref(value) else {
                return false;
            };
            if map.is_empty() {
                store.insert(path, EMPTY_MAP.to_string());
                return true;
            }
            // Walked in DECLARATION order rather than the value's, so two
            // values of one schema produce keys in one order. The store
            // is sorted anyway; this is for anything reading the walk.
            for declared in kind.fields() {
                if let Some(v) = map.get(declared.key()) {
                    stack.push((named(&path, declared.key()), declared, v, below));
                }
            }
            true
        }
        Kind::MapOf(_) => {
            let Some(map) = TryAsRef::<Map>::try_as_ref(value) else {
                return false;
            };
            if map.is_empty() {
                store.insert(path, EMPTY_MAP.to_string());
                return true;
            }
            let Some(values) = values_of(field).and_then(|v| FieldRef::new("", v)) else {
                return false;
            };
            for entry in map {
                stack.push((keyed(&path, entry.key()), values, entry.value(), below));
            }
            true
        }
        Kind::List { items, .. } => {
            let Some(list) = TryAsRef::<List>::try_as_ref(value) else {
                return false;
            };
            if list.is_empty() {
                store.insert(path, EMPTY_LIST.to_string());
                return true;
            }
            let Some(items) = FieldRef::new("", items) else {
                return false;
            };
            for (at, v) in list.iter().enumerate() {
                stack.push((indexed(&path, at), items, v, below));
            }
            true
        }
        // Each position has its own kind; an element past them is
        // described by nothing and stores nothing.
        Kind::Tuple(owner) => {
            let Some(list) = TryAsRef::<List>::try_as_ref(value) else {
                return false;
            };
            if list.is_empty() {
                store.insert(path, EMPTY_LIST.to_string());
                return true;
            }
            let positions = positions_of(owner).unwrap_or(&[]);
            for ((at, v), position) in list.iter().enumerate().zip(positions) {
                if let Some(position) = FieldRef::new("", position) {
                    stack.push((indexed(&path, at), position, v, below));
                }
            }
            true
        }
        Kind::Union(any_of) => {
            let alternatives = alternatives(any_of);
            let of = |wanted: fn(&Kind<'_>) -> bool| {
                alternatives.iter().find(|a| wanted(&a.kind())).copied()
            };
            match value.tag() {
                Ok(
                    Tag::GUATIAO_BOOL
                    | Tag::GUATIAO_NUMBER
                    | Tag::GUATIAO_STRING
                    | Tag::GUATIAO_BYTES,
                ) => {
                    let Some(text) = text_for(field, value) else {
                        return false;
                    };
                    // `{}` and `[]` at a union's own key are its empty
                    // object and array alternatives, so a text that
                    // spells one cannot also be a scalar.
                    let reserved = (text == EMPTY_MAP && of(is_object).is_some())
                        || (text == EMPTY_LIST && of(is_array).is_some());
                    if reserved {
                        return false;
                    }
                    store.insert(path, text);
                    true
                }
                Ok(Tag::GUATIAO_MAP) => match of(is_object) {
                    Some(alternative) => visit(store, stack, path, alternative, value, depth),
                    None => false,
                },
                Ok(Tag::GUATIAO_LIST) => match of(is_array) {
                    Some(alternative) => visit(store, stack, path, alternative, value, depth),
                    None => false,
                },
                _ => false,
            }
        }
        _ => match text_for(field, value) {
            Some(text) => {
                store.insert(path, text);
                true
            }
            None => false,
        },
    }
}

/// What a store holds at the key of a container with nothing in it.
const EMPTY_LIST: &str = "[]";
/// What a store holds at the key of an object or open map with nothing in it.
const EMPTY_MAP: &str = "{}";

/// An alternative the store spells by named members: a declared object or
/// an open map. A variant or a union is not one: it has no flat spelling
/// inside a union.
pub(crate) fn is_object(kind: &Kind<'_>) -> bool {
    matches!(kind, Kind::Map(_) | Kind::MapOf(_))
}

/// An alternative the store spells by positions.
pub(crate) fn is_array(kind: &Kind<'_>) -> bool {
    matches!(kind, Kind::List { .. } | Kind::Tuple(_))
}

/// A union's alternatives, each as a field over its own schema.
pub(crate) fn alternatives(any_of: &Value) -> Vec<FieldRef<'_>> {
    TryAsRef::<List>::try_as_ref(any_of)
        .map(|list| &list[..])
        .unwrap_or(&[])
        .iter()
        .filter_map(|alternative| FieldRef::new("", alternative))
        .collect()
}

/// `path.name`, or `path[na.me]` when the name would not read back as
/// one segment. A declared key may hold a separator, so this is not
/// always a dot.
fn named(path: &str, name: &str) -> String {
    if path::is_bare_name(name) {
        format!("{path}{SEPARATOR}{name}")
    } else {
        keyed(path, name)
    }
}

/// How the store spells a top-level field's own key: the name, or a
/// bracket when the name holds a `.`, a bracket or nothing at all.
///
/// So a field called `a.b` is stored under `[a.b]` and cannot be mistaken
/// for the member `b` of a field called `a`.
pub(crate) fn root_path(name: &str) -> String {
    if path::is_bare_name(name) {
        name.to_string()
    } else {
        keyed("", name)
    }
}

/// `path[key]`, quoted if it would otherwise read as a position.
fn keyed(path: &str, key: &str) -> String {
    format!("{path}{}", Segment::Key(Cow::Borrowed(key)))
}

/// `path[3]`.
fn indexed(path: &str, at: usize) -> String {
    format!("{path}{}", Segment::Index(at))
}

/// Reads a value back out of flat storage, rebuilding what the schema
/// declares.
///
/// The inverse of [`flatten`], and the same rule in reverse: **an entry
/// the schema does not declare is dropped**, so a record that picked up
/// a stale key some other way still reads back as the schema says. A
/// container with nothing under it reads as absent, unless its own key
/// holds `[]` or `{}`, which is the empty list or object.
///
/// **A leaf is typed by its field's kind**
/// (`guatiao::schema::validate::read_text`): an integer is a
/// number, a boolean a boolean, bytes are decoded from base64, an open
/// value is read as JSON. A text that does not read as its kind is left
/// out, as an undeclared entry is; [`validate_texts`](crate::validate_texts)
/// is the check that names it.
///
/// A union reads its shape from the store: named children are its object
/// alternative, positions its array alternative (a store with both reads the
/// object), `{}` and `[]` at its own key their empty values, and any other
/// text at its own key is read by its scalar alternatives in declared order.
///
/// `None` when nothing under this field is present at all, or when the
/// stored shape cannot be a value of this kind — a tagged field whose
/// discriminant is missing or names no arm is the case that matters,
/// because "no tagged value here" and "an arm with an empty payload" are
/// different answers and must not be confused.
///
/// # Every spelling the path grammar reads is read
///
/// An open map's key is found however the store spelled it (`env[01]`,
/// `env["01"]`, `env.PATH`). Where two spellings of one key are both
/// present, the one [`flatten`] writes wins and the other is ignored. A
/// top-level field whose name holds a `.` or a bracket is read under
/// `[a.b]`, the one spelling of its key.
pub fn unflatten(
    alloc: Alloc,
    field: FieldRef<'_>,
    store: &BTreeMap<String, String>,
) -> Option<Value> {
    let root = root_path(field.key());
    if !holds(store, &root) {
        return None;
    }
    rebuild(alloc, &root, field, store, 0)
}

/// Whether anything is stored at or under `path`.
pub(crate) fn holds(store: &BTreeMap<String, String>, path: &str) -> bool {
    store.contains_key(path)
        || [SEPARATOR, '['].into_iter().any(|opener| {
            let prefix = format!("{path}{opener}");
            store
                .range::<str, _>((Bound::Included(prefix.as_str()), Bound::Unbounded))
                .next()
                .is_some_and(|(k, _)| k.starts_with(&prefix))
        })
}

/// One node of [`unflatten`], bounded like every other walk over two
/// trees a caller supplied.
fn rebuild(
    alloc: Alloc,
    path: &str,
    field: FieldRef<'_>,
    store: &BTreeMap<String, String>,
    depth: u32,
) -> Option<Value> {
    if depth >= MAX_DEPTH {
        return None;
    }
    let kind = field.kind();
    match kind {
        Kind::Variant { tag, .. } => {
            let chosen = store.get(path)?;
            let arm = kind.arms().find(|a| a.value() == chosen)?;
            let mut map = Map::new_in(alloc);
            // The discriminant goes in FIRST, so re-emission is
            // byte-stable: a map is insertion-ordered by contract.
            map.try_set(tag, Text::new_in(alloc, chosen).map(Value::from).ok()?)
                .ok()?;
            for member in arm.fields() {
                let at = named(path, member.key());
                if let Some(v) = rebuild(alloc, &at, member, store, depth + 1) {
                    map.try_set(member.key(), v).ok()?;
                }
            }
            Some(map.into())
        }
        Kind::Map(_) => {
            let mut map = Map::new_in(alloc);
            let mut any = false;
            for declared in kind.fields() {
                let at = named(path, declared.key());
                if let Some(v) = rebuild(alloc, &at, declared, store, depth + 1) {
                    map.try_set(declared.key(), v).ok()?;
                    any = true;
                }
            }
            (any || holds_empty(store, path, EMPTY_MAP)).then(|| map.into())
        }
        Kind::MapOf(_) => {
            let values = values_of(field).and_then(|v| FieldRef::new("", v))?;
            let mut map = Map::new_in(alloc);
            let mut any = false;
            // A key that reads as a position is still a key here: an open
            // map's keys are data. So `[1]` and `["1"]` are one key, read
            // through the spelling `flatten` writes first.
            let mut keys: Vec<(String, Vec<String>)> = Vec::new();
            for (step, spelled) in children(store, path) {
                let key = match step {
                    Step::Named(key) => key,
                    Step::At(index) => index.to_string(),
                };
                match keys.iter_mut().find(|(k, _)| *k == key) {
                    Some((_, spellings)) => spellings.push(spelled),
                    None => keys.push((key, vec![spelled])),
                }
            }
            for (key, mut spellings) in keys {
                let written = keyed(path, &key);
                spellings.retain(|s| *s != written);
                spellings.insert(0, written);
                let found = spellings
                    .iter()
                    .filter(|at| holds(store, at))
                    .find_map(|at| rebuild(alloc, at, values, store, depth + 1));
                if let Some(v) = found {
                    map.try_set(&key, v).ok()?;
                    any = true;
                }
            }
            (any || holds_empty(store, path, EMPTY_MAP)).then(|| map.into())
        }
        Kind::List { items, .. } => {
            let items = FieldRef::new("", items)?;
            let mut at: Vec<usize> = children(store, path)
                .into_iter()
                .filter_map(|(step, _)| match step {
                    Step::At(index) => Some(index),
                    // A key under a list is not a position, so there is
                    // no element it could be.
                    Step::Named(_) => None,
                })
                .collect();
            at.sort_unstable();
            at.dedup();
            let mut list = List::new_in(alloc);
            for index in at {
                if let Some(v) = rebuild(alloc, &indexed(path, index), items, store, depth + 1) {
                    // Positions are taken in order and CLOSED UP: a store
                    // holding 0 and 2 rebuilds two elements, because a
                    // list has no hole to leave.
                    list.push_in(v, alloc).ok()?;
                }
            }
            (!list.is_empty() || holds_empty(store, path, EMPTY_LIST)).then(|| list.into())
        }
        // Positions in order, up to the first with nothing stored: a
        // later one cannot move up into a gap, since its kind is its own.
        Kind::Tuple(owner) => {
            let positions = positions_of(owner).unwrap_or(&[]);
            let mut list = List::new_in(alloc);
            for (index, position) in positions.iter().enumerate() {
                let at = indexed(path, index);
                if !holds(store, &at) {
                    break;
                }
                let position = FieldRef::new("", position)?;
                list.push_in(rebuild(alloc, &at, position, store, depth + 1)?, alloc)
                    .ok()?;
            }
            (!list.is_empty() || holds_empty(store, path, EMPTY_LIST)).then(|| list.into())
        }
        Kind::Union(any_of) => rebuild_union(alloc, path, field, any_of, store, depth),
        _ => {
            let text = store.get(path)?;
            read_text(field, text, alloc).ok()
        }
    }
}

/// Whether the store holds exactly `empty` (`[]` or `{}`) at `path`: the
/// spelling of a container with nothing in it.
fn holds_empty(store: &BTreeMap<String, String>, path: &str, empty: &str) -> bool {
    store.get(path).is_some_and(|text| text == empty)
}

/// A union read from the shape of its store: named children are its object
/// alternative and positions its array alternative (both present reads the
/// object), `{}` and `[]` at its own key are their empty values, and any
/// other text there is read by its scalar alternatives in declared order.
fn rebuild_union(
    alloc: Alloc,
    path: &str,
    field: FieldRef<'_>,
    any_of: &Value,
    store: &BTreeMap<String, String>,
    depth: u32,
) -> Option<Value> {
    let alternatives = alternatives(any_of);
    let object = alternatives.iter().copied().find(|a| is_object(&a.kind()));
    let array = alternatives.iter().copied().find(|a| is_array(&a.kind()));
    let below = children(store, path);
    let named = below.iter().any(|(step, _)| matches!(step, Step::Named(_)));
    let positional = below.iter().any(|(step, _)| matches!(step, Step::At(_)));
    let shaped = [
        (named, object),
        (positional, array),
        (named || positional, object),
        (named || positional, array),
    ];
    for (present, alternative) in shaped {
        if let Some(alternative) = alternative.filter(|_| present)
            && let Some(v) = rebuild(alloc, path, alternative, store, depth + 1)
        {
            return Some(v);
        }
    }
    if let Some(object) = object.filter(|_| holds_empty(store, path, EMPTY_MAP)) {
        return rebuild(alloc, path, object, store, depth + 1);
    }
    if let Some(array) = array.filter(|_| holds_empty(store, path, EMPTY_LIST)) {
        return rebuild(alloc, path, array, store, depth + 1);
    }
    let text = store.get(path)?;
    read_text(field, text, alloc).ok()
}

/// One step below a path, as the store spells it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Step {
    /// A name or a quoted key: `path.name`, `path["a.b"]`.
    Named(String),
    /// A position, or a key that reads as one: `path[3]`.
    At(usize),
}

/// The distinct next steps under `path`, each with the prefix that spells
/// it (`path.name`, `path[3]`, `path["a.b"]`), in the order the store
/// holds them. One step spelled two ways appears once per spelling.
///
/// The keys of a `BTreeMap` are sorted, so everything under one prefix is
/// contiguous. There are two prefixes, `path.` and `path[`, and a sibling
/// such as `pathName` or `path-file` can sort **between** them, so each is
/// its own scan rather than one scan that stops at the first stranger.
/// `.` sorts before `[`, which keeps the result in store order.
fn children(store: &BTreeMap<String, String>, path: &str) -> Vec<(Step, String)> {
    let mut out: Vec<(Step, String)> = Vec::new();
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    for opener in [SEPARATOR, '['] {
        let prefix = format!("{path}{opener}");
        for key in store
            .range::<str, _>((Bound::Included(prefix.as_str()), Bound::Unbounded))
            .map(|(k, _)| k)
            .take_while(|k| k.starts_with(&prefix))
        {
            let Some((step, read)) = first_step(&key[path.len()..]) else {
                continue;
            };
            let spelled = &key[..path.len() + read];
            if seen.insert(spelled) {
                out.push((step, spelled.to_string()));
            }
        }
    }
    out
}

/// The first segment of what follows a prefix (`.name`, `[3]`,
/// `["a.b"]`) and how many bytes spell it, when all of `rest` reads as
/// the path's continuation.
fn first_step(rest: &str) -> Option<(Step, usize)> {
    let mut segments = path::spelled(rest, true)?.into_iter();
    let (segment, read) = segments.next()?;
    let step = match segment {
        Segment::Field(name) => Step::Named(name.to_string()),
        Segment::Key(key) => Step::Named(key.into_owned()),
        Segment::Index(at) => Step::At(at),
    };
    Some((step, read))
}

/// The flat keys a field and its arms' members are stored under: its own,
/// plus one per field of every arm, spelled as [`flatten`] spells them.
///
/// **Not every key [`flatten`] can write.** A member that is itself a
/// container stores its leaves below its key (`auth.inner.plain`,
/// `agent[0]`, `env[PATH]`), and those are open-ended, so they are not
/// listed; everything this field writes is at or under one of these, and
/// all of it under the first. For a caller deciding whether a key it holds
/// belongs to this field — a config reader partitioning a flat record —
/// that is the question to ask of each, as [`clear_under`] asks it.
pub fn keys(field: FieldRef<'_>) -> Vec<String> {
    let own = root_path(field.key());
    let mut out = vec![own.clone()];
    let kind = field.kind();
    // The members an arm adds, and those of a union's object alternative.
    let object = match kind {
        Kind::Union(any_of) => alternatives(any_of)
            .into_iter()
            .find(|a| matches!(a.kind(), Kind::Map(_))),
        _ => None,
    };
    let members = kind
        .arms()
        .flat_map(|arm| arm.fields().collect::<Vec<_>>())
        .chain(object.into_iter().flat_map(|a| a.kind().fields()));
    // `member`, not `field`: the inner binding would shadow the
    // parameter and the key would be built from one of them twice.
    // It compiles either way, which is the whole danger.
    for member in members {
        // Spelled the way `flatten` writes it, so a member whose name
        // holds a `.` is `owner[a.b]` here as it is in the store.
        let key = named(&own, member.key());
        if !out.contains(&key) {
            out.push(key);
        }
    }
    out
}

/// Splits a flat key into `(owner key, member name)`, if it is one: a key
/// of at least two segments, split before the last.
///
/// Reads the key with the path grammar, so it agrees with [`flatten`] and
/// [`keys`]: `auth.username` is `("auth", "username")` and `auth[c.d]`,
/// the spelling of a member called `c.d`, is `("auth", "c.d")`. The member
/// is a [`Cow`] because a quoted name with an escape is not a slice of the
/// key. `None` for a key that is a single segment or is not a path.
pub fn split(key: &str) -> Option<(&str, Cow<'_, str>)> {
    let (owner, last) = path::split_last(key)?;
    Some((owner, name_of_owned(last)))
}

/// The field governing a path, walking every segment of it.
///
/// `auth.password` reaches the arm field an arm of a variant adds;
/// `connection.tls.ca` walks two declared objects; `agent[1].name`
/// indexes a list and then names a member; `env[PATH]` reaches into an
/// open map. A segment that names nothing answers `None`, and so does a
/// segment applied to something that has no members at all.
///
/// **A key that names a field outright wins**, whatever it contains: a
/// schema may declare a field called `a.b`, and `resolve(schema, "a.b")`
/// means that field rather than a walk. To reach a *member* called `a.b`
/// of a declared object, quote it: `owner["a.b"]`.
///
/// What comes back for a list element or an open map's entry is a
/// [`FieldRef`] over the **element's** schema with an **empty key**: such
/// a thing has no declared name, and the path that reached it is the
/// caller's to keep.
pub fn resolve<'a>(schema: SchemaRef<'a>, key: &str) -> Option<FieldRef<'a>> {
    if let Some(direct) = schema.find(key) {
        return Some(direct);
    }
    path::spelled(key, false).and_then(|segments| {
        let mut segments = segments.into_iter();
        let (first, _) = segments.next()?;
        walk_from(root(schema, &first)?, segments)
    })
}

/// Steps into `at` by each segment in turn.
fn walk_from<'a, 's>(
    at: FieldRef<'a>,
    segments: impl Iterator<Item = (Segment<'s>, usize)>,
) -> Option<FieldRef<'a>> {
    let mut at = at;
    for (segment, _) in segments {
        at = into(at, &segment)?;
    }
    Some(at)
}

/// The top-level field a path's first segment names.
///
/// A schema's root is an object, so a bracket there is a key like any
/// other: `["a.b"]` names the field spelled `a.b`, and `[0]` names one
/// spelled `0`.
fn root<'a>(schema: SchemaRef<'a>, first: &Segment<'_>) -> Option<FieldRef<'a>> {
    schema.find(&name_of(first))
}

/// A segment as the text it names, for a container that is keyed.
pub(crate) fn name_of<'a>(segment: &'a Segment<'_>) -> Cow<'a, str> {
    match segment {
        Segment::Field(name) => Cow::Borrowed(name),
        Segment::Key(key) => Cow::Borrowed(key.as_ref()),
        // A number applied to something keyed is that key's text, the
        // same rule `path::get` follows over a value.
        Segment::Index(at) => Cow::Owned(at.to_string()),
    }
}

/// The same, consuming the segment, so a key borrowed from the text
/// stays borrowed from it.
fn name_of_owned(segment: Segment<'_>) -> Cow<'_, str> {
    match segment {
        Segment::Field(name) => Cow::Borrowed(name),
        Segment::Key(key) => key,
        Segment::Index(at) => Cow::Owned(at.to_string()),
    }
}

/// One step INTO a field, by one segment.
pub(crate) fn into<'a>(field: FieldRef<'a>, segment: &Segment<'_>) -> Option<FieldRef<'a>> {
    let kind = field.kind();
    match kind {
        // A declared object, or the members an arm of a variant adds:
        // both are named fields, and the segment names one.
        Kind::Map(_) => kind.fields().find(|f| f.key() == name_of(segment)),
        Kind::Variant { .. } => kind
            .arms()
            .find_map(|arm| arm.fields().find(|f| f.key() == name_of(segment))),
        // A list is indexed, never keyed: `agent[0]` reaches an element
        // and `agent[first]` reaches nothing. Every element has the one
        // schema, so WHICH index it is changes nothing here.
        Kind::List { items, .. } => {
            matches!(segment, Segment::Index(_)).then(|| FieldRef::new("", items))?
        }
        // An open map is the other way round: its keys are data, so any
        // segment reaches its one value schema.
        Kind::MapOf(_) => FieldRef::new("", values_of(field)?),
        // A tuple is indexed too, and each position has its own schema.
        Kind::Tuple(owner) => match segment {
            Segment::Index(at) => FieldRef::new("", positions_of(owner)?.get(*at)?),
            _ => None,
        },
        // A union is the alternative the segment names: a position its
        // array, a name or a key its object (an open map's keys may read
        // as positions, so an index falls to it when there is no array).
        Kind::Union(any_of) => {
            let alternatives = alternatives(any_of);
            let pick = |wanted: fn(&Kind<'_>) -> bool| {
                alternatives.iter().copied().find(|a| wanted(&a.kind()))
            };
            let alternative = match segment {
                Segment::Index(_) => pick(is_array).or_else(|| pick(is_object)),
                _ => pick(is_object),
            }?;
            into(alternative, segment)
        }
        _ => None,
    }
}

/// The named members a kind has: an object's, or those of a union's
/// object alternative.
fn members_of<'a>(kind: Kind<'a>) -> impl Iterator<Item = FieldRef<'a>> {
    let object = match kind {
        Kind::Union(any_of) => alternatives(any_of)
            .into_iter()
            .find(|a| matches!(a.kind(), Kind::Map(_))),
        _ => None,
    };
    kind.fields()
        .chain(object.into_iter().flat_map(|a| a.kind().fields()))
}

/// A tuple's position schemas, as the values they are written as.
fn positions_of(owner: &Value) -> Option<&[Value]> {
    TryAsRef::<Map>::try_as_ref(owner)
        .and_then(|m| m.get(schema_vocab::PREFIX_ITEMS))
        .and_then(TryAsRef::<List>::try_as_ref)
        .map(|list| &list[..])
}

/// The value schema of an open map, as the value it is written as.
///
/// [`Kind::values`](guatiao::schema::read::Kind::values) answers a kind;
/// a [`FieldRef`] needs the value under it, which is the same place JSON
/// Schema puts it.
fn values_of<'a>(field: FieldRef<'a>) -> Option<&'a Value> {
    TryAsRef::<Map>::try_as_ref(field.as_value())
        .and_then(|m| m.get(schema_vocab::ADDITIONAL_PROPERTIES))
}

/// The field governing a path **in a particular store**: the arm a
/// payload key belongs to must be the one the store selects.
///
/// [`resolve`] answers for the schema alone, and for a schema alone
/// `auth.username` is a field of SOME arm. A store has said which arm --
/// `selected(path)` is the discriminant's text there, or `None` when
/// nothing was written and the field's default decides -- and a payload
/// key the chosen arm does not declare is an error rather than something
/// to drop. Ignoring it is how a credential ends up stored under a key
/// the chosen arm does not have.
///
/// The discriminant is asked for **by the owner's own path**, which is
/// the key it is stored under: `auth` at the root, `agent[0].auth` for a
/// variant inside a list of objects.
///
/// Every refusal names the **prefix that failed**, not the whole path: a
/// path is wrong at one step, and saying which one is the difference
/// between a message a person can act on and one they have to bisect.
///
/// `key` is a store's key, spelled as [`flatten`] spells it: a top-level
/// field holding a `.` or a bracket is `[a.b]`, and `a.b` walks.
pub fn resolve_in<'a>(
    schema: SchemaRef<'a>,
    key: &str,
    selected: impl Fn(&str) -> Option<String>,
) -> Result<FieldRef<'a>, ValidationError> {
    if let Some(direct) = schema.find(key).filter(|_| path::is_bare_name(key)) {
        return Ok(direct);
    }
    let unknown = || ValidationError::UnknownOption {
        key: key.to_string(),
        known: schema.fields().map(|f| f.key().to_string()).collect(),
    };
    let walked = path::spelled(key, false).and_then(|segments| {
        let mut segments = segments.into_iter();
        let (first, end) = segments.next()?;
        let at = root(schema, &first)?;
        Some(walk_in(
            at,
            &first_name(&first),
            end,
            segments,
            key,
            &selected,
        ))
    });
    walked.unwrap_or_else(|| Err(unknown()))
}

/// A first segment as the name of the top-level field it reaches.
fn first_name(first: &Segment<'_>) -> String {
    name_of(first).into_owned()
}

/// The walk of [`resolve_in`] from a top-level field called `name`, whose
/// spelling in `key` ends at `end`.
fn walk_in<'a, 's>(
    field: FieldRef<'a>,
    name: &str,
    end: usize,
    segments: impl Iterator<Item = (Segment<'s>, usize)>,
    key: &str,
    selected: &impl Fn(&str) -> Option<String>,
) -> Result<FieldRef<'a>, ValidationError> {
    let mut at = field;
    // The path walked so far as `flatten` spells it, which is what a
    // refusal names and where a discriminant is stored; and as `key`
    // spells it, which is where a store written another way holds it.
    let mut walked = root_path(name);
    let mut spelled = end;
    for (segment, end) in segments {
        at = step_in(at, &segment, &walked, &key[..spelled], key, selected)?;
        if !matches!(segment, Segment::Field(_)) {
            walked.push_str(&segment.to_string());
        } else {
            walked.push(SEPARATOR);
            walked.push_str(&segment.to_string());
        }
        spelled = end;
    }
    Ok(at)
}

/// One step of [`resolve_in`], with the arm a store selected.
fn step_in<'a>(
    field: FieldRef<'a>,
    segment: &Segment<'_>,
    walked: &str,
    spelled: &str,
    whole: &str,
    selected: &impl Fn(&str) -> Option<String>,
) -> Result<FieldRef<'a>, ValidationError> {
    let kind = field.kind();
    let Kind::Variant { .. } = kind else {
        // Everything else steps the same way it does without a store:
        // which element or member a path reaches is not something a
        // store's contents can change.
        return into(field, segment).ok_or_else(|| {
            let known: Vec<String> = members_of(kind).map(|f| f.key().to_string()).collect();
            if known.is_empty() {
                ValidationError::BadValue {
                    key: walked.to_string(),
                    expected: format!(
                        "something with members — '{whole}' reads through it as if it had them"
                    ),
                    refusal: None,
                }
            } else {
                ValidationError::UnknownOption {
                    key: whole.to_string(),
                    known,
                }
            }
        });
    };

    let chosen = selected(walked)
        .filter(|t| !t.is_empty())
        .or_else(|| selected(spelled).filter(|t| !t.is_empty()))
        .or_else(|| field.default().map(text_of))
        .unwrap_or_default();
    let Some(arm) = kind.arms().find(|a| a.value() == chosen) else {
        // Either the tag names no arm -- which the tag's own entry
        // reports if it was given -- or nothing selected one and there is
        // no default. Naming the tag is the actionable half: the payload
        // cannot be checked until the arm is known.
        let names: Vec<&str> = kind.arms().map(|a| a.value()).collect();
        return Err(ValidationError::BadValue {
            key: walked.to_string(),
            expected: format!(
                "a value naming one of {} — '{whole}' belongs to an arm and cannot be \
                 checked until one is chosen",
                names.join(", ")
            ),
            refusal: arms_refusal(kind),
        });
    };
    let wanted = name_of(segment);
    arm.fields().find(|f| f.key() == wanted).ok_or_else(|| {
        // Names the ARM rather than listing keys, for a measured
        // reason: the empty arm is the interesting case, and its list
        // of accepted payload keys is EMPTY -- a sentence that stops
        // mid-air. The key is not wrong in general, it is wrong for
        // what was chosen.
        let accepted: Vec<&str> = arm.fields().map(|f| f.key()).collect();
        ValidationError::BadValue {
            key: whole.to_string(),
            expected: if accepted.is_empty() {
                format!("nothing — the '{chosen}' arm of '{walked}' stores no fields at all")
            } else {
                format!(
                    "nothing — the '{chosen}' arm of '{walked}' accepts only {}",
                    accepted.join(", ")
                )
            },
            refusal: Refusal::of(arm.as_value(), schema_vocab::ADDITIONAL_PROPERTIES),
        }
    })
}

/// The refusal of a tag naming no arm: `x-variant-tag`, its limit the
/// names the arms go by, read from the schema.
pub(crate) fn arms_refusal(kind: Kind<'_>) -> Option<Refusal> {
    let mut names = List::new_in(Alloc::rust());
    for arm in kind.arms() {
        let name = Text::new_in(Alloc::rust(), arm.value()).ok()?;
        names.try_push(name).ok()?;
    }
    Some(Refusal::new(
        schema_vocab::X_VARIANT_TAG,
        Some(names.into()),
    ))
}

/// Whether a flat key names a secret, or lies under one: what a caller
/// asks before showing the text stored there.
///
/// Every field the key passes through is asked
/// ([`FieldRef::is_secret`]), so `auth.token` is a secret when `auth` is,
/// whether or not `token` is declared. The schema alone does not say which
/// arm a store selected, so a member of **any** arm, or of any alternative
/// of a union, marked secret makes it one.
///
/// A key that is declared nowhere and lies under no secret answers
/// **false**: a caller that does not know what a key is and must not show
/// a secret asks [`resolve`] first.
pub fn is_sensitive(schema: SchemaRef<'_>, key: &str) -> bool {
    if let Some(direct) = schema.find(key) {
        return secret_along(direct, &[]);
    }
    let Some(segments) = path::spelled(key, false) else {
        return false;
    };
    let segments: Vec<Segment<'_>> = segments.into_iter().map(|(segment, _)| segment).collect();
    segments
        .split_first()
        .and_then(|(first, rest)| Some(secret_along(root(schema, first)?, rest)))
        .unwrap_or(false)
}

/// Whether `at`, or a field reached from it by `rest`, is a secret.
fn secret_along(at: FieldRef<'_>, rest: &[Segment<'_>]) -> bool {
    if at.is_secret() {
        return true;
    }
    let Some((segment, rest)) = rest.split_first() else {
        return match at.kind() {
            Kind::Union(any_of) => alternatives(any_of).iter().any(FieldRef::is_secret),
            _ => false,
        };
    };
    let kind = at.kind();
    match kind {
        Kind::Variant { .. } => kind
            .arms()
            .flat_map(|arm| arm.fields())
            .filter(|field| field.key() == name_of(segment))
            .any(|field| secret_along(field, rest)),
        Kind::Union(any_of) => alternatives(any_of).into_iter().any(|alternative| {
            alternative.is_secret()
                || into(alternative, segment).is_some_and(|field| secret_along(field, rest))
        }),
        _ => into(at, segment).is_some_and(|field| secret_along(field, rest)),
    }
}

/// The error type a caller of [`unflatten`] sees when an allocation fails.
///
/// Re-exported so a consumer does not have to name the module the value
/// model lives in today, which is moving.
pub type Error = ValueError;
