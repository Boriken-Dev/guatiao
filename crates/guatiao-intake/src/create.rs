// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The form a schema implies, and a written one laid over it.
//!
//! **An object is a form.** A renderer handed a schema and no form
//! should not have to invent the grouping itself — the schema already
//! says which section each field belongs to, and a form made of exactly
//! that is one every renderer agrees on.
//!
//! # What a created form says, and what it does not
//!
//! It says **one section per distinct `x-section` the fields name**, in
//! first-appearance order, and **ids only**. What a section is *called*
//! is a form's business and a schema has no opinion, so a created form
//! declares the id and leaves the title empty; a renderer shows the id,
//! or a person writes a form that titles it.
//!
//! It also carries, for each member that has members of its own, **that
//! member's created form** under its `form` hint — but only when there
//! is something in it. A nested object whose fields name no section
//! contributes nothing, and a form full of empty forms is noise.
//!
//! It says nothing about widgets or placeholders but what the schema has
//! said of a text field: one it marks sensitive (`x-sensitive`, or
//! `writeOnly`) is given the
//! [`password`](crate::vocab::widget::PASSWORD) widget, because a renderer
//! that shows it as typed would be showing a secret, and one whose
//! `format` is a name in [`format`](crate::vocab::format) the widget of
//! that name. Anything else would be this crate guessing.
//!
//! # A written form lies over the implied one
//!
//! [`provider_form`] and [`form_for`] answer a written form over the one
//! the schema implies, so it names only what it adds or changes:
//!
//! - a field's hints are the implied ones, with each hint the written form
//!   gives in its place, hint by hint;
//! - a field's sub-form (`form`) is laid over the implied sub-form by this
//!   same rule;
//! - the sections are the written ones, or the implied ones where the
//!   written form has no `sections`;
//! - what is written is kept as written, a hint or a member of the form the
//!   vocabulary does not know included.
//!
//! Nothing written is dropped or refused: what is wrong in it, such as a
//! field the schema does not have, is [`check`](crate::check)'s to report.
//!
//! # Empty is complete
//!
//! For a schema whose fields name no section at all, the created form is
//! `{}` — valid, and exactly as informative as the schema was. That is
//! the answer, not a failure.

#![forbid(unsafe_code)]

use guatiao::schema::read::{FieldRef, Kind, SchemaRef};
use guatiao::value::alloc::Alloc;
use guatiao::value::convert::{TryAsMut, TryAsRef};
use guatiao::value::error::{MAX_DEPTH, ValueError};
use guatiao::value::types::{Map, Value};

use crate::build::{Form, Hints, Section};
use crate::flat::{into, name_of};
use crate::judge::member_schema;
use crate::path::Segment;
use crate::read::FormRef;
use crate::vocab;

/// The form a schema implies.
///
/// ```
/// use guatiao::schema::read::SchemaRef;
/// use guatiao::schema::{FieldBuilder, KindBuilder, SchemaBuilder};
/// use guatiao::value::alloc::Alloc;
/// use guatiao_intake::{FormBuilder, FormRef, check, for_schema};
///
/// let schema = SchemaBuilder::new()
///     .field(FieldBuilder::new("host", KindBuilder::string()).section("net"))
///     .field(FieldBuilder::new("port", KindBuilder::int()).section("net"))
///     .field(FieldBuilder::new("name", KindBuilder::string()))
///     .finish()?;
///
/// let s = SchemaRef::new(&schema).expect("a schema is a map");
/// let form = for_schema(s, Alloc::rust())?;
/// let f = FormRef::new(&form).expect("what it made is a form");
///
/// // One section, because the fields name one; `name` names none and
/// // joins the default group.
/// let ids: Vec<&str> = f.sections().map(|s| s.id()).collect();
/// assert_eq!(ids, ["net"]);
/// check(s, f).expect("what a schema implies fits that schema");
/// # Ok::<(), guatiao::ValueError>(())
/// ```
pub fn for_schema(schema: SchemaRef<'_>, alloc: Alloc) -> Result<Value, ValueError> {
    build(schema, alloc, 0)
}

/// The form a **field** implies, from the members it has.
///
/// `None` when the field has none — a text is shown by a control, not by
/// a form, and there is nothing to make one out of. An object, a list of
/// objects and a map of them each answer with the form of their member.
pub fn for_field(field: FieldRef<'_>, alloc: Alloc) -> Option<Result<Value, ValueError>> {
    let members = SchemaRef::new(member_schema(field)?)?;
    Some(build(members, alloc, 0))
}

