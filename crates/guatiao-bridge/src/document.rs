// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A manifest's text, read through `anycfg` into a guatiao value.
//!
//! The file's name never chooses the format: a first line `#!toml`, `#!json`
//! or `#!yaml` does, and is removed before parsing, and a document without
//! one is TOML. The formats are the ones `guatiao-serde` was built with: JSON
//! always, YAML with the bridge's `yaml` feature; a document that names
//! another is refused by `anycfg`. A failure carries the position the parser
//! gave and never quotes the document.

use std::sync::OnceLock;

use anycfg::{Formats, Options};
use guatiao::Value;
use guatiao_serde::Presentation;

fn build() -> Result<Formats<Value>, anycfg::Error> {
    let mut formats = Formats::new();
    guatiao_serde::anycfg::register(&mut formats, Presentation::new())?;
    formats.set_default(guatiao_serde::text::toml::NAME)?;
    Ok(formats)
}

fn formats() -> &'static Formats<Value> {
    static FORMATS: OnceLock<Formats<Value>> = OnceLock::new();
    FORMATS.get_or_init(|| build().expect("the formats register"))
}

/// A manifest's bytes as a value, in the format their first line names,
/// else TOML.
pub(crate) fn parse(bytes: &[u8]) -> Result<Value, anycfg::Error> {
    formats().from_slice(bytes, Options::new())
}
