// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Writing a schema as a value.
//!
//! A schema is a map written with the keys in [`super::vocab`] — JSON
//! Schema's — so it can be built with `map_set` and `list_push` and nothing
//! else. These builders are the typed way to do that: they read as a table
//! of declarations rather than as a wall of string keys, and they cannot
//! misspell one.
//!
//! # A field's name and its requiredness are collected, not written
//!
//! JSON Schema puts a field's name in the [`PROPERTIES`](super::vocab::PROPERTIES)
//! map key and its requiredness in the owner's
//! [`REQUIRED`](super::vocab::REQUIRED) list — two places, neither of them
//! inside the field. So a builder **holds its fields** and writes both at
//! `finish` rather than appending as it goes. That is invisible from the
//! call site, which still reads `FieldBuilder::new(..).required()`.
//!
//! # A schema does not know about forms
//!
//! What a value **is** — its kind, its bounds, whether it is required, and
//! JSON Schema's own `title` and `description` — is substance, and lives
//! here. How it is **shown** is presentation: it is written by whatever
//! crate holds that opinion, through [`Extras`], and **this crate does
//! not name a single one of those keys**. Not even to say where they
//! live — a name written down here is a name that goes stale when the
//! crate that owns it renames one, and it teaches a reader that the
//! schema has a stake in the answer. It does not.
//!
//! The one presentation-shaped thing that stays is
//! [`FieldBuilder::sensitive`], and it stays because it is not really
//! about drawing: it says "never print this value", which a log, a dump
//! and a store all obey with no screen in sight.
//!
//! # Building names no allocator
//!
//! `SchemaBuilder::new()`, `KindBuilder::string()` and the rest use the
//! crate's own allocator, exactly as `Map::new()` and `Value::string()`
//! do — so a schema written by hand reads as a declaration rather than as
//! the same argument threaded through every line.
//!
//! The `_in` forms name one, and that is what a schema built into a
//! host's arena uses. **Use them throughout when you use them at all**: a
//! sub-builder left on the plain form allocates through the crate's
//! allocator, and the tree then holds some of both. That is sound — every
//! container carries the allocator that made it, which is what lets a
//! host free a library's tree — but it is not what somebody building into
//! an arena meant.
//!
//! # Errors are collected, not returned per call
//!
//! The allocator belongs to the caller and can fail, so every step could
//! in principle fail. Returning a `Result` from each would put a `?` on
//! every line of what is meant to read as a declaration. Instead a builder
//! holds its first error and hands it back from [`SchemaBuilder::finish`],
//! which is the one place a caller has to look.
//!
//! Nothing is lost by deferring: a builder that has failed does nothing
//! further, so the error a caller sees is the first one, which is the one
//! that explains the rest.

#![forbid(unsafe_code)]

use super::vocab;
use crate::value::alloc::Alloc;
use crate::value::convert::{TryAsMut, TryAsRef};
use crate::value::error::ValueError;
use crate::value::types::{List, Map, Number, Text, Value};

/// Builds a schema: the root document, with its dialect declared.
#[must_use = "a builder does nothing until it is finished or handed on"]
pub struct SchemaBuilder {
    alloc: Alloc,
    state: Result<Value, ValueError>,
    fields: Vec<FieldBuilder>,
}

/// Builds one field: its name, what it accepts, and whether it is
/// required.
///
/// The name and the requiredness are the owner's to write; everything else
/// goes onto the field's own subschema, which is what `state` holds.
#[must_use = "a builder does nothing until it is finished or handed on"]
pub struct FieldBuilder {
    alloc: Alloc,
    state: Result<Value, ValueError>,
    key: String,
    required: bool,
}

/// Builds one kind: a subschema with no name of its own.
///
/// Holds its allocator, as the other builders do, so a constraint chained
/// onto it -- `.max_length(64)` -- lands in the same arena as the kind.
#[must_use = "a builder does nothing until it is finished or handed on"]
pub struct KindBuilder {
    alloc: Alloc,
    state: Result<Value, ValueError>,
}

/// Builds one arm of a tagged kind.
///
/// Holds its discriminant until the variant assembles it, because an arm
/// does not know which key the discriminant is stored under — that is the
/// variant's declaration, not the arm's.
#[must_use = "a builder does nothing until it is finished or handed on"]
pub struct ArmBuilder {
    alloc: Alloc,
    state: Result<Value, ValueError>,
    discriminant: Result<Value, ValueError>,
    /// The discriminant's text, which the variant compares across arms.
    value: String,
    fields: Vec<FieldBuilder>,
    /// The values of the keys no field declares, for an arm that is open.
    open: Option<Result<Value, ValueError>>,
}

impl core::fmt::Debug for SchemaBuilder {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        debug_state(f, "SchemaBuilder", &self.state)
    }
}

impl core::fmt::Debug for FieldBuilder {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        debug_state(f, "FieldBuilder", &self.state)
    }
}

impl core::fmt::Debug for KindBuilder {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        debug_state(f, "KindBuilder", &self.state)
    }
}

impl core::fmt::Debug for ArmBuilder {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        debug_state(f, "ArmBuilder", &self.state)
    }
}

/// Whether a builder has failed, and with what.
///
/// Deliberately says nothing about what has been built so far: a
/// half-built tree is the worst possible thing to walk, and a builder is
/// printed precisely when something has already gone wrong.
fn debug_state(
    f: &mut core::fmt::Formatter<'_>,
    name: &str,
    state: &Result<Value, ValueError>,
) -> core::fmt::Result {
    match state {
        Ok(_) => write!(f, "{name} {{ ok }}"),
        Err(e) => write!(f, "{name} {{ failed: {e} }}"),
    }
}

/// Sets `key` to `value`, keeping the first error rather than the last.
fn put(state: &mut Result<Value, ValueError>, key: &str, value: Result<Value, ValueError>) {
    let node = match state {
        Ok(n) => n,
        // Already failed: do nothing further, so the error a caller sees
        // is the first one, which is the one that explains the rest.
        Err(_) => return,
    };
    match value.and_then(|v| {
        TryAsMut::<Map>::try_as_mut(node)
            .ok_or(ValueError::WrongKind)
            .and_then(|m| Ok(m.try_set(key, v)?))
    }) {
        Ok(()) => {}
        Err(e) => *state = Err(e),
    }
}

