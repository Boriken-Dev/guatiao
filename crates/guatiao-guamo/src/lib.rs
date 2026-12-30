// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

#![doc = include_str!("../README.md")]
#![forbid(unsafe_code)]
#![warn(missing_docs, missing_debug_implementations)]

extern crate alloc;

use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt;

use guamo::connection::Pair;
use guamo::dialect::{
    Dialect, HostRule, KeyCase, OptionKind, Repeated, RestValue, Standard, Undeclared,
};
use guatiao::schema::ValidationError;
use guatiao::schema::read::{FieldRef, Kind, SchemaRef};
use guatiao::{Alloc, Map, Value};
use guatiao_intake::{flat, resolve, resolve_in, unflatten, validate_given_texts_in};

/// A dialect whose options a schema declares; every other answer is `base`'s.
///
/// An option is the key of a flat store (`quality`, `tls.ca`, `env[PATH]`). One the schema marks
/// secret (`x-sensitive` or `writeOnly`, on the field or on any it lies under) is
/// [`OptionKind::Secret`], another it declares is [`OptionKind::Plain`], and what `base` says of a
/// key the schema does not declare stands: that is where a program's own options go.
#[derive(Clone, Copy)]
pub struct SchemaDialect<'a, D = Standard> {
    schema: SchemaRef<'a>,
    base: D,
}

impl<'a> SchemaDialect<'a> {
    /// The standard shape with the options `schema` declares.
    #[must_use]
    pub fn new(schema: SchemaRef<'a>) -> Self {
        Self::over(schema, Standard)
    }
}

impl<'a, D: Dialect> SchemaDialect<'a, D> {
    /// The shape `base` describes with the options `schema` declares.
    #[must_use]
    pub fn over(schema: SchemaRef<'a>, base: D) -> Self {
        Self { schema, base }
    }
}

impl<D: fmt::Debug> fmt::Debug for SchemaDialect<'_, D> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SchemaDialect")
            .field("base", &self.base)
            .finish_non_exhaustive()
    }
}

impl<D: Dialect> Dialect for SchemaDialect<'_, D> {
    fn owns_rest(&self, rest: &str) -> bool {
        self.base.owns_rest(rest)
    }

    fn host(&self) -> HostRule {
        self.base.host()
    }

    fn several_hosts(&self) -> bool {
        self.base.several_hosts()
    }

    fn key_case(&self) -> KeyCase {
        self.base.key_case()
    }

    fn plus_is_space(&self) -> bool {
        self.base.plus_is_space()
    }

    fn repeated(&self) -> Repeated {
        self.base.repeated()
    }

    fn option(&self, key: &str) -> OptionKind {
        if flat::is_sensitive(self.schema, key) {
            OptionKind::Secret
        } else if resolve(self.schema, key).is_some() {
            OptionKind::Plain
        } else {
            self.base.option(key)
        }
    }

    fn undeclared(&self) -> Undeclared {
        self.base.undeclared()
    }

    fn hidden_in_rest(&self, rest: &str) -> Vec<RestValue> {
        self.base.hidden_in_rest(rest)
    }
}

/// The value `options` say by `schema`: a map of the options given, each typed and within its
/// limits.
///
/// - A key with no `=` is `true`.
/// - A list is an option written once for each item, in order (`tag=a&tag=b`), or by position
///   (`tag[0]=a`); `tag=[]` is the empty one. Anything else written twice is refused.
/// - A nested field is written by its path, `tls.ca=…`; bytes are base64, a choice between
///   shapes names its arm first (`auth=userpass&auth.username=…`).
/// - A field left out is left out of the value: neither its default nor whether it is required is
///   looked at, since the address and the caller may say the rest. The whole is judged by
///   `guatiao::schema::validate`, or by the provider it is given to.
///
/// `options` is [`ConnectionString::options`](guamo::ConnectionString::options), filtered of the
/// keys that are the caller's own.
///
/// # Errors
///
/// [`OptionError`], which names the option and what it takes, never the text it was given.
pub fn read<'p>(
    options: impl IntoIterator<Item = Pair<'p>>,
    schema: SchemaRef<'_>,
) -> Result<Value, OptionError> {
    read_in(options, schema, Alloc::rust())
}

