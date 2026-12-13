// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A serde [`Serializer`] that writes straight into an [`io::Write`], for
//! a document that holds a secret.
//!
//! The format crates build a document through intermediate strings of
//! their own (a key's spelling, a value's escaped form) that they free
//! unwiped, and which this crate cannot reach. This writer keeps nothing:
//! every character goes to the writer as it is decided, so a caller that
//! hands it a block of exactly the document's length ends with the one copy
//! it asked for. It writes one spelling of each format, always the same
//! one: TOML as `key = value` lines holding inline arrays and tables, and
//! YAML in flow style, which is YAML as well as JSON.

#![forbid(unsafe_code)]

use alloc::string::{String, ToString};
use core::fmt;
use std::io;

use serde::ser::{self, Serialize};

/// The format a document is written in.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Dialect {
    /// Lines of `key = value`, the top level a map.
    Toml,
    /// Flow style: `{"key": value}` and `[a, b]`, then a newline.
    Yaml,
}

/// Why a document could not be written.
#[derive(Debug)]
pub(crate) struct Failed(String);

impl fmt::Display for Failed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl core::error::Error for Failed {}

impl ser::Error for Failed {
    fn custom<T: fmt::Display>(msg: T) -> Failed {
        Failed(msg.to_string())
    }
}

impl From<io::Error> for Failed {
    fn from(e: io::Error) -> Failed {
        Failed(e.to_string())
    }
}

type Done = Result<(), Failed>;

/// Writes `value` as a document of `dialect` to `out`.
pub(crate) fn write<T: Serialize + ?Sized>(
    out: &mut dyn io::Write,
    dialect: Dialect,
    value: &T,
) -> Done {
    value.serialize(Inline {
        out: &mut *out,
        dialect,
        top: true,
    })?;
    if dialect == Dialect::Yaml {
        out.write_all(b"\n")?;
    }
    Ok(())
}

struct Inline<'a> {
    out: &'a mut dyn io::Write,
    dialect: Dialect,
    /// The document's own value, which TOML spells as lines.
    top: bool,
}

impl Inline<'_> {
    fn text(self, text: &str) -> Done {
        self.out.write_all(text.as_bytes())?;
        Ok(())
    }

    fn number(self, args: fmt::Arguments<'_>) -> Done {
        self.out.write_fmt(args)?;
        Ok(())
    }

    fn float(self, v: f64) -> Done {
        match (v.is_nan(), v.is_infinite(), self.dialect) {
            (true, _, Dialect::Toml) => self.text("nan"),
            (true, _, Dialect::Yaml) => self.text(".nan"),
            (_, true, dialect) => {
                let negative = v < 0.0;
                match (dialect, negative) {
                    (Dialect::Toml, false) => self.text("inf"),
                    (Dialect::Toml, true) => self.text("-inf"),
                    (Dialect::Yaml, false) => self.text(".inf"),
                    (Dialect::Yaml, true) => self.text("-.inf"),
                }
            }
            // `Debug` keeps a fraction (`5.0`), which both formats need to
            // read a float back as one.
            _ => self.number(format_args!("{v:?}")),
        }
    }
}

/// A quoted string, escaped so that every format reading it gets the same
/// characters back: the JSON escapes, and `\u` for the controls and line
/// separators YAML would otherwise fold.
fn quoted(out: &mut dyn io::Write, text: &str) -> Done {
    out.write_all(b"\"")?;
    let mut start = 0;
    for (at, c) in text.char_indices() {
        let escape: Option<&str> = match c {
            '"' => Some("\\\""),
            '\\' => Some("\\\\"),
            '\n' => Some("\\n"),
            '\r' => Some("\\r"),
            '\t' => Some("\\t"),
            '\u{8}' => Some("\\b"),
            '\u{c}' => Some("\\f"),
            _ => None,
        };
        let unicode = matches!(
            c,
            // What YAML's printable set leaves out (controls, DEL, the C1
            // controls and the two non-characters at the end of the plane),
            // and the line separators and byte order mark it would fold.
            '\0'..='\u{1f}'
                | '\u{7f}'..='\u{9f}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{feff}'
                | '\u{fffe}'
                | '\u{ffff}'
        );
        if escape.is_none() && !unicode {
            continue;
        }
        out.write_all(&text.as_bytes()[start..at])?;
        match escape {
            Some(e) => out.write_all(e.as_bytes())?,
            None => write!(out, "\\u{:04x}", u32::from(c))?,
        }
        start = at + c.len_utf8();
    }
    out.write_all(&text.as_bytes()[start..])?;
    out.write_all(b"\"")?;
    Ok(())
}