/// Appends `value` to the list under `key`, creating the list if needed.
fn push(state: &mut Result<Value, ValueError>, key: &str, value: Result<Value, ValueError>) {
    let node = match state {
        Ok(n) => n,
        Err(_) => return,
    };
    match value.and_then(|v| {
        TryAsMut::<Map>::try_as_mut(node)
            .ok_or(ValueError::WrongKind)
            .and_then(|m| m.push_into(key, v))
    }) {
        Ok(()) => {}
        Err(e) => *state = Err(e),
    }
}

/// Appends one name to a list being built.
fn push_name(list: &mut Result<Value, ValueError>, alloc: Alloc, name: &str) {
    let node = match list {
        Ok(n) => n,
        Err(_) => return,
    };
    match Text::new_in(alloc, name).map(Value::from).and_then(|v| {
        TryAsMut::<List>::try_as_mut(node)
            .ok_or(ValueError::WrongKind)
            .and_then(|l| Ok(l.try_push(v)?))
    }) {
        Ok(()) => {}
        Err(e) => *list = Err(e),
    }
}

/// Writes `properties` and `required` onto an object schema.
///
/// The one place that knows a field's name and its requiredness live
/// outside the field. `tag` is the discriminant an arm carries: it goes in
/// first, so the arm reads as the thing it selects, and it is always
/// required — an arm without its discriminant is not that arm.
///
/// `properties` is written even when empty, so a reader can tell an object
/// that declares nothing from a kind that forgot to say.
fn seal(
    state: &mut Result<Value, ValueError>,
    alloc: Alloc,
    tag: Option<(&str, Result<Value, ValueError>)>,
    fields: Vec<FieldBuilder>,
) {
    let mut properties = Ok(Map::new_in(alloc).into());
    let mut required = Ok(List::new_in(alloc).into());
    let mut any_required = false;
    let tag_key = tag.as_ref().map(|(tag, _)| *tag);

    if let Some((tag, discriminant)) = tag {
        put(&mut properties, tag, discriminant);
        push_name(&mut required, alloc, tag);
        any_required = true;
    }
    // Two fields under one name write one property and, if both are
    // required, the same name twice in `required`, which a general
    // validator rejects. The derive refuses it at compile time; a
    // builder refuses it here.
    let mut seen: Vec<&str> = tag_key.into_iter().collect();
    let mut repeated = false;
    for field in &fields {
        repeated |= seen.contains(&field.key.as_str());
        seen.push(&field.key);
    }
    if repeated && state.is_ok() {
        *state = Err(ValueError::DuplicateKey);
    }
    for field in fields {
        put(&mut properties, &field.key, field.state);
        if field.required {
            push_name(&mut required, alloc, &field.key);
            any_required = true;
        }
    }

    put(state, vocab::PROPERTIES, properties);
    // The key set is closed, and the document says so: what `validate`
    // refuses, a general validator now refuses too.
    put(state, vocab::ADDITIONAL_PROPERTIES, Ok(Value::from(false)));
    // Absent means nothing is required, which is what JSON Schema says an
    // absent `required` means. An empty list would say the same thing in
    // more bytes.
    if any_required {
        put(state, vocab::REQUIRED, required);
    }
}

/// Sets a key this crate has no method for, through the builder's own
/// allocator.
///
/// **The door another crate writes through.** The `option` methods take a
/// value already built, which is everything a caller holding a `bool` or
/// an `i64` needs. A caller building a [`Text`] needs the allocator this
/// builder is using — reaching for the crate's own instead is how half a
/// schema meant for a host's arena lands somewhere else — and it needs
/// somewhere to put the failure that allocator can return. This hands the
/// first over and takes the second, so an extension living in another
/// crate collects its errors exactly as the builders here do.
///
/// An extension writing presentation hints is what this exists for, and
/// what those hints ARE is deliberately not stated here: the vocabulary
/// belongs to whoever writes it, and this crate's part is the door, the
/// allocator and the collected error.
pub trait Extras: Sized {
    /// Sets `key`, keeping the first error rather than the last.
    #[must_use]
    fn extra(self, key: &str, value: Result<Value, ValueError>) -> Self;

    /// The allocator this builder is writing through.
    fn extra_alloc(&self) -> Alloc;
}

impl Extras for SchemaBuilder {
    fn extra(mut self, key: &str, value: Result<Value, ValueError>) -> SchemaBuilder {
        put(&mut self.state, key, value);
        self
    }

    fn extra_alloc(&self) -> Alloc {
        self.alloc
    }
}

impl Extras for FieldBuilder {
    fn extra(mut self, key: &str, value: Result<Value, ValueError>) -> FieldBuilder {
        put(&mut self.state, key, value);
        self
    }

    fn extra_alloc(&self) -> Alloc {
        self.alloc
    }
}

impl Extras for KindBuilder {
    fn extra(self, key: &str, value: Result<Value, ValueError>) -> KindBuilder {
        self.keyword(key, value)
    }

    fn extra_alloc(&self) -> Alloc {
        self.alloc
    }
}

impl Extras for ArmBuilder {
    fn extra(mut self, key: &str, value: Result<Value, ValueError>) -> ArmBuilder {
        put(&mut self.state, key, value);
        self
    }

    fn extra_alloc(&self) -> Alloc {
        self.alloc
    }
}

impl SchemaBuilder {
    /// An empty schema, through the crate's own allocator.
    ///
    /// [`new_in`](SchemaBuilder::new_in) names one, which is what a
    /// schema built into a host's arena needs.
    pub fn new() -> SchemaBuilder {
        SchemaBuilder::new_in(Alloc::rust())
    }

    /// An empty schema, through an allocator you name.
    ///
    /// The dialect and the type go in here rather than at `finish`, so
    /// they come first in the document — which is where a reader looks for
    /// them.
    pub fn new_in(alloc: Alloc) -> SchemaBuilder {
        let mut state = Ok(Map::new_in(alloc).into());
        put(
            &mut state,
            vocab::SCHEMA,
            Text::new_in(alloc, vocab::DIALECT).map(Value::from),
        );
        put(
            &mut state,
            vocab::TYPE,
            Text::new_in(alloc, vocab::TYPE_OBJECT).map(Value::from),
        );
        SchemaBuilder {
            alloc,
            state,
            fields: Vec::new(),
        }
    }

    /// Declares a field. Order of declaration is the order a consumer
    /// sees, because a map here is insertion-ordered by contract.
    pub fn field(mut self, field: FieldBuilder) -> SchemaBuilder {
        self.fields.push(field);
        self
    }