/// [`read`], building the value through `alloc`: `Alloc::wiping()` when an option is a secret, so
/// that the value is overwritten when dropped. The texts read on the way are overwritten either
/// way; the connection string itself is not.
///
/// # Errors
///
/// As [`read`].
pub fn read_in<'p>(
    options: impl IntoIterator<Item = Pair<'p>>,
    schema: SchemaRef<'_>,
    alloc: Alloc,
) -> Result<Value, OptionError> {
    let options: Vec<Pair<'p>> = options.into_iter().collect();
    let mut texts = BTreeMap::new();
    let value = store(&options, schema, &mut texts).and_then(|()| {
        validate_given_texts_in(schema, &texts, alloc).map_err(OptionError::Refused)?;
        let mut value = Map::new_in(alloc);
        for field in schema.fields() {
            if let Some(member) = unflatten(alloc, field, &texts) {
                value
                    .try_set(field.key(), member)
                    .map_err(|_| OptionError::Memory)?;
            }
        }
        Ok(value.into())
    });
    flat::wipe(&mut texts);
    value
}

/// Puts `options` in `texts` as guatiao-intake keys a flat store.
fn store(
    options: &[Pair<'_>],
    schema: SchemaRef<'_>,
    texts: &mut BTreeMap<String, String>,
) -> Result<(), OptionError> {
    let text = |pair: &Pair<'_>| pair.value().unwrap_or("true").to_string();
    // The arm of a choice between shapes, as the options themselves say it.
    let chosen = |key: &str| options.iter().find(|pair| pair.key() == key).map(text);
    let mut positions: BTreeMap<&str, usize> = BTreeMap::new();
    for pair in options {
        let written = pair.key();
        // A field whose own name reads as a path is stored in brackets.
        let key = match schema.find(written) {
            Some(field) if !guatiao_intake::path::is_bare_name(written) => {
                guatiao_intake::keys(field).swap_remove(0)
            }
            _ => written.to_string(),
        };
        let times = options.iter().filter(|other| other.key() == written);
        let several = times.count() > 1;
        let field = resolve_in(schema, &key, chosen).ok();
        let key = if field.is_some_and(|field| is_list(field, several, pair)) {
            let next = positions.entry(written).or_default();
            *next += 1;
            alloc::format!("{key}[{}]", *next - 1)
        } else {
            key
        };
        if texts.insert(key, text(pair)).is_some() {
            return Err(OptionError::Repeated {
                key: written.to_string(),
            });
        }
    }
    Ok(())
}

/// Whether `pair` is an item of a list. A field that is a list or something else is a list when it
/// is written several times.
fn is_list(field: FieldRef<'_>, several: bool, pair: &Pair<'_>) -> bool {
    match field.kind() {
        Kind::List { .. } | Kind::Tuple(_) => several || pair.value() != Some("[]"),
        Kind::Union(_) => several,
        _ => false,
    }
}

/// Why the options of an address are not a value of a schema. It names the option, never the text
/// it was given.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum OptionError {
    /// An option that is no list is written twice.
    Repeated {
        /// The option.
        key: String,
    },
    /// The schema does not declare the option or refuses its value; guatiao's own error says which
    /// keyword refused it, and its limit.
    Refused(ValidationError),
    /// The allocator had no memory for the value.
    Memory,
}

impl fmt::Display for OptionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Repeated { key } => write!(formatter, "the option {key} is written twice"),
            Self::Refused(why) => why.fmt(formatter),
            Self::Memory => formatter.write_str("there is no memory for the options"),
        }
    }
}

impl core::error::Error for OptionError {}