/// A TOML key: bare when it can be, quoted when not.
fn toml_key(out: &mut dyn io::Write, key: &str) -> Done {
    let bare = !key.is_empty()
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    if bare {
        out.write_all(key.as_bytes())?;
        Ok(())
    } else {
        quoted(out, key)
    }
}

impl<'a> ser::Serializer for Inline<'a> {
    type Ok = ();
    type Error = Failed;
    type SerializeSeq = Items<'a>;
    type SerializeTuple = Items<'a>;
    type SerializeTupleStruct = Items<'a>;
    type SerializeTupleVariant = ser::Impossible<(), Failed>;
    type SerializeMap = Entries<'a>;
    type SerializeStruct = Entries<'a>;
    type SerializeStructVariant = ser::Impossible<(), Failed>;

    fn serialize_bool(self, v: bool) -> Done {
        self.text(if v { "true" } else { "false" })
    }

    fn serialize_i8(self, v: i8) -> Done {
        self.number(format_args!("{v}"))
    }

    fn serialize_i16(self, v: i16) -> Done {
        self.number(format_args!("{v}"))
    }

    fn serialize_i32(self, v: i32) -> Done {
        self.number(format_args!("{v}"))
    }

    fn serialize_i64(self, v: i64) -> Done {
        self.number(format_args!("{v}"))
    }

    fn serialize_i128(self, v: i128) -> Done {
        self.number(format_args!("{v}"))
    }

    fn serialize_u8(self, v: u8) -> Done {
        self.number(format_args!("{v}"))
    }

    fn serialize_u16(self, v: u16) -> Done {
        self.number(format_args!("{v}"))
    }

    fn serialize_u32(self, v: u32) -> Done {
        self.number(format_args!("{v}"))
    }

    fn serialize_u64(self, v: u64) -> Done {
        self.number(format_args!("{v}"))
    }

    fn serialize_u128(self, v: u128) -> Done {
        self.number(format_args!("{v}"))
    }

    fn serialize_f32(self, v: f32) -> Done {
        self.float(f64::from(v))
    }

    fn serialize_f64(self, v: f64) -> Done {
        self.float(v)
    }

    fn serialize_char(self, v: char) -> Done {
        let mut one = [0u8; 4];
        quoted(self.out, v.encode_utf8(&mut one))
    }

    fn serialize_str(self, v: &str) -> Done {
        quoted(self.out, v)
    }

    fn serialize_bytes(self, _: &[u8]) -> Done {
        Err(Failed("a byte string has no spelling here".to_string()))
    }

    fn serialize_none(self) -> Done {
        self.serialize_unit()
    }

    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Done {
        value.serialize(self)
    }

    fn serialize_unit(self) -> Done {
        match self.dialect {
            Dialect::Yaml => self.text("null"),
            Dialect::Toml => Err(Failed("TOML has no null".to_string())),
        }
    }

    fn serialize_unit_struct(self, _: &'static str) -> Done {
        self.serialize_unit()
    }

    fn serialize_unit_variant(self, _: &'static str, _: u32, variant: &'static str) -> Done {
        quoted(self.out, variant)
    }