    /// JSON Schema's `title`: a short line naming what this describes.
    ///
    /// A schema keyword, not a presentation one — which is why it is
    /// here. A consumer with no screen still reads it: an error message
    /// and a `--help` line both want the name of the thing.
    pub fn title(mut self, title: &str) -> SchemaBuilder {
        let alloc = self.alloc;
        put(
            &mut self.state,
            vocab::TITLE,
            Text::new_in(alloc, title).map(Value::from),
        );
        self
    }

    /// JSON Schema's `description`: the longer prose under the title.
    pub fn description(mut self, description: &str) -> SchemaBuilder {
        let alloc = self.alloc;
        put(
            &mut self.state,
            vocab::DESCRIPTION,
            Text::new_in(alloc, description).map(Value::from),
        );
        self
    }

    /// Sets any key at all: one from [`vocab`], or an annotation nobody
    /// interprets.
    ///
    /// **The general door.** The named setters are conveniences over this
    /// one, and anything they do not cover goes through here -- a keyword
    /// this build has no method for, or a vendor's own key. A key outside
    /// the vocabulary is carried through every reader, every merge and
    /// every round trip and interpreted by nobody; `x-` prefixed, by
    /// convention.
    ///
    /// Takes a **value**, not a `Result`. Building one names no allocator
    /// and cannot fail, so there is nothing for a caller to have handled;
    /// one building into an arena writes `?` at the call site.
    pub fn option(mut self, key: &str, value: impl Into<Value>) -> SchemaBuilder {
        put(&mut self.state, key, Ok(value.into()));
        self
    }

    /// The schema, or the first error that stopped it.
    ///
    /// Where the fields become `properties` and the `required()` calls
    /// become the `required` list.
    ///
    /// **Any field key at all is accepted here**, including one holding a
    /// `.` or a bracket. A schema describes the struct as it is, and a
    /// field named `a.b` is a field named `a.b`; a consumer that names
    /// places inside a value has a grammar that can spell one
    /// (`guatiao-intake`'s `["a.b"]`).
    pub fn finish(mut self) -> Result<Value, ValueError> {
        let (alloc, fields) = (self.alloc, core::mem::take(&mut self.fields));
        seal(&mut self.state, alloc, None, fields);
        self.state
    }
}

/// The same as [`SchemaBuilder::new`].
impl Default for SchemaBuilder {
    fn default() -> SchemaBuilder {
        SchemaBuilder::new()
    }
}

impl FieldBuilder {
    /// A field under `key`, accepting `kind`, through the crate's own
    /// allocator.
    pub fn new(key: &str, kind: KindBuilder) -> FieldBuilder {
        FieldBuilder::new_in(Alloc::rust(), key, kind)
    }

    /// The same, through an allocator you name.
    ///
    /// **The kind's map IS the field's subschema.** There is no nesting
    /// under a `kind` key, because JSON Schema has none: a field's schema
    /// says what it accepts, and `title`, `default` and the rest sit on the
    /// same map.
    pub fn new_in(alloc: Alloc, key: &str, kind: KindBuilder) -> FieldBuilder {
        FieldBuilder {
            alloc,
            state: kind.state,
            key: key.to_string(),
            required: false,
        }
    }

    /// The default value, of whatever kind the field accepts.
    ///
    /// Setting it to null is different from not setting it: the first says
    /// the default is nothing, the second that there is no default.
    pub fn default(mut self, value: impl Into<Value>) -> FieldBuilder {
        put(&mut self.state, vocab::DEFAULT, Ok(value.into()));
        self
    }

    /// The same, for a caller holding a `Result`.
    ///
    /// **For generated code**, which converts a Rust expression through
    /// `ToValue` and has nowhere to put a failure: the builder keeps the
    /// first error and [`SchemaBuilder::finish`] reports it, which is the
    /// whole reason a builder collects rather than returns. A caller
    /// writing by hand wants [`default`](FieldBuilder::default) and an
    /// infallible constructor.
    pub fn default_checked(mut self, value: Result<Value, ValueError>) -> FieldBuilder {
        put(&mut self.state, vocab::DEFAULT, value);
        self
    }

    /// Must be given.
    ///
    /// Recorded on the builder rather than written onto the field: the
    /// name lands in the **owner's** `required` list when the owner
    /// finishes, which is where JSON Schema keeps it.
    pub fn required(mut self) -> FieldBuilder {
        self.required = true;
        self
    }

    /// JSON Schema's `title`: what this field is called.
    pub fn title(mut self, title: &str) -> FieldBuilder {
        let alloc = self.alloc;
        put(
            &mut self.state,
            vocab::TITLE,
            Text::new_in(alloc, title).map(Value::from),
        );
        self
    }

    /// JSON Schema's `description`: the longer prose under the title.
    pub fn description(mut self, description: &str) -> FieldBuilder {
        let alloc = self.alloc;
        put(
            &mut self.state,
            vocab::DESCRIPTION,
            Text::new_in(alloc, description).map(Value::from),
        );
        self
    }

    /// A secret: never print this value.
    ///
    /// **The one `x-` key here, and it is not about drawing**, which is
    /// what earns it a place: a form masks it, but so do a log, a debug
    /// dump and a crash report, none of which have a screen. What each of
    /// them actually does about it stays its own decision; this says only
    /// that somebody declared the field one. A hint only a renderer acts
    /// on goes through [`Extras`] instead, under whatever name the crate
    /// that reads it chose.
    ///
    /// Also writes JSON Schema's `writeOnly: true` -- "accepted, never
    /// handed back" -- so a tool that knows no `x-` key still treats the
    /// field as a secret.
    ///
    /// Read back with
    /// [`FieldRef::is_sensitive`](super::read::FieldRef::is_sensitive).
    pub fn sensitive(mut self) -> FieldBuilder {
        put(&mut self.state, vocab::X_SENSITIVE, Ok(Value::from(true)));
        put(&mut self.state, vocab::WRITE_ONLY, Ok(Value::from(true)));
        self
    }

    /// JSON Schema's `writeOnly` alone: accepted, never handed back.
    ///
    /// [`sensitive`](FieldBuilder::sensitive) writes this and `x-sensitive`
    /// together; this is for a field that is only to be kept out of what a
    /// reader gets back, with no claim that it is a secret.
    pub fn write_only(mut self) -> FieldBuilder {
        put(&mut self.state, vocab::WRITE_ONLY, Ok(Value::from(true)));
        self
    }