/// The form to show the field at `path` with: **the one assigned, laid
/// over the one its schema implies**
/// (see [the rule](self#a-written-form-lies-over-the-implied-one)).
///
/// This is the question a renderer actually asks. A form may assign a
/// sub-form to a field ([`Hints::form`](crate::Hints::form)). Where nobody
/// did, the schema still says enough to group the member's fields, so the
/// answer is [`for_field`] rather than nothing. A form assigned where the
/// schema has no members is answered as written.
///
/// A form is found however deep it is assigned: that of `list[0].listen` is
/// the one the form of `list` assigns to `listen`. An entry of a list or of
/// a map has its owner's form.
///
/// `None` when the path names no field, or names one with no members, and
/// no form is assigned to it.
///
/// **What comes back is owned**, in `alloc`, whichever way it was
/// reached: it borrows from neither the form nor the schema.
pub fn form_for(
    form: FormRef<'_>,
    schema: SchemaRef<'_>,
    path: &str,
    alloc: Alloc,
) -> Option<Result<Value, ValueError>> {
    let implied = crate::flat::resolve(schema, path).and_then(|field| for_field(field, alloc));
    match (assigned_to(form, schema, path), implied) {
        (None, implied) => implied,
        (Some(assigned), None) => Some(assigned.as_value().clone_in(alloc)),
        (Some(assigned), Some(implied)) => {
            Some(implied.and_then(|implied| lay_over(assigned.as_value(), &implied, alloc)))
        }
    }
}

/// The form assigned to the field at `path`, by `form` itself or by the form
/// of a field above it. The outermost one that names it wins.
fn assigned_to<'a>(form: FormRef<'a>, schema: SchemaRef<'_>, path: &str) -> Option<FormRef<'a>> {
    if let Some(direct) = form.hints(path).form() {
        return Some(direct);
    }
    let mut segments = crate::path::spelled(path, false)?.into_iter();
    let first = name_of(&segments.next()?.0).into_owned();
    let mut at = schema.find(&first)?;
    // Each form that can name the field, with the key it does so by.
    let mut naming = Vec::from([(form, first)]);
    for (segment, _) in segments {
        let entry = match at.kind() {
            Kind::List { .. } | Kind::Tuple(_) | Kind::MapOf(_) => true,
            Kind::Union(_) => matches!(segment, Segment::Index(_)),
            _ => false,
        };
        at = into(at, &segment)?;
        if entry {
            continue;
        }
        let name = name_of(&segment);
        let inner: Vec<_> = naming
            .iter()
            .filter_map(|(form, key)| Some((form.hints(key).form()?, name.to_string())))
            .collect();
        for (_, key) in &mut naming {
            *key = format!("{key}.{name}");
        }
        naming.extend(inner);
    }
    naming
        .into_iter()
        .find_map(|(form, key)| form.hints(&key).form())
}

/// The form a provider's settings are shown with: **the one it declares**
/// in its `meta` under [`PROVIDER_FORM_KEY`](crate::PROVIDER_FORM_KEY),
/// **laid over the one its configuration schema implies** ([`for_schema`];
/// see [the rule](self#a-written-form-lies-over-the-implied-one)). The
/// question a settings screen asks of every provider a registry lists,
/// before any is built.
///
/// `schema` and `meta` are what the registry answers for the provider
/// (`Provider::config_schema` and `Provider::meta`), either one absent:
/// with no schema the declared form is answered alone, with no declared
/// form the implied one. **What is malformed is skipped, as a host reading
/// it by hand skips it** (`meta.get(PROVIDER_FORM_KEY).and_then(FormRef::new)`):
/// a value under the key that is not a map is no form, and a schema that is
/// not a map implies none. `Ok(None)` when that leaves nothing to show: no
/// configuration and no form. A declared form is not checked against the
/// schema here; [`check`](crate::check) does that.
///
/// **What comes back is owned**, in `alloc`, whichever way it was
/// reached.
///
/// # Errors
///
/// An allocator's refusal, or a schema nested past the depth bound.
pub fn provider_form(
    schema: Option<&Value>,
    meta: Option<&Map>,
    alloc: Alloc,
) -> Result<Option<Value>, ValueError> {
    let declared = meta
        .and_then(|m| m.get(crate::PROVIDER_FORM_KEY))
        .and_then(FormRef::new);
    let implied = schema
        .and_then(SchemaRef::new)
        .map(|schema| for_schema(schema, alloc))
        .transpose()?;
    match (declared, implied) {
        (Some(form), Some(implied)) => lay_over(form.as_value(), &implied, alloc).map(Some),
        (Some(form), None) => form.as_value().clone_in(alloc).map(Some),
        (None, implied) => Ok(implied),
    }
}

