// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The formats this crate names, one module each.
//!
//! Each is a feature, and each is the same two functions over the same
//! two types — the [`Serializable`](crate::Serializable) wrapper and the
//! [`ValueSeed`](crate::ValueSeed). Nothing format-specific happens in
//! the value model; these modules are the plumbing to somebody else's
//! parser and nothing more.
//!
//! A format this crate has never heard of still works: reach for
//! `to_serde` and `ValueSeed` directly and hand them that format's own
//! serialiser. These exist because a caller usually has a string and
//! wants a value.

#![forbid(unsafe_code)]

use alloc::fmt;

#[cfg(any(feature = "json", feature = "toml", feature = "yaml"))]
use {
    alloc::string::String, alloc::vec::Vec, guatiao::Wipe, guatiao::value::alloc::Alloc,
    guatiao::value::types::Text, std::io,
};

#[cfg(any(feature = "json", feature = "toml", feature = "yaml"))]
use crate::Presentation;

/// Whether a document is written leaving no stray copy: when the caller
/// said so, or builds it in the wiping allocator.
#[cfg(any(feature = "json", feature = "toml", feature = "yaml"))]
fn wiping(how: Presentation, alloc: Alloc) -> bool {
    how.wipes() || alloc.is_wiping()
}

/// The document an ordinary writer made, as a `Text` through `alloc`.
#[cfg(any(feature = "json", feature = "toml", feature = "yaml"))]
fn plain(
    format: &'static str,
    alloc: Alloc,
    written: Result<String, Error>,
) -> Result<Text, Error> {
    let written = written?;
    Text::new_in(alloc, &written).map_err(|error| Error::Alloc { format, error })
}

/// Counts what is written to it.
#[cfg(any(feature = "json", feature = "toml", feature = "yaml"))]
struct Count(usize);

#[cfg(any(feature = "json", feature = "toml", feature = "yaml"))]
impl io::Write for Count {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0 += buf.len();
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// A document written in two passes of `pass`, the first counting and the
/// second into a block of exactly that length, so no earlier, smaller block
/// is left behind; copied into a `Text` through `alloc`, and the block
/// wiped.
#[cfg(any(feature = "json", feature = "toml", feature = "yaml"))]
fn sized(
    format: &'static str,
    alloc: Alloc,
    pass: impl Fn(&mut dyn io::Write) -> Result<(), Error>,
) -> Result<Text, Error> {
    let mut count = Count(0);
    pass(&mut count)?;
    let mut block: Vec<u8> = Vec::with_capacity(count.0);
    let written = pass(&mut block);
    debug_assert_eq!(
        block.len(),
        count.0,
        "the two passes write the same document"
    );
    let text = written.and_then(|()| {
        let text = core::str::from_utf8(&block).map_err(|e| Error::writing(format, e))?;
        Text::new_in(alloc, text).map_err(|error| Error::Alloc { format, error })
    });
    block.wipe();
    text
}

/// Where in a document a parser stopped: 1-based, a column counted in
/// characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    /// The line, from 1.
    pub line: usize,
    /// The column, from 1.
    pub column: usize,
}

/// Why a document could not be read or written.
///
/// **No variant carries text from the document**: a document can hold a
/// secret, so a parser's own error that quotes the offending line is
/// translated into its message and a [`Position`], and the excerpt is
/// dropped.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// The writer refused a value, and said why.
    Format {
        /// Which format.
        format: &'static str,
        /// Its own message, which names the real cause better than any
        /// wording here could.
        detail: String,
    },
    /// The text is not a document of the format, or is one nested deeper
    /// than a value can be.
    Syntax {
        /// Which format.
        format: &'static str,
        /// Where the parser stopped, when it said.
        position: Option<Position>,
        /// What it expected, in the parser's words and without an excerpt
        /// of the document.
        detail: String,
    },
    /// The document is fine and this format cannot carry that shape.
    Unsupported {
        /// Which format.
        format: &'static str,
        /// What it cannot carry.
        detail: String,
    },
    /// The document is fine and the type it was read into refuses it,
    /// naming the key; the value is not quoted.
    Refused {
        /// Which format.
        format: &'static str,
        /// The type's refusal.
        error: guatiao::MapError,
    },
    /// The document was written and the allocator it was to be built in
    /// refused it.
    Alloc {
        /// Which format.
        format: &'static str,
        /// What the allocator or the value model said.
        error: guatiao::ValueError,
    },
}