    /// What is here decides who receives the secrets of the entry it is
    /// in: writes `x-destination: true`, so any change of it counts. See
    /// [`unredact`](super::unredact), which then asks for the secret again.
    ///
    /// Read back with
    /// [`FieldRef::destination`](super::read::FieldRef::destination).
    pub fn destination(mut self) -> FieldBuilder {
        put(&mut self.state, vocab::X_DESTINATION, Ok(Value::from(true)));
        self
    }

    /// [`destination`](FieldBuilder::destination) for a URL whose path,
    /// query and fragment may change: writes `x-destination: "origin"`.
    /// The field's `format` must be `uri`, or any change counts.
    ///
    /// On a host shared by several customers the path alone may name
    /// another one: use [`destination`](FieldBuilder::destination) there.
    pub fn destination_origin(mut self) -> FieldBuilder {
        let alloc = self.alloc;
        put(
            &mut self.state,
            vocab::X_DESTINATION,
            Text::new_in(alloc, vocab::DESTINATION_ORIGIN).map(Value::from),
        );
        self
    }

    /// Names the list element this field belongs to: writes
    /// `x-identity: true`, so [`unredact`](super::unredact) pairs the
    /// elements of the list by this value and not by what they hold.
    pub fn identity(mut self) -> FieldBuilder {
        put(&mut self.state, vocab::X_IDENTITY, Ok(Value::from(true)));
        self
    }

    /// The value names a secret kept elsewhere: writes
    /// `x-secret-name: true`. Nothing in it is hidden;
    /// [`destinations_changed`](super::destinations_changed) answers for it.
    pub fn secret_name(mut self) -> FieldBuilder {
        put(&mut self.state, vocab::X_SECRET_NAME, Ok(Value::from(true)));
        self
    }

    /// JSON Schema's `readOnly`: whoever serves the value owns it, and a
    /// person sees it without editing it. An annotation -- validation
    /// does not refuse a value for it.
    ///
    /// Read back with
    /// [`FieldRef::is_read_only`](super::read::FieldRef::is_read_only).
    pub fn read_only(mut self) -> FieldBuilder {
        put(&mut self.state, vocab::READ_ONLY, Ok(Value::from(true)));
        self
    }

    /// JSON Schema's `deprecated`: kept for old documents, not offered for
    /// new ones. An annotation.
    pub fn deprecated(mut self) -> FieldBuilder {
        put(&mut self.state, vocab::DEPRECATED, Ok(Value::from(true)));
        self
    }

    /// JSON Schema's `examples`: sample values of the field's own kind,
    /// which a renderer may offer. An annotation -- nothing is refused for
    /// not being one, and nothing checks that they are acceptable.
    pub fn examples<I, V>(mut self, examples: I) -> FieldBuilder
    where
        I: IntoIterator<Item = V>,
        V: Into<Value>,
    {
        let mut list = List::new_in(self.alloc);
        let alloc = self.alloc;
        let pushed = examples
            .into_iter()
            .try_for_each(|v| list.push_in(v.into(), alloc));
        put(
            &mut self.state,
            vocab::EXAMPLES,
            pushed.map(|()| list.into()),
        );
        self
    }

    /// Sets any key at all: one from [`vocab`], or an annotation nobody
    /// interprets. See [`SchemaBuilder::option`].
    pub fn option(mut self, key: &str, value: impl Into<Value>) -> FieldBuilder {
        put(&mut self.state, key, Ok(value.into()));
        self
    }
}

impl KindBuilder {
    fn typed(alloc: Alloc, ty: &str) -> KindBuilder {
        let mut state = Ok(Map::new_in(alloc).into());
        put(
            &mut state,
            vocab::TYPE,
            Text::new_in(alloc, ty).map(Value::from),
        );
        KindBuilder { alloc, state }
    }

    /// Writes a count, which JSON Schema requires to be a non-negative
    /// integer -- a `u64` cannot be anything else.
    fn count(mut self, key: &str, n: u64) -> KindBuilder {
        let alloc = self.alloc;
        put(
            &mut self.state,
            key,
            Number::new_in(alloc, &n.to_string()).map(Value::from),
        );
        self
    }

    /// Writes text through this kind's allocator.
    fn text(mut self, key: &str, text: &str) -> KindBuilder {
        let alloc = self.alloc;
        put(
            &mut self.state,
            key,
            Text::new_in(alloc, text).map(Value::from),
        );
        self
    }

    /// JSON Schema's `minLength`: at least `n` characters, counted in
    /// Unicode code points. For a string; carried and ignored on any other
    /// kind, as JSON Schema says a keyword for another type is.
    pub fn min_length(self, n: u64) -> KindBuilder {
        self.count(vocab::MIN_LENGTH, n)
    }

    /// JSON Schema's `maxLength`: at most `n` characters, counted as
    /// [`min_length`](KindBuilder::min_length) counts. For a string.
    pub fn max_length(self, n: u64) -> KindBuilder {
        self.count(vocab::MAX_LENGTH, n)
    }

    /// JSON Schema's `pattern`: a regular expression the string must
    /// match, **unanchored** -- write `^...$` to mean the whole string.
    ///
    /// Enforced by [`validate_text`](super::validate::validate_text) only
    /// with the `regex` feature; carried either way. See
    /// [`vocab::PATTERN`].
    pub fn pattern(self, pattern: &str) -> KindBuilder {
        self.text(vocab::PATTERN, pattern)
    }

    /// JSON Schema's `format`: what the string holds -- `email`, `uri`,
    /// `hostname`, `ipv4`, `date`. **An annotation, never checked**; a
    /// renderer picks an input from it. See [`vocab::FORMAT`].
    pub fn format(self, format: &str) -> KindBuilder {
        self.text(vocab::FORMAT, format)
    }

    /// JSON Schema's `multipleOf`: the number must be an exact multiple
    /// of `step`, which is also the step a slider moves by. For an integer
    /// or a real number; `step` must be greater than zero, and a reader
    /// ignores one that is not.
    pub fn multiple_of(mut self, step: f64) -> KindBuilder {
        let alloc = self.alloc;
        put(
            &mut self.state,
            vocab::MULTIPLE_OF,
            Number::float_in(alloc, step).map(Value::from),
        );
        self
    }

    /// JSON Schema's `minItems`: at least `n` elements. For a list.
    pub fn min_items(self, n: u64) -> KindBuilder {
        self.count(vocab::MIN_ITEMS, n)
    }

    /// JSON Schema's `maxItems`: at most `n` elements. For a list.
    pub fn max_items(self, n: u64) -> KindBuilder {
        self.count(vocab::MAX_ITEMS, n)
    }