/// `written` over `implied`, by the module's rule. `implied` is a form
/// [`build`] made, which bounds how deep this recurses.
///
/// A `fields` written in the wrong shape stays as written, with nothing
/// added to it. Laying the result over `implied` again
/// changes nothing.
fn lay_over(written: &Value, implied: &Value, alloc: Alloc) -> Result<Value, ValueError> {
    let mut out = written.clone_in(alloc)?;
    let (Some(form), Some(implied)) = (
        TryAsMut::<Map>::try_as_mut(&mut out),
        TryAsRef::<Map>::try_as_ref(implied),
    ) else {
        return Ok(out);
    };

    if let Some(sections) = implied.get(vocab::SECTIONS)
        && !form.contains_key(vocab::SECTIONS)
    {
        form.set_in(vocab::SECTIONS, sections.clone_in(alloc)?, alloc)?;
    }

    if let Some(theirs) = implied
        .get(vocab::FIELDS)
        .and_then(TryAsRef::<Map>::try_as_ref)
    {
        if !form.contains_key(vocab::FIELDS) {
            form.set_in(vocab::FIELDS, Map::new_in(alloc), alloc)?;
        }
        if let Some(fields) = form
            .get_mut(vocab::FIELDS)
            .and_then(TryAsMut::<Map>::try_as_mut)
        {
            for entry in theirs.entries() {
                match fields.get_mut(entry.key()) {
                    Some(hints) => lay_hints(hints, entry.value(), alloc)?,
                    None => fields.set_in(entry.key(), entry.value().clone_in(alloc)?, alloc)?,
                }
            }
        }
    }
    Ok(out)
}

/// One field's hints: each implied hint the written ones do not give, and
/// the implied sub-form under the written one.
fn lay_hints(written: &mut Value, implied: &Value, alloc: Alloc) -> Result<(), ValueError> {
    let (Some(hints), Some(implied)) = (
        TryAsMut::<Map>::try_as_mut(written),
        TryAsRef::<Map>::try_as_ref(implied),
    ) else {
        return Ok(());
    };
    for entry in implied.entries() {
        match hints.get_mut(entry.key()) {
            Some(form) if entry.key() == vocab::FORM => {
                *form = lay_over(form, entry.value(), alloc)?;
            }
            Some(_) => {}
            None => hints.set_in(entry.key(), entry.value().clone_in(alloc)?, alloc)?,
        }
    }
    Ok(())
}

/// One level, bounded: a schema whose members nest each other past the
/// bound is refused rather than followed.
fn build(schema: SchemaRef<'_>, alloc: Alloc, depth: u32) -> Result<Value, ValueError> {
    if depth >= MAX_DEPTH {
        return Err(ValueError::TooDeep);
    }
    let mut form = Form::new_in(alloc);

    // The sections, in the order the fields first name them. Ids only:
    // see the module note.
    let mut seen: Vec<&str> = Vec::new();
    for field in schema.fields() {
        let id = crate::FormField::section(&field);
        if !id.is_empty() && !seen.contains(&id) {
            seen.push(id);
            form = form.section(Section::new_in(alloc, id));
        }
    }

    // Then each text the schema says how to ask for, and each member that
    // has a form of its own worth carrying.
    for field in schema.fields() {
        if let Some(widget) = text_widget(&field) {
            form = form.field(field.key(), Hints::new_in(alloc).widget(widget));
            continue;
        }
        let Some(members) = member_schema(field).and_then(SchemaRef::new) else {
            continue;
        };
        let nested = build(members, alloc, depth + 1)?;
        if says_nothing(&nested) {
            continue;
        }
        form = form.field(field.key(), Hints::new_in(alloc).form_value(Ok(nested)));
    }

    form.finish()
}

/// The widget the schema of a text field asks for, by its `format` or by
/// its mark as a secret. A secret that is a path stays masked.
fn text_widget(field: &FieldRef<'_>) -> Option<&'static str> {
    use crate::vocab::{format, widget};
    let Kind::Str { .. } = field.kind() else {
        return None;
    };
    match field.format() {
        Some(format::NEW_PASSWORD) => Some(widget::NEW_PASSWORD),
        _ if field.is_secret() => Some(widget::PASSWORD),
        Some(format::FILE_PATH) => Some(widget::FILE),
        Some(format::NEW_FILE_PATH) => Some(widget::NEW_FILE),
        Some(format::FOLDER_PATH) => Some(widget::FOLDER),
        _ => None,
    }
}

/// Whether a form would tell a renderer anything it did not know.
fn says_nothing(form: &Value) -> bool {
    FormRef::new(form).is_none_or(|f| f.sections().next().is_none() && f.fields().next().is_none())
}