impl Error {
    /// Which format refused.
    pub fn format(&self) -> &'static str {
        match self {
            Error::Format { format, .. }
            | Error::Syntax { format, .. }
            | Error::Unsupported { format, .. }
            | Error::Alloc { format, .. }
            | Error::Refused { format, .. } => format,
        }
    }

    /// Where a parser stopped, for an [`Error::Syntax`] that knows.
    pub fn position(&self) -> Option<Position> {
        match self {
            Error::Syntax { position, .. } => *position,
            _ => None,
        }
    }

    /// A parse refusal at `position`, in the parser's own words.
    #[cfg(any(feature = "json", feature = "toml", feature = "yaml"))]
    fn syntax(format: &'static str, position: Option<Position>, detail: String) -> Error {
        Error::Syntax {
            format,
            position,
            detail,
        }
    }

    /// A refusal to write a value.
    #[cfg(any(feature = "json", feature = "toml", feature = "yaml"))]
    fn writing(format: &'static str, detail: impl fmt::Display) -> Error {
        Error::Format {
            format,
            detail: detail.to_string(),
        }
    }

    /// A read the type refused.
    #[cfg(any(feature = "json", feature = "toml", feature = "yaml"))]
    fn refused(format: &'static str, error: guatiao::MapError) -> Error {
        Error::Refused { format, error }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Format { format, detail } => write!(f, "{format}: {detail}"),
            Error::Syntax {
                format,
                position: Some(Position { line, column }),
                detail,
            } => write!(f, "{format}: {detail} at line {line}, column {column}"),
            Error::Syntax {
                format,
                position: None,
                detail,
            } => write!(f, "{format}: {detail}"),
            Error::Unsupported { format, detail } => {
                write!(f, "{format} cannot carry this: {detail}")
            }
            Error::Refused { format, error } => write!(f, "{format}: {error}"),
            Error::Alloc { format, error } => write!(f, "{format}: {error}"),
        }
    }
}

/// The 1-based line and column of byte `offset` in `text`.
pub(crate) fn position_at(text: &str, offset: usize) -> Position {
    let mut end = offset.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let before = &text[..end];
    let line = before.matches('\n').count() + 1;
    let start = before.rfind('\n').map_or(0, |at| at + 1);
    Position {
        line,
        column: before[start..].chars().count() + 1,
    }
}

impl core::error::Error for Error {}

#[cfg(feature = "json")]
pub mod json {
    //! JSON, through `serde_json`.
    //!
    //! **Writing is exact; reading is exact with `exact-numbers`.** A
    //! number goes out as its own text (`1.10`, a 200-digit integer,
    //! `1e400`). It comes back as that text only when this crate's
    //! `exact-numbers` feature turns `serde_json/arbitrary_precision` on;
    //! without it, a number that fits no `i64`/`u64` reads as an `f64` and
    //! `1.10` reads back `1.1`. The feature reaches `serde_json::Value`
    //! everywhere in a consumer's graph, because cargo unifies features,
    //! which is why it is not part of `json`.

    use serde::de::DeserializeSeed;

    use guatiao::value::alloc::Alloc;
    use guatiao::value::types::{Text, Value};

    use guatiao::value::visit::{FromWalk, Sink, Walk};

    use super::{Error, Position};
    use crate::{
        BridgeError, Numbers, Presentation, Serializable, ValueSeed, Walked, deserialize_into,
        from_deserializer,
    };

    /// The format's name, for a diagnostic.
    pub const NAME: &str = "json";

    /// JSON is the one format that can take a number as raw text, so
    /// this module sets that policy rather than leaving it to a caller
    /// who would have to know the token exists.
    fn exact(how: Presentation) -> Presentation {
        how.numbers(Numbers::RawText)
    }

