// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A kind as data: the description `#[guatiao::kind]` writes
//! (`<Trait>Vtable::description()`) and a kind crate commits as
//! `<crate>.kinds.json`, read from a [`Value`] and written back as one.
//!
//! The format is stated in `docs/encodings.md`, "A kind, described". A
//! description is read from a value; the JSON text a provider carries in
//! its descriptor is read by a small reader of this module's own, so the
//! crate takes no format dependency.

#![forbid(unsafe_code)]

mod floor_hash;
use crate::json;

use crate::value::alloc::Alloc;
use crate::value::convert::{FromValue, ToValue, TryAsRef};
use crate::value::error::ValueError;
use crate::value::types::{List, Map, Value};

/// A scalar argument or answer, under its Rust name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Scalar {
    /// `bool`
    Bool,
    /// `i8`
    I8,
    /// `i16`
    I16,
    /// `i32`
    I32,
    /// `i64`
    I64,
    /// `i128`
    I128,
    /// `isize`
    Isize,
    /// `u8`
    U8,
    /// `u16`
    U16,
    /// `u32`
    U32,
    /// `u64`
    U64,
    /// `u128`
    U128,
    /// `usize`
    Usize,
    /// `f32`
    F32,
    /// `f64`
    F64,
}

impl Scalar {
    /// The scalar a description names, or `None`.
    pub fn from_name(name: &str) -> Option<Scalar> {
        Some(match name {
            "bool" => Scalar::Bool,
            "i8" => Scalar::I8,
            "i16" => Scalar::I16,
            "i32" => Scalar::I32,
            "i64" => Scalar::I64,
            "i128" => Scalar::I128,
            "isize" => Scalar::Isize,
            "u8" => Scalar::U8,
            "u16" => Scalar::U16,
            "u32" => Scalar::U32,
            "u64" => Scalar::U64,
            "u128" => Scalar::U128,
            "usize" => Scalar::Usize,
            "f32" => Scalar::F32,
            "f64" => Scalar::F64,
            _ => return None,
        })
    }

    /// Its name in a description.
    pub fn name(self) -> &'static str {
        match self {
            Scalar::Bool => "bool",
            Scalar::I8 => "i8",
            Scalar::I16 => "i16",
            Scalar::I32 => "i32",
            Scalar::I64 => "i64",
            Scalar::I128 => "i128",
            Scalar::Isize => "isize",
            Scalar::U8 => "u8",
            Scalar::U16 => "u16",
            Scalar::U32 => "u32",
            Scalar::U64 => "u64",
            Scalar::U128 => "u128",
            Scalar::Usize => "usize",
            Scalar::F32 => "f32",
            Scalar::F64 => "f64",
        }
    }
}

/// Which tree an argument or answer is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Tree {
    /// A `guatiao_value`.
    Value,
    /// A `guatiao_map`.
    Map,
    /// A `guatiao_list`.
    List,
}

/// How a tree or an object argument crosses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Pass {
    /// Read for the call, the caller keeps it (`const` in C).
    Borrowed,
    /// Handed over: the callee owns it from the call on.
    Taken,
    /// The caller's, lent for the call: the callee may change it, never
    /// free or keep it.
    Lent,
}

/// What one argument is.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ArgType {
    /// A number or a flag, by value.
    Scalar(Scalar),
    /// Borrowed UTF-8 text (`guatiao_str`).
    Str,
    /// Borrowed bytes (`guatiao_bytes`).
    Bytes,
    /// The caller's bytes to write into (`guatiao_bytes_mut`).
    BytesMut,
    /// The caller's records, lent for the call (`guatiao_records_<record>`):
    /// a slice of a `repr(C)` struct only Rust and C carry.
    Records {
        /// The record's name, as C names its struct.
        record: String,
        /// Its layout number (`RecordLayout::LAYOUT`).
        layout: u32,
    },
    /// A tree, and how it crosses; `nullable` only for a borrowed value.
    Tree {
        /// Which tree.
        tree: Tree,
        /// How it crosses.
        pass: Pass,
        /// Whether a borrowed value may be null.
        nullable: bool,
    },
    /// An object of the kind named, taken (`guatiao_object` by value) or
    /// lent (`const guatiao_object *`).
    Object {
        /// The object kind's name.
        kind: String,
        /// [`Pass::Taken`] or [`Pass::Lent`].
        pass: Pass,
    },
}

/// What a slot answers through its out slot.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum AnswerType {
    /// A scalar.
    Scalar(Scalar),
    /// Text the callee builds (`guatiao_string`).
    Text,
    /// A tree, built in the caller's carrier.
    Tree(Tree),
    /// An object of the kind named, handed to the caller.
    Object {
        /// The object kind's name.
        kind: String,
    },
}

/// One argument: its name and type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArgDescription {
    name: String,
    ty: ArgType,
}

impl ArgDescription {
    /// Its name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Its type.
    pub fn ty(&self) -> &ArgType {
        &self.ty
    }
}

/// One slot, in table order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotDescription {
    name: String,
    required: bool,
    fallible: bool,
    args: Vec<ArgDescription>,
    answer: Option<AnswerType>,
    sensitive: bool,
    since: u32,
    doc: Option<String>,
}

impl SlotDescription {
    /// The method's name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Whether a table must fill it.
    pub fn required(&self) -> bool {
        self.required
    }

    /// Whether it takes a `guatiao_provider_error *err` last.
    pub fn fallible(&self) -> bool {
        self.fallible
    }

    /// Its arguments, after `ctx`.
    pub fn args(&self) -> &[ArgDescription] {
        &self.args
    }

    /// What it answers through `out`, or `None` for nothing.
    pub fn answer(&self) -> Option<&AnswerType> {
        self.answer.as_ref()
    }

    /// Whether its kind marks it `sensitive`: a caller names the wiping
    /// allocator for its answer. Not part of the floor hash: it changes
    /// which allocator is named, not the table.
    pub fn sensitive(&self) -> bool {
        self.sensitive
    }

    /// The generation it came in: 0 for a slot the kind was born with, `n`
    /// for one appended when the kind grew the `n`th time, which a table
    /// may leave out.
    pub fn since(&self) -> u32 {
        self.since
    }

    /// Its documentation, or `None`.
    pub fn doc(&self) -> Option<&str> {
        self.doc.as_deref()
    }
}

/// A kind, described: what its table holds and how each slot is called.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KindDescription {
    name: String,
    floor_hash: u32,
    generations: Vec<u32>,
    object: bool,
    doc: Option<String>,
    slots: Vec<SlotDescription>,
    carried: Carried,
}

