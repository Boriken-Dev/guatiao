// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! JSON text (RFC 8259) read into a value, and a value written as JSON text.
//!
//! The reader is how a provider's kind descriptions arrive and how a text
//! store's open value is read; the writer is that value's spelling. Only
//! what those need, and no more.

#![forbid(unsafe_code)]

use alloc::collections::BTreeSet;
use alloc::string::String;
use alloc::vec::Vec;

use crate::value::alloc::Alloc;
use crate::value::convert::TryAsRef;
use crate::value::error::MAX_DEPTH;
use crate::value::types::{Entry, List, Number, Tag, Value};
use crate::value::visit::{Sink, TreeSink};

/// Where the text stopped being JSON, as a byte offset, and why.
pub(crate) type JsonError = (usize, &'static str);

/// The value `text` holds, built in `alloc`. Nesting deeper than a value
/// holds is refused by the builder, and so is a key repeated in one object
/// (at the second key): which of two values a reader keeps differs between
/// readers, so a document that says both has no one meaning.
pub(crate) fn read(text: &str, alloc: Alloc) -> Result<Value, JsonError> {
    let mut reader = Reader {
        text: text.as_bytes(),
        at: 0,
        sink: TreeSink::new_in(alloc),
        keys: Vec::new(),
        wipe: alloc.is_wiping(),
    };
    reader.document()?;
    let at = reader.at;
    core::mem::take(&mut reader.sink)
        .into_value()
        .map_err(|_| (at, "an incomplete value"))
}

impl Drop for Reader<'_> {
    fn drop(&mut self) {
        if self.wipe {
            for set in self.keys.drain(..) {
                for mut key in set {
                    crate::value::wipe::Wipe::wipe(&mut key);
                }
            }
        }
    }
}

struct Reader<'a> {
    text: &'a [u8],
    at: usize,
    sink: TreeSink,
    /// The keys read so far in each object still open, innermost last.
    keys: Vec<BTreeSet<String>>,
    /// Building a secret: the strings held on the way are overwritten.
    wipe: bool,
}

/// An open container: a map wants a key next, or each wants a value.
#[derive(Clone, Copy, PartialEq)]
enum Open {
    Map,
    List,
}