    /// A parse refusal as its message and position. serde_json writes the
    /// position into the message, so it is taken back out of it, and
    /// counts the column in bytes, so it is counted again in characters.
    fn refusal(text: &str, e: &serde_json::Error) -> Error {
        let (line, column) = (e.line(), e.column());
        let full = e.to_string();
        let detail = full
            .strip_suffix(&format!(" at line {line} column {column}"))
            .unwrap_or(&full)
            .to_string();
        let position = (line > 0).then(|| Position {
            line,
            column: in_characters(text, line, column),
        });
        Error::syntax(NAME, position, detail)
    }

    /// The column of byte `column` (from 1) of line `line`, counted in
    /// characters. A byte inside a character counts as that character.
    fn in_characters(text: &str, line: usize, column: usize) -> usize {
        let row = text.split('\n').nth(line - 1).unwrap_or("");
        let mut end = column.min(row.len());
        while !row.is_char_boundary(end) {
            end += 1;
        }
        row[..end].chars().count()
    }

    /// A value as compact JSON.
    pub fn to_string(value: &Value, how: Presentation) -> Result<String, Error> {
        serde_json::to_string(&Serializable::new(value, exact(how)))
            .map_err(|e| Error::writing(NAME, e))
    }

    /// The same, indented for a person to read.
    pub fn to_string_pretty(value: &Value, how: Presentation) -> Result<String, Error> {
        serde_json::to_string_pretty(&Serializable::new(value, exact(how)))
            .map_err(|e| Error::writing(NAME, e))
    }

    /// One value out of a JSON document, built through `alloc`.
    pub fn from_str(text: &str, alloc: Alloc, how: Presentation) -> Result<Value, Error> {
        let mut de = serde_json::Deserializer::from_str(text);
        let value = ValueSeed::with(alloc, how)
            .deserialize(&mut de)
            .map_err(|e| refusal(text, &e))?;
        // Trailing rubbish is a malformed document, not a value with a
        // tail: a reader that stopped at the first complete value would
        // accept `{} garbage` and report success.
        de.end().map_err(|e| refusal(text, &e))?;
        Ok(value)
    }

    /// Anything that walks, as compact JSON, with no tree built.
    pub fn to_string_of<T: Walk + ?Sized>(value: &T, how: Presentation) -> Result<String, Error> {
        serde_json::to_string(&Walked::new(value, exact(how))).map_err(|e| Error::writing(NAME, e))
    }

    /// The same, indented for a person to read.
    pub fn to_string_pretty_of<T: Walk + ?Sized>(
        value: &T,
        how: Presentation,
    ) -> Result<String, Error> {
        serde_json::to_string_pretty(&Walked::new(value, exact(how)))
            .map_err(|e| Error::writing(NAME, e))
    }

    /// A value as compact JSON, in a `Text` built through `alloc`.
    ///
    /// Into the wiping allocator (or under [`Presentation::wiping`]) the
    /// document is written into a block of exactly its length and that
    /// block is wiped, so the only copy is the `Text`.
    pub fn to_text(value: &Value, how: Presentation, alloc: Alloc) -> Result<Text, Error> {
        to_text_of(value, how, alloc)
    }

    /// The same, indented for a person to read.
    pub fn to_text_pretty(value: &Value, how: Presentation, alloc: Alloc) -> Result<Text, Error> {
        to_text_pretty_of(value, how, alloc)
    }

    /// Anything that walks, as compact JSON in a `Text`, as [`to_text`].
    pub fn to_text_of<T: Walk + ?Sized>(
        value: &T,
        how: Presentation,
        alloc: Alloc,
    ) -> Result<Text, Error> {
        if !super::wiping(how, alloc) {
            return super::plain(NAME, alloc, to_string_of(value, how));
        }
        let how = how.wiping();
        super::sized(NAME, alloc, |out| {
            serde_json::to_writer(out, &Walked::new(value, exact(how)))
                .map_err(|e| Error::writing(NAME, e))
        })
    }

    /// The same, indented for a person to read.
    pub fn to_text_pretty_of<T: Walk + ?Sized>(
        value: &T,
        how: Presentation,
        alloc: Alloc,
    ) -> Result<Text, Error> {
        if !super::wiping(how, alloc) {
            return super::plain(NAME, alloc, to_string_pretty_of(value, how));
        }
        let how = how.wiping();
        super::sized(NAME, alloc, |out| {
            serde_json::to_writer_pretty(out, &Walked::new(value, exact(how)))
                .map_err(|e| Error::writing(NAME, e))
        })
    }