    /// JSON Schema's `title`, on the kind itself: what an arm of a
    /// [`union`](KindBuilder::union) is called. A field's title belongs on
    /// its [`FieldBuilder`].
    pub fn title(self, title: &str) -> KindBuilder {
        self.text(vocab::TITLE, title)
    }

    /// JSON Schema's `description`, on the kind itself, as
    /// [`title`](KindBuilder::title) is.
    pub fn description(self, description: &str) -> KindBuilder {
        self.text(vocab::DESCRIPTION, description)
    }

    /// Any value at all: `{}`, the schema that constrains nothing.
    /// Built through the crate's own allocator. `any_in` names one,
    /// which is what a schema built into a host's arena needs.
    pub fn any() -> KindBuilder {
        KindBuilder::any_in(Alloc::rust())
    }

    /// The same, through an allocator you name.
    pub fn any_in(alloc: Alloc) -> KindBuilder {
        KindBuilder {
            alloc,
            state: Ok(Map::new_in(alloc).into()),
        }
    }

    /// True or false.
    /// Built through the crate's own allocator. `bool_in` names one,
    /// which is what a schema built into a host's arena needs.
    pub fn bool() -> KindBuilder {
        KindBuilder::bool_in(Alloc::rust())
    }

    /// The same, through an allocator you name.
    pub fn bool_in(alloc: Alloc) -> KindBuilder {
        KindBuilder::typed(alloc, vocab::TYPE_BOOLEAN)
    }

    /// Free text.
    /// Built through the crate's own allocator. `string_in` names one,
    /// which is what a schema built into a host's arena needs.
    pub fn string() -> KindBuilder {
        KindBuilder::string_in(Alloc::rust())
    }

    /// The same, through an allocator you name.
    pub fn string_in(alloc: Alloc) -> KindBuilder {
        KindBuilder::typed(alloc, vocab::TYPE_STRING)
    }

    /// A whole number, unbounded.
    /// Built through the crate's own allocator. `int_in` names one,
    /// which is what a schema built into a host's arena needs.
    pub fn int() -> KindBuilder {
        KindBuilder::int_in(Alloc::rust())
    }

    /// The same, through an allocator you name.
    pub fn int_in(alloc: Alloc) -> KindBuilder {
        KindBuilder::typed(alloc, vocab::TYPE_INTEGER)
    }

    /// A whole number between `min` and `max`, both inclusive.
    /// Built through the crate's own allocator. `int_range_in` names one,
    /// which is what a schema built into a host's arena needs.
    pub fn int_range(min: i64, max: i64) -> KindBuilder {
        KindBuilder::int_range_in(Alloc::rust(), min, max)
    }

    /// The same, through an allocator you name.
    pub fn int_range_in(alloc: Alloc, min: i64, max: i64) -> KindBuilder {
        let mut k = KindBuilder::typed(alloc, vocab::TYPE_INTEGER);
        put(
            &mut k.state,
            vocab::MINIMUM,
            Number::new_in(alloc, &min.to_string()).map(Value::from),
        );
        put(
            &mut k.state,
            vocab::MAXIMUM,
            Number::new_in(alloc, &max.to_string()).map(Value::from),
        );
        k
    }

    /// A whole number, bounded on either side or neither.
    ///
    /// The form a generated schema reaches for: a Rust integer width has
    /// bounds that fit an `i64` sometimes and not always, and a bound that
    /// does not fit must be left off rather than clamped -- a clamped
    /// bound enforces a limit nobody declared.
    /// Built through the crate's own allocator. `int_bounds_in` names one,
    /// which is what a schema built into a host's arena needs.
    pub fn int_bounds(min: Option<i64>, max: Option<i64>) -> KindBuilder {
        KindBuilder::int_bounds_in(Alloc::rust(), min, max)
    }

    /// The same, through an allocator you name.
    pub fn int_bounds_in(alloc: Alloc, min: Option<i64>, max: Option<i64>) -> KindBuilder {
        let mut k = KindBuilder::typed(alloc, vocab::TYPE_INTEGER);
        if let Some(min) = min {
            put(
                &mut k.state,
                vocab::MINIMUM,
                Number::new_in(alloc, &min.to_string()).map(Value::from),
            );
        }
        if let Some(max) = max {
            put(
                &mut k.state,
                vocab::MAXIMUM,
                Number::new_in(alloc, &max.to_string()).map(Value::from),
            );
        }
        k
    }

    /// A real number, unbounded.
    /// Built through the crate's own allocator. `float_in` names one,
    /// which is what a schema built into a host's arena needs.
    pub fn float() -> KindBuilder {
        KindBuilder::float_in(Alloc::rust())
    }

    /// The same, through an allocator you name.
    pub fn float_in(alloc: Alloc) -> KindBuilder {
        KindBuilder::typed(alloc, vocab::TYPE_NUMBER)
    }

    /// A real number, bounded on either side or neither.
    /// Built through the crate's own allocator. `float_bounds_in` names one,
    /// which is what a schema built into a host's arena needs.
    pub fn float_bounds(min: Option<f64>, max: Option<f64>) -> KindBuilder {
        KindBuilder::float_bounds_in(Alloc::rust(), min, max)
    }

    /// The same, through an allocator you name.
    pub fn float_bounds_in(alloc: Alloc, min: Option<f64>, max: Option<f64>) -> KindBuilder {
        let mut k = KindBuilder::typed(alloc, vocab::TYPE_NUMBER);
        if let Some(min) = min {
            put(
                &mut k.state,
                vocab::MINIMUM,
                Number::float_in(alloc, min).map(Value::from),
            );
        }
        if let Some(max) = max {
            put(
                &mut k.state,
                vocab::MAXIMUM,
                Number::float_in(alloc, max).map(Value::from),
            );
        }
        k
    }

    /// Opaque bytes.
    ///
    /// `type: "bytes"`, which is **ours** and not one of JSON Schema's
    /// seven. See [`vocab::TYPE_BYTES`] for what that costs.
    /// Built through the crate's own allocator. `bytes_in` names one,
    /// which is what a schema built into a host's arena needs.
    pub fn bytes() -> KindBuilder {
        KindBuilder::bytes_in(Alloc::rust())
    }

    /// The same, through an allocator you name.
    pub fn bytes_in(alloc: Alloc) -> KindBuilder {
        KindBuilder::typed(alloc, vocab::TYPE_BYTES)
    }