impl Reader<'_> {
    fn peek(&self) -> Option<u8> {
        self.text.get(self.at).copied()
    }

    fn space(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.at += 1;
        }
    }

    fn fail<T>(&self, why: &'static str) -> Result<T, JsonError> {
        Err((self.at, why))
    }

    /// Hands what the sink refused back at the current offset.
    fn sunk(&self, built: Result<(), crate::ValueError>) -> Result<(), JsonError> {
        built.map_err(|_| (self.at, "a value the builder refuses"))
    }

    fn document(&mut self) -> Result<(), JsonError> {
        let mut open: Vec<Open> = Vec::new();
        loop {
            // A value is due.
            self.space();
            match self.peek() {
                Some(b'{') => {
                    self.at += 1;
                    let begun = self.sink.map_begin(None);
                    self.sunk(begun)?;
                    self.space();
                    if self.peek() == Some(b'}') {
                        self.at += 1;
                        let ended = self.sink.map_end();
                        self.sunk(ended)?;
                    } else {
                        open.push(Open::Map);
                        self.keys.push(BTreeSet::new());
                        self.key()?;
                        continue;
                    }
                }
                Some(b'[') => {
                    self.at += 1;
                    let begun = self.sink.list_begin(None);
                    self.sunk(begun)?;
                    self.space();
                    if self.peek() == Some(b']') {
                        self.at += 1;
                        let ended = self.sink.list_end();
                        self.sunk(ended)?;
                    } else {
                        open.push(Open::List);
                        continue;
                    }
                }
                _ => self.scalar()?,
            }
            // A value was read: close what it ends, or go on to the next.
            loop {
                self.space();
                let Some(&top) = open.last() else {
                    return match self.peek() {
                        None => Ok(()),
                        Some(_) => self.fail("text after the value"),
                    };
                };
                match (top, self.peek()) {
                    (_, Some(b',')) => {
                        self.at += 1;
                        if top == Open::Map {
                            self.key()?;
                        }
                        break;
                    }
                    (Open::Map, Some(b'}')) => {
                        self.at += 1;
                        open.pop();
                        if let Some(set) = self.keys.pop()
                            && self.wipe
                        {
                            for mut key in set {
                                crate::value::wipe::Wipe::wipe(&mut key);
                            }
                        }
                        let ended = self.sink.map_end();
                        self.sunk(ended)?;
                    }
                    (Open::List, Some(b']')) => {
                        self.at += 1;
                        open.pop();
                        let ended = self.sink.list_end();
                        self.sunk(ended)?;
                    }
                    _ => return self.fail("a comma or the end of the container"),
                }
            }
        }
    }

    /// `"key"` and its colon.
    fn key(&mut self) -> Result<(), JsonError> {
        self.space();
        if self.peek() != Some(b'"') {
            return self.fail("a key in quotes");
        }
        let start = self.at;
        let mut key = self.string()?;
        // Looked for before it is copied, so a repeat leaves no copy.
        if self.keys.last().is_some_and(|seen| seen.contains(&key)) {
            self.forget(&mut key);
            return Err((start, "a key repeated in its object"));
        }
        if let Some(seen) = self.keys.last_mut() {
            seen.insert(key.clone());
        }
        let keyed = self.sink.key(&key);
        self.forget(&mut key);
        self.sunk(keyed)?;
        self.space();
        if self.peek() != Some(b':') {
            return self.fail("a colon after the key");
        }
        self.at += 1;
        Ok(())
    }

    fn scalar(&mut self) -> Result<(), JsonError> {
        let built = match self.peek() {
            Some(b'"') => {
                let mut text = self.string()?;
                let built = self.sink.string(&text);
                self.forget(&mut text);
                built
            }
            Some(b't') => {
                self.word("true")?;
                self.sink.bool(true)
            }
            Some(b'f') => {
                self.word("false")?;
                self.sink.bool(false)
            }
            Some(b'n') => {
                self.word("null")?;
                self.sink.null()
            }
            Some(b'-' | b'0'..=b'9') => {
                let start = self.at;
                while matches!(
                    self.peek(),
                    Some(b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')
                ) {
                    self.at += 1;
                }
                // The builder holds the number grammar and refuses the rest.
                let text = core::str::from_utf8(&self.text[start..self.at]).unwrap_or("");
                return self.sink.number(text).map_err(|_| (start, "a number"));
            }
            _ => return self.fail("a value"),
        };
        self.sunk(built)
    }

    fn word(&mut self, word: &'static str) -> Result<(), JsonError> {
        if self.text[self.at..].starts_with(word.as_bytes()) {
            self.at += word.len();
            Ok(())
        } else {
            self.fail("true, false or null")
        }
    }

    /// A string at the opening quote, unescaped.
    fn string(&mut self) -> Result<String, JsonError> {
        self.at += 1;
        // Building a secret, the string never grows: it is sized for the
        // longest it can be, the text up to its closing quote.
        let mut out = if self.wipe {
            String::with_capacity(self.string_span())
        } else {
            String::new()
        };
        match self.string_body(&mut out) {
            Ok(()) => Ok(out),
            Err(refusal) => {
                // A malformed document keeps no part of the string read.
                self.forget(&mut out);
                Err(refusal)
            }
        }
    }

    /// The string's characters, past its opening quote, into `out`.
    fn string_body(&mut self, out: &mut String) -> Result<(), JsonError> {
        loop {
            let start = self.at;
            while !matches!(self.peek(), None | Some(b'"' | b'\\' | 0..=0x1f)) {
                self.at += 1;
            }
            // The text is a `str`, and every stop is an ASCII byte, so the
            // run between is whole characters.
            out.push_str(core::str::from_utf8(&self.text[start..self.at]).unwrap_or(""));
            match self.peek() {
                Some(b'"') => {
                    self.at += 1;
                    return Ok(());
                }
                Some(b'\\') => {
                    self.at += 1;
                    let escaped = match self.peek() {
                        Some(b'"') => '"',
                        Some(b'\\') => '\\',
                        Some(b'/') => '/',
                        Some(b'b') => '\u{8}',
                        Some(b'f') => '\u{c}',
                        Some(b'n') => '\n',
                        Some(b'r') => '\r',
                        Some(b't') => '\t',
                        Some(b'u') => {
                            self.at += 1;
                            out.push(self.unicode()?);
                            continue;
                        }
                        _ => return self.fail("an escape JSON defines"),
                    };
                    self.at += 1;
                    out.push(escaped);
                }
                None => return self.fail("the closing quote"),
                Some(_) => return self.fail("a control character escaped"),
            }
        }
    }

    /// Overwrites `text`, which is done with, when building a secret.
    fn forget(&self, text: &mut String) {
        if self.wipe {
            crate::value::wipe::Wipe::wipe(text);
        }
    }

    /// How many bytes lie between here and the quote that closes the
    /// string, or the end of the text: no unescaped string is longer.
    fn string_span(&self) -> usize {
        let rest = &self.text[self.at.min(self.text.len())..];
        let mut at = 0;
        while at < rest.len() && rest[at] != b'"' {
            at += if rest[at] == b'\\' { 2 } else { 1 };
        }
        at.min(rest.len())
    }

    /// The character a `\u` escape names, past the `u`: a pair of escapes
    /// for one outside the Basic Multilingual Plane.
    fn unicode(&mut self) -> Result<char, JsonError> {
        let high = self.hex4()?;
        let code = if (0xd800..0xdc00).contains(&high) {
            if !self.text[self.at..].starts_with(b"\\u") {
                return self.fail("the second half of a surrogate pair");
            }
            self.at += 2;
            let low = self.hex4()?;
            if !(0xdc00..0xe000).contains(&low) {
                return self.fail("the second half of a surrogate pair");
            }
            0x10000 + ((high - 0xd800) << 10) + (low - 0xdc00)
        } else {
            high
        };
        match char::from_u32(code) {
            Some(c) => Ok(c),
            None => self.fail("a character, not half of a surrogate pair"),
        }
    }

    fn hex4(&mut self) -> Result<u32, JsonError> {
        let digits = self.text.get(self.at..self.at + 4);
        let code = digits
            .and_then(|d| core::str::from_utf8(d).ok())
            .filter(|d| d.bytes().all(|b| b.is_ascii_hexdigit()))
            .and_then(|d| u32::from_str_radix(d, 16).ok());
        match code {
            Some(code) => {
                self.at += 4;
                Ok(code)
            }
            None => self.fail("four hexadecimal digits"),
        }
    }
}

