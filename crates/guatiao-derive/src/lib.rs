// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `#[derive(ToValue)]` and `#[derive(FromValue)]` for `guatiao`.
//!
//! **You almost certainly do not want to depend on this crate directly.**
//! Write
//!
//! ```toml
//! guatiao = { version = "0.1", features = ["derive"] }
//! ```
//!
//! and use `guatiao::{ToValue, FromValue}`, which re-exports both macros
//! beside the traits they implement. That is the shape `serde` uses for
//! `serde_derive`, and it is the shape here for the same reason: which
//! crate a macro is *compiled* in is an implementation detail, and a
//! consumer that has to name it is a consumer who will get the two
//! versions out of step.
//!
//! # What it generates
//!
//! For a struct with named fields, `#[derive(ToValue)]` writes an impl
//! of `ToValue` that builds a map, and `#[derive(FromValue)]` writes the
//! reader. The other shapes are written as serde writes them:
//!
//! | declaration | value | schema kind |
//! |---|---|---|
//! | newtype struct, or `#[map(transparent)]` | the field's value | the field's kind |
//! | tuple struct | a list by position | `prefixItems` |
//! | unit struct | null | `type: null` |
//! | unit variants only | the variant's name, as text | a string `enum` |
//! | `#[map(tag = "k")]` on the enum | a map: the name under `k`, then the variant's fields (or a `Name(T)` variant's map) | a tagged variant |
//! | `#[map(untagged)]` on the enum | what the variant writes: a unit variant its name, named fields a map, `Name(T)` `T`'s value | `anyOf` of the arms |
//!
//! A generic type's parameters are each bound by the trait derived.
//!
//! An enum whose variants carry fields and that names no tag is refused.
//! The key that tells two variants apart is a wire-format decision, and it
//! is yours to make rather than this crate's, unless each variant writes
//! a different kind of value: `#[map(untagged)]` stores no name, and a
//! reader picks the variant by the value's kind. **One trait each way, not two.** A map is a value whose tag
//! says map, so a struct that converts to a map converts to a value, and
//! a second pair of map-shaped traits would differ from these in their
//! name and in nothing else. Nesting needs nothing extra: a field whose
//! type derives this converts exactly like any other field.
//!
//! ```ignore
//! #[derive(ToValue, FromValue)]
//! struct Connection {
//!     host: String,
//!     port: i64,
//!     #[map(rename = "tls-verify")]
//!     verify: bool,
//!     motd: Option<String>,   // omitted from the map when None
//!     #[map(skip)]
//!     cache: Vec<String>,     // never stored; Default::default() on read
//! }
//! ```
//!
//! # Writing takes an allocator
//!
//! `to_value` takes the allocator the value is built through, because an
//! owned tree carries its allocator with it rather than assuming a global
//! one. Reading takes none: it copies into ordinary Rust types.
//!
//! # Field attributes
//!
//! | attribute | effect |
//! |---|---|
//! | `#[map(rename = "...")]` | store under this key instead of the field name |
//! | `#[map(skip)]` | never store; on read, `Default::default()` |
//! | `#[map(default)]`, `#[map(default = <expr>)]` | an absent key reads as `Default::default()` or the expression; the schema does not require the field and carries that value as `default` |
//! | `#[map(flatten)]` | the field's map is written beside the other keys, and read from the whole map |
//! | `#[map(rest)]` | the field (an open map, as `BTreeMap<String, T>`) takes the keys no other field declares, the enum's tag aside, and writes its own after theirs; the schema allows other keys of its values' kind. On a struct's field or a variant's |
//! | `#[map(with = path)]` | `path::{to_value_in, from_value, kind}` convert the field |
//! | `#[map(as_text)]` | the field crosses as its `Display` text, read with `FromStr`, described as a string; on a `Vec<T>` or `Option<Vec<T>>`, per item |
//! | `#[map(default = <expr>, none = "text")]` | on an `Option<T>`: `None` is written as the text, which reads back as `None`; the schema is `anyOf` the text and `T`'s kind |
//! | `#[map(none = null)]` | on an `Option<T>`: `None` is written as null and reads back as `None`; an absent key is refused, and the schema requires the field, which takes null |
//! | `#[map(none = null, default)]` | the same member, always written, but an absent key reads as `None` too, so the schema does not require it |
//! | `#[map(skip_serializing_if = path)]` | the key is left out when `path(&field)` is true; needs `default` |
//!
//! On a struct, `#[map(transparent)]` and `#[map(deny_unknown_fields)]`; and
//! `#[map(default)]`, which reads each field that has no default of its own
//! from the struct's `Default` (and writes that as the schema's `default`).
//!
//! On an enum, `#[map(tag = "...")]` names the key a variant's name is
//! stored under, and `#[map(untagged)]` stores none; on a variant, `#[map(rename = "...")]` changes the name
//! stored. On a struct or an enum, `#[map(rename_all = "...")]` names
//! every field (a struct's) or every variant (an enum's) by one of
//! serde's rules, `"lowercase"`, `"snake_case"`, `"kebab-case"` or
//! `"SCREAMING_SNAKE_CASE"`, before any `rename`. A variant cannot be skipped — a value of it would have no way to
//! be written.
//!
//! A skipped field must implement [`Default`]; nothing here can invent a
//! value for it, and requiring the bound at the use site is what makes
//! that a message about *your* type rather than about the expansion.
//!
//! # `Option<T>`
//!
//! `None` **omits the key**; on the way back, both an absent key and a
//! stored null read as `None`. The full argument — and what to do when
//! that distinction actually matters — is in `guatiao`'s `convert` module
//! documentation, which is the one place it should be written down.
//!
//! `Option` is recognised **syntactically**, by the last path segment. So
//! `Option<T>`, `std::option::Option<T>` and `core::option::Option<T>` are
//! all seen, a type alias for one is **not**, and a type of your own
//! actually named `Option` would be. This is what every derive in the
//! ecosystem does — a proc macro has no type information — and it is
//! written down here because the failure is otherwise mystifying.
//!
//! # Hygiene: the generated code names everything absolutely
//!
//! Every path it emits is rooted — `::guatiao::Value`,
//! `::core::option::Option`, and `::guatiao::__private::alloc::vec::Vec`
//! for the one list a schema builds — and it assumes **no** `use` at the
//! call site. A derive that works only when the caller happens to have
//! imported the right names is a derive that fails mysteriously in the
//! one module that did not, and the person hitting it has no way to know
//! what is missing.
//!
//! The local bindings it introduces are `__alloc`, `__map`, `__value`,
//! `__field`, `__fields`, `__arms`, `__tag`, `__e`, and `__f0`, `__f1`, …
//! for the fields of a variant. They cannot collide with anything of
//! yours: the only tokens of yours that reach the same scope are field
//! names behind `self.`, and a variant's fields are bound to the
//! generated `__fN` names precisely so that a field called `__map` cannot
//! shadow one of these.
//!
//! # How this is tested
//!
//! The entry points below are one-line wrappers over ordinary functions
//! taking and returning [`proc_macro2::TokenStream`]. That is not
//! decoration: `proc_macro::TokenStream` can only be constructed inside a
//! real macro expansion, so a crate that used it throughout could not
//! call its own expander from a `#[test]`. Because the work sits on the
//! `proc_macro2` type, the **error messages this derive produces are unit
//! tested by their text** — see `src/expand.rs` — rather than merely
//! asserted to be "some compile error".
//!
//! The companion half lives in `guatiao`: `compile_fail` doctests there
//! prove the unsupported shapes genuinely fail to compile, which is the
//! half a token-level test cannot show.