/// Why only Rust and C carry a kind, or `None`: what its document says
/// about it, which two readings of the same kind may differ in without the
/// kind differing.
#[derive(Debug, Clone, Default)]
struct Carried(Option<String>);

impl PartialEq for Carried {
    fn eq(&self, _: &Carried) -> bool {
        true
    }
}

impl Eq for Carried {}

/// Why a value is not a description: where, and what was wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DescriptionError {
    at: String,
    why: String,
}

impl DescriptionError {
    fn new(at: impl Into<String>, why: impl Into<String>) -> DescriptionError {
        DescriptionError {
            at: at.into(),
            why: why.into(),
        }
    }

    /// Where in the description, as a path (`kinds[0].slots[2].args[1]`).
    pub fn at(&self) -> &str {
        &self.at
    }

    /// What was wrong.
    pub fn why(&self) -> &str {
        &self.why
    }
}

impl core::fmt::Display for DescriptionError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        if self.at.is_empty() {
            write!(f, "the kind description {}", self.why)
        } else {
            write!(f, "the kind description's `{}` {}", self.at, self.why)
        }
    }
}

impl core::error::Error for DescriptionError {}

fn under(at: &str, key: &str) -> String {
    if at.is_empty() {
        key.to_string()
    } else {
        format!("{at}.{key}")
    }
}

fn map_at<'a>(value: &'a Value, at: &str) -> Result<&'a Map, DescriptionError> {
    TryAsRef::<Map>::try_as_ref(value).ok_or_else(|| DescriptionError::new(at, "is not a map"))
}

fn text<'a>(map: &'a Map, at: &str, key: &str) -> Result<&'a str, DescriptionError> {
    let at = under(at, key);
    let value = map
        .get(key)
        .ok_or_else(|| DescriptionError::new(&at, "is missing"))?;
    let text = TryAsRef::<str>::try_as_ref(value)
        .ok_or_else(|| DescriptionError::new(&at, "is not text"))?;
    if text.is_empty() {
        return Err(DescriptionError::new(at, "is empty"));
    }
    Ok(text)
}

fn flag(map: &Map, at: &str, key: &str, default: Option<bool>) -> Result<bool, DescriptionError> {
    let at = under(at, key);
    match (map.get(key), default) {
        (None, Some(default)) => Ok(default),
        (None, None) => Err(DescriptionError::new(at, "is missing")),
        (Some(value), _) => {
            bool::from_value(value).map_err(|_| DescriptionError::new(at, "is not a bool"))
        }
    }
}

fn doc(map: &Map, at: &str) -> Result<Option<String>, DescriptionError> {
    match map.get("doc") {
        None => Ok(None),
        Some(value) => TryAsRef::<str>::try_as_ref(value)
            .map(|d| Some(d.to_string()))
            .ok_or_else(|| DescriptionError::new(under(at, "doc"), "is not text")),
    }
}

fn list_at<'a>(map: &'a Map, at: &str, key: &str) -> Result<&'a List, DescriptionError> {
    let at = under(at, key);
    let value = map
        .get(key)
        .ok_or_else(|| DescriptionError::new(&at, "is missing"))?;
    TryAsRef::<List>::try_as_ref(value).ok_or_else(|| DescriptionError::new(at, "is not a list"))
}

fn tree_of(name: &str) -> Option<Tree> {
    Some(match name {
        "value" => Tree::Value,
        "map" => Tree::Map,
        "list" => Tree::List,
        _ => return None,
    })
}

fn pass_of(map: &Map, at: &str) -> Result<Pass, DescriptionError> {
    Ok(match text(map, at, "pass")? {
        "borrowed" => Pass::Borrowed,
        "taken" => Pass::Taken,
        "lent" => Pass::Lent,
        other => {
            return Err(DescriptionError::new(
                under(at, "pass"),
                format!("is `{other}`, not borrowed, taken or lent"),
            ));
        }
    })
}

fn arg(value: &Value, at: &str) -> Result<ArgDescription, DescriptionError> {
    let map = map_at(value, at)?;
    let name = text(map, at, "name")?.to_string();
    let ty = text(map, at, "type")?;
    let nullable = flag(map, at, "nullable", Some(false))?;
    let ty = if let Some(scalar) = Scalar::from_name(ty) {
        ArgType::Scalar(scalar)
    } else if let Some(tree) = tree_of(ty) {
        let pass = pass_of(map, at)?;
        if nullable && (tree != Tree::Value || pass != Pass::Borrowed) {
            return Err(DescriptionError::new(
                under(at, "nullable"),
                "is set on something other than a borrowed value",
            ));
        }
        ArgType::Tree {
            tree,
            pass,
            nullable,
        }
    } else {
        match ty {
            "str" => ArgType::Str,
            "bytes" => ArgType::Bytes,
            "bytes_mut" => ArgType::BytesMut,
            "records" => {
                let record = text(map, at, "record")?.to_string();
                let layout = u32::from_value(
                    map.get("layout")
                        .ok_or_else(|| DescriptionError::new(under(at, "layout"), "is missing"))?,
                )
                .map_err(|_| DescriptionError::new(under(at, "layout"), "is not a u32"))?;
                ArgType::Records { record, layout }
            }
            "object" => {
                let kind = text(map, at, "kind")?.to_string();
                let pass = pass_of(map, at)?;
                if pass == Pass::Borrowed {
                    return Err(DescriptionError::new(
                        under(at, "pass"),
                        "is borrowed: an object is taken or lent",
                    ));
                }
                ArgType::Object { kind, pass }
            }
            other => {
                return Err(DescriptionError::new(
                    under(at, "type"),
                    format!("is `{other}`, which no argument is"),
                ));
            }
        }
    };
    if nullable && !matches!(ty, ArgType::Tree { .. }) {
        return Err(DescriptionError::new(
            under(at, "nullable"),
            "is set on something other than a borrowed value",
        ));
    }
    Ok(ArgDescription { name, ty })
}

fn answer(value: &Value, at: &str) -> Result<AnswerType, DescriptionError> {
    let map = map_at(value, at)?;
    let ty = text(map, at, "type")?;
    if let Some(scalar) = Scalar::from_name(ty) {
        return Ok(AnswerType::Scalar(scalar));
    }
    if let Some(tree) = tree_of(ty) {
        return Ok(AnswerType::Tree(tree));
    }
    match ty {
        "text" => Ok(AnswerType::Text),
        "object" => Ok(AnswerType::Object {
            kind: text(map, at, "kind")?.to_string(),
        }),
        other => Err(DescriptionError::new(
            under(at, "type"),
            format!("is `{other}`, which no answer is"),
        )),
    }
}