    /// A sequence, every element of `items`.
    /// Built through the crate's own allocator. `list_in` names one,
    /// which is what a schema built into a host's arena needs.
    pub fn list(items: KindBuilder) -> KindBuilder {
        KindBuilder::list_in(Alloc::rust(), items)
    }

    /// The same, through an allocator you name.
    pub fn list_in(alloc: Alloc, items: KindBuilder) -> KindBuilder {
        let mut k = KindBuilder::typed(alloc, vocab::TYPE_ARRAY);
        put(&mut k.state, vocab::ITEMS, items.state);
        k
    }

    /// A nested object with its own fields.
    ///
    /// An object with no fields is ordinary and complete -- an object
    /// nothing further is declared about -- exactly as an arm with no
    /// fields is.
    /// Built through the crate's own allocator. `map_in` names one,
    /// which is what a schema built into a host's arena needs.
    pub fn map(fields: Vec<FieldBuilder>) -> KindBuilder {
        KindBuilder::map_in(Alloc::rust(), fields)
    }

    /// The same, through an allocator you name.
    pub fn map_in(alloc: Alloc, fields: Vec<FieldBuilder>) -> KindBuilder {
        let mut k = KindBuilder::typed(alloc, vocab::TYPE_OBJECT);
        seal(&mut k.state, alloc, None, fields);
        k
    }

    /// An object whose **keys are data**: any number of them, every value
    /// of one kind.
    ///
    /// [`map`](KindBuilder::map) declares the keys; this one declares that
    /// nobody does — an environment, a set of named agents, labels on a
    /// record. The difference reaches the document as
    /// [`ADDITIONAL_PROPERTIES`](vocab::ADDITIONAL_PROPERTIES): a sealed
    /// object writes `false` there, and this writes the schema every value
    /// must match, which is what JSON Schema means by the keyword. A
    /// general validator accepts exactly what [`validate`](super::validate)
    /// accepts, with no keyword of ours involved.
    ///
    /// `map_of`, not `dict` or `record`: the container this describes is a
    /// [`Map`], and one thing has one name.
    ///
    /// Built through the crate's own allocator. `map_of_in` names one,
    /// which is what a schema built into a host's arena needs.
    pub fn map_of(values: KindBuilder) -> KindBuilder {
        KindBuilder::map_of_in(Alloc::rust(), values)
    }

    /// The same, through an allocator you name.
    pub fn map_of_in(alloc: Alloc, values: KindBuilder) -> KindBuilder {
        let mut k = KindBuilder::typed(alloc, vocab::TYPE_OBJECT);
        put(&mut k.state, vocab::ADDITIONAL_PROPERTIES, values.state);
        k
    }

    /// JSON Schema's `propertyNames`: every key of the object satisfies
    /// `names`, read as text. For a [`map_of`](KindBuilder::map_of) whose
    /// keys are written from another type -- an integer, an address.
    pub fn property_names(mut self, names: KindBuilder) -> KindBuilder {
        put(&mut self.state, vocab::PROPERTY_NAMES, names.state);
        self
    }

    /// JSON Schema's `uniqueItems: true`: no two elements are equal. For a
    /// list that is a set.
    pub fn unique_items(mut self) -> KindBuilder {
        put(&mut self.state, vocab::UNIQUE_ITEMS, Ok(Value::from(true)));
        self
    }

    /// Nothing: the only value is null, what `()` describes.
    /// Built through the crate's own allocator. `null_in` names one,
    /// which is what a schema built into a host's arena needs.
    pub fn null() -> KindBuilder {
        KindBuilder::null_in(Alloc::rust())
    }

    /// The same, through an allocator you name.
    pub fn null_in(alloc: Alloc) -> KindBuilder {
        KindBuilder::typed(alloc, vocab::TYPE_NULL)
    }

    /// A fixed-length array whose element at each position has its own
    /// kind: `prefixItems` in order, `items: false`, and `minItems` and
    /// `maxItems` both the number of positions.
    /// Built through the crate's own allocator. `tuple_in` names one,
    /// which is what a schema built into a host's arena needs.
    pub fn tuple(positions: Vec<KindBuilder>) -> KindBuilder {
        KindBuilder::tuple_in(Alloc::rust(), positions)
    }

    /// The same, through an allocator you name.
    pub fn tuple_in(alloc: Alloc, positions: Vec<KindBuilder>) -> KindBuilder {
        let n = positions.len() as u64;
        let mut k = KindBuilder::typed(alloc, vocab::TYPE_ARRAY);
        put(
            &mut k.state,
            vocab::PREFIX_ITEMS,
            Ok(List::new_in(alloc).into()),
        );
        for position in positions {
            push(&mut k.state, vocab::PREFIX_ITEMS, position.state);
        }
        put(&mut k.state, vocab::ITEMS, Ok(Value::from(false)));
        k.min_items(n).max_items(n)
    }

    /// Exactly one of a fixed set of alternatives.
    ///
    /// A `string` with an `enum`, and the labels in a **map** keyed by the
    /// value — never a second list, which would let the two drift in length
    /// or order and show a person one alternative while storing another.
    /// Built through the crate's own allocator. `enumeration_in` names one,
    /// which is what a schema built into a host's arena needs.
    pub fn enumeration(choices: &[(&str, &str)]) -> KindBuilder {
        KindBuilder::enumeration_in(Alloc::rust(), choices)
    }

    /// The same, through an allocator you name.
    pub fn enumeration_in(alloc: Alloc, choices: &[(&str, &str)]) -> KindBuilder {
        KindBuilder::names_in(alloc, vocab::ENUM, choices)
    }

    /// One of a set of known names, **or any other text**.
    ///
    /// For a vocabulary that grows on the other side of a boundary -- a
    /// codec, a media type -- where a name this build has never met is
    /// still accepted and passed on. A plain `string` carrying the known
    /// names as `examples`, labelled as an enumeration's are: a validator
    /// accepts any text, and a renderer offers the names
    /// ([`FieldRef::suggestions`](super::read::FieldRef::suggestions)).
    /// Built through the crate's own allocator. `open_enumeration_in`
    /// names one, which is what a schema built into a host's arena needs.
    pub fn open_enumeration(choices: &[(&str, &str)]) -> KindBuilder {
        KindBuilder::open_enumeration_in(Alloc::rust(), choices)
    }

    /// The same, through an allocator you name.
    pub fn open_enumeration_in(alloc: Alloc, choices: &[(&str, &str)]) -> KindBuilder {
        KindBuilder::names_in(alloc, vocab::EXAMPLES, choices)
    }