// This crate has no C ABI and no reason for `unsafe` anywhere in it, so
// the guard is crate-level rather than per-module -- strictly stronger
// than the per-module arrangement `guatiao` needs, and it needs that one
// only because its `ffi` module cannot compile under an enclosing
// `forbid`.
#![forbid(unsafe_code)]
#![deny(missing_docs)]
extern crate alloc;

mod expand;
#[cfg(feature = "form")]
mod form;
#[cfg(feature = "provider")]
mod kind;
mod krate;
#[cfg(feature = "provider")]
mod provider;
#[cfg(feature = "provider")]
mod record;
mod rename;
mod shapes;
#[cfg(feature = "provider")]
mod spelling;
mod untagged;
mod walk;

use proc_macro::TokenStream;

use crate::expand::{Derive, expand};

/// Derives `guatiao::ToValue` for a struct of any shape, an enum of unit
/// variants, or an enum with `#[map(tag = "...")]` or `#[map(untagged)]`.
///
/// A struct with named fields builds a map keyed by field name; a newtype
/// its field's value, a tuple struct a list, a unit struct a null; a unit
/// enum, its variant's name; a tagged enum, a map holding the name under
/// the tag beside the variant's fields.
///
/// See the [crate documentation](crate) for the field attributes and the
/// `Option<T>` rule.
///
/// `#[schema(...)]` is **accepted and ignored** here. It is registered so
/// that a type deriving only this one still compiles with the attribute on
/// its fields; what it means is `Schema`'s business.
#[proc_macro_derive(ToValue, attributes(map, schema))]
pub fn derive_to_value(input: TokenStream) -> TokenStream {
    expand(Derive::ToValue, input.into()).into()
}