    /// A `T` read from a JSON document, with no tree built. A document the
    /// type refuses is [`Error::Refused`], naming the key.
    pub fn from_str_as<T: FromWalk>(text: &str, how: Presentation) -> Result<T, Error> {
        let mut de = serde_json::Deserializer::from_str(text);
        let read = from_deserializer::<T, _>(&mut de, how).map_err(|e| match e {
            BridgeError::Format(e) => refusal(text, &e),
            BridgeError::Refused(error) => Error::refused(NAME, error),
        })?;
        de.end().map_err(|e| refusal(text, &e))?;
        Ok(read)
    }

    /// Hands every event of a JSON document to `sink`, with no tree
    /// built: the document's refusal is [`BridgeError::Format`], the
    /// sink's [`BridgeError::Refused`].
    pub fn visit_str<S: Sink + ?Sized>(
        text: &str,
        sink: &mut S,
        how: Presentation,
    ) -> Result<(), BridgeError<Error, S::Error>> {
        let mut de = serde_json::Deserializer::from_str(text);
        match deserialize_into(&mut de, sink, how) {
            Ok(()) => de.end().map_err(|e| BridgeError::Format(refusal(text, &e))),
            Err(BridgeError::Format(e)) => Err(BridgeError::Format(refusal(text, &e))),
            Err(BridgeError::Refused(e)) => Err(BridgeError::Refused(e)),
        }
    }
}

#[cfg(feature = "toml")]
pub mod toml {
    //! TOML, through the `toml` crate.
    //!
    //! # A TOML document is a TABLE
    //!
    //! The format has no spelling for a bare string, number or array at
    //! the top level, so writing one is [`Error::Unsupported`] rather than
    //! a wrapper object invented here. Wrapping would put a key in the
    //! document that the value never had, and every reader would then have
    //! to know to strip it.

    use serde::de::DeserializeSeed;

    use guatiao::value::alloc::Alloc;
    use guatiao::value::types::{Tag, Text, Value};

    use guatiao::value::visit::{FromWalk, Sink, Visitor, Walk};

    use super::{Error, position_at};
    use crate::inline::Dialect;
    use crate::{
        BridgeError, Presentation, Serializable, ValueSeed, Walked, deserialize_into,
        from_deserializer,
    };

    /// The format's name, for a diagnostic.
    pub const NAME: &str = "toml";

    /// A parse refusal as the parser's message and where it stopped. The
    /// parser's own `Display` quotes the offending line, so it is not used.
    fn refusal(text: &str, e: &::toml::de::Error) -> Error {
        let position = e.span().map(|span| position_at(text, span.start));
        Error::syntax(NAME, position, e.message().to_string())
    }

    /// A value as TOML. The value must be a map.
    pub fn to_string(value: &Value, how: Presentation) -> Result<String, Error> {
        if value.tag() != Ok(Tag::GUATIAO_MAP) {
            return Err(Error::Unsupported {
                format: NAME,
                detail: "a TOML document is a table, so only a map can be one".to_string(),
            });
        }
        ::toml::to_string(&Serializable::new(value, how)).map_err(|e| Error::writing(NAME, e))
    }

    /// One value out of a TOML document, built through `alloc`.
    ///
    /// A table keeps the order the document wrote it in, and a date or
    /// time reads as its text.
    pub fn from_str(text: &str, alloc: Alloc, how: Presentation) -> Result<Value, Error> {
        let de = ::toml::Deserializer::parse(text).map_err(|e| refusal(text, &e))?;
        ValueSeed::with(alloc, how)
            .deserialize(de)
            .map_err(|e| refusal(text, &e))
    }

    /// Anything that walks, as TOML, with no tree built. Only a map is a
    /// document, as for [`to_string`].
    pub fn to_string_of<T: Walk + ?Sized>(value: &T, how: Presentation) -> Result<String, Error> {
        let table = TableOnly {
            value,
            refused: core::cell::Cell::new(false),
        };
        ::toml::to_string(&Walked::new(&table, how)).map_err(|e| {
            if table.refused.get() {
                Error::Unsupported {
                    format: NAME,
                    detail: "a TOML document is a table, so only a map can be one".to_string(),
                }
            } else {
                Error::writing(NAME, e)
            }
        })
    }