    /// A `string` with its names under `key` and their labels keyed by name.
    fn names_in(alloc: Alloc, key: &str, choices: &[(&str, &str)]) -> KindBuilder {
        let mut k = KindBuilder::typed(alloc, vocab::TYPE_STRING);
        let mut values = Ok(List::new_in(alloc).into());
        let mut labels = Ok(Map::new_in(alloc).into());
        let mut any_label = false;
        for (value, label) in choices {
            push_name(&mut values, alloc, value);
            // A label that says nothing the value does not is left off: a
            // reader shows the value when there is no label, so writing it
            // would only put `"off": ""` or `"off": "off"` in the document.
            if !label.is_empty() && label != value {
                put(
                    &mut labels,
                    value,
                    Text::new_in(alloc, label).map(Value::from),
                );
                any_label = true;
            }
        }
        put(&mut k.state, key, values);
        if any_label {
            put(&mut k.state, vocab::X_ENUM_LABELS, labels);
        }
        k
    }

    /// Any one of several kinds. Untagged.
    ///
    /// `anyOf`: the question is whether the value is acceptable at all, and
    /// which arm took it is explicitly not the point.
    /// Built through the crate's own allocator. `union_in` names one,
    /// which is what a schema built into a host's arena needs.
    pub fn union(arms: Vec<KindBuilder>) -> KindBuilder {
        KindBuilder::union_in(Alloc::rust(), arms)
    }

    /// The same, through an allocator you name.
    pub fn union_in(alloc: Alloc, arms: Vec<KindBuilder>) -> KindBuilder {
        // No `type` of its own: `anyOf` alone is what a union is, and a
        // union of an integer and a string has no single type to name.
        let mut k = KindBuilder {
            alloc,
            state: Ok(Map::new_in(alloc).into()),
        };
        put(&mut k.state, vocab::ANY_OF, Ok(List::new_in(alloc).into()));
        for arm in arms {
            push(&mut k.state, vocab::ANY_OF, arm.state);
        }
        k
    }

    /// One of several alternatives, each with its own fields. Tagged: the
    /// discriminant is stored under `tag`.
    ///
    /// An object with `oneOf` arms, each of which pins the discriminant
    /// with a `const` and requires it. The tag itself travels under
    /// [`vocab::X_VARIANT_TAG`], because JSON Schema has no discriminator keyword
    /// and inferring one stops working the moment two properties are
    /// `const`.
    /// Built through the crate's own allocator. `variant_in` names one,
    /// which is what a schema built into a host's arena needs.
    pub fn variant(tag: &str, arms: Vec<ArmBuilder>) -> KindBuilder {
        KindBuilder::variant_in(Alloc::rust(), tag, arms)
    }

    /// The same, through an allocator you name.
    pub fn variant_in(alloc: Alloc, tag: &str, arms: Vec<ArmBuilder>) -> KindBuilder {
        let mut k = KindBuilder::typed(alloc, vocab::TYPE_OBJECT);
        put(
            &mut k.state,
            vocab::X_VARIANT_TAG,
            Text::new_in(alloc, tag).map(Value::from),
        );
        // Written even when empty, so a variant that declares no arms is a
        // variant with no arms rather than a kind that forgot to say.
        put(&mut k.state, vocab::ONE_OF, Ok(List::new_in(alloc).into()));
        // Two arms stored as one discriminant cannot be told apart: a
        // reader selects the first, and the second is unreachable.
        let repeated = arms
            .iter()
            .enumerate()
            .any(|(i, arm)| arms[..i].iter().any(|earlier| earlier.value == arm.value));
        if repeated && k.state.is_ok() {
            k.state = Err(ValueError::DuplicateKey);
        }
        for arm in arms {
            let mut state = arm.state;
            seal(
                &mut state,
                arm.alloc,
                Some((tag, arm.discriminant)),
                arm.fields,
            );
            if let Some(values) = arm.open {
                put(&mut state, vocab::ADDITIONAL_PROPERTIES, values);
            }
            push(&mut k.state, vocab::ONE_OF, state);
        }
        k
    }

    /// The kind, or the first error that stopped it.
    pub fn finish(self) -> Result<Value, ValueError> {
        self.state
    }

    /// `additionalProperties` of an object kind that leaves its keys open,
    /// copied; `None` for a closed one.
    pub(crate) fn open_values(&self) -> Option<Result<Value, ValueError>> {
        let kind = self.state.as_ref().ok()?;
        let values = TryAsRef::<Map>::try_as_ref(kind)?.get(vocab::ADDITIONAL_PROPERTIES)?;
        (bool::try_from(values) != Ok(false)).then(|| values.clone_in(self.alloc))
    }

    /// The fields an object kind declares, each with its requiredness, to
    /// be declared again on another object: what a flattened member or a
    /// tagged enum's newtype arm contributes. A kind that is not an object
    /// declaring `properties` comes back as one field holding
    /// [`ValueError::WrongKind`], which the owner's `finish` reports.
    pub(crate) fn into_fields(self) -> Vec<FieldBuilder> {
        let alloc = self.alloc;
        let refused = |e: ValueError| {
            alloc::vec![FieldBuilder {
                alloc,
                state: Err(e),
                key: String::new(),
                required: false,
            }]
        };
        let kind = match self.state {
            Ok(kind) => kind,
            Err(e) => return refused(e),
        };
        let Some(properties) = TryAsRef::<Map>::try_as_ref(&kind)
            .and_then(|m| m.get(vocab::PROPERTIES))
            .and_then(TryAsRef::<Map>::try_as_ref)
        else {
            return refused(ValueError::WrongKind);
        };
        let required: Vec<&str> = TryAsRef::<Map>::try_as_ref(&kind)
            .and_then(|m| m.get(vocab::REQUIRED))
            .and_then(TryAsRef::<List>::try_as_ref)
            .map(|l| l.iter().filter_map(TryAsRef::<str>::try_as_ref).collect())
            .unwrap_or_default();
        properties
            .iter()
            .map(|entry| FieldBuilder {
                alloc,
                state: entry.value().clone_in(alloc),
                key: entry.key().to_string(),
                required: required.contains(&entry.key()),
            })
            .collect()
    }

    /// The names of the fields an object kind declares; none for a kind
    /// that is not one.
    pub(crate) fn into_keys(self) -> Vec<String> {
        self.into_fields()
            .into_iter()
            .map(|field| field.key)
            .collect()
    }

    /// Sets `key` to `value`, keeping the first error.
    pub(crate) fn keyword(mut self, key: &str, value: Result<Value, ValueError>) -> KindBuilder {
        put(&mut self.state, key, value);
        self
    }