/// Derives `guatiao::Schema` for a struct of any shape or an enum:
/// the values the type accepts, described as a value a consumer can read.
///
/// A unit enum describes itself as a choice, a tagged enum as a variant
/// and an untagged one as a union of its arms. **A doc comment fills the most descriptive slot the thing
/// has**: a field or an arm has a description as well as a title, so its
/// doc comment is the description; a choice has only a label, so its doc
/// comment is the label.
///
/// The kind of each option comes from the field's **type**, which already
/// states it -- `u16` is an integer between 0 and 65535 -- and everything
/// else comes from the declaration: the key from `#[map(rename = "...")]`
/// or the field name, `required` from the type not being `Option<T>`, and
/// the description from the field's own doc comment.
///
/// | attribute | effect |
/// |---|---|
/// | `#[schema(title = "...")]` | the name a person sees |
/// | `#[schema(description = "...")]` | overrides the doc comment |
/// | `#[schema(section = "...")]` | the section id this option belongs to |
/// | `#[schema(order = N)]` | sort position within its section |
/// | `#[schema(advanced)]` | hide unless asked for |
/// | `#[schema(sensitive)]` | a passphrase or a key: never log it |
/// | `#[schema(write_only)]` | `writeOnly` alone: accepted, never handed back |
/// | `#[schema(destination)]` | the value decides who receives its entry's secrets: any change counts |
/// | `#[schema(destination = "origin")]` | the same for a URL whose path may change |
/// | `#[schema(identity)]` | the value names the list element it is in |
/// | `#[schema(secret_name)]` | the value names a secret kept elsewhere |
/// | `#[schema(annotate("x-key", <expr>))]` | an `x-` annotation, any `ToValue` value |
/// | `#[schema(default = <expr>)]` | the value a consumer starts from |
/// | `#[schema(read_only)]`, `#[schema(deprecated)]` | JSON Schema's annotations |
/// | `#[schema(examples(<expr>, ..))]` | sample values, each through `ToValue` |
/// | `#[schema(min_length = N, max_length = N)]` | text length, in code points |
/// | `#[schema(pattern = "..", format = "..")]` | a regex to match; what the text holds |
/// | `#[schema(multiple_of = 5)]` | the step a number moves by |
/// | `#[schema(min_items = N, max_items = N)]` | how many elements a list holds |
///
/// `#[map(rename)]` and `#[map(skip)]` are read here too, so the schema
/// and the value agree about keys by construction rather than by care.
///
/// See the [crate documentation](crate) for the rest.
#[proc_macro_derive(Schema, attributes(map, schema))]
pub fn derive_schema(input: TokenStream) -> TokenStream {
    expand(Derive::Schema, input.into()).into()
}

/// Derives `guatiao::FromValue` for a struct of any shape, an enum of unit
/// variants, or an enum with `#[map(tag = "...")]` or `#[map(untagged)]`.
///
/// A name no variant declares is `MapError::BadValue`, naming the
/// alternatives and never the value it was given.
///
/// See the [crate documentation](crate) for the field attributes and the
/// `Option<T>` rule.
///
/// `#[schema(...)]` is **accepted and ignored** here. It is registered so
/// that a type deriving only this one still compiles with the attribute on
/// its fields; what it means is `Schema`'s business.
#[proc_macro_derive(FromValue, attributes(map, schema))]
pub fn derive_from_value(input: TokenStream) -> TokenStream {
    expand(Derive::FromValue, input.into()).into()
}