    /// A value as TOML in a `Text` built through `alloc`. The value must
    /// be a map.
    ///
    /// Into the wiping allocator (or under [`Presentation::wiping`]) the
    /// document is written by this crate rather than by the `toml` crate,
    /// whose intermediate strings it cannot reach: one `key = value` line
    /// per top-level key, with every nested table written inline
    /// (`a = { b = 1 }`), into a block of exactly its length that is then
    /// wiped. It reads back as the same value.
    pub fn to_text(value: &Value, how: Presentation, alloc: Alloc) -> Result<Text, Error> {
        if value.tag() != Ok(Tag::GUATIAO_MAP) {
            return Err(Error::Unsupported {
                format: NAME,
                detail: "a TOML document is a table, so only a map can be one".to_string(),
            });
        }
        to_text_of(value, how, alloc)
    }

    /// Anything that walks, as TOML in a `Text`, as [`to_text`].
    pub fn to_text_of<T: Walk + ?Sized>(
        value: &T,
        how: Presentation,
        alloc: Alloc,
    ) -> Result<Text, Error> {
        if !super::wiping(how, alloc) {
            return super::plain(NAME, alloc, to_string_of(value, how));
        }
        let table = TableOnly {
            value,
            refused: core::cell::Cell::new(false),
        };
        let how = how.wiping();
        super::sized(NAME, alloc, |out| {
            crate::inline::write(out, Dialect::Toml, &Walked::new(&table, how)).map_err(|e| {
                if table.refused.get() {
                    Error::Unsupported {
                        format: NAME,
                        detail: "a TOML document is a table, so only a map can be one".to_string(),
                    }
                } else {
                    Error::writing(NAME, e)
                }
            })
        })
    }

    /// A walk that must be a map, which notes when it was not.
    struct TableOnly<'a, T: ?Sized> {
        value: &'a T,
        refused: core::cell::Cell<bool>,
    }

    impl<T: Walk + ?Sized> Walk for TableOnly<'_, T> {
        fn walk<V: Visitor>(&self, visitor: V) -> Result<V::Ok, V::Error> {
            self.value.walk(OnlyMap {
                visitor,
                refused: &self.refused,
            })
        }
    }

    /// Hands a map on and refuses anything else.
    struct OnlyMap<'r, V> {
        visitor: V,
        refused: &'r core::cell::Cell<bool>,
    }

    impl<V: Visitor> OnlyMap<'_, V> {
        fn refuse(&self) -> V::Error {
            self.refused.set(true);
            V::Error::from(guatiao::ValueError::WrongKind)
        }
    }

    impl<V: Visitor> Visitor for OnlyMap<'_, V> {
        type Ok = V::Ok;
        type Error = V::Error;
        type List = V::List;
        type Map = V::Map;

        fn absent(self) -> Result<V::Ok, V::Error> {
            Err(self.refuse())
        }

        fn null(self) -> Result<V::Ok, V::Error> {
            Err(self.refuse())
        }

        fn bool(self, _: bool) -> Result<V::Ok, V::Error> {
            Err(self.refuse())
        }

        fn number(self, _: &str) -> Result<V::Ok, V::Error> {
            Err(self.refuse())
        }

        fn string(self, _: &str) -> Result<V::Ok, V::Error> {
            Err(self.refuse())
        }

        fn bytes(self, _: &[u8]) -> Result<V::Ok, V::Error> {
            Err(self.refuse())
        }

        fn list(self, _: Option<usize>) -> Result<V::List, V::Error> {
            Err(self.refuse())
        }

        fn map(self, len: Option<usize>) -> Result<V::Map, V::Error> {
            self.visitor.map(len)
        }
    }

    /// A `T` read from a TOML document, with no tree built.
    pub fn from_str_as<T: FromWalk>(text: &str, how: Presentation) -> Result<T, Error> {
        let de = ::toml::Deserializer::parse(text).map_err(|e| refusal(text, &e))?;
        from_deserializer::<T, _>(de, how).map_err(|e| match e {
            BridgeError::Format(e) => refusal(text, &e),
            BridgeError::Refused(error) => Error::refused(NAME, error),
        })
    }

    /// Hands every event of a TOML document to `sink`, with no tree
    /// built.
    pub fn visit_str<S: Sink + ?Sized>(
        text: &str,
        sink: &mut S,
        how: Presentation,
    ) -> Result<(), BridgeError<Error, S::Error>> {
        let de = ::toml::Deserializer::parse(text)
            .map_err(|e| BridgeError::Format(refusal(text, &e)))?;
        deserialize_into(de, sink, how).map_err(|e| match e {
            BridgeError::Format(e) => BridgeError::Format(refusal(text, &e)),
            BridgeError::Refused(e) => BridgeError::Refused(e),
        })
    }
}