    /// Sets `key` to the number written as `text`, exactly: a bound past
    /// what an `i64` or an `f64` holds is written as its own digits.
    pub(crate) fn number(mut self, key: &str, text: &str) -> KindBuilder {
        let alloc = self.alloc;
        put(
            &mut self.state,
            key,
            Number::new_in(alloc, text).map(Value::from),
        );
        self
    }

    /// Sets any key at all on this kind: one from [`vocab`], or an
    /// annotation nobody interprets (`x-` prefixed, by convention). See
    /// [`SchemaBuilder::option`]; [`Extras`] is the form that takes a
    /// value built through this builder's allocator.
    pub fn option(self, key: &str, value: impl Into<Value>) -> KindBuilder {
        self.keyword(key, Ok(value.into()))
    }

    /// The same kind marked `writeOnly: true` alone: for a list's items,
    /// a map's values, or a type that is never handed back. See
    /// [`FieldBuilder::write_only`].
    pub fn write_only(self) -> KindBuilder {
        self.keyword(vocab::WRITE_ONLY, Ok(Value::from(true)))
    }

    /// The same kind marked as a secret: `writeOnly: true` and `x-sensitive: true`, the two
    /// marks [`FieldBuilder::sensitive`] writes on a field, for a kind that is not a field's
    /// own -- a list's items, a map's values, a type that is a secret by itself.
    pub fn sensitive(self) -> KindBuilder {
        self.keyword(vocab::WRITE_ONLY, Ok(Value::from(true)))
            .keyword(vocab::X_SENSITIVE, Ok(Value::from(true)))
    }

    /// The same kind, accepting null as well: what an `Option` describes.
    ///
    /// A kind whose `type` alone says what it accepts gains `"null"` in a
    /// `type` list, so a keyword chained on afterwards (`maxLength`) still
    /// sits beside the type it constrains. Any other -- an enumeration, a
    /// union, a variant, whose members or arms would refuse null -- is
    /// wrapped as `anyOf: [kind, {"type": "null"}]`.
    pub fn nullable(self) -> KindBuilder {
        let alloc = self.alloc;
        let Ok(mut kind) = self.state else {
            return self;
        };
        if let Some(map) = TryAsMut::<Map>::try_as_mut(&mut kind) {
            // `{}` accepts null already.
            if map.is_empty() {
                return KindBuilder {
                    alloc,
                    state: Ok(kind),
                };
            }
            let constrained = [
                vocab::ENUM,
                vocab::CONST,
                vocab::ANY_OF,
                vocab::ONE_OF,
                vocab::ALL_OF,
                vocab::X_VARIANT_TAG,
            ]
            .iter()
            .any(|key| map.get(key).is_some());
            let named = map
                .get(vocab::TYPE)
                .and_then(TryAsRef::<str>::try_as_ref)
                .map(str::to_string);
            if let (false, Some(name)) = (constrained, named) {
                if name == vocab::TYPE_NULL {
                    return KindBuilder {
                        alloc,
                        state: Ok(kind),
                    };
                }
                let mut types = Ok(List::new_in(alloc).into());
                push_name(&mut types, alloc, &name);
                push_name(&mut types, alloc, vocab::TYPE_NULL);
                let mut state = Ok(kind);
                put(&mut state, vocab::TYPE, types);
                return KindBuilder { alloc, state };
            }
        }
        let mut null_arm = Ok(Map::new_in(alloc).into());
        put(
            &mut null_arm,
            vocab::TYPE,
            Text::new_in(alloc, vocab::TYPE_NULL).map(Value::from),
        );
        let mut state = Ok(Map::new_in(alloc).into());
        put(&mut state, vocab::ANY_OF, Ok(List::new_in(alloc).into()));
        push(&mut state, vocab::ANY_OF, Ok(kind));
        push(&mut state, vocab::ANY_OF, null_arm);
        KindBuilder { alloc, state }
    }
}

impl ArmBuilder {
    /// An arm storing `value` when selected.
    ///
    /// **An arm with no fields is complete.** It is the common case, so a
    /// design making it exceptional would make the exception the thing
    /// everyone must remember.
    /// One arm, through the crate's own allocator.
    pub fn new(value: &str, title: &str) -> ArmBuilder {
        ArmBuilder::new_in(Alloc::rust(), value, title)
    }

    /// The same, through an allocator you name.
    pub fn new_in(alloc: Alloc, value: &str, title: &str) -> ArmBuilder {
        let mut state = Ok(Map::new_in(alloc).into());
        // Left off when it says nothing the value does not, for the reason
        // `enumeration_in` gives: a reader shows the value when there is no
        // title.
        if !title.is_empty() && title != value {
            put(
                &mut state,
                vocab::TITLE,
                Text::new_in(alloc, title).map(Value::from),
            );
        }
        // Held rather than written: an arm does not know which key its
        // discriminant is stored under, because that is the variant's
        // declaration.
        let mut discriminant = Ok(Map::new_in(alloc).into());
        put(
            &mut discriminant,
            vocab::CONST,
            Text::new_in(alloc, value).map(Value::from),
        );
        ArmBuilder {
            alloc,
            state,
            discriminant,
            value: value.to_string(),
            fields: Vec::new(),
            open: None,
        }
    }

    /// Allows keys the arm does not declare, their values as `values`
    /// says: what a newtype variant over an open struct describes.
    pub(crate) fn open(mut self, values: Option<Result<Value, ValueError>>) -> ArmBuilder {
        self.open = self.open.or(values);
        self
    }

    /// A field this arm adds when selected.
    pub fn field(mut self, field: FieldBuilder) -> ArmBuilder {
        self.fields.push(field);
        self
    }

    /// JSON Schema's `title`: what this arm is called.
    ///
    /// The same key [`new`](ArmBuilder::new) writes from its second
    /// argument, for an arm that wants to set it later or to overwrite it.
    pub fn title(mut self, title: &str) -> ArmBuilder {
        let alloc = self.alloc;
        put(
            &mut self.state,
            vocab::TITLE,
            Text::new_in(alloc, title).map(Value::from),
        );
        self
    }

    /// JSON Schema's `description`: the longer prose under the title.
    pub fn description(mut self, description: &str) -> ArmBuilder {
        let alloc = self.alloc;
        put(
            &mut self.state,
            vocab::DESCRIPTION,
            Text::new_in(alloc, description).map(Value::from),
        );
        self
    }
}