    fn serialize_newtype_struct<T: Serialize + ?Sized>(self, _: &'static str, value: &T) -> Done {
        value.serialize(self)
    }

    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: &T,
    ) -> Done {
        Err(Failed("an enum variant has no spelling here".to_string()))
    }

    fn serialize_seq(self, _: Option<usize>) -> Result<Items<'a>, Failed> {
        if self.top && self.dialect == Dialect::Toml {
            return Err(Failed("a TOML document is a table".to_string()));
        }
        self.out.write_all(b"[")?;
        Ok(Items {
            out: self.out,
            dialect: self.dialect,
            first: true,
        })
    }

    fn serialize_tuple(self, len: usize) -> Result<Items<'a>, Failed> {
        self.serialize_seq(Some(len))
    }

    fn serialize_tuple_struct(self, _: &'static str, len: usize) -> Result<Items<'a>, Failed> {
        self.serialize_seq(Some(len))
    }

    fn serialize_tuple_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeTupleVariant, Failed> {
        Err(Failed("an enum variant has no spelling here".to_string()))
    }

    fn serialize_map(self, _: Option<usize>) -> Result<Entries<'a>, Failed> {
        let lines = self.top && self.dialect == Dialect::Toml;
        if !lines {
            self.out.write_all(b"{")?;
        }
        Ok(Entries {
            out: self.out,
            dialect: self.dialect,
            lines,
            first: true,
        })
    }

    fn serialize_struct(self, _: &'static str, len: usize) -> Result<Entries<'a>, Failed> {
        self.serialize_map(Some(len))
    }

    fn serialize_struct_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeStructVariant, Failed> {
        Err(Failed("an enum variant has no spelling here".to_string()))
    }

    fn is_human_readable(&self) -> bool {
        true
    }
}

struct Items<'a> {
    out: &'a mut dyn io::Write,
    dialect: Dialect,
    first: bool,
}

impl Items<'_> {
    fn item<T: Serialize + ?Sized>(&mut self, value: &T) -> Done {
        if !self.first {
            self.out.write_all(b", ")?;
        }
        self.first = false;
        value.serialize(Inline {
            out: &mut *self.out,
            dialect: self.dialect,
            top: false,
        })
    }

    fn close(self) -> Done {
        self.out.write_all(b"]")?;
        Ok(())
    }
}

impl ser::SerializeSeq for Items<'_> {
    type Ok = ();
    type Error = Failed;

    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Done {
        self.item(value)
    }

    fn end(self) -> Done {
        self.close()
    }
}

impl ser::SerializeTuple for Items<'_> {
    type Ok = ();
    type Error = Failed;

    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Done {
        self.item(value)
    }

    fn end(self) -> Done {
        self.close()
    }
}

impl ser::SerializeTupleStruct for Items<'_> {
    type Ok = ();
    type Error = Failed;

    fn serialize_field<T: Serialize + ?Sized>(&mut self, value: &T) -> Done {
        self.item(value)
    }

    fn end(self) -> Done {
        self.close()
    }
}

struct Entries<'a> {
    out: &'a mut dyn io::Write,
    dialect: Dialect,
    /// TOML's top level: one `key = value` per line.
    lines: bool,
    first: bool,
}

impl Entries<'_> {
    fn entry<K: Serialize + ?Sized, V: Serialize + ?Sized>(&mut self, key: &K, value: &V) -> Done {
        if self.lines {
            self.first = false;
        } else {
            if !self.first {
                self.out.write_all(b", ")?;
            } else if self.dialect == Dialect::Toml {
                self.out.write_all(b" ")?;
            }
            self.first = false;
        }
        key.serialize(Key {
            out: &mut *self.out,
            dialect: self.dialect,
        })?;
        self.out.write_all(match self.dialect {
            Dialect::Toml => b" = ",
            Dialect::Yaml => b": ",
        })?;
        value.serialize(Inline {
            out: &mut *self.out,
            dialect: self.dialect,
            top: false,
        })?;
        if self.lines {
            self.out.write_all(b"\n")?;
        }
        Ok(())
    }

    fn close(self) -> Done {
        if self.lines {
            return Ok(());
        }
        match (self.dialect, self.first) {
            (Dialect::Toml, false) => self.out.write_all(b" }")?,
            _ => self.out.write_all(b"}")?,
        }
        Ok(())
    }
}

impl ser::SerializeMap for Entries<'_> {
    type Ok = ();
    type Error = Failed;

    fn serialize_key<T: Serialize + ?Sized>(&mut self, _: &T) -> Done {
        unreachable!("`serialize_entry` is the only way in")
    }

    fn serialize_value<T: Serialize + ?Sized>(&mut self, _: &T) -> Done {
        unreachable!("`serialize_entry` is the only way in")
    }

    fn serialize_entry<K: Serialize + ?Sized, V: Serialize + ?Sized>(
        &mut self,
        key: &K,
        value: &V,
    ) -> Done {
        self.entry(key, value)
    }

    fn end(self) -> Done {
        self.close()
    }
}