#[cfg(feature = "yaml")]
pub mod yaml {
    //! YAML, through `serde-saphyr`.
    //!
    //! # Why that one
    //!
    //! The obvious crates are gone: `serde_yaml` is deprecated and
    //! `serde_yml` is deprecated too, its own description calling itself
    //! an unmaintained shim. Of what is maintained, this one **forbids
    //! unsafe and emphasises panic-free parsing** — which are the two
    //! properties that matter for a library whose whole job is reading a
    //! document somebody else wrote, at an FFI boundary where a panic is
    //! an abort.

    use serde::de::DeserializeSeed;

    use guatiao::value::alloc::Alloc;
    use guatiao::value::types::{Text, Value};

    use alloc::borrow::Cow;

    use serde_saphyr::{DefaultMessageFormatter, MessageFormatter, Options};

    use guatiao::value::visit::{FromWalk, Sink, Walk};

    use super::{Error, Position};
    use crate::inline::Dialect;
    use crate::{
        BridgeError, Presentation, Serializable, ValueSeed, Walked, deserialize_into,
        from_deserializer,
    };

    /// The format's name, for a diagnostic.
    pub const NAME: &str = "yaml";

    /// The parser's message, but not where it names the document's own
    /// text: a key it saw twice, a value it would not accept, a tag or an
    /// anchor. Those are the cases whose message quotes the input, and a
    /// document can hold a secret.
    struct WithoutExcerpts;

