// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! This crate's formats as `anycfg` codecs over a guatiao value.
//!
//! [`register`] adds TOML, JSON and YAML, whichever this build has, to a
//! [`Formats`] the caller owns. Everything else is the caller's: which
//! extensions choose a format, a `#!` first line, a marker, the default
//! format, the limits. A format this build lacks is not registered, and
//! `anycfg` refuses a document that names it.

#![forbid(unsafe_code)]
#![cfg_attr(
    not(any(feature = "json", feature = "toml", feature = "yaml")),
    allow(unused)
)]

use ::anycfg::{Callbacks, CodecError, Formats};
use alloc::string::String;
use alloc::vec::Vec;
use guatiao::{Alloc, Value};

use crate::{Presentation, text};

/// What a codec may pass on: the parser's words and the line and column it
/// gave, without the format's name (`anycfg` adds it), without a position of
/// its own, and never an excerpt of the document.
fn failure(error: text::Error) -> CodecError {
    let mut at = CodecError::new();
    if let Some(position) = error.position()
        && position.line > 0
    {
        at = at.line(position.line);
        // A parser that reports the end of its input says no column.
        if position.column > 0 {
            at = at.column(position.column);
        }
    }
    let words = match error {
        text::Error::Syntax { detail, .. }
        | text::Error::Format { detail, .. }
        | text::Error::Unsupported { detail, .. } => detail,
        text::Error::Refused { error, .. } => error.to_string(),
        text::Error::Alloc { error, .. } => error.to_string(),
    };
    // TOML's parser says `duplicate key`, YAML's `duplicate mapping key` and
    // the JSON reader here `a key repeated in its map`. One wording, every
    // format.
    let words = if words.contains("a key repeated") || words.contains("duplicate mapping key") {
        String::from("duplicate key")
    } else {
        words
    };
    at.message(words)
}

/// A refusal to write: the value has no form in the format. Nothing of the
/// value is quoted.
fn no_form(format: &str) -> CodecError {
    CodecError::new().message(alloc::format!("the value has no {format} form"))
}

fn utf8(bytes: &[u8]) -> Result<&str, CodecError> {
    core::str::from_utf8(bytes).map_err(|error| {
        CodecError::at_offset(bytes, error.valid_up_to()).message("not valid UTF-8")
    })
}

/// Registers each format this build has into `formats`: `toml` under
/// `toml`, `json` under `json`, and `yaml` under `yaml` and `yml`.
///
/// A document is read UTF-8 checked, into the Rust allocator, under
/// `presentation`; a value is written under it too (JSON pretty-printed with
/// a final newline). A refusal carries the parser's line, its column when it
/// gave one and its words, and never an excerpt of the document. A repeated
/// key is refused in every format as `duplicate key`.
///
/// Nothing else is chosen here: the caller sets extensions beyond these, a
/// `.cfg` first line (`register_auto`), a marker, the default format and the
/// limits on its `Formats`.
///
/// # Errors
///
/// `anycfg`'s own, when `formats` already holds one of the names or
/// extensions.
pub fn register(
    formats: &mut Formats<Value>,
    presentation: Presentation,
) -> Result<(), ::anycfg::Error> {
    let how = presentation;
    #[cfg(feature = "toml")]
    formats.register(
        text::toml::NAME,
        ["toml"],
        Callbacks::new(
            move |bytes: &[u8]| {
                text::toml::from_str(utf8(bytes)?, Alloc::rust(), how).map_err(failure)
            },
            move |value: &Value| {
                text::toml::to_string(value, how)
                    .map(String::into_bytes)
                    .map_err(|_| no_form(text::toml::NAME))
            },
        ),
    )?;
    #[cfg(feature = "json")]
    formats.register(
        text::json::NAME,
        ["json"],
        Callbacks::new(
            move |bytes: &[u8]| {
                text::json::from_str(utf8(bytes)?, Alloc::rust(), how).map_err(failure)
            },
            move |value: &Value| {
                text::json::to_string_pretty(value, how)
                    .map(|text| {
                        let mut bytes: Vec<u8> = text.into_bytes();
                        bytes.push(b'\n');
                        bytes
                    })
                    .map_err(|_| no_form(text::json::NAME))
            },
        ),
    )?;
    #[cfg(feature = "yaml")]
    formats.register(
        text::yaml::NAME,
        ["yaml", "yml"],
        Callbacks::new(
            move |bytes: &[u8]| {
                text::yaml::from_str(utf8(bytes)?, Alloc::rust(), how).map_err(failure)
            },
            move |value: &Value| {
                text::yaml::to_string(value, how)
                    .map(String::into_bytes)
                    .map_err(|_| no_form(text::yaml::NAME))
            },
        ),
    )?;
    let _ = (formats, how);
    Ok(())
}