impl ser::SerializeStruct for Entries<'_> {
    type Ok = ();
    type Error = Failed;

    fn serialize_field<T: Serialize + ?Sized>(&mut self, key: &'static str, value: &T) -> Done {
        self.entry(key, value)
    }

    fn end(self) -> Done {
        self.close()
    }
}

/// A map's key, which both formats spell as text.
struct Key<'a> {
    out: &'a mut dyn io::Write,
    dialect: Dialect,
}

impl Key<'_> {
    fn text(self, text: &str) -> Done {
        match self.dialect {
            Dialect::Toml => toml_key(self.out, text),
            Dialect::Yaml => quoted(self.out, text),
        }
    }

    fn refused(&self) -> Done {
        Err(Failed("a key is text".to_string()))
    }
}

impl ser::Serializer for Key<'_> {
    type Ok = ();
    type Error = Failed;
    type SerializeSeq = ser::Impossible<(), Failed>;
    type SerializeTuple = ser::Impossible<(), Failed>;
    type SerializeTupleStruct = ser::Impossible<(), Failed>;
    type SerializeTupleVariant = ser::Impossible<(), Failed>;
    type SerializeMap = ser::Impossible<(), Failed>;
    type SerializeStruct = ser::Impossible<(), Failed>;
    type SerializeStructVariant = ser::Impossible<(), Failed>;

    fn serialize_str(self, v: &str) -> Done {
        self.text(v)
    }

    fn serialize_char(self, v: char) -> Done {
        let mut one = [0u8; 4];
        self.text(v.encode_utf8(&mut one))
    }

    fn serialize_newtype_struct<T: Serialize + ?Sized>(self, _: &'static str, value: &T) -> Done {
        value.serialize(self)
    }

    fn serialize_unit_variant(self, _: &'static str, _: u32, variant: &'static str) -> Done {
        self.text(variant)
    }

    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Done {
        value.serialize(self)
    }

    fn serialize_bool(self, _: bool) -> Done {
        self.refused()
    }

    fn serialize_i8(self, _: i8) -> Done {
        self.refused()
    }

    fn serialize_i16(self, _: i16) -> Done {
        self.refused()
    }

    fn serialize_i32(self, _: i32) -> Done {
        self.refused()
    }

    fn serialize_i64(self, _: i64) -> Done {
        self.refused()
    }

    fn serialize_u8(self, _: u8) -> Done {
        self.refused()
    }

    fn serialize_u16(self, _: u16) -> Done {
        self.refused()
    }

    fn serialize_u32(self, _: u32) -> Done {
        self.refused()
    }

    fn serialize_u64(self, _: u64) -> Done {
        self.refused()
    }

    fn serialize_f32(self, _: f32) -> Done {
        self.refused()
    }

    fn serialize_f64(self, _: f64) -> Done {
        self.refused()
    }

    fn serialize_bytes(self, _: &[u8]) -> Done {
        self.refused()
    }

    fn serialize_none(self) -> Done {
        self.refused()
    }

    fn serialize_unit(self) -> Done {
        self.refused()
    }

    fn serialize_unit_struct(self, _: &'static str) -> Done {
        self.refused()
    }

    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: &T,
    ) -> Done {
        self.refused()
    }

    fn serialize_seq(self, _: Option<usize>) -> Result<Self::SerializeSeq, Failed> {
        Err(Failed("a key is text".to_string()))
    }

    fn serialize_tuple(self, _: usize) -> Result<Self::SerializeTuple, Failed> {
        Err(Failed("a key is text".to_string()))
    }

    fn serialize_tuple_struct(
        self,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeTupleStruct, Failed> {
        Err(Failed("a key is text".to_string()))
    }

    fn serialize_tuple_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeTupleVariant, Failed> {
        Err(Failed("a key is text".to_string()))
    }

    fn serialize_map(self, _: Option<usize>) -> Result<Self::SerializeMap, Failed> {
        Err(Failed("a key is text".to_string()))
    }

    fn serialize_struct(self, _: &'static str, _: usize) -> Result<Self::SerializeStruct, Failed> {
        Err(Failed("a key is text".to_string()))
    }

    fn serialize_struct_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeStructVariant, Failed> {
        Err(Failed("a key is text".to_string()))
    }

    fn is_human_readable(&self) -> bool {
        true
    }
}