    impl MessageFormatter for WithoutExcerpts {
        fn format_message<'a>(&self, err: &'a serde_saphyr::Error) -> Cow<'a, str> {
            use serde_saphyr::Error as E;
            Cow::Borrowed(match err {
                E::DuplicateMappingKey { .. } => "duplicate mapping key",
                E::NonFiniteFloat { .. } => "a non-finite float is not accepted",
                E::QuotingRequired { .. } => "a value that reads as another type needs quoting",
                E::SerdeInvalidType { .. } | E::SerdeInvalidValue { .. } => "an unexpected value",
                E::SerdeUnknownVariant { .. } | E::SerdeUnknownField { .. } => "an unknown name",
                E::TaggedEnumMismatch { .. } | E::UnsupportedTag { .. } => "an unsupported tag",
                E::UnknownAnchor { .. } => "an alias names no anchor",
                // The scanner's own message quotes the character.
                E::ExternalMessage { msg, .. } if msg.starts_with("unexpected character") => {
                    "an unexpected character"
                }
                _ => return DefaultMessageFormatter.format_message(err),
            })
        }
    }

    /// A parse refusal as the parser's message and where it stopped. The
    /// parser's own `Display` shows lines of the document around the
    /// error, so the message is asked for on its own.
    fn refusal(e: &serde_saphyr::Error) -> Error {
        let position = e.location().and_then(|at| {
            Some(Position {
                line: usize::try_from(at.line()).ok().filter(|line| *line > 0)?,
                column: usize::try_from(at.column()).ok()?,
            })
        });
        // The formatter's text is not neutralised the way the parser's own
        // rendering is, so control characters are made inert here, and
        // only those: a quote is the parser's wording, not an escape.
        let detail = WithoutExcerpts.format_message(e.without_snippet());
        let mut inert = String::with_capacity(detail.len());
        for c in detail.chars() {
            if c.is_control() {
                inert.extend(c.escape_default());
            } else {
                inert.push(c);
            }
        }
        Error::syntax(NAME, position, inert)
    }

    /// A value as YAML.
    pub fn to_string(value: &Value, how: Presentation) -> Result<String, Error> {
        serde_saphyr::to_string(&Serializable::new(value, how)).map_err(|e| Error::writing(NAME, e))
    }

    /// One value out of a YAML document, built through `alloc`.
    ///
    /// A `!!binary` scalar reads as its base64 text: reading goes through
    /// `deserialize_any`, which tells the seed nothing of the tag, so
    /// bytes are out of reach, and the text is neither decoded behind the
    /// caller's back nor refused when it is not UTF-8.
    ///
    /// The deserialiser arrives through a closure rather than a
    /// constructor — it borrows the parser's own state, so the crate hands
    /// it out only for as long as that state lives. The seed goes in;
    /// the value comes out.
    pub fn from_str(text: &str, alloc: Alloc, how: Presentation) -> Result<Value, Error> {
        let mut options = Options::default();
        options.with_snippet = false;
        options.ignore_binary_tag_for_string = true;
        serde_saphyr::with_deserializer_from_str_with_options(text, options, |de| {
            ValueSeed::with(alloc, how).deserialize(de)
        })
        .map_err(|e| refusal(&e))
    }

    /// The options every read takes.
    fn options() -> Options {
        let mut options = Options::default();
        options.with_snippet = false;
        options.ignore_binary_tag_for_string = true;
        options
    }

    /// Anything that walks, as YAML, with no tree built.
    pub fn to_string_of<T: Walk + ?Sized>(value: &T, how: Presentation) -> Result<String, Error> {
        serde_saphyr::to_string(&Walked::new(value, how)).map_err(|e| Error::writing(NAME, e))
    }

    /// A value as YAML in a `Text` built through `alloc`.
    ///
    /// Into the wiping allocator (or under [`Presentation::wiping`]) the
    /// document is written by this crate rather than by `serde-saphyr`,
    /// whose intermediate strings it cannot reach: in flow style
    /// (`{"a": [1, 2]}`, which is YAML as well as JSON), into a block of
    /// exactly its length that is then wiped. It reads back as the same
    /// value.
    pub fn to_text(value: &Value, how: Presentation, alloc: Alloc) -> Result<Text, Error> {
        to_text_of(value, how, alloc)
    }

    /// Anything that walks, as YAML in a `Text`, as [`to_text`].
    pub fn to_text_of<T: Walk + ?Sized>(
        value: &T,
        how: Presentation,
        alloc: Alloc,
    ) -> Result<Text, Error> {
        if !super::wiping(how, alloc) {
            return super::plain(NAME, alloc, to_string_of(value, how));
        }
        let how = how.wiping();
        super::sized(NAME, alloc, |out| {
            crate::inline::write(out, Dialect::Yaml, &Walked::new(value, how))
                .map_err(|e| Error::writing(NAME, e))
        })
    }

    /// A `T` read from a YAML document, with no tree built.
    pub fn from_str_as<T: FromWalk>(text: &str, how: Presentation) -> Result<T, Error> {
        // The type's refusal rides out of the closure as a value, since
        // only the format's error may leave it as one.
        let read = serde_saphyr::with_deserializer_from_str_with_options(text, options(), |de| {
            match from_deserializer::<T, _>(de, how) {
                Ok(value) => Ok(Ok(value)),
                Err(BridgeError::Format(e)) => Err(e),
                Err(BridgeError::Refused(error)) => Ok(Err(error)),
            }
        })
        .map_err(|e| refusal(&e))?;
        read.map_err(|error| Error::refused(NAME, error))
    }

    /// Hands every event of a YAML document to `sink`, with no tree
    /// built.
    pub fn visit_str<S: Sink + ?Sized>(
        text: &str,
        sink: &mut S,
        how: Presentation,
    ) -> Result<(), BridgeError<Error, S::Error>> {
        let fed = serde_saphyr::with_deserializer_from_str_with_options(text, options(), |de| {
            match deserialize_into(de, &mut *sink, how) {
                Ok(()) => Ok(Ok(())),
                Err(BridgeError::Format(e)) => Err(e),
                Err(BridgeError::Refused(e)) => Ok(Err(e)),
            }
        })
        .map_err(|e| BridgeError::Format(refusal(&e)))?;
        fed.map_err(BridgeError::Refused)
    }
}