/// Declares a provider kind: a trait the host and a library both compile
/// against, with the `repr(C)` function table, the shims and the proxy
/// generated beside it. Reached as `#[guatiao::kind]` with the `provider`
/// feature.
///
/// `#[kind]` names the kind after the trait in snake case (`Greeter` →
/// `"greeter"`, `SessionBackend` → `"session_backend"`);
/// `#[kind(name = "...")]` names it explicitly.
///
/// The trait names `Send + Sync`, and every method takes `&self`.
/// Arguments: integers, floats, `bool`, `&str`, `&[u8]`, `&Value`,
/// `Option<&Value>`, `&Map`, `&List`, an object kind's `Object<dyn K>` (handed
/// over) or `&mut dyn K`/`&dyn K` (lent for the call), or any other type
/// by value through `ToValue`. Returns: `()`, the scalars, `Value`, `Map`, `List`, `String`,
/// or any other type through `FromValue`; each optionally inside
/// `Result<_, ProviderError>`, which a method that converts must use. A
/// method with a default body is an optional slot a provider may leave
/// null; a required method may not follow one.
#[cfg(feature = "provider")]
#[proc_macro_attribute]
pub fn kind(attr: TokenStream, item: TokenStream) -> TokenStream {
    kind::expand(attr.into(), item.into()).into()
}

/// Makes a type that implements kind traits a provider, with every piece
/// of glue generated: one table per kind, the instance, the descriptor.
/// Reached as `guatiao::Provider` with the `provider` feature.
///
/// `#[provider(Greeter, Counter)]` names the kinds and defaults the rest;
/// the long form is `#[provider(kinds(..), id = "..", name = "..",
/// version = "..", config = T, new = path, new_with_host = path,
/// available = path)]`. `id` defaults to `{package}_{type}` in snake case,
/// `name` to the type's ident, `version` to empty (the library's), the
/// instance to `Default`.
#[cfg(feature = "provider")]
#[proc_macro_derive(Provider, attributes(provider))]
pub fn derive_provider(input: TokenStream) -> TokenStream {
    provider::expand(input.into()).into()
}

/// Derives `guatiao::RecordLayout` for a `repr(C)` struct, or a
/// `repr(transparent)` one over a record: the number a kind's
/// `records(Name = 0x...)` names and both sides of its table compare.
/// Reached as `guatiao::RecordLayout` with the `provider` feature.
///
/// Each field is an integer of a fixed size, `usize`, `isize`, `f32`,
/// `f64`, a raw pointer, an `Option` of an `extern "C"` function, an
/// array of these, or another record; `PhantomData` is skipped. `bool`,
/// `char`, a reference, a bare function and a 128-bit integer are refused
/// at the field, and an enum by its missing `RecordLayout`.
#[cfg(feature = "provider")]
#[proc_macro_derive(RecordLayout)]
pub fn derive_record_layout(input: TokenStream) -> TokenStream {
    record::expand(input.into()).into()
}

/// Derives `guatiao_intake::Screen`: the type's default screen, as a form
/// value beside its schema. Reached as `guatiao_intake::Form` with that
/// crate's `derive` feature.
///
/// On the type, `#[form(section(id = "..", label = "..", help = ".."))]`,
/// repeated in display order. On a field, `#[form(widget = "..",
/// placeholder = "..", unit = "..", visible_when(field = "..", equals =
/// <value>), nested)]`, or `visible_when(field = "..", in(<value>, ..))`
/// for several values; `option("name", <value>)`, repeated, gives a hint
/// with no spelling of its own, as `Hints::option` does; `nested` composes the field type's own hints under
/// `<key>.`. Keys follow `#[map(rename)]`; which section a field is in
/// stays `#[schema(section)]`'s.
#[cfg(feature = "form")]
#[proc_macro_derive(Form, attributes(form))]
pub fn derive_form(input: TokenStream) -> TokenStream {
    form::expand(input.into()).into()
}
