// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Every string leaf of a value, with the path that names it.
//!
//! For masking a secret wherever it sits, scanning text for hidden
//! characters, or listing what a person typed, where the walk has to know
//! *where* each string is and not only what it says. The path is text in
//! this crate's grammar, so what is reported parses with
//! [`parse`](super::parse) and reaches the leaf again through
//! [`get`](super::get) and [`get_mut`](super::get_mut).
//!
//! Only strings are leaves: a number, a byte string, a boolean and a null
//! are not text and are passed over. Keys are not visited either; they
//! are the path, not what a path leads to.
//!
//! Iterative, never recursive, for the reason `get` is.

#![forbid(unsafe_code)]

use alloc::borrow::Cow;
use alloc::string::String;
use core::slice;

use guatiao::value::convert::{TryAsMut, TryAsRef};
use guatiao::value::error::ValueError;
use guatiao::value::types::{List, Map, Text, Value};

use super::{Segment, is_bare_name};

/// Appends one step to the path text.
fn step(path: &mut String, segment: &Segment<'_>) {
    use core::fmt::Write as _;
    // A field after another step is `.name`; a bracket needs no dot.
    if !path.is_empty() && matches!(segment, Segment::Field(_)) {
        path.push('.');
    }
    // Writing into a `String` cannot fail.
    let _ = write!(path, "{segment}");
}

fn key_step(path: &mut String, key: &str) {
    if is_bare_name(key) {
        step(path, &Segment::Field(key));
    } else {
        step(path, &Segment::Key(Cow::Borrowed(key)));
    }
}

/// Calls `f(path, text)` for every string in `value`, in document order.
///
/// The path of the root is empty, so a value that is itself a string is
/// reported as `("", text)`.
///
/// ```
/// use guatiao_intake::path;
///
/// let mut env = guatiao::Map::new();
/// env.set("PATH", "/bin");
/// env.set("a.b", "dotted");
/// let mut args = guatiao::List::new();
/// args.push("--flag");
/// args.push(3);
/// let mut root = guatiao::Map::new();
/// root.set("env", env);
/// root.set("args", args);
/// let value = guatiao::Value::from(root);
///
/// let mut seen = Vec::new();
/// path::visit_texts(&value, |at, text| seen.push((at.to_string(), text.to_string())));
/// assert_eq!(
///     seen,
///     [
///         ("env.PATH".to_string(), "/bin".to_string()),
///         ("env[a.b]".to_string(), "dotted".to_string()),
///         ("args[0]".to_string(), "--flag".to_string()),
///     ]
/// );
/// ```
pub fn visit_texts(value: &Value, mut f: impl FnMut(&str, &str)) {
    enum Frame<'v> {
        List(slice::Iter<'v, Value>, usize),
        Map(slice::Iter<'v, guatiao::value::types::Entry>),
    }

    let mut path = String::new();
    if let Some(text) = TryAsRef::<str>::try_as_ref(value) {
        f("", text);
        return;
    }
    fn open(v: &Value) -> Option<Frame<'_>> {
        if let Some(list) = TryAsRef::<List>::try_as_ref(v) {
            return Some(Frame::List(list.iter(), 0));
        }
        TryAsRef::<Map>::try_as_ref(v).map(|m| Frame::Map(m.iter()))
    }
    let mut stack: Vec<(Frame<'_>, usize)> = Vec::new();
    if let Some(frame) = open(value) {
        stack.push((frame, 0));
    }
    while let Some((frame, base)) = stack.last_mut() {
        path.truncate(*base);
        let child = match frame {
            Frame::List(items, at) => items.next().inspect(|_| {
                step(&mut path, &Segment::Index(*at));
                *at += 1;
            }),
            Frame::Map(entries) => entries.next().map(|e| {
                key_step(&mut path, e.key());
                e.value()
            }),
        };
        let Some(child) = child else {
            stack.pop();
            continue;
        };
        if let Some(text) = TryAsRef::<str>::try_as_ref(child) {
            f(&path, text);
        } else if let Some(frame) = open(child) {
            stack.push((frame, path.len()));
        }
    }
}

/// Replaces every string in `value` for which `f(path, text)` answers
/// `Some(new)`, in document order, and leaves the others as they are.
///
/// The new text is built through the allocator of the string it replaces.
/// A failure to build it stops the walk with that error; strings already
/// replaced stay replaced.
///
/// ```
/// use guatiao_intake::path;
///
/// let mut login = guatiao::Map::new();
/// login.set("user", "ana");
/// login.set("token", "s3cret");
/// let mut value = guatiao::Value::from(login);
///
/// path::map_texts(&mut value, |at, _| (at == "token").then(|| "****".to_string()))?;
/// assert_eq!(
///     path::get(&value, path::parse("token").unwrap()).and_then(|v| v.try_into().ok()),
///     Some("****")
/// );
/// assert_eq!(
///     path::get(&value, path::parse("user").unwrap()).and_then(|v| v.try_into().ok()),
///     Some("ana")
/// );
/// # Ok::<(), guatiao::ValueError>(())
/// ```
pub fn map_texts(
    value: &mut Value,
    mut f: impl FnMut(&str, &str) -> Option<String>,
) -> Result<(), ValueError> {
    enum Frame<'v> {
        List(slice::IterMut<'v, Value>, usize),
        Map(guatiao::value::types::map::IterMut<'v>),
    }

    fn replace(
        leaf: &mut Value,
        path: &str,
        f: &mut impl FnMut(&str, &str) -> Option<String>,
    ) -> Result<(), ValueError> {
        let Some(new) = TryAsRef::<str>::try_as_ref(leaf).and_then(|t| f(path, t)) else {
            return Ok(());
        };
        let alloc = leaf.alloc()?;
        *leaf = Value::from(Text::new_in(alloc, &new)?);
        Ok(())
    }

    let mut path = String::new();
    if TryAsRef::<str>::try_as_ref(value).is_some() {
        return replace(value, "", &mut f);
    }
    fn open(v: &mut Value) -> Option<Frame<'_>> {
        if TryAsRef::<List>::try_as_ref(v).is_some() {
            return TryAsMut::<List>::try_as_mut(v).map(|l| Frame::List(l.iter_mut(), 0));
        }
        TryAsMut::<Map>::try_as_mut(v).map(|m| Frame::Map(m.iter_mut()))
    }
    let mut stack: Vec<(Frame<'_>, usize)> = Vec::new();
    if let Some(frame) = open(value) {
        stack.push((frame, 0));
    }
    while let Some((frame, base)) = stack.last_mut() {
        path.truncate(*base);
        let child = match frame {
            Frame::List(items, at) => items.next().inspect(|_| {
                step(&mut path, &Segment::Index(*at));
                *at += 1;
            }),
            Frame::Map(entries) => entries.next().map(|(k, v)| {
                key_step(&mut path, k);
                v
            }),
        };
        let Some(child) = child else {
            stack.pop();
            continue;
        };
        if TryAsRef::<str>::try_as_ref(child).is_some() {
            replace(child, &path, &mut f)?;
        } else if let Some(frame) = open(child) {
            stack.push((frame, path.len()));
        }
    }
    Ok(())
}