/// One open container of [`write`]: what is left of it, and whether an
/// element has been written yet.
enum Frame<'a> {
    List(core::slice::Iter<'a, Value>, bool),
    Map(core::slice::Iter<'a, Entry>, bool),
}

/// `value` as compact JSON text (no whitespace, a map in the order its keys
/// were set), or `None` when it has no JSON spelling: bytes, the absent
/// marker, text or a key that is not UTF-8, a number outside JSON's
/// grammar, or a tree nested past [`MAX_DEPTH`].
///
/// Escapes `"`, `\`, `\b`, `\f`, `\n`, `\r`, `\t` and every other control
/// below U+0020 as `\u00xx` (lowercase hex); `/` and everything non-ASCII
/// is written as it is. Not `Display`, which prints a placeholder for a
/// sensitive node.
pub(crate) fn write(value: &Value) -> Option<String> {
    // A secret is written into a block of exactly its length, so no smaller
    // block is left behind to be freed with a piece of it.
    if value.is_sensitive() {
        let mut size = Measure(0);
        write_into(value, &mut size)?;
        let mut out = String::with_capacity(size.0);
        write_into(value, &mut out)?;
        return Some(out);
    }
    let mut out = String::new();
    write_into(value, &mut out)?;
    Some(out)
}

/// Counts the bytes of what is written to it.
struct Measure(usize);

impl core::fmt::Write for Measure {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        self.0 += s.len();
        Ok(())
    }
}

fn put<O: core::fmt::Write>(out: &mut O, text: &str) {
    let _ = out.write_str(text);
}

fn write_into<O: core::fmt::Write>(value: &Value, out: &mut O) -> Option<()> {
    let mut stack: Vec<Frame<'_>> = Vec::new();
    let mut next = Some(value);
    loop {
        if let Some(v) = next.take() {
            match v.tag().ok()? {
                Tag::GUATIAO_NULL => put(out, "null"),
                Tag::GUATIAO_BOOL => {
                    put(
                        out,
                        if bool::try_from(v).ok()? {
                            "true"
                        } else {
                            "false"
                        },
                    );
                }
                Tag::GUATIAO_NUMBER => {
                    let text = core::str::from_utf8(v.text_bytes(Tag::GUATIAO_NUMBER)?).ok()?;
                    if !Number::is_number(text) {
                        return None;
                    }
                    put(out, text);
                }
                Tag::GUATIAO_STRING => quote(out, TryAsRef::<str>::try_as_ref(v)?),
                Tag::GUATIAO_LIST => {
                    if stack.len() as u32 >= MAX_DEPTH {
                        return None;
                    }
                    put(out, "[");
                    stack.push(Frame::List(TryAsRef::<List>::try_as_ref(v)?.iter(), false));
                }
                Tag::GUATIAO_MAP => {
                    if stack.len() as u32 >= MAX_DEPTH {
                        return None;
                    }
                    put(out, "{");
                    stack.push(Frame::Map(v.map_arm()?.iter(), false));
                }
                _ => return None,
            }
        }
        // The next element of the innermost open container, closing every
        // container that has none left.
        loop {
            match stack.last_mut() {
                None => return Some(()),
                Some(Frame::List(items, started)) => {
                    if let Some(item) = items.next() {
                        if core::mem::replace(started, true) {
                            put(out, ",");
                        }
                        next = Some(item);
                        break;
                    }
                    put(out, "]");
                }
                Some(Frame::Map(entries, started)) => {
                    if let Some(entry) = entries.next() {
                        if core::mem::replace(started, true) {
                            put(out, ",");
                        }
                        quote(out, core::str::from_utf8(entry.key_bytes()).ok()?);
                        put(out, ":");
                        next = Some(entry.value());
                        break;
                    }
                    put(out, "}");
                }
            }
            stack.pop();
        }
    }
}