fn slot(value: &Value, at: &str) -> Result<SlotDescription, DescriptionError> {
    let map = map_at(value, at)?;
    let name = text(map, at, "name")?.to_string();
    let required = flag(map, at, "required", None)?;
    let fallible = flag(map, at, "fallible", None)?;
    let mut args = Vec::new();
    for (i, a) in list_at(map, at, "args")?.iter().enumerate() {
        args.push(arg(a, &format!("{}[{i}]", under(at, "args")))?);
    }
    let answer = match map.get("answer") {
        None => None,
        Some(value) => Some(answer(value, &under(at, "answer"))?),
    };
    Ok(SlotDescription {
        name,
        required,
        fallible,
        args,
        answer,
        sensitive: flag(map, at, "sensitive", Some(false))?,
        since: since(map, at)?,
        doc: doc(map, at)?,
    })
}

/// A slot's `since`: absent for a slot the kind was born with, else the
/// generation it came in, from 1.
fn since(map: &Map, at: &str) -> Result<u32, DescriptionError> {
    let Some(value) = map.get("since") else {
        return Ok(0);
    };
    let at = under(at, "since");
    match u32::from_value(value) {
        Ok(0) => Err(DescriptionError::new(
            at,
            "is 0: a slot the kind was born with says no `since`",
        )),
        Ok(n) => Ok(n),
        Err(_) => Err(DescriptionError::new(at, "is not a u32")),
    }
}

/// The generations of `slots` follow one another, from 1 with none left
/// out, and a slot of a later generation is optional: what a kind that
/// grew keeps, checked where its `since` is read.
fn generations_in_order(slots: &[SlotDescription], at: &str) -> Result<(), DescriptionError> {
    let mut last = 0;
    for (i, slot) in slots.iter().enumerate() {
        let here = format!("{}[{i}]", under(at, "slots"));
        if i == 0 && slot.since > 0 {
            return Err(DescriptionError::new(
                format!("{here}.since"),
                format!(
                    "is {} on the first slot: a kind is born with at least one slot, of \
                     generation 0",
                    slot.since
                ),
            ));
        }
        if slot.since < last {
            let at = if slot.since == 0 {
                here
            } else {
                format!("{here}.since")
            };
            return Err(DescriptionError::new(
                at,
                format!(
                    "is of generation {}, after a slot of generation {last}: a generation's slots \
                     come after every earlier generation's",
                    slot.since
                ),
            ));
        }
        if slot.since > last + 1 {
            return Err(DescriptionError::new(
                format!("{here}.since"),
                format!(
                    "is {}, after generation {last}: generations are numbered from 1 with none \
                     left out",
                    slot.since
                ),
            ));
        }
        if slot.since > 0 && slot.required {
            return Err(DescriptionError::new(
                format!("{here}.required"),
                format!(
                    "is true on a slot of generation {}: a slot added after a kind was born may \
                     be absent, so it is optional",
                    slot.since
                ),
            ));
        }
        last = slot.since;
    }
    Ok(())
}

/// Why only Rust and C carry a kind whose slots these are: the first slot
/// taking records, named with its record.
fn takes_records(slots: &[SlotDescription]) -> Option<String> {
    slots.iter().find_map(|slot| {
        slot.args.iter().find_map(|a| match &a.ty {
            ArgType::Records { record, .. } => Some(format!(
                "slot `{}` takes records (`{record}`), which only Rust and C carry",
                slot.name
            )),
            _ => None,
        })
    })
}

/// A kind's `slots`: at least one, each name once and none `header`, an
/// object kind's never `destroy`, each argument named once, `bytes_mut` on
/// an object kind only, an object only on a fallible slot, and generations
/// in order: what `#[guatiao::kind]` refuses to declare, checked here for
/// a kind declared anywhere else. Required and optional slots of one
/// generation come in any order.
fn slots_of(map: &Map, at: &str, object: bool) -> Result<Vec<SlotDescription>, DescriptionError> {
    let listed = list_at(map, at, "slots")?;
    if listed.is_empty() {
        return Err(DescriptionError::new(
            under(at, "slots"),
            "is empty: a kind needs at least one slot, and an empty table serves nothing",
        ));
    }
    let mut slots = Vec::new();
    for (i, s) in listed.iter().enumerate() {
        let here = format!("{}[{i}]", under(at, "slots"));
        let slot = slot(s, &here)?;
        for (j, a) in slot.args.iter().enumerate() {
            if slot.args[..j].iter().any(|b| b.name == a.name) {
                return Err(DescriptionError::new(
                    format!("{here}.args[{j}]"),
                    format!("names `{}` a second time", a.name),
                ));
            }
        }
        let records = slot
            .args
            .iter()
            .position(|a| matches!(a.ty, ArgType::Records { .. }));
        if let Some(j) = records
            && !object
        {
            return Err(DescriptionError::new(
                format!("{here}.args[{j}].type"),
                "is `records`, the caller's records written in place, which cross on an object \
                 kind only",
            ));
        }
        if let Some(j) = records
            && !slot.fallible
        {
            return Err(DescriptionError::new(
                format!("{here}.args[{j}].type"),
                "is `records`, which cross on a fallible slot only: a refused slice is answered \
                 as an error",
            ));
        }
        if let Some(j) = slot.args.iter().position(|a| a.ty == ArgType::BytesMut)
            && !object
        {
            return Err(DescriptionError::new(
                format!("{here}.args[{j}].type"),
                "is `bytes_mut`, the caller's bytes written in place, which cross on an object \
                 kind only",
            ));
        }
        // The object's table is checked where it arrives, and only a
        // fallible slot can answer that it was refused.
        if !slot.fallible {
            let fallible_only = "is `object`, which crosses on a fallible slot only: its table is \
                                 checked where it arrives";
            if let Some(j) = slot
                .args
                .iter()
                .position(|a| matches!(a.ty, ArgType::Object { .. }))
            {
                return Err(DescriptionError::new(
                    format!("{here}.args[{j}].type"),
                    fallible_only,
                ));
            }
            if matches!(slot.answer, Some(AnswerType::Object { .. })) {
                return Err(DescriptionError::new(
                    format!("{here}.answer.type"),
                    fallible_only,
                ));
            }
        }
        if slot.name == "header" {
            return Err(DescriptionError::new(
                here,
                "names `header`: the table's first field is its `header`",
            ));
        }
        if slots
            .iter()
            .any(|known: &SlotDescription| known.name == slot.name)
        {
            return Err(DescriptionError::new(
                here,
                format!("names `{}` a second time", slot.name),
            ));
        }
        if object && slot.name == "destroy" {
            return Err(DescriptionError::new(
                here,
                "names `destroy`, which an object kind's table holds before its slots",
            ));
        }
        slots.push(slot);
    }
    generations_in_order(&slots, at)?;
    Ok(slots)
}

/// A kind's `generations`: absent for a kind that never grew, else one
/// hash per generation its slots reach after the first.
fn generations_of(
    map: &Map,
    at: &str,
    slots: &[SlotDescription],
) -> Result<Vec<u32>, DescriptionError> {
    let reached = slots.last().map_or(0, |s| s.since) as usize;
    let here = under(at, "generations");
    let Some(value) = map.get("generations") else {
        if reached == 0 {
            return Ok(Vec::new());
        }
        return Err(DescriptionError::new(
            here,
            format!(
                "is missing, and the slots reach generation {reached}: a kind that grew holds \
                 each later generation's hash"
            ),
        ));
    };
    let list = TryAsRef::<List>::try_as_ref(value)
        .ok_or_else(|| DescriptionError::new(&here, "is not a list"))?;
    let mut hashes = Vec::with_capacity(list.len());
    for (i, hash) in list.iter().enumerate() {
        hashes.push(
            u32::from_value(hash)
                .map_err(|_| DescriptionError::new(format!("{here}[{i}]"), "is not a u32"))?,
        );
    }
    if reached == 0 || hashes.len() != reached {
        let why = if reached == 0 {
            "is there, and no slot says `since`: a kind that never grew has no `generations`"
                .to_string()
        } else {
            format!(
                "holds {} hashes, and the slots reach generation {reached}: one for each \
                 generation after the first",
                hashes.len()
            )
        };
        return Err(DescriptionError::new(here, why));
    }
    Ok(hashes)
}

impl KindDescription {
    /// Reads one kind, as `<Trait>Vtable::description()` writes it.
    pub fn from_value(value: &Value) -> Result<KindDescription, DescriptionError> {
        Self::read(value, "")
    }

    fn read(value: &Value, at: &str) -> Result<KindDescription, DescriptionError> {
        let map = map_at(value, at)?;
        let name = text(map, at, "name")?.to_string();
        let floor_hash = u32::from_value(
            map.get("floor_hash")
                .ok_or_else(|| DescriptionError::new(under(at, "floor_hash"), "is missing"))?,
        )
        .map_err(|_| DescriptionError::new(under(at, "floor_hash"), "is not a u32"))?;
        let object = flag(map, at, "object", None)?;
        let slots = slots_of(map, at, object)?;
        let generations = generations_of(map, at, &slots)?;
        let carried = Carried(takes_records(&slots));
        Ok(KindDescription {
            name,
            floor_hash,
            generations,
            object,
            doc: doc(map, at)?,
            slots,
            carried,
        })
    }

    /// Reads a document, `{"kinds": [..]}`, as a kind crate commits it. A
    /// key other than `kinds` is skipped.
    pub fn document(value: &Value) -> Result<Vec<KindDescription>, DescriptionError> {
        let map = map_at(value, "")?;
        let mut kinds = Vec::new();
        for (i, k) in list_at(map, "", "kinds")?.iter().enumerate() {
            kinds.push(Self::read(k, &format!("kinds[{i}]"))?);
        }
        Self::carry_refusals(&mut kinds);
        Ok(kinds)
    }