/// `text` in double quotes, escaped as [`write`] says.
fn quote<O: core::fmt::Write>(out: &mut O, text: &str) {
    put(out, "\"");
    for c in text.chars() {
        match c {
            '"' => put(out, "\\\""),
            '\\' => put(out, "\\\\"),
            '\u{8}' => put(out, "\\b"),
            '\u{c}' => put(out, "\\f"),
            '\n' => put(out, "\\n"),
            '\r' => put(out, "\\r"),
            '\t' => put(out, "\\t"),
            c if c < '\u{20}' => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => put(out, c.encode_utf8(&mut [0u8; 4])),
        }
    }
    put(out, "\"");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::types::{Map, Number};

    fn read_rust(text: &str) -> Result<Value, JsonError> {
        read(text, Alloc::rust())
    }

    #[test]
    fn every_kind_of_value_is_read() {
        let value = read_rust(
            r#" {"a": [1, -2.5e3, true, false, null, {}, []], "s": "q\"\\\/\b\f\n\r\t\u00e9\ud83d\ude00"} "#,
        )
        .unwrap();
        let map: &crate::Map = crate::TryAsRef::try_as_ref(&value).unwrap();
        let list: &crate::List = crate::TryAsRef::try_as_ref(&map["a"]).unwrap();
        assert_eq!(list.len(), 7);
        assert_eq!(list[1], Value::from(Number::new("-2.5e3").unwrap()));
        assert_eq!(list[4], Value::null());
        assert_eq!(
            TryAsRef::<str>::try_as_ref(&map["s"]),
            Some("q\"\\/\u{8}\u{c}\n\r\t\u{e9}\u{1f600}")
        );
    }

    use crate::TryAsRef;

    #[test]
    fn what_is_not_json_is_refused_where_it_stops() {
        for (text, at) in [
            ("", 0),
            ("{", 1),
            ("{\"a\" 1}", 5),
            ("{\"a\":1,}", 7),
            ("[1 2]", 3),
            ("[1,]", 3),
            ("tru", 0),
            ("01", 0),
            ("\"\\x\"", 2),
            ("\"\\ud800\"", 7),
            ("\"a\nb\"", 2),
            ("{} {}", 3),
            ("{1:2}", 1),
        ] {
            assert_eq!(read_rust(text).map(|_| ()).unwrap_err().0, at, "{text:?}");
        }
    }

    #[test]
    fn a_key_repeated_in_its_object_is_refused_at_the_second() {
        assert_eq!(read_rust(r#"{"a":1,"a":2}"#).unwrap_err().0, 7);
        assert_eq!(read_rust(r#"{"a":1,"b":{"c":1,"c":2}}"#).unwrap_err().0, 18);
        // The same key in different objects is not a repeat.
        assert!(read_rust(r#"{"a":{"a":1},"b":[{"x":1},{"x":2}]}"#).is_ok());
    }

    #[test]
    fn a_value_is_written_compact_and_reads_back() {
        let text = "{\"a\":[1,-2.5e3,true,false,null,{},[]],\"s\":\"q\\\"\\\\/\\b\\f\\n\\r\\t\\u0001\\u001f\u{7f}\u{e9}\"}";
        let value = read_rust(text).unwrap();
        let written = write(&value).unwrap();
        assert_eq!(written, text);
        assert_eq!(read_rust(&written).unwrap(), value);
    }

    #[test]
    fn what_has_no_json_spelling_is_none() {
        use crate::Buffer;
        assert_eq!(write(&Value::from(Buffer::new(b"x"))), None);
        assert_eq!(write(&Value::absent()), None);
        let mut map = Map::new();
        map.set("k", Value::from(Buffer::new(b"x")));
        assert_eq!(write(&Value::from(map)), None);
        let mut deep = Value::null();
        for _ in 0..MAX_DEPTH + 2 {
            let mut list = List::new();
            list.push(deep);
            deep = list.into();
        }
        assert_eq!(write(&deep), None);
    }

    #[test]
    fn nesting_past_what_a_value_holds_is_refused() {
        let deep = "[".repeat(crate::MAX_DEPTH as usize + 1);
        assert!(read_rust(&deep).is_err());
    }
}