    /// Marks every kind of `kinds` that takes or answers an object of a
    /// kind only Rust and C carry as carried by them alone too, whatever
    /// the path between the two, so [`only_rust_and_c`](Self::only_rust_and_c)
    /// names both (`` `converter` opens a `run`: `` then the other's
    /// reason). [`document`](Self::document) does it for the kinds it
    /// reads; a collection of kinds added one at a time does it again
    /// after each.
    pub fn carry_refusals(kinds: &mut [KindDescription]) {
        loop {
            let mut changed = false;
            for i in 0..kinds.len() {
                if kinds[i].carried.0.is_some() {
                    continue;
                }
                let opened = kinds[i].opens().find_map(|other| {
                    kinds
                        .iter()
                        .find(|k| k.name == other && k.name != kinds[i].name)
                        .and_then(|k| k.carried.0.as_ref())
                        .map(|why| format!("`{}` opens a `{other}`: {why}", kinds[i].name))
                });
                if let Some(why) = opened {
                    kinds[i].carried = Carried(Some(why));
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
    }

    /// The kinds of the objects its slots take, lend or answer, in table
    /// order.
    fn opens(&self) -> impl Iterator<Item = &str> {
        self.slots.iter().flat_map(|s| {
            let taken = s.args.iter().filter_map(|a| match &a.ty {
                ArgType::Object { kind, .. } => Some(kind.as_str()),
                _ => None,
            });
            let answered = match &s.answer {
                Some(AnswerType::Object { kind }) => Some(kind.as_str()),
                _ => None,
            };
            taken.chain(answered)
        })
    }

    /// Why only Rust and C carry this kind, as one sentence: a slot of it
    /// takes records (`slot `pull` takes records (`Unit`), which only Rust
    /// and C carry`), or, read in a document, a slot of it takes or answers
    /// an object of such a kind (`` `converter` opens a `run`: `` then the
    /// other's reason). `None` for a kind every language carries. A table
    /// built at run time refuses such a kind, and so does every binding
    /// but Rust's and C's.
    pub fn only_rust_and_c(&self) -> Option<&str> {
        self.carried.0.as_deref()
    }

    /// Reads a document from its JSON text, as a provider carries it in
    /// [`ProviderInfo::kind_descriptions`](crate::library::ProviderInfo::kind_descriptions)
    /// and a kind crate commits it. Text that is not JSON is refused at
    /// `byte N`, where it stops being JSON.
    pub fn document_json(text: &str) -> Result<Vec<KindDescription>, DescriptionError> {
        Self::document(&Self::document_value(text, Alloc::rust())?)
    }

    /// The document `text` holds as a value built in `alloc`, refused as
    /// [`document_json`](KindDescription::document_json) refuses it.
    pub(crate) fn document_value(text: &str, alloc: Alloc) -> Result<Value, DescriptionError> {
        let value = json::read(text, alloc).map_err(|(at, why)| {
            DescriptionError::new(format!("byte {at}"), format!("is not {why}"))
        })?;
        Self::document(&value)?;
        Ok(value)
    }

    /// The kind's name, as a descriptor's `kinds` and `tables` name it.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// What the table's header carries: the hash of the slots the kind was
    /// born with, generation 0.
    pub fn floor_hash(&self) -> u32 {
        self.floor_hash
    }

    /// The hash of each generation after the first, in order: what the
    /// word that starts generation `n` holds is `generations()[n - 1]`.
    /// Empty for a kind that never grew.
    pub fn generations(&self) -> &[u32] {
        &self.generations
    }

    /// Whether it is an object kind: `destroy` first, never offered by a
    /// provider.
    pub fn object(&self) -> bool {
        self.object
    }

    /// Its documentation, or `None`.
    pub fn doc(&self) -> Option<&str> {
        self.doc.as_deref()
    }

    /// Its slots, in table order (without an object kind's `destroy`).
    pub fn slots(&self) -> &[SlotDescription] {
        &self.slots
    }

    /// The slot named `name`, and its index in [`slots`](Self::slots).
    pub fn slot(&self, name: &str) -> Option<(usize, &SlotDescription)> {
        self.slots.iter().enumerate().find(|(_, s)| s.name == name)
    }

    /// Where slot `index` sits in the table, in pointer-sized words after
    /// the 8-byte header: an object kind's `destroy` is word 0, and each
    /// generation after the first starts with a word holding its hash.
    pub fn word_of(&self, index: usize) -> usize {
        let since = self.slots.get(index).map_or(0, |s| s.since as usize);
        index + usize::from(self.object) + since
    }

    /// `sizeof` the whole table on this target: the header, one pointer
    /// per slot, and one word per generation after the first.
    pub fn size(&self) -> usize {
        size_of::<super::KindHeader>()
            + (self.slots.len() + usize::from(self.object) + self.generations.len())
                * size_of::<usize>()
    }

    /// The smallest table a caller accepts: the header and every slot the
    /// kind was born with, generation 0. The whole table, [`size`](Self::size),
    /// for a kind that never grew.
    pub fn floor(&self) -> usize {
        let born = self.slots.iter().filter(|s| s.since == 0).count();
        size_of::<super::KindHeader>() + (born + usize::from(self.object)) * size_of::<usize>()
    }

    /// Each generation after the first as where its hash word sits, in
    /// bytes from the table's start, and the hash it holds, in order.
    pub(crate) fn generation_words(&self) -> Vec<(usize, u32)> {
        self.generations
            .iter()
            .enumerate()
            .map(|(i, &hash)| {
                let before = self
                    .slots
                    .iter()
                    .filter(|s| (s.since as usize) <= i)
                    .count();
                let word = before + usize::from(self.object) + i;
                (
                    size_of::<super::KindHeader>() + word * size_of::<usize>(),
                    hash,
                )
            })
            .collect()
    }
}

/// The kind as `<Trait>Vtable::description()` writes it, key for key and
/// in the same order: what [`KindDescription::from_value`] reads back.
/// How a host that holds a description, but not its text, hands it on,
/// as a provider's document or to a language that loads it.
impl ToValue for KindDescription {
    fn to_value_in(&self, alloc: Alloc) -> Result<Value, ValueError> {
        let mut kind = Map::new_in(alloc);
        put(&mut kind, "name", self.name.as_str(), alloc)?;
        put(&mut kind, "floor_hash", self.floor_hash, alloc)?;
        if !self.generations.is_empty() {
            let mut hashes = List::new_in(alloc);
            for &hash in &self.generations {
                hashes.push_in(hash.to_value_in(alloc)?, alloc)?;
            }
            kind.set_in("generations", hashes, alloc)?;
        }
        put(&mut kind, "object", self.object, alloc)?;
        if let Some(doc) = &self.doc {
            put(&mut kind, "doc", doc.as_str(), alloc)?;
        }
        let mut slots = List::new_in(alloc);
        for slot in &self.slots {
            slots.push_in(slot_value(slot, alloc)?, alloc)?;
        }
        kind.set_in("slots", slots, alloc)?;
        Ok(kind.into())
    }
}

fn put(map: &mut Map, key: &str, value: impl ToValue, alloc: Alloc) -> Result<(), ValueError> {
    map.set_in(key, value.to_value_in(alloc)?, alloc)
}

fn tree_name(tree: Tree) -> &'static str {
    match tree {
        Tree::Value => "value",
        Tree::Map => "map",
        Tree::List => "list",
    }
}

fn pass_name(pass: Pass) -> &'static str {
    match pass {
        Pass::Borrowed => "borrowed",
        Pass::Taken => "taken",
        Pass::Lent => "lent",
    }
}

fn slot_value(slot: &SlotDescription, alloc: Alloc) -> Result<Value, ValueError> {
    let mut map = Map::new_in(alloc);
    put(&mut map, "name", slot.name.as_str(), alloc)?;
    put(&mut map, "required", slot.required, alloc)?;
    put(&mut map, "fallible", slot.fallible, alloc)?;
    if slot.since > 0 {
        put(&mut map, "since", slot.since, alloc)?;
    }
    let mut args = List::new_in(alloc);
    for arg in &slot.args {
        args.push_in(arg_value(arg, alloc)?, alloc)?;
    }
    map.set_in("args", args, alloc)?;
    if let Some(answer) = &slot.answer {
        map.set_in("answer", answer_value(answer, alloc)?, alloc)?;
    }
    if slot.sensitive {
        put(&mut map, "sensitive", true, alloc)?;
    }
    if let Some(doc) = &slot.doc {
        put(&mut map, "doc", doc.as_str(), alloc)?;
    }
    Ok(map.into())
}

fn arg_value(arg: &ArgDescription, alloc: Alloc) -> Result<Value, ValueError> {
    let mut map = Map::new_in(alloc);
    put(&mut map, "name", arg.name.as_str(), alloc)?;
    match &arg.ty {
        ArgType::Scalar(scalar) => put(&mut map, "type", scalar.name(), alloc)?,
        ArgType::Str => put(&mut map, "type", "str", alloc)?,
        ArgType::Bytes => put(&mut map, "type", "bytes", alloc)?,
        ArgType::BytesMut => put(&mut map, "type", "bytes_mut", alloc)?,
        ArgType::Records { record, layout } => {
            put(&mut map, "type", "records", alloc)?;
            put(&mut map, "record", record.as_str(), alloc)?;
            put(&mut map, "layout", *layout, alloc)?;
        }
        ArgType::Tree {
            tree,
            pass,
            nullable,
        } => {
            put(&mut map, "type", tree_name(*tree), alloc)?;
            put(&mut map, "pass", pass_name(*pass), alloc)?;
            if *nullable {
                put(&mut map, "nullable", true, alloc)?;
            }
        }
        ArgType::Object { kind, pass } => {
            put(&mut map, "type", "object", alloc)?;
            put(&mut map, "kind", kind.as_str(), alloc)?;
            put(&mut map, "pass", pass_name(*pass), alloc)?;
        }
    }
    Ok(map.into())
}

fn answer_value(answer: &AnswerType, alloc: Alloc) -> Result<Value, ValueError> {
    let mut map = Map::new_in(alloc);
    match answer {
        AnswerType::Scalar(scalar) => put(&mut map, "type", scalar.name(), alloc)?,
        AnswerType::Text => put(&mut map, "type", "text", alloc)?,
        AnswerType::Tree(tree) => put(&mut map, "type", tree_name(*tree), alloc)?,
        AnswerType::Object { kind } => {
            put(&mut map, "type", "object", alloc)?;
            put(&mut map, "kind", kind.as_str(), alloc)?;
        }
    }
    Ok(map.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_value(s: &str) -> Value {
        Value::from(s)
    }

    fn map_of(entries: Vec<(&str, Value)>) -> Value {
        let mut map = Map::new();
        for (k, v) in entries {
            map.set(k, v);
        }
        Value::from(map)
    }

    fn list_of(items: Vec<Value>) -> Value {
        let mut list = List::new();
        for v in items {
            list.push(v);
        }
        Value::from(list)
    }

    fn greeter() -> Value {
        map_of(vec![
            ("name", text_value("greeter")),
            ("floor_hash", Value::from(2695856491u32)),
            ("object", Value::from(false)),
            (
                "slots",
                list_of(vec![
                    map_of(vec![
                        ("name", text_value("greet")),
                        ("required", Value::from(true)),
                        ("fallible", Value::from(true)),
                        (
                            "args",
                            list_of(vec![map_of(vec![
                                ("name", text_value("name")),
                                ("type", text_value("str")),
                            ])]),
                        ),
                        ("answer", map_of(vec![("type", text_value("map"))])),
                    ]),
                    map_of(vec![
                        ("name", text_value("check")),
                        ("required", Value::from(false)),
                        ("fallible", Value::from(true)),
                        (
                            "args",
                            list_of(vec![map_of(vec![
                                ("name", text_value("config")),
                                ("type", text_value("map")),
                                ("pass", text_value("lent")),
                            ])]),
                        ),
                        ("answer", map_of(vec![("type", text_value("bool"))])),
                    ]),
                ]),
            ),
        ])
    }

    #[test]
    fn a_kind_is_read_with_its_slots_in_table_order() {
        let kind = KindDescription::from_value(&greeter()).expect("a description");
        assert_eq!(kind.name(), "greeter");
        assert_eq!(kind.floor_hash(), 2695856491);
        assert!(!kind.object());
        assert_eq!(kind.slots().len(), 2);
        let (at, check) = kind.slot("check").expect("named");
        assert_eq!(at, 1);
        assert_eq!(
            check.args()[0].ty(),
            &ArgType::Tree {
                tree: Tree::Map,
                pass: Pass::Lent,
                nullable: false
            }
        );
        assert_eq!(check.answer(), Some(&AnswerType::Scalar(Scalar::Bool)));
        let word = size_of::<usize>();
        assert_eq!(kind.size(), 8 + 2 * word);
        assert_eq!(kind.floor(), kind.size(), "every slot, optional ones too");
    }

    #[test]
    fn a_document_is_read_by_its_kinds() {
        let doc = map_of(vec![("kinds", list_of(vec![greeter()]))]);
        assert_eq!(KindDescription::document(&doc).expect("read").len(), 1);
        let noted = map_of(vec![
            ("x-note", text_value("a key this build does not know")),
            ("kinds", list_of(vec![greeter()])),
        ]);
        assert_eq!(
            KindDescription::document(&noted).expect("an unknown key is skipped"),
            KindDescription::document(&doc).unwrap()
        );
        let none = map_of(vec![("name", text_value("greeter"))]);
        assert_eq!(KindDescription::document(&none).unwrap_err().at(), "kinds");
    }

    #[test]
    fn what_is_wrong_is_named_with_where() {
        let wrong = map_of(vec![
            ("name", text_value("w")),
            ("floor_hash", Value::from(1u32)),
            ("object", Value::from(false)),
            (
                "slots",
                list_of(vec![map_of(vec![
                    ("name", text_value("s")),
                    ("required", Value::from(true)),
                    ("fallible", Value::from(false)),
                    (
                        "args",
                        list_of(vec![map_of(vec![
                            ("name", text_value("x")),
                            ("type", text_value("u7")),
                        ])]),
                    ),
                ])]),
            ),
        ]);
        let e = KindDescription::from_value(&wrong).unwrap_err();
        assert_eq!(e.at(), "slots[0].args[0].type");
        assert!(e.to_string().contains("u7"), "{e}");

        let lent_object_borrowed = map_of(vec![
            ("name", text_value("o")),
            ("floor_hash", Value::from(1u32)),
            ("object", Value::from(true)),
            (
                "slots",
                list_of(vec![map_of(vec![
                    ("name", text_value("destroy")),
                    ("required", Value::from(true)),
                    ("fallible", Value::from(false)),
                    ("args", list_of(vec![])),
                ])]),
            ),
        ]);
        assert!(
            KindDescription::from_value(&lent_object_borrowed)
                .unwrap_err()
                .why()
                .contains("destroy")
        );
    }

    /// `bytes_mut` crosses on an object kind only, as `#[guatiao::kind]`
    /// says; whether a slot is required has nothing to do with its place.
    #[test]
    fn bytes_mut_is_an_object_kinds_and_slots_are_in_any_order() {
        let kind = |object: bool, required: [bool; 3]| {
            let slot = |name: &str, required: bool, ty: &str| {
                map_of(vec![
                    ("name", text_value(name)),
                    ("required", Value::from(required)),
                    ("fallible", Value::from(false)),
                    (
                        "args",
                        list_of(vec![map_of(vec![
                            ("name", text_value("dst")),
                            ("type", text_value(ty)),
                        ])]),
                    ),
                ])
            };
            map_of(vec![
                ("name", text_value("k")),
                ("floor_hash", Value::from(1u32)),
                ("object", Value::from(object)),
                (
                    "slots",
                    list_of(vec![
                        slot("a", required[0], "bytes"),
                        slot("b", required[1], "str"),
                        slot("c", required[2], "bytes_mut"),
                    ]),
                ),
            ])
        };
        let e = KindDescription::from_value(&kind(false, [true; 3])).unwrap_err();
        assert_eq!(e.at(), "slots[2].args[0].type");
        assert!(e.why().contains("on an object kind only"), "{e}");
        let read = KindDescription::from_value(&kind(true, [true, false, true])).expect("read");
        let required: Vec<bool> = read.slots().iter().map(|s| s.required()).collect();
        assert_eq!(required, [true, false, true]);
    }

    /// What `#[guatiao::kind]` cannot declare: an object on a slot that
    /// cannot fail, a slot named `header`; each refused where it is said.
    /// A list crosses borrowed, lent or taken, as a map does.
    #[test]
    fn what_no_trait_declares_is_refused_where_it_is_said() {
        let kind = |slot: Value| {
            map_of(vec![
                ("name", text_value("k")),
                ("floor_hash", Value::from(1u32)),
                ("object", Value::from(false)),
                ("slots", list_of(vec![slot])),
            ])
        };
        let slot = |name: &str, fallible: bool, args: Vec<Value>, answer: Option<&str>| {
            let mut entries = vec![
                ("name", text_value(name)),
                ("required", Value::from(true)),
                ("fallible", Value::from(fallible)),
                ("args", list_of(args)),
            ];
            if let Some(kind) = answer {
                entries.push((
                    "answer",
                    map_of(vec![
                        ("type", text_value("object")),
                        ("kind", text_value(kind)),
                    ]),
                ));
            }
            map_of(entries)
        };
        let object = |pass: &str| {
            map_of(vec![
                ("name", text_value("memo")),
                ("type", text_value("object")),
                ("kind", text_value("memo")),
                ("pass", text_value(pass)),
            ])
        };
        let list = |pass: &str| {
            map_of(vec![
                ("name", text_value("items")),
                ("type", text_value("list")),
                ("pass", text_value(pass)),
            ])
        };
        for (description, at, why) in [
            (
                slot("f", false, vec![text_arg(), object("lent")], None),
                "slots[0].args[1].type",
                "on a fallible slot only",
            ),
            (
                slot("f", false, vec![object("taken")], None),
                "slots[0].args[0].type",
                "on a fallible slot only",
            ),
            (
                slot("f", false, vec![], Some("memo")),
                "slots[0].answer.type",
                "on a fallible slot only",
            ),
            (
                slot("header", true, vec![], None),
                "slots[0]",
                "the table's first field",
            ),
        ] {
            let e = KindDescription::from_value(&kind(description)).unwrap_err();
            assert_eq!(e.at(), at, "{e}");
            assert!(e.why().contains(why), "{e}");
        }
        for fine in [
            slot(
                "f",
                true,
                vec![object("lent"), named(object("taken"), "kept")],
                Some("memo"),
            ),
            slot(
                "f",
                false,
                vec![
                    list("lent"),
                    named(list("taken"), "kept"),
                    named(list("borrowed"), "read"),
                ],
                None,
            ),
        ] {
            KindDescription::from_value(&kind(fine)).expect("a kind");
        }
    }

    /// A kind with no slot, an object kind's included, and a slot naming
    /// one argument twice: what no trait declares either.
    #[test]
    fn an_empty_kind_and_an_argument_named_twice_are_refused() {
        let kind = |object: bool, slots: Vec<Value>| {
            map_of(vec![
                ("name", text_value("k")),
                ("floor_hash", Value::from(1u32)),
                ("object", Value::from(object)),
                ("slots", list_of(slots)),
            ])
        };
        for object in [false, true] {
            let e = KindDescription::from_value(&kind(object, vec![])).unwrap_err();
            assert_eq!(e.at(), "slots", "{e}");
            assert!(e.why().contains("an empty table serves nothing"), "{e}");
        }
        let slot = |name: &str, names: &[&str]| {
            let args = names
                .iter()
                .map(|n| map_of(vec![("name", text_value(n)), ("type", text_value("u32"))]))
                .collect();
            map_of(vec![
                ("name", text_value(name)),
                ("required", Value::from(true)),
                ("fallible", Value::from(false)),
                ("args", list_of(args)),
            ])
        };
        let e = KindDescription::from_value(&kind(false, vec![slot("add", &["n", "m", "n"])]))
            .unwrap_err();
        assert_eq!(e.at(), "slots[0].args[2]", "{e}");
        assert!(e.why().contains("names `n` a second time"), "{e}");
        // Two slots may each name an argument alike.
        let two = vec![slot("add", &["n", "m"]), slot("sub", &["n"])];
        KindDescription::from_value(&kind(false, two)).expect("a kind");
    }

    /// `arg` named `name` instead.
    fn named(arg: Value, name: &str) -> Value {
        let mut map = Map::try_from(arg).expect("an argument is a map");
        map.set("name", name);
        Value::from(map)
    }

    fn text_arg() -> Value {
        map_of(vec![("name", text_value("s")), ("type", text_value("str"))])
    }

    #[test]
    fn an_object_kind_counts_its_destroy_slot() {
        let listener = map_of(vec![
            ("name", text_value("listener")),
            ("floor_hash", Value::from(1867921573u32)),
            ("object", Value::from(true)),
            (
                "slots",
                list_of(vec![map_of(vec![
                    ("name", text_value("heard")),
                    ("required", Value::from(true)),
                    ("fallible", Value::from(false)),
                    (
                        "args",
                        list_of(vec![map_of(vec![
                            ("name", text_value("what")),
                            ("type", text_value("str")),
                        ])]),
                    ),
                ])]),
            ),
        ]);
        let kind = KindDescription::from_value(&listener).expect("read");
        let word = size_of::<usize>();
        assert_eq!(kind.word_of(0), 1);
        assert_eq!(kind.size(), 8 + 2 * word);
        assert_eq!(kind.floor(), 8 + 2 * word);
    }

    /// Each kind of the committed document, read and written back, is the
    /// value it was read from, key for key and in order: the writer spells
    /// a kind as the kind macro does.
    #[test]
    fn a_kind_written_back_is_the_value_it_was_read_from() {
        let document = KindDescription::document_value(
            include_str!("../../../../../examples/greeter_kind/include/greeter_kind.kinds.json"),
            Alloc::rust(),
        )
        .expect("the committed document reads");
        let kinds = TryAsRef::<Map>::try_as_ref(&document)
            .and_then(|m| m.get("kinds"))
            .and_then(TryAsRef::<List>::try_as_ref)
            .expect("a list of kinds");
        assert!(kinds.len() >= 5);
        for value in kinds.iter() {
            let kind = KindDescription::from_value(value).expect("a kind");
            let written = kind.to_value().expect("written");
            assert_eq!(written, *value, "`{}`", kind.name());
            assert_eq!(KindDescription::from_value(&written), Ok(kind));
        }
    }

    /// What the committed document has no example of: a nullable value,
    /// a scalar answer, a kind with no docs.
    #[test]
    fn a_nullable_value_and_a_scalar_answer_are_written_back() {
        let arg = |name: &str, ty: &str, extra: Vec<(&str, Value)>| {
            let mut entries = vec![("name", text_value(name)), ("type", text_value(ty))];
            entries.extend(extra);
            map_of(entries)
        };
        let kind = map_of(vec![
            ("name", text_value("probe")),
            ("floor_hash", Value::from(7u32)),
            ("object", Value::from(false)),
            (
                "slots",
                list_of(vec![map_of(vec![
                    ("name", text_value("weigh")),
                    ("required", Value::from(true)),
                    ("fallible", Value::from(true)),
                    (
                        "args",
                        list_of(vec![
                            arg(
                                "maybe",
                                "value",
                                vec![
                                    ("pass", text_value("borrowed")),
                                    ("nullable", Value::from(true)),
                                ],
                            ),
                            arg("items", "list", vec![("pass", text_value("lent"))]),
                            arg(
                                "who",
                                "object",
                                vec![
                                    ("kind", text_value("listener")),
                                    ("pass", text_value("lent")),
                                ],
                            ),
                            arg("scale", "f64", vec![]),
                        ]),
                    ),
                    ("answer", map_of(vec![("type", text_value("u64"))])),
                ])]),
            ),
        ]);
        let read = KindDescription::from_value(&kind).expect("a kind");
        assert_eq!(read.to_value().expect("written"), kind);
    }

    /// A slot `a` of generation 0 and the slots `since` names after it, as
    /// JSON text.
    fn grown(object: bool, since: &[(&str, u32, bool)], generations: Option<&str>) -> String {
        let mut slots = vec![
            r#"{"name": "a", "required": true, "fallible": false, "args": [], "answer": {"type": "i64"}}"#
                .to_string(),
        ];
        for (name, since, required) in since {
            let since = if *since == 0 {
                String::new()
            } else {
                format!(r#", "since": {since}"#)
            };
            slots.push(format!(
                r#"{{"name": "{name}", "required": {required}, "fallible": false{since}, "args": []}}"#
            ));
        }
        let generations = generations.map_or(String::new(), |g| format!(r#", "generations": {g}"#));
        format!(
            r#"{{"kinds": [{{"name": "k", "floor_hash": 1{generations}, "object": {object}, "slots": [{}]}}]}}"#,
            slots.join(", ")
        )
    }

    #[test]
    fn a_kind_that_grew_lays_a_hash_word_before_each_later_generation() {
        let text = grown(
            true,
            &[
                ("b", 0, false),
                ("c", 1, false),
                ("d", 2, false),
                ("e", 2, false),
            ],
            Some("[11, 22]"),
        );
        let kind = &KindDescription::document_json(&text).expect("a kind that grew")[0];
        let word = size_of::<usize>();
        assert_eq!(kind.generations(), &[11, 22]);
        let since: Vec<u32> = kind.slots().iter().map(SlotDescription::since).collect();
        assert_eq!(since, [0, 0, 1, 2, 2]);
        // header | destroy a b | 11 c | 22 d e
        assert_eq!(kind.floor(), 8 + 3 * word, "generation 0 alone");
        assert_eq!(kind.size(), 8 + 8 * word, "every slot and both words");
        let words: Vec<usize> = (0..5).map(|i| kind.word_of(i)).collect();
        assert_eq!(words, [1, 2, 4, 6, 7]);
        assert_eq!(
            kind.generation_words(),
            [(8 + 3 * word, 11), (8 + 5 * word, 22)]
        );
        // Written back with its `since` and `generations`, and read again.
        let written = kind.to_value().expect("written");
        assert_eq!(KindDescription::from_value(&written).as_ref(), Ok(kind));
        let map: &Map = TryAsRef::try_as_ref(&written).unwrap();
        let keys: Vec<&str> = map.keys().collect();
        assert_eq!(
            keys,
            ["name", "floor_hash", "generations", "object", "slots"]
        );
    }

    #[test]
    fn a_kind_that_never_grew_lays_out_and_writes_as_it_did() {
        let text = grown(false, &[("b", 0, false)], None);
        let kind = &KindDescription::document_json(&text).expect("a kind")[0];
        assert!(kind.generations().is_empty());
        assert_eq!(kind.floor(), kind.size());
        assert!(kind.generation_words().is_empty());
        let written = kind.to_value().expect("written");
        let map: &Map = TryAsRef::try_as_ref(&written).unwrap();
        assert!(map.get("generations").is_none());
        let slots: &List = TryAsRef::try_as_ref(map.get("slots").unwrap()).unwrap();
        for slot in slots.iter() {
            let slot: &Map = TryAsRef::try_as_ref(slot).unwrap();
            assert!(slot.get("since").is_none());
        }
    }

    #[test]
    fn a_kind_that_grew_wrongly_is_refused_where_it_went_wrong() {
        for (text, at, says) in [
            (
                grown(false, &[("b", 2, false)], Some("[1, 2]")),
                "kinds[0].slots[1].since",
                "generations are numbered from 1 with none left out",
            ),
            (
                grown(false, &[("b", 0, false)], None).replace(
                    r#""name": "a", "required": true, "fallible": false, "args""#,
                    r#""name": "a", "required": false, "fallible": false, "since": 1, "args""#,
                ),
                "kinds[0].slots[0].since",
                "a kind is born with at least one slot",
            ),
            (
                grown(false, &[("b", 1, false), ("c", 0, false)], Some("[1]")),
                "kinds[0].slots[2]",
                "a generation's slots come after every earlier generation's",
            ),
            (
                grown(
                    false,
                    &[("b", 1, false), ("c", 2, false), ("d", 1, false)],
                    Some("[1, 2]"),
                ),
                "kinds[0].slots[3].since",
                "after a slot of generation 2",
            ),
            (
                grown(false, &[("b", 1, true)], Some("[1]")),
                "kinds[0].slots[1].required",
                "a slot added after a kind was born may be absent",
            ),
            (
                grown(false, &[("b", 1, false)], None),
                "kinds[0].generations",
                "is missing, and the slots reach generation 1",
            ),
            (
                grown(false, &[("b", 1, false)], Some("[1, 2]")),
                "kinds[0].generations",
                "holds 2 hashes, and the slots reach generation 1",
            ),
            (
                grown(false, &[("b", 0, false)], Some("[]")),
                "kinds[0].generations",
                "a kind that never grew has no `generations`",
            ),
            (
                grown(false, &[("b", 1, false)], Some("[-1]")),
                "kinds[0].generations[0]",
                "is not a u32",
            ),
            (
                grown(false, &[("b", 1, false)], Some("7")),
                "kinds[0].generations",
                "is not a list",
            ),
            (
                grown(false, &[("b", 0, false)], None)
                    .replace(r#""args": []}]"#, r#""since": 0, "args": []}]"#),
                "kinds[0].slots[1].since",
                "a slot the kind was born with says no `since`",
            ),
        ] {
            let e = KindDescription::document_json(&text).expect_err(says);
            assert_eq!(e.at(), at, "{text}: {e}");
            assert!(e.why().contains(says), "{text}: {e}");
        }
    }
}
