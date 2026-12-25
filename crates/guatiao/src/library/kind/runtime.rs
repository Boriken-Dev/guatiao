// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Kind tables built at run time from a [`KindDescription`], and any table
//! called from one.
//!
//! A kind compiled into a program has its table, shims and proxy written
//! by `#[guatiao::kind]`. A kind an engine learns while it runs -- a Lua or
//! JavaScript provider, a remote peer -- has only its description, so its
//! slots are built here: each a function pointer of the slot's C
//! signature ([`CSignature`]), all of a table's slots calling one
//! [`Serve`] handler with the slot and its arguments as [`Arg`]s, and
//! writing the [`Answer`] back as the kind's C table promises (a tree in
//! the caller's carrier, an error through `err`). [`Caller`] goes the
//! other way: it calls any table of a described kind, so an engine can
//! call an object it was handed, or a provider a registry offers.
//!
//! Rust cannot make a function pointer for a signature it learns at run
//! time, nor call one, so a [`Mechanism`] does those two things; the crate
//! `guatiao-libffi` is one, over libffi. Everything else -- reading the
//! arguments, writing the answer, laying out a call -- is here.
//!
//! The description is the producer's contract, as a header is: a table is
//! checked against its floor hash and size, and its slots are then called
//! with the shapes the description gives.

use alloc::sync::Arc;
use core::ffi::c_void;
use core::mem::ManuallyDrop;

use super::description::{AnswerType, ArgType, KindDescription, Pass, Scalar, Tree};
use super::*;
use crate::library::raw::{CreateFn, DestroyFn, Hold, ProviderView};
use crate::value::convert::FromValue;
use crate::value::types::Bytes;

/// One argument a slot was called with, or one a [`Caller`] passes.
///
/// Scalars arrive widened: every signed integer as [`Arg::Int`], every
/// unsigned one as [`Arg::Uint`], `f32` as [`Arg::Float`]; the slot's
/// description keeps the width, and a [`Caller`] narrows to it, refusing
/// a number that does not fit.
#[derive(Debug)]
#[non_exhaustive]
pub enum Arg<'a> {
    /// `bool`.
    Bool(bool),
    /// `i8` to `i64`, `isize`.
    Int(i64),
    /// `u8` to `u64`, `usize`.
    Uint(u64),
    /// `f32`, `f64`.
    Float(f64),
    /// Borrowed text, checked as UTF-8.
    Str(&'a str),
    /// Borrowed bytes.
    Bytes(&'a [u8]),
    /// The caller's buffer, to write into.
    Buffer(&'a mut [u8]),
    /// A borrowed value; `None` only for a nullable one.
    Value(Option<&'a Value>),
    /// A borrowed map.
    Map(&'a Map),
    /// A borrowed list.
    List(&'a List),
    /// A value handed over.
    TakenValue(Value),
    /// A map handed over.
    TakenMap(Map),
    /// A list handed over.
    TakenList(List),
    /// The caller's value, lent for the call.
    LentValue(&'a mut Value),
    /// The caller's map, lent for the call.
    LentMap(&'a mut Map),
    /// The caller's list, lent for the call.
    LentList(&'a mut List),
    /// An object handed over: destroyed when dropped.
    Object(RawObject),
    /// An object lent for the call: called, never destroyed or kept.
    LentObject(LentObject<'a>),
}

/// What a slot answers, or what a [`Caller`] got back.
///
/// A slot's handler may answer a [`Value`] for a scalar or a text slot:
/// it is converted as `FromValue` converts it, exactly, and refused when it
/// does not fit.
#[derive(Debug)]
#[non_exhaustive]
pub enum Answer {
    /// For a slot that answers nothing.
    Nothing,
    /// A flag.
    Bool(bool),
    /// A signed integer.
    Int(i64),
    /// An unsigned integer.
    Uint(u64),
    /// A float.
    Float(f64),
    /// Text.
    Text(String),
    /// A value, or anything a value converts to for the slot.
    Value(Value),
    /// A map.
    Map(Map),
    /// A list.
    List(List),
    /// An object, handed to the caller.
    Object(RawObject),
}

impl Answer {
    fn what(&self) -> &'static str {
        match self {
            Answer::Nothing => "nothing",
            Answer::Bool(_) => "a bool",
            Answer::Int(_) => "an integer",
            Answer::Uint(_) => "an unsigned integer",
            Answer::Float(_) => "a float",
            Answer::Text(_) => "text",
            Answer::Value(_) => "a value",
            Answer::Map(_) => "a map",
            Answer::List(_) => "a list",
            Answer::Object(_) => "an object",
        }
    }
}

/// What every slot of a [`ServedTable`] calls.
///
/// Called from whichever thread calls the table, as a kind's C table may
/// be; a panic stops at the slot and answers `GUATIAO_ERR_INTERNAL`.
pub trait Serve: Send + Sync + 'static {
    /// Slot `slot` of `kind` (an index into [`KindDescription::slots`]),
    /// called with `ctx` as the caller passed it (the provider's, an
    /// instance's or an object's, as the table's builder chose) and its
    /// arguments in order. An error is written through the slot's `err`;
    /// for a slot that cannot fail, its status alone answers, which a Rust
    /// caller treats as a broken contract.
    fn call(
        &self,
        ctx: usize,
        kind: &KindDescription,
        slot: usize,
        args: Vec<Arg<'_>>,
    ) -> Result<Answer, ProviderError>;

    /// An object kind's `destroy`: the object `ctx` is let go. Nothing by
    /// default.
    fn destroy(&self, ctx: usize) {
        let _ = ctx;
    }

    /// A provider's `create` ([`ServedProvider`]): an instance of the
    /// provider numbered `provider` built from `config`, answered as the
    /// `ctx` every table slot gets for it, which must not be 0. Refused
    /// `GUATIAO_ERR_UNSUPPORTED` by default.
    fn create(&self, provider: usize, config: &Value) -> Result<usize, ProviderError> {
        let _ = (provider, config);
        Err(ProviderError::new(
            Status::GUATIAO_ERR_UNSUPPORTED,
            "this provider builds no instances",
        ))
    }

    /// A provider's `destroy`: the instance [`create`](Serve::create)
    /// answered as `instance` is let go. Nothing by default.
    fn destroy_instance(&self, provider: usize, instance: usize) {
        let _ = (provider, instance);
    }

    /// A provider's `available`: `Ok` when the provider numbered
    /// `provider` can run now, or why not. Asked every time, never cached;
    /// each distinct reason is kept as long as the provider's slots (up to
    /// a bound), so stable words are best. Available by default.
    fn available(&self, provider: usize) -> Result<(), String> {
        let _ = provider;
        Ok(())
    }
}

/// Why a table could not be built or called from a description.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum TableError {
    /// A type the run-time tables do not carry (`i128`, `u128`), named.
    Unsupported(String),
    /// A required slot the builder was told is not implemented, named.
    MissingRequired(String),
    /// The mechanism could not prepare a signature or make a closure, in
    /// its words.
    Mechanism(String),
    /// A kind only Rust and C carry, named, and why
    /// ([`KindDescription::only_rust_and_c`]).
    OnlyRustAndC {
        /// The kind refused.
        kind: String,
        /// Why, in one sentence.
        why: String,
    },
}

impl core::fmt::Display for TableError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            TableError::Unsupported(what) => {
                write!(f, "{what} cannot cross a table built at run time")
            }
            TableError::MissingRequired(slot) => {
                write!(f, "the required slot `{slot}` is not implemented")
            }
            TableError::Mechanism(why) => write!(f, "the mechanism refused: {why}"),
            TableError::OnlyRustAndC { kind, why } => {
                write!(
                    f,
                    "the kind `{kind}` cannot cross a table built at run time: {why}"
                )
            }
        }
    }
}

impl core::error::Error for TableError {}

// --- signatures and the mechanism ---------------------------------------------

/// A C type a slot's signature is made of, as the description lays it out.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum CType {
    /// `uint8_t`, and `bool`.
    U8,
    /// `int8_t`.
    I8,
    /// `uint16_t`.
    U16,
    /// `int16_t`.
    I16,
    /// `uint32_t`.
    U32,
    /// `int32_t`.
    I32,
    /// `uint64_t`.
    U64,
    /// `int64_t`.
    I64,
    /// `size_t`.
    Usize,
    /// `ptrdiff_t`.
    Isize,
    /// `float`.
    F32,
    /// `double`.
    F64,
    /// Any pointer.
    Pointer,
    /// A struct passed by value, its fields in order (`Str` is a pointer
    /// and a `size_t`).
    Struct(Vec<CType>),
}

fn scalar_type(s: Scalar) -> Result<CType, TableError> {
    Ok(match s {
        Scalar::Bool | Scalar::U8 => CType::U8,
        Scalar::I8 => CType::I8,
        Scalar::I16 => CType::I16,
        Scalar::I32 => CType::I32,
        Scalar::I64 => CType::I64,
        Scalar::Isize => CType::Isize,
        Scalar::U16 => CType::U16,
        Scalar::U32 => CType::U32,
        Scalar::U64 => CType::U64,
        Scalar::Usize => CType::Usize,
        Scalar::F32 => CType::F32,
        Scalar::F64 => CType::F64,
        Scalar::I128 | Scalar::U128 => {
            return Err(TableError::Unsupported(format!("`{}`", s.name())));
        }
    })
}

fn view_type() -> CType {
    CType::Struct(vec![CType::Pointer, CType::Usize])
}

fn arg_type(ty: &ArgType) -> Result<CType, TableError> {
    Ok(match ty {
        ArgType::Scalar(s) => scalar_type(*s)?,
        ArgType::Str | ArgType::Bytes | ArgType::BytesMut => view_type(),
        ArgType::Tree { .. } => CType::Pointer,
        ArgType::Object {
            pass: Pass::Taken, ..
        } => CType::Struct(vec![CType::Pointer, CType::Usize, CType::Pointer]),
        ArgType::Object { .. } => CType::Pointer,
        ArgType::Records { record, .. } => {
            return Err(TableError::Unsupported(format!(
                "records (`{record}`), which only Rust and C carry,"
            )));
        }
    })
}

/// `kind`, unless only Rust and C carry it.
fn carried(kind: &KindDescription) -> Result<(), TableError> {
    match kind.only_rust_and_c() {
        Some(why) => Err(TableError::OnlyRustAndC {
            kind: kind.name().to_string(),
            why: why.to_string(),
        }),
        None => Ok(()),
    }
}

/// What a signature returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum CReturn {
    /// Nothing (`void`).
    Nothing,
    /// A `uint32_t` status.
    Status,
    /// A C `bool`, one byte: a provider's `available`.
    Bool,
}

/// A slot's C signature: `ctx`, its arguments, `out` when it answers,
/// `err` when it can fail, and a `u32` status back; an object kind's
/// `destroy`, `ctx` and nothing back; or one of a provider's own slots.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CSignature {
    args: Vec<CType>,
    returns: CReturn,
}

impl CSignature {
    /// The signature of `kind`'s slot `slot` (an index into its slots).
    pub fn of_slot(kind: &KindDescription, slot: usize) -> Result<CSignature, TableError> {
        let s = kind
            .slots()
            .get(slot)
            .ok_or_else(|| TableError::Unsupported(format!("slot {slot} of `{}`", kind.name())))?;
        let mut args = vec![CType::Pointer];
        for a in s.args() {
            args.push(arg_type(a.ty())?);
        }
        if let Some(answer) = s.answer() {
            if let AnswerType::Scalar(scalar) = answer {
                scalar_type(*scalar)?;
            }
            args.push(CType::Pointer);
        }
        if s.fallible() {
            args.push(CType::Pointer);
        }
        Ok(CSignature {
            args,
            returns: CReturn::Status,
        })
    }

    /// An object kind's `destroy`: `ctx`, nothing back.
    pub fn destroy() -> CSignature {
        CSignature {
            args: vec![CType::Pointer],
            returns: CReturn::Nothing,
        }
    }

    /// A provider's `create`: `ctx`, the configuration, `out` and `err`,
    /// a status back.
    pub fn create() -> CSignature {
        CSignature {
            args: vec![CType::Pointer; 4],
            returns: CReturn::Status,
        }
    }

    /// A provider's `destroy`: `ctx` and the instance, nothing back.
    pub fn destroy_instance() -> CSignature {
        CSignature {
            args: vec![CType::Pointer; 2],
            returns: CReturn::Nothing,
        }
    }

    /// A provider's `available`: `ctx` and where the reason goes, a `bool`
    /// back.
    pub fn available() -> CSignature {
        CSignature {
            args: vec![CType::Pointer; 2],
            returns: CReturn::Bool,
        }
    }

    /// Its arguments, in order.
    pub fn args(&self) -> &[CType] {
        &self.args
    }

    /// What it returns: a mechanism refuses a [`CReturn`] it does not
    /// know rather than guess.
    pub fn returns(&self) -> CReturn {
        self.returns
    }
}

/// Turns a signature known only at run time into function pointers and
/// calls: what [`ServedTable`] and [`Caller`] are built on.
///
/// # Safety
///
/// An implementation upholds, for every signature it prepares:
///
/// - a [`Closure`] made by [`Prepared::closure`] has a code address
///   callable with exactly that C signature, from any thread, until the
///   closure drops; each call runs the handler's [`SlotHandler::call`] once
///   with an array holding one address per argument, in order, each
///   addressing a value of that argument's [`CType`], and returns what it
///   answers as the signature's [`CReturn`] says: the `u32` status, a
///   `bool` that is the answer's low bit (0 or 1), or nothing;
/// - [`Prepared::call`] calls `f` with that C signature, passing the values
///   `args` addresses, and returns what `f` returned (a `bool` as 0 or 1,
///   nothing as 0).
pub unsafe trait Mechanism: Send + Sync + 'static {
    /// Prepares `signature` once, for every closure and call of it.
    fn prepare(&self, signature: &CSignature) -> Result<Arc<dyn Prepared>, TableError>;
}

/// One signature a [`Mechanism`] prepared.
///
/// # Safety
///
/// As [`Mechanism`].
pub unsafe trait Prepared: Send + Sync {
    /// A function pointer of this signature that calls `handler`. The
    /// closure keeps this signature alive.
    fn closure(self: Arc<Self>, handler: SlotHandler) -> Result<Closure, TableError>;

    /// Calls `f` with this signature.
    ///
    /// # Safety
    ///
    /// `f` has this signature; `args` holds one address per argument, each
    /// addressing a value of its type, valid for the call.
    unsafe fn call(&self, f: unsafe extern "C" fn(), args: &[*mut c_void]) -> u32;
}

/// A function pointer a [`Mechanism`] made, and what keeps it callable.
pub struct Closure {
    code: unsafe extern "C" fn(),
    _owner: Box<dyn Send + Sync>,
}

impl Closure {
    /// A closure whose `code` stays callable, as [`Mechanism`] states,
    /// while `owner` lives.
    ///
    /// # Safety
    ///
    /// The contract on [`Mechanism`] holds for `code` until `owner` drops.
    pub unsafe fn new(code: unsafe extern "C" fn(), owner: Box<dyn Send + Sync>) -> Closure {
        Closure {
            code,
            _owner: owner,
        }
    }

    /// The code address.
    pub fn code(&self) -> unsafe extern "C" fn() {
        self.code
    }
}

impl core::fmt::Debug for Closure {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Closure").finish_non_exhaustive()
    }
}

/// What a closure calls: one slot of a [`ServedTable`], an object kind's
/// `destroy`, or one of a [`ServedProvider`]'s slots, reading its
/// arguments and calling the [`Serve`] handler.
pub struct SlotHandler {
    serve: Arc<dyn Serve>,
    role: Role,
}

/// Which slot a [`SlotHandler`] is.
enum Role {
    /// A kind's slot, by its index.
    Slot(Arc<KindDescription>, usize),
    /// An object kind's `destroy`.
    Destroy(Arc<KindDescription>),
    /// A provider's `create`, the provider by its number.
    Create(usize),
    /// A provider's `destroy`.
    DestroyInstance(usize),
    /// A provider's `available`, and the reasons it has given.
    Available(usize, Arc<Reasons>),
}

impl core::fmt::Debug for SlotHandler {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let mut d = f.debug_struct("SlotHandler");
        match &self.role {
            Role::Slot(kind, slot) => d.field("kind", &kind.name()).field("slot", slot),
            Role::Destroy(kind) => d.field("kind", &kind.name()).field("slot", &"destroy"),
            Role::Create(p) => d.field("provider", p).field("slot", &"create"),
            Role::DestroyInstance(p) => d.field("provider", p).field("slot", &"destroy"),
            Role::Available(p, _) => d.field("provider", p).field("slot", &"available"),
        }
        .finish()
    }
}

impl SlotHandler {
    /// Runs the slot on a call's arguments: the status it answers, 1 or 0
    /// for `available`, and 0 for a slot that answers nothing.
    ///
    /// # Safety
    ///
    /// `args` is the argument array of a call with the slot's
    /// [`CSignature`]: one address per argument, each addressing a value
    /// of its type, valid for the call.
    pub unsafe fn call(&self, args: *const *mut c_void) -> u32 {
        // SAFETY (every read below): the caller's contract: argument `i`
        // addresses a value of the signature's type, every one a pointer
        // for the slots read this way.
        let pointer = |i: usize| unsafe { args.add(i).read().cast::<*mut c_void>().read() };
        match &self.role {
            Role::Destroy(_) => {
                let ctx = pointer(0);
                catch_unit(|| self.serve.destroy(ctx.addr()));
                0
            }
            Role::Slot(kind, slot) => {
                // SAFETY: the caller's contract.
                let status = unsafe { dispatch(&*self.serve, kind, *slot, args) };
                u32::from(status)
            }
            Role::Create(provider) => {
                let (config, out, err) = (pointer(1), pointer(2), pointer(3));
                // SAFETY: `create(ctx, config, out, err)`: the caller's
                // contract on the slot.
                let status = unsafe {
                    create(
                        &*self.serve,
                        *provider,
                        config.cast::<Value>(),
                        out.cast::<*mut c_void>(),
                        err.cast::<ProviderError>(),
                    )
                };
                u32::from(status)
            }
            Role::DestroyInstance(provider) => {
                let instance = pointer(1);
                catch_unit(|| self.serve.destroy_instance(*provider, instance.addr()));
                0
            }
            Role::Available(provider, reasons) => {
                let reason = pointer(1).cast::<Str<'static>>();
                let mut asked = Err(String::from("the provider's `available` panicked"));
                catch_unit(|| asked = self.serve.available(*provider));
                match asked {
                    Ok(()) => 1,
                    Err(why) => {
                        if !reason.is_null() {
                            // SAFETY: `available(ctx, reason)`: `reason` is
                            // writable; the words live as long as `reasons`,
                            // which the provider's slots keep.
                            unsafe { reason.write(reasons.keep(why)) };
                        }
                        0
                    }
                }
            }
        }
    }
}

/// A provider's `create`: reads the configuration, asks the handler,
/// writes the instance or the error.
///
/// # Safety
///
/// `config` is null or addresses a value for the call; `out` and `err`
/// are null or writable.
unsafe fn create(
    serve: &dyn Serve,
    provider: usize,
    config: *const Value,
    out: *mut *mut c_void,
    err: *mut ProviderError,
) -> Status {
    catch(|| {
        // SAFETY: the caller's contract.
        let built = match unsafe { config.as_ref() } {
            None => Err(ProviderError::new(
                Status::GUATIAO_ERR_NULL,
                "no configuration",
            )),
            Some(config) => serve.create(provider, config).and_then(|ctx| match ctx {
                0 => Err(ProviderError::new(
                    Status::GUATIAO_ERR_INTERNAL,
                    "the provider answered an instance of 0",
                )),
                ctx => Ok(ctx),
            }),
        };
        match built {
            Ok(ctx) if out.is_null() => {
                // Nowhere to hand it: let it go again.
                serve.destroy_instance(provider, ctx);
                Status::GUATIAO_ERR_NULL
            }
            Ok(ctx) => {
                // SAFETY: the caller's contract.
                unsafe { out.write(core::ptr::without_provenance_mut(ctx)) };
                Status::GUATIAO_OK
            }
            Err(mut e) => {
                if e.status == Status::GUATIAO_OK {
                    e.status = Status::GUATIAO_ERR_INTERNAL;
                }
                // SAFETY: the caller's contract.
                unsafe { write_err(err, e) }
            }
        }
    })
}

/// Every reason a provider's `available` gave, each kept once for as long
/// as the provider's slots: a reader may hold one as long as the library
/// lives, from any thread, so no reason is ever freed or rewritten while
/// the slots stand. Past [`REASONS`] distinct ones, a fixed sentence
/// stands for any new one, so words that change with every call cannot
/// grow the store without end.
#[derive(Default)]
struct Reasons(std::sync::Mutex<Vec<String>>);

/// How many distinct reasons one provider's `available` keeps.
const REASONS: usize = 64;

/// What stands for a reason past [`REASONS`].
const TOO_MANY_REASONS: &str =
    "unavailable (the provider has given more distinct reasons than are kept)";

impl Reasons {
    /// `why`, as a view of the copy kept here.
    fn keep(&self, why: String) -> Str<'static> {
        let mut kept = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let at = match kept.iter().position(|k| *k == why) {
            Some(at) => at,
            None if kept.len() >= REASONS => return Str::new(TOO_MANY_REASONS),
            None => {
                kept.push(why);
                kept.len() - 1
            }
        };
        // SAFETY: the text is a `String`'s heap storage, never removed or
        // changed while this lives; moving the string as the vector grows
        // leaves its text where it is (a `String`, unlike a `Box`, is not
        // retagged when it moves).
        unsafe { crate::library::raw::view_of_owned(&kept[at]) }
    }
}

// --- the served side ----------------------------------------------------------

/// A kind's table whose slots call one [`Serve`] handler, built from the
/// kind's description.
///
/// The table, its closures and the cells they read live exactly as long
/// as this value: keep it as long as anything may call the table (a
/// provider keeps it in its parts with
/// [`ProviderPartsBuilder::keep`](super::ProviderPartsBuilder::keep)).
pub struct ServedTable {
    // Each keeps its signature and its handler alive.
    _closures: Vec<Closure>,
    /// The header's bytes, then a code pointer or null per slot.
    words: Vec<*const c_void>,
    kind: Arc<KindDescription>,
}

// SAFETY: built once and only read after; the closures are callable from
// any thread, as `Mechanism` promises, and call a handler that is
// `Send + Sync`.
unsafe impl Send for ServedTable {}
// SAFETY: as above.
unsafe impl Sync for ServedTable {}

impl core::fmt::Debug for ServedTable {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ServedTable")
            .field("kind", &self.kind.name())
            .field("size", &self.size())
            .finish()
    }
}

/// The words a table's header takes before its first slot.
const HEADER_WORDS: usize = size_of::<KindHeader>().div_ceil(size_of::<usize>());

impl ServedTable {
    /// Builds `kind`'s table, its slots made by `mechanism`. A slot
    /// `implemented` answers `false` for is null, so a caller runs the
    /// kind's default for it; a required one is refused. An object kind's
    /// `destroy` calls [`Serve::destroy`]. Of a kind that grew, every
    /// generation it describes is offered, its word holding its hash.
    pub fn new(
        kind: Arc<KindDescription>,
        implemented: impl Fn(&SlotDescription) -> bool,
        serve: Arc<dyn Serve>,
        mechanism: &dyn Mechanism,
    ) -> Result<ServedTable, TableError> {
        carried(&kind)?;
        let mut made = Vec::new();
        if kind.object() {
            made.push((CSignature::destroy(), None));
        }
        for (i, slot) in kind.slots().iter().enumerate() {
            let signature = CSignature::of_slot(&kind, i)?;
            if !implemented(slot) {
                if slot.required() {
                    return Err(TableError::MissingRequired(slot.name().to_string()));
                }
                continue;
            }
            made.push((signature, Some(i)));
        }
        let words_len = HEADER_WORDS + (kind.size() - size_of::<KindHeader>()) / size_of::<usize>();
        let mut words = vec![core::ptr::null::<c_void>(); words_len];
        // Each later generation's word, holding its hash: a table built
        // from a description offers every generation it describes.
        for (at, hash) in kind.generation_words() {
            let word = (at - size_of::<KindHeader>()) / size_of::<usize>();
            words[HEADER_WORDS + word] = core::ptr::without_provenance(hash as usize);
        }
        let header = KindHeader::new(kind.size(), kind.floor_hash());
        let mut bytes = [0u8; size_of::<KindHeader>()];
        bytes[..4].copy_from_slice(&header.struct_size.to_ne_bytes());
        bytes[4..].copy_from_slice(&header.floor_hash.to_ne_bytes());
        for (w, chunk) in words[..HEADER_WORDS]
            .iter_mut()
            .zip(bytes.chunks(size_of::<usize>()))
        {
            let mut word = [0u8; size_of::<usize>()];
            word[..chunk.len()].copy_from_slice(chunk);
            *w = core::ptr::without_provenance(usize::from_ne_bytes(word));
        }
        let mut closures = Vec::with_capacity(made.len());
        for (signature, slot) in made {
            let role = match slot {
                None => Role::Destroy(Arc::clone(&kind)),
                Some(i) => Role::Slot(Arc::clone(&kind), i),
            };
            let closure = mechanism.prepare(&signature)?.closure(SlotHandler {
                serve: Arc::clone(&serve),
                role,
            })?;
            let word = match slot {
                None => 0,
                Some(i) => kind.word_of(i),
            };
            words[HEADER_WORDS + word] = (closure.code() as *const ()).cast::<c_void>();
            closures.push(closure);
        }
        Ok(ServedTable {
            _closures: closures,
            words,
            kind,
        })
    }

    /// The table, as a provider's `tables` or an object's `table` names it.
    pub fn as_ptr(&self) -> *const c_void {
        self.words.as_ptr().cast::<c_void>()
    }

    /// `sizeof` the table, as its header says.
    pub fn size(&self) -> usize {
        self.kind.size()
    }

    /// The kind it serves.
    pub fn kind(&self) -> &Arc<KindDescription> {
        &self.kind
    }

    /// This table as a provider offers it.
    pub fn kind_table(&self) -> KindTable<'_> {
        KindTable::new(self.kind.name(), self.as_ptr(), self.size())
    }

    /// An object of this kind for `ctx`, owned: what a slot answering an
    /// object hands back ([`Answer::Object`]), or what a caller passes for
    /// one. Dropping it, or the `destroy` of whoever holds it last, reaches
    /// [`Serve::destroy`] with `ctx`. `None` for a kind that is not an
    /// object kind.
    ///
    /// The table is the builder's to keep for as long as any object of it
    /// lives, as a provider's tables are: keep it with the parts of the
    /// library whose slots answer the objects, which every handle into the
    /// library holds.
    pub fn object(&self, ctx: usize) -> Option<RawObject> {
        self.kind.object().then(|| RawObject {
            raw: ObjectRaw {
                table: self.as_ptr(),
                size: self.size(),
                ctx: core::ptr::without_provenance_mut(ctx),
            },
        })
    }
}

/// A provider's own slots -- `create` and `destroy`, `available` -- built
/// at run time, each calling a [`Serve`] handler with the provider's
/// number: what lets a provider whose kinds are served from descriptions
/// be built from a configuration and asked whether it can run.
///
/// Its slots and the reasons `available` gave live exactly as long as
/// this value: [`slots`](ServedProvider::slots) keeps it with the
/// provider's parts.
pub struct ServedProvider {
    // Each keeps its signature and its handler alive.
    _closures: Vec<Closure>,
    create: Option<(CreateFn, DestroyFn)>,
    available: Option<AvailableFn>,
}

/// [`ProviderInfo::available`](super::ProviderInfo::available)'s slot.
type AvailableFn = unsafe extern "C" fn(ctx: *mut c_void, reason: *mut Str) -> bool;

impl core::fmt::Debug for ServedProvider {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ServedProvider")
            .field("create", &self.create.is_some())
            .field("available", &self.available.is_some())
            .finish()
    }
}

impl ServedProvider {
    /// The slots of the provider `serve` knows as `provider`, made by
    /// `mechanism`: `create` and `destroy` when `create` is set
    /// ([`Serve::create`], [`Serve::destroy_instance`]), `available` when
    /// `available` is ([`Serve::available`]). A slot left out stays null:
    /// a provider that builds no instances, or one always available.
    pub fn new(
        provider: usize,
        create: bool,
        available: bool,
        serve: Arc<dyn Serve>,
        mechanism: &dyn Mechanism,
    ) -> Result<ServedProvider, TableError> {
        let make = |signature: CSignature, role: Role| -> Result<Closure, TableError> {
            mechanism.prepare(&signature)?.closure(SlotHandler {
                serve: Arc::clone(&serve),
                role,
            })
        };
        let mut closures = Vec::new();
        let mut served = ServedProvider {
            _closures: Vec::new(),
            create: None,
            available: None,
        };
        if create {
            let made = make(CSignature::create(), Role::Create(provider))?;
            let gone = make(
                CSignature::destroy_instance(),
                Role::DestroyInstance(provider),
            )?;
            // SAFETY: each code address is callable with exactly that
            // signature while its closure lives (the `Mechanism`
            // contract), and the closures live as long as `served`.
            served.create = Some(unsafe {
                (
                    core::mem::transmute::<unsafe extern "C" fn(), CreateFn>(made.code()),
                    core::mem::transmute::<unsafe extern "C" fn(), DestroyFn>(gone.code()),
                )
            });
            closures.push(made);
            closures.push(gone);
        }
        if available {
            let asked = make(
                CSignature::available(),
                Role::Available(provider, Arc::new(Reasons::default())),
            )?;
            // SAFETY: as above.
            served.available = Some(unsafe {
                core::mem::transmute::<unsafe extern "C" fn(), AvailableFn>(asked.code())
            });
            closures.push(asked);
        }
        served._closures = closures;
        Ok(served)
    }

    /// `builder` with these slots, keeping this value with the parts it
    /// builds.
    pub fn slots(self, builder: ProviderPartsBuilder) -> ProviderPartsBuilder {
        let mut builder = builder;
        if let Some((create, destroy)) = self.create {
            builder = builder.create(create).destroy(destroy);
        }
        if let Some(available) = self.available {
            builder = builder.available(available);
        }
        builder.keep(self)
    }

    /// Its `create` slot, or `None`.
    pub fn create_slot(&self) -> Option<CreateFn> {
        self.create.map(|(create, _)| create)
    }

    /// Its `destroy` slot, or `None`.
    pub fn destroy_slot(&self) -> Option<DestroyFn> {
        self.create.map(|(_, destroy)| destroy)
    }

    /// Its `available` slot, or `None`.
    pub fn available_slot(&self) -> Option<AvailableFn> {
        self.available
    }
}

/// Reads one argument of the shape `ty` at `at`.
///
/// # Safety
///
/// `at` addresses an argument of that shape, valid for the call.
unsafe fn read_arg<'a>(ty: &ArgType, at: *const c_void) -> Result<Arg<'a>, ProviderError> {
    // SAFETY (every arm): the caller's contract.
    unsafe {
        Ok(match ty {
            ArgType::Scalar(s) => match s {
                Scalar::Bool => Arg::Bool(at.cast::<u8>().read() != 0),
                Scalar::I8 => Arg::Int(at.cast::<i8>().read().into()),
                Scalar::I16 => Arg::Int(at.cast::<i16>().read().into()),
                Scalar::I32 => Arg::Int(at.cast::<i32>().read().into()),
                Scalar::I64 => Arg::Int(at.cast::<i64>().read()),
                Scalar::Isize => Arg::Int(at.cast::<isize>().read() as i64),
                Scalar::U8 => Arg::Uint(at.cast::<u8>().read().into()),
                Scalar::U16 => Arg::Uint(at.cast::<u16>().read().into()),
                Scalar::U32 => Arg::Uint(at.cast::<u32>().read().into()),
                Scalar::U64 => Arg::Uint(at.cast::<u64>().read()),
                Scalar::Usize => Arg::Uint(at.cast::<usize>().read() as u64),
                Scalar::F32 => Arg::Float(at.cast::<f32>().read().into()),
                Scalar::F64 => Arg::Float(at.cast::<f64>().read()),
                _ => return Err(ProviderError::from(Status::GUATIAO_ERR_UNSUPPORTED)),
            },
            ArgType::Str => {
                let bytes: &[u8] = at.cast::<Str<'a>>().read().into();
                Arg::Str(core::str::from_utf8(bytes).map_err(|_| {
                    ProviderError::new(Status::GUATIAO_ERR_BAD_VALUE, "an argument is not UTF-8")
                })?)
            }
            ArgType::Bytes => Arg::Bytes(at.cast::<Bytes<'a>>().read().into()),
            ArgType::BytesMut => Arg::Buffer(at.cast::<BytesMut<'a>>().read().into()),
            ArgType::Tree {
                tree,
                pass,
                nullable,
            } => {
                let p = at.cast::<*mut c_void>().read();
                match (tree, pass) {
                    (Tree::Value, Pass::Borrowed) if *nullable => {
                        Arg::Value(value_opt(p.cast::<Value>()))
                    }
                    (Tree::Value, Pass::Borrowed) => Arg::Value(Some(value_arg(p.cast())?)),
                    (Tree::Map, Pass::Borrowed) => Arg::Map(map_arg(p.cast())?),
                    (Tree::List, Pass::Borrowed) => Arg::List(list_arg(p.cast())?),
                    (Tree::Value, Pass::Lent) => Arg::LentValue(value_mut_arg(p.cast())?),
                    (Tree::Map, Pass::Lent) => Arg::LentMap(map_mut_arg(p.cast())?),
                    (Tree::List, Pass::Lent) => Arg::LentList(list_mut_arg(p.cast())?),
                    // Taken trees were read before anything else.
                    _ => return Err(ProviderError::from(Status::GUATIAO_ERR_INTERNAL)),
                }
            }
            ArgType::Object {
                pass: Pass::Lent, ..
            } => {
                let raw = at.cast::<*const ObjectRaw>().read();
                Arg::LentObject(LentObject {
                    raw: raw.as_ref().ok_or_else(|| {
                        ProviderError::new(Status::GUATIAO_ERR_NULL, "no object was lent")
                    })?,
                })
            }
            _ => return Err(ProviderError::from(Status::GUATIAO_ERR_INTERNAL)),
        })
    }
}

/// Whether an argument is handed over: read before anything else, so an
/// early refusal still frees it.
fn is_taken(ty: &ArgType) -> bool {
    matches!(
        ty,
        ArgType::Tree {
            pass: Pass::Taken,
            ..
        } | ArgType::Object {
            pass: Pass::Taken,
            ..
        }
    )
}

/// Takes ownership of a handed-over argument at `at`.
///
/// # Safety
///
/// `at` addresses an argument of that shape the caller gave up.
unsafe fn take_arg<'a>(ty: &ArgType, at: *const c_void) -> Result<Arg<'a>, ProviderError> {
    // SAFETY (every arm): the caller's contract.
    unsafe {
        Ok(match ty {
            ArgType::Tree { tree, .. } => {
                let p = at.cast::<*mut c_void>().read();
                match tree {
                    Tree::Value => Arg::TakenValue(value_owned(p.cast())?),
                    Tree::Map => Arg::TakenMap(map_owned(p.cast())?),
                    Tree::List => Arg::TakenList(list_owned(p.cast())?),
                }
            }
            _ => Arg::Object(RawObject::from_raw(at.cast::<ObjectRaw>().read())),
        })
    }
}

/// One served slot called: reads its arguments from the call's array,
/// calls the handler, writes the answer or the error.
///
/// # Safety
///
/// `args` is the argument array of a call to `kind`'s slot `slot`, as
/// [`SlotHandler::call`] takes one: a pointer per argument (`ctx` first, then
/// the slot's arguments, `out` if it answers, `err` if it can fail), each
/// addressing an argument of the slot's described shape.
pub(crate) unsafe fn dispatch(
    serve: &dyn Serve,
    kind: &KindDescription,
    slot: usize,
    args: *const *mut c_void,
) -> Status {
    let s = &kind.slots()[slot];
    let n = s.args().len();
    // SAFETY: the caller's contract, for every read of `args` below.
    let at = |i: usize| unsafe { args.add(i).read().cast_const() };
    // SAFETY: as above: the first argument is `ctx`.
    let ctx = unsafe { at(0).cast::<*mut c_void>().read() };
    let out = if s.answer().is_some() {
        // SAFETY: as above.
        unsafe { at(1 + n).cast::<*mut c_void>().read() }
    } else {
        core::ptr::null_mut()
    };
    let err = if s.fallible() {
        let i = 1 + n + usize::from(s.answer().is_some());
        // SAFETY: as above.
        unsafe { at(i).cast::<*mut ProviderError>().read() }
    } else {
        core::ptr::null_mut()
    };
    catch(|| {
        // Handed-over arguments first, so a refusal below drops them.
        let mut taken: Vec<Option<Arg<'_>>> = Vec::with_capacity(n);
        let mut refused = None;
        for (i, a) in s.args().iter().enumerate() {
            if is_taken(a.ty()) {
                // SAFETY: the caller's contract.
                match unsafe { take_arg(a.ty(), at(1 + i)) } {
                    Ok(arg) => taken.push(Some(arg)),
                    Err(e) => {
                        taken.push(None);
                        refused.get_or_insert(e);
                    }
                }
            } else {
                taken.push(None);
            }
        }
        let mut read = Vec::with_capacity(n);
        if refused.is_none() {
            for (i, a) in s.args().iter().enumerate() {
                if let Some(arg) = taken[i].take() {
                    read.push(arg);
                    continue;
                }
                // SAFETY: the caller's contract.
                match unsafe { read_arg(a.ty(), at(1 + i)) } {
                    Ok(arg) => read.push(arg),
                    Err(e) => {
                        refused = Some(e);
                        break;
                    }
                }
            }
        }
        let answered = match refused {
            Some(e) => Err(e),
            None => {
                drop(taken);
                serve.call(ctx.addr(), kind, slot, read)
            }
        };
        // SAFETY: `out` and `err` as the slot's interface gives them.
        unsafe { answer(s, answered, out, err) }
    })
}

/// Writes what a handler answered through the slot's `out`, or its error
/// through `err`.
///
/// # Safety
///
/// `out` is null or the slot's out slot of its described answer type,
/// holding a carrier for a tree; `err` is null or writable.
unsafe fn answer(
    s: &SlotDescription,
    answered: Result<Answer, ProviderError>,
    out: *mut c_void,
    err: *mut ProviderError,
) -> Status {
    let written = answered.and_then(|a| {
        // SAFETY: forwarded.
        unsafe { write_answer(s.answer(), s.sensitive(), a, out) }
    });
    match written {
        Ok(status) => status,
        Err(mut e) => {
            // An error that says OK would read as an answer never written.
            if e.status == Status::GUATIAO_OK {
                e.status = Status::GUATIAO_ERR_INTERNAL;
            }
            if s.fallible() {
                // SAFETY: the caller's contract.
                unsafe { write_err(err, e) }
            } else {
                e.status
            }
        }
    }
}

fn wrong(answer: &Answer, want: &str) -> ProviderError {
    ProviderError::new(
        Status::GUATIAO_ERR_WRONG_KIND,
        &format!(
            "the provider answered {} where the kind answers {want}",
            answer.what()
        ),
    )
}

fn out_of_range(scalar: Scalar) -> ProviderError {
    ProviderError::new(
        Status::GUATIAO_ERR_BAD_VALUE,
        &format!("the provider's answer does not fit `{}`", scalar.name()),
    )
}

/// The answer as `T`, from whatever number or value it holds.
fn number<T>(a: Answer, scalar: Scalar) -> Result<T, ProviderError>
where
    T: TryFrom<i64> + TryFrom<u64> + FromValue,
{
    match a {
        Answer::Int(n) => T::try_from(n).map_err(|_| out_of_range(scalar)),
        Answer::Uint(n) => T::try_from(n).map_err(|_| out_of_range(scalar)),
        Answer::Value(v) => T::from_value(&v).map_err(|_| out_of_range(scalar)),
        other => Err(wrong(&other, scalar.name())),
    }
}

/// # Safety
///
/// `out` is null or addresses the slot's out slot for `ty`.
unsafe fn write_scalar(
    scalar: Scalar,
    a: Answer,
    out: *mut c_void,
) -> Result<Status, ProviderError> {
    // SAFETY (every arm): the caller's contract.
    unsafe {
        Ok(match scalar {
            Scalar::Bool => match a {
                Answer::Bool(b) => write_out(out.cast::<bool>(), b),
                Answer::Value(v) => write_out(
                    out.cast::<bool>(),
                    bool::from_value(&v).map_err(|_| out_of_range(scalar))?,
                ),
                other => return Err(wrong(&other, "a bool")),
            },
            Scalar::I8 => write_out(out.cast::<i8>(), number(a, scalar)?),
            Scalar::I16 => write_out(out.cast::<i16>(), number(a, scalar)?),
            Scalar::I32 => write_out(out.cast::<i32>(), number(a, scalar)?),
            Scalar::I64 => write_out(out.cast::<i64>(), number(a, scalar)?),
            Scalar::Isize => write_out(out.cast::<isize>(), number(a, scalar)?),
            Scalar::U8 => write_out(out.cast::<u8>(), number(a, scalar)?),
            Scalar::U16 => write_out(out.cast::<u16>(), number(a, scalar)?),
            Scalar::U32 => write_out(out.cast::<u32>(), number(a, scalar)?),
            Scalar::U64 => write_out(out.cast::<u64>(), number(a, scalar)?),
            Scalar::Usize => write_out(out.cast::<usize>(), number(a, scalar)?),
            Scalar::F32 | Scalar::F64 => {
                let f = match a {
                    Answer::Float(f) => f,
                    Answer::Int(n) => n as f64,
                    Answer::Uint(n) => n as f64,
                    Answer::Value(v) => f64::from_value(&v).map_err(|_| out_of_range(scalar))?,
                    other => return Err(wrong(&other, "a float")),
                };
                if scalar == Scalar::F32 {
                    write_out(out.cast::<f32>(), f as f32)
                } else {
                    write_out(out.cast::<f64>(), f)
                }
            }
            _ => return Err(ProviderError::from(Status::GUATIAO_ERR_UNSUPPORTED)),
        })
    }
}

/// # Safety
///
/// As [`answer`].
unsafe fn write_answer(
    ty: Option<&AnswerType>,
    sensitive: bool,
    a: Answer,
    out: *mut c_void,
) -> Result<Status, ProviderError> {
    let Some(ty) = ty else {
        return Ok(Status::GUATIAO_OK);
    };
    // Where a sensitive slot's answer goes when its caller named nothing.
    let fallback = if sensitive {
        Alloc::wiping()
    } else {
        Alloc::rust()
    };
    // SAFETY (every arm): the caller's contract.
    unsafe {
        Ok(match ty {
            AnswerType::Scalar(scalar) => write_scalar(*scalar, a, out)?,
            AnswerType::Text => {
                let mut text = match a {
                    Answer::Text(t) => t,
                    Answer::Value(mut v) => {
                        let read = String::from_value(&v);
                        if sensitive {
                            crate::value::Wipe::wipe(&mut v);
                        }
                        read.map_err(|_| wrong(&Answer::Value(v), "text"))?
                    }
                    other => return Err(wrong(&other, "text")),
                };
                let answered = if sensitive {
                    sensitive_text(&text)
                } else {
                    Text::new(&text)
                };
                if sensitive {
                    crate::value::Wipe::wipe(&mut text);
                }
                write_out(out.cast::<Text>(), answered)
            }
            AnswerType::Tree(Tree::Map) => {
                let map = match a {
                    Answer::Map(m) => m,
                    Answer::Value(v) => Map::try_from(v)
                        .map_err(|_| ProviderError::new(Status::GUATIAO_ERR_WRONG_KIND, "the provider answered a value that is not a map where the kind answers a map"))?,
                    other => return Err(wrong(&other, "a map")),
                };
                if out.is_null() {
                    return Ok(Status::GUATIAO_ERR_NULL);
                }
                let home = return_alloc_or(out.cast_const().cast::<Map>(), fallback);
                write_out(out.cast::<Map>(), map_ret(map, home)?)
            }
            AnswerType::Tree(Tree::List) => {
                let list = match a {
                    Answer::List(l) => l,
                    Answer::Value(v) => List::try_from(v)
                        .map_err(|_| ProviderError::new(Status::GUATIAO_ERR_WRONG_KIND, "the provider answered a value that is not a list where the kind answers a list"))?,
                    other => return Err(wrong(&other, "a list")),
                };
                if out.is_null() {
                    return Ok(Status::GUATIAO_ERR_NULL);
                }
                let home = return_alloc_or(out.cast_const().cast::<List>(), fallback);
                write_out(out.cast::<List>(), list_ret(list, home)?)
            }
            AnswerType::Tree(Tree::Value) => {
                let value = match a {
                    Answer::Value(v) => v,
                    Answer::Map(m) => Value::from(m),
                    Answer::List(l) => Value::from(l),
                    Answer::Bool(b) => Value::from(b),
                    Answer::Int(n) => Value::from(n),
                    Answer::Uint(n) => Value::from(n),
                    Answer::Float(f) => Value::from(
                        crate::value::types::Number::try_from(f).map_err(ProviderError::from)?,
                    ),
                    Answer::Text(t) => Value::from(t.as_str()),
                    other => return Err(wrong(&other, "a value")),
                };
                if out.is_null() {
                    return Ok(Status::GUATIAO_ERR_NULL);
                }
                let home = return_alloc_or(out.cast_const().cast::<Value>(), fallback);
                write_out(out.cast::<Value>(), value_ret(value, home)?)
            }
            AnswerType::Object { .. } => match a {
                Answer::Object(object) => {
                    if out.is_null() {
                        // Dropped: destroyed, since nobody can receive it.
                        drop(object);
                        return Ok(Status::GUATIAO_ERR_NULL);
                    }
                    write_out(out.cast::<ObjectRaw>(), object.into_raw())
                }
                other => return Err(wrong(&other, "an object")),
            },
        })
    }
}

/// How many of `kind`'s generations a table of it declares, checked as
/// every door into a table checks it ([`generations_declared`]); `words`
/// is `kind`'s [`generation_words`](KindDescription::generation_words).
///
/// # Safety
///
/// `table` addresses `size` readable bytes, at least `kind`'s floor.
unsafe fn generations_in(
    kind: &KindDescription,
    words: &[(usize, u32)],
    table: *const c_void,
    size: usize,
) -> Result<usize, KindMismatch> {
    if words.is_empty() {
        return Ok(1);
    }
    // SAFETY: forwarded.
    unsafe {
        generations_declared(
            table,
            size,
            kind.name(),
            kind.floor(),
            kind.size(),
            words,
            false,
        )
    }
}

// --- objects ------------------------------------------------------------------

/// An object handed over through a slot: its table, size and `ctx`, owned.
/// Dropping it calls the table's `destroy` once.
#[derive(Debug)]
pub struct RawObject {
    raw: ObjectRaw,
}

// SAFETY: an object crosses the C ABI to whichever thread calls next; its
// kind's contract is one caller at a time, which an owner gives.
unsafe impl Send for RawObject {}

impl RawObject {
    /// Takes ownership of an object a C caller handed over.
    ///
    /// # Safety
    ///
    /// `raw.table` is null or addresses `raw.size` readable bytes of an
    /// object kind's table (a header, then `destroy`) valid while the
    /// object lives; `ctx` is what its slots take; nothing else destroys it.
    pub unsafe fn from_raw(raw: ObjectRaw) -> RawObject {
        RawObject { raw }
    }

    /// Gives the object up without destroying it.
    pub fn into_raw(self) -> ObjectRaw {
        let this = ManuallyDrop::new(self);
        this.raw
    }

    /// The table, size and `ctx`.
    pub fn as_raw(&self) -> &ObjectRaw {
        &self.raw
    }

    /// Lends the object to a slot that takes a lent one: it stays this
    /// owner's, which outlives the lend.
    pub fn lend(&self) -> LentObject<'_> {
        LentObject { raw: &self.raw }
    }

    /// Calls slot `slot` of the object through `caller`, whose kind it must
    /// be.
    pub fn call(
        &mut self,
        caller: &Caller,
        slot: usize,
        args: Vec<Arg<'_>>,
    ) -> Result<Answer, ProviderError> {
        // SAFETY: an owned object's table and `ctx`, by `from_raw`'s
        // contract; `call` checks the header against the kind.
        unsafe { caller.call_raw(self.raw.table, self.raw.size, self.raw.ctx, slot, args) }
    }

    /// How many of `caller`'s kind's generations the object's table
    /// declares, the table checked as a call checks it: 1 for one built as
    /// the kind was born.
    pub fn generations(&self, caller: &Caller) -> Result<usize, ProviderError> {
        // SAFETY: an owned object's table, by `from_raw`'s contract.
        unsafe { caller.declared(self.raw.table, self.raw.size) }.map(|(_, g)| g)
    }

    /// Whether the object's table fills slot `slot` of `caller`'s kind: the
    /// table is of the kind, as a call checks it, reaches the slot and
    /// does not leave it null. No for a slot of a generation the table was
    /// built before, as calling it answers `GUATIAO_ERR_UNSUPPORTED`.
    pub fn implements(&self, caller: &Caller, slot: usize) -> bool {
        // SAFETY: an owned object's table, by `from_raw`'s contract.
        unsafe { caller.implements_raw(self.raw.table, self.raw.size, slot) }
    }
}

impl Drop for RawObject {
    fn drop(&mut self) {
        let raw = self.raw;
        if raw.table.is_null() || raw.size < size_of::<KindHeader>() + size_of::<usize>() {
            return;
        }
        // SAFETY: an object kind's table holds `destroy` right after its
        // header, by `from_raw`'s contract; a null one is skipped.
        let destroy = unsafe {
            raw.table
                .cast::<u8>()
                .add(size_of::<KindHeader>())
                .cast::<Option<unsafe extern "C" fn(*mut c_void)>>()
                .read_unaligned()
        };
        if let Some(destroy) = destroy {
            // SAFETY: the object's own `destroy`, called once, here.
            unsafe { destroy(raw.ctx) };
        }
    }
}

/// An object lent for one call: called, never destroyed or kept.
#[derive(Debug, Clone, Copy)]
pub struct LentObject<'a> {
    raw: &'a ObjectRaw,
}

impl<'a> LentObject<'a> {
    /// Lends an object a caller holds.
    ///
    /// # Safety
    ///
    /// As [`RawObject::from_raw`], for `'a`, without the ownership.
    pub unsafe fn from_raw(raw: &'a ObjectRaw) -> LentObject<'a> {
        LentObject { raw }
    }

    /// The table, size and `ctx`.
    pub fn as_raw(&self) -> &'a ObjectRaw {
        self.raw
    }

    /// Calls slot `slot` of the lent object through `caller`.
    pub fn call(
        &self,
        caller: &Caller,
        slot: usize,
        args: Vec<Arg<'_>>,
    ) -> Result<Answer, ProviderError> {
        // SAFETY: a lent object's table and `ctx`, by `from_raw`'s contract.
        unsafe { caller.call_raw(self.raw.table, self.raw.size, self.raw.ctx, slot, args) }
    }

    /// How many of `caller`'s kind's generations the lent object's table
    /// declares: as [`RawObject::generations`].
    pub fn generations(&self, caller: &Caller) -> Result<usize, ProviderError> {
        // SAFETY: a lent object's table, by `from_raw`'s contract.
        unsafe { caller.declared(self.raw.table, self.raw.size) }.map(|(_, g)| g)
    }

    /// Whether the lent object's table fills slot `slot` of `caller`'s
    /// kind: as [`RawObject::implements`].
    pub fn implements(&self, caller: &Caller, slot: usize) -> bool {
        // SAFETY: a lent object's table, by `from_raw`'s contract.
        unsafe { caller.implements_raw(self.raw.table, self.raw.size, slot) }
    }

    /// Runs `f` with a handle on the lent object that another thread may
    /// call while `f` runs (an engine's own thread, while this one waits),
    /// and that refuses every call once `f` returns.
    pub fn share<R>(&self, f: impl FnOnce(LentHandle) -> R) -> R {
        let cell = Arc::new(std::sync::RwLock::new(Lend(Some(*self.raw))));
        let answer = f(LentHandle {
            cell: Arc::clone(&cell),
        });
        // A call in flight holds the read side: the lend ends after it.
        cell.write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .0 = None;
        answer
    }
}

/// A lent object, callable from any thread until the lend that made it
/// ends ([`LentObject::share`]); every call after answers
/// `GUATIAO_ERR_GONE`.
#[derive(Debug, Clone)]
pub struct LentHandle {
    cell: Arc<std::sync::RwLock<Lend>>,
}

/// The lent object while the lend lasts.
#[derive(Debug)]
struct Lend(Option<ObjectRaw>);

// SAFETY: the object is the lender's for the length of its call, and the
// lender waits while another thread calls it; once the lend ends nothing
// is read through it.
unsafe impl Send for Lend {}
// SAFETY: as above.
unsafe impl Sync for Lend {}

impl LentHandle {
    /// Calls slot `slot` of the lent object through `caller`, or answers
    /// `GUATIAO_ERR_GONE` after the lend.
    pub fn call(
        &self,
        caller: &Caller,
        slot: usize,
        args: Vec<Arg<'_>>,
    ) -> Result<Answer, ProviderError> {
        let lent = self
            .cell
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(raw) = lent.0 else {
            return Err(ProviderError::new(
                Status::GUATIAO_ERR_GONE,
                "the object was lent for a call that has returned",
            ));
        };
        // SAFETY: the lent object's table and `ctx`, alive while the lend
        // lasts, which the read side held across the call guarantees.
        unsafe { caller.call_raw(raw.table, raw.size, raw.ctx, slot, args) }
    }

    /// How many of `caller`'s kind's generations the lent object's table
    /// declares, as [`RawObject::generations`]; `GUATIAO_ERR_GONE` after
    /// the lend.
    pub fn generations(&self, caller: &Caller) -> Result<usize, ProviderError> {
        self.lend(|lent| match lent {
            Some(lent) => lent.generations(caller),
            None => Err(ProviderError::new(
                Status::GUATIAO_ERR_GONE,
                "the object was lent for a call that has returned",
            )),
        })
    }

    /// Whether the lent object's table fills slot `slot` of `caller`'s
    /// kind, as [`RawObject::implements`]; no after the lend.
    pub fn implements(&self, caller: &Caller, slot: usize) -> bool {
        self.lend(|lent| lent.is_some_and(|lent| lent.implements(caller, slot)))
    }

    /// The lent object, passed on to a slot that takes a lent object, for
    /// as long as `f` runs. `None` after the lend.
    pub fn lend<R>(&self, f: impl FnOnce(Option<LentObject<'_>>) -> R) -> R {
        let lent = self
            .cell
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        f(lent.0.as_ref().map(|raw| LentObject { raw }))
    }
}

// --- the calling side -----------------------------------------------------------

/// Calls any table of one described kind: its slots' signatures, prepared
/// once by a [`Mechanism`].
pub struct Caller {
    kind: Arc<KindDescription>,
    interfaces: Vec<Arc<dyn Prepared>>,
    /// The kind's generation words, where each sits and its hash, read
    /// once: every call checks a table's against them.
    words: Vec<(usize, u32)>,
}

impl core::fmt::Debug for Caller {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Caller")
            .field("kind", &self.kind.name())
            .finish()
    }
}

/// One argument's storage for a call.
enum Cell<'a> {
    U8(u8),
    I8(i8),
    I16(i16),
    I32(i32),
    I64(i64),
    Isize(isize),
    U16(u16),
    U32(u32),
    U64(u64),
    Usize(usize),
    F32(f32),
    F64(f64),
    Str(Str<'a>),
    Bytes(Bytes<'a>),
    BytesMut(BytesMut<'a>),
    Ptr(*mut c_void),
    Object(ObjectRaw),
}

impl Cell<'_> {
    fn address(&mut self) -> *mut c_void {
        match self {
            Cell::U8(v) => (v as *mut u8).cast(),
            Cell::I8(v) => (v as *mut i8).cast(),
            Cell::I16(v) => (v as *mut i16).cast(),
            Cell::I32(v) => (v as *mut i32).cast(),
            Cell::I64(v) => (v as *mut i64).cast(),
            Cell::Isize(v) => (v as *mut isize).cast(),
            Cell::U16(v) => (v as *mut u16).cast(),
            Cell::U32(v) => (v as *mut u32).cast(),
            Cell::U64(v) => (v as *mut u64).cast(),
            Cell::Usize(v) => (v as *mut usize).cast(),
            Cell::F32(v) => (v as *mut f32).cast(),
            Cell::F64(v) => (v as *mut f64).cast(),
            Cell::Str(v) => (v as *mut Str<'_>).cast(),
            Cell::Bytes(v) => (v as *mut Bytes<'_>).cast(),
            Cell::BytesMut(v) => (v as *mut BytesMut<'_>).cast(),
            Cell::Ptr(v) => (v as *mut *mut c_void).cast(),
            Cell::Object(v) => (v as *mut ObjectRaw).cast(),
        }
    }
}

fn mismatch(i: usize, want: &str) -> ProviderError {
    ProviderError::new(
        Status::GUATIAO_ERR_WRONG_KIND,
        &format!("argument {i} is not {want}"),
    )
}

fn narrow<T: TryFrom<i64> + TryFrom<u64>>(
    arg: &Arg<'_>,
    i: usize,
    s: Scalar,
) -> Result<T, ProviderError> {
    let fits = || {
        ProviderError::new(
            Status::GUATIAO_ERR_BAD_VALUE,
            &format!("argument {i} does not fit `{}`", s.name()),
        )
    };
    match arg {
        Arg::Int(n) => T::try_from(*n).map_err(|_| fits()),
        Arg::Uint(n) => T::try_from(*n).map_err(|_| fits()),
        _ => Err(mismatch(i, "a number")),
    }
}

/// What a tree or object argument becomes for the call, and what is done
/// after it. A handed-over one is dropped here only when the call never
/// happened; once it is made, the callee owns it.
enum Pending<'a> {
    Nothing,
    Moved(Value),
    MovedMap(Map),
    MovedList(List),
    Object(RawObject),
    /// Lent: settled into its home after the call.
    LentValue(&'a mut Value, Alloc),
    LentMap(&'a mut Map, Alloc),
    LentList(&'a mut List, Alloc),
}

impl Caller {
    /// Prepares every slot of `kind` with `mechanism`.
    pub fn new(
        kind: Arc<KindDescription>,
        mechanism: &dyn Mechanism,
    ) -> Result<Caller, TableError> {
        carried(&kind)?;
        let mut interfaces = Vec::new();
        for i in 0..kind.slots().len() {
            interfaces.push(mechanism.prepare(&CSignature::of_slot(&kind, i)?)?);
        }
        let words = kind.generation_words();
        Ok(Caller {
            kind,
            interfaces,
            words,
        })
    }

    /// The kind it calls.
    pub fn kind(&self) -> &Arc<KindDescription> {
        &self.kind
    }

    /// The size a table of this kind declares and how many of the kind's
    /// generations it declares, the table checked as every call checks it.
    ///
    /// # Safety
    ///
    /// As [`call_raw`](Self::call_raw).
    unsafe fn declared(
        &self,
        table: *const c_void,
        size: usize,
    ) -> Result<(usize, usize), ProviderError> {
        let kind = &*self.kind;
        if table.is_null() || size < size_of::<KindHeader>() {
            return Err(ProviderError::new(Status::GUATIAO_ERR_NULL, "no table"));
        }
        // SAFETY: the caller's contract: at least the header is readable.
        let header = unsafe { table.cast::<KindHeader>().read_unaligned() };
        if header.floor_hash != kind.floor_hash() {
            return Err(ProviderError::new(
                Status::GUATIAO_ERR_WRONG_KIND,
                "the table was not built for this kind",
            ));
        }
        // The table's own size and the one given: the smaller covers every
        // slot the kind was born with, ends where a generation ends, and
        // holds each generation's word as the kind says, or the table is
        // refused.
        let declared = (header.struct_size as usize).min(size);
        if declared < kind.floor() {
            return Err(ProviderError::new(
                Status::GUATIAO_ERR_WRONG_KIND,
                &format!(
                    "the table is {declared} bytes, smaller than the {} bytes of the kind's",
                    kind.floor()
                ),
            ));
        }
        // SAFETY: `declared` readable bytes by the caller's contract, at
        // least the floor.
        let generations = unsafe { generations_in(kind, &self.words, table, declared) }
            .map_err(|why| ProviderError::new(Status::GUATIAO_ERR_WRONG_KIND, &why.to_string()))?;
        Ok((declared, generations))
    }

    /// Whether a table of this kind fills slot `slot`: the table checked as
    /// a call checks it, reaching the slot, which is not null.
    ///
    /// # Safety
    ///
    /// As [`call_raw`](Self::call_raw).
    unsafe fn implements_raw(&self, table: *const c_void, size: usize, slot: usize) -> bool {
        if slot >= self.kind.slots().len() {
            return false;
        }
        // SAFETY: forwarded.
        let Ok((declared, _)) = (unsafe { self.declared(table, size) }) else {
            return false;
        };
        let word = self.kind.word_of(slot);
        if size_of::<KindHeader>() + (word + 1) * size_of::<usize>() > declared {
            return false;
        }
        // SAFETY: within the declared size, a pointer-sized slot.
        let f = unsafe {
            table
                .cast::<u8>()
                .add(size_of::<KindHeader>() + word * size_of::<usize>())
                .cast::<Option<unsafe extern "C" fn()>>()
                .read_unaligned()
        };
        f.is_some()
    }

    /// Calls slot `slot` of a table of this kind.
    ///
    /// The table's header must carry the kind's floor hash and a size
    /// reaching the slot; a slot the table leaves null answers
    /// `GUATIAO_ERR_UNSUPPORTED`, the caller choosing a default. Arguments
    /// must match the slot's description in number and shape.
    ///
    /// # Safety
    ///
    /// `table` is null or addresses `size` readable bytes of a table built
    /// for this kind, valid for the call; `ctx` is what its slots take.
    pub unsafe fn call_raw(
        &self,
        table: *const c_void,
        size: usize,
        ctx: *mut c_void,
        slot: usize,
        mut args: Vec<Arg<'_>>,
    ) -> Result<Answer, ProviderError> {
        let kind = &*self.kind;
        let Some(s) = kind.slots().get(slot) else {
            return Err(ProviderError::new(
                Status::GUATIAO_ERR_NOT_FOUND,
                "the kind has no such slot",
            ));
        };
        // SAFETY: forwarded.
        let (declared, _) = unsafe { self.declared(table, size) }?;
        let word = kind.word_of(slot);
        let end = size_of::<KindHeader>() + (word + 1) * size_of::<usize>();
        if end > declared {
            return Err(ProviderError::new(
                Status::GUATIAO_ERR_UNSUPPORTED,
                &format!(
                    "the table ends before `{}`, of generation {}: it was built before the kind \
                     grew it",
                    s.name(),
                    s.since()
                ),
            ));
        }
        // SAFETY: within the declared size, a pointer-sized slot.
        let f = unsafe {
            table
                .cast::<u8>()
                .add(size_of::<KindHeader>() + word * size_of::<usize>())
                .cast::<Option<unsafe extern "C" fn()>>()
                .read_unaligned()
        };
        let Some(f) = f else {
            return Err(ProviderError::new(
                Status::GUATIAO_ERR_UNSUPPORTED,
                &format!("the table does not fill `{}`", s.name()),
            ));
        };
        if args.len() != s.args().len() {
            return Err(ProviderError::new(
                Status::GUATIAO_ERR_BAD_VALUE,
                &format!(
                    "`{}` takes {} arguments, and {} were given",
                    s.name(),
                    s.args().len(),
                    args.len()
                ),
            ));
        }
        let Some(interface) = self.interfaces.get(slot) else {
            return Err(ProviderError::from(Status::GUATIAO_ERR_INTERNAL));
        };

        // Every argument's storage, laid out before any address is taken.
        let mut cells: Vec<Cell<'_>> = Vec::with_capacity(s.args().len() + 3);
        let mut pending: Vec<Pending<'_>> = Vec::with_capacity(s.args().len());
        cells.push(Cell::Ptr(ctx));
        for (i, (a, d)) in args.iter_mut().zip(s.args()).enumerate() {
            let taken = core::mem::replace(a, Arg::Bool(false));
            let (cell, after) = match (d.ty(), taken) {
                (ArgType::Scalar(sc), arg) => (
                    match sc {
                        Scalar::Bool => match arg {
                            Arg::Bool(b) => Cell::U8(u8::from(b)),
                            _ => return Err(mismatch(i, "a bool")),
                        },
                        Scalar::I8 => Cell::I8(narrow(&arg, i, *sc)?),
                        Scalar::I16 => Cell::I16(narrow(&arg, i, *sc)?),
                        Scalar::I32 => Cell::I32(narrow(&arg, i, *sc)?),
                        Scalar::I64 => Cell::I64(narrow(&arg, i, *sc)?),
                        Scalar::Isize => Cell::Isize(narrow(&arg, i, *sc)?),
                        Scalar::U8 => Cell::U8(narrow(&arg, i, *sc)?),
                        Scalar::U16 => Cell::U16(narrow(&arg, i, *sc)?),
                        Scalar::U32 => Cell::U32(narrow(&arg, i, *sc)?),
                        Scalar::U64 => Cell::U64(narrow(&arg, i, *sc)?),
                        Scalar::Usize => Cell::Usize(narrow(&arg, i, *sc)?),
                        Scalar::F32 | Scalar::F64 => {
                            let f = match arg {
                                Arg::Float(f) => f,
                                Arg::Int(n) => n as f64,
                                Arg::Uint(n) => n as f64,
                                _ => return Err(mismatch(i, "a number")),
                            };
                            if *sc == Scalar::F32 {
                                Cell::F32(f as f32)
                            } else {
                                Cell::F64(f)
                            }
                        }
                        _ => return Err(ProviderError::from(Status::GUATIAO_ERR_UNSUPPORTED)),
                    },
                    Pending::Nothing,
                ),
                (ArgType::Str, Arg::Str(t)) => (Cell::Str(Str::new(t)), Pending::Nothing),
                (ArgType::Bytes, Arg::Bytes(b)) => (Cell::Bytes(Bytes::new(b)), Pending::Nothing),
                (ArgType::BytesMut, Arg::Buffer(b)) => {
                    (Cell::BytesMut(BytesMut::new(b)), Pending::Nothing)
                }
                (
                    ArgType::Tree {
                        tree,
                        pass,
                        nullable,
                    },
                    arg,
                ) => match (tree, pass, arg) {
                    (Tree::Value, Pass::Borrowed, Arg::Value(v)) => {
                        if v.is_none() && !nullable {
                            return Err(mismatch(i, "a value"));
                        }
                        (
                            Cell::Ptr(v.map_or(core::ptr::null_mut(), |v| {
                                (v as *const Value).cast_mut().cast()
                            })),
                            Pending::Nothing,
                        )
                    }
                    (Tree::Map, Pass::Borrowed, Arg::Map(m)) => (
                        Cell::Ptr((m as *const Map).cast_mut().cast()),
                        Pending::Nothing,
                    ),
                    (Tree::List, Pass::Borrowed, Arg::List(l)) => (
                        Cell::Ptr((l as *const List).cast_mut().cast()),
                        Pending::Nothing,
                    ),
                    (Tree::Value, Pass::Taken, Arg::TakenValue(v)) => {
                        (Cell::Ptr(core::ptr::null_mut()), Pending::Moved(v))
                    }
                    (Tree::Map, Pass::Taken, Arg::TakenMap(m)) => {
                        (Cell::Ptr(core::ptr::null_mut()), Pending::MovedMap(m))
                    }
                    (Tree::List, Pass::Taken, Arg::TakenList(l)) => {
                        (Cell::Ptr(core::ptr::null_mut()), Pending::MovedList(l))
                    }
                    (Tree::Value, Pass::Lent, Arg::LentValue(v)) => {
                        let home = lent_home(&*v);
                        (
                            Cell::Ptr(core::ptr::null_mut()),
                            Pending::LentValue(v, home),
                        )
                    }
                    (Tree::Map, Pass::Lent, Arg::LentMap(m)) => {
                        let home = lent_home(&*m);
                        (Cell::Ptr(core::ptr::null_mut()), Pending::LentMap(m, home))
                    }
                    (Tree::List, Pass::Lent, Arg::LentList(l)) => {
                        let home = lent_home(&*l);
                        (Cell::Ptr(core::ptr::null_mut()), Pending::LentList(l, home))
                    }
                    _ => return Err(mismatch(i, "the tree the slot takes")),
                },
                (
                    ArgType::Object {
                        pass: Pass::Taken, ..
                    },
                    Arg::Object(o),
                ) => (Cell::Object(*o.as_raw()), Pending::Object(o)),
                (ArgType::Object { .. }, Arg::LentObject(o)) => (
                    Cell::Ptr((o.raw as *const ObjectRaw).cast_mut().cast()),
                    Pending::Nothing,
                ),
                _ => return Err(mismatch(i, "what the slot takes")),
            };
            cells.push(cell);
            pending.push(after);
        }
        // Trees: their addresses, now that nothing moves them again.
        for (k, p) in pending.iter_mut().enumerate() {
            let at = match p {
                Pending::Nothing | Pending::Object(_) => continue,
                Pending::Moved(v) => (v as *mut Value).cast(),
                Pending::MovedMap(m) => (m as *mut Map).cast(),
                Pending::MovedList(l) => (l as *mut List).cast(),
                Pending::LentValue(v, _) => (*v as *mut Value).cast(),
                Pending::LentMap(m, _) => (*m as *mut Map).cast(),
                Pending::LentList(l, _) => (*l as *mut List).cast(),
            };
            cells[1 + k] = Cell::Ptr(at);
        }
        // The answer's storage: a carrier in this side's allocator, the
        // wiping one for a slot its kind marks sensitive.
        let home = if s.sensitive() {
            Alloc::wiping()
        } else {
            Alloc::rust()
        };
        let mut out = Out::for_answer(s.answer(), home)?;
        if let Some(at) = out.address() {
            cells.push(Cell::Ptr(at));
        }
        let mut err = ProviderError::none();
        if s.fallible() {
            cells.push(Cell::Ptr((&mut err as *mut ProviderError).cast()));
        }
        let addresses: Vec<*mut c_void> = cells.iter_mut().map(Cell::address).collect();
        // SAFETY: the signature was prepared from this slot's description,
        // which the table was built for (its hash checked); each address
        // holds an argument of the shape the signature names, and lives
        // until the call returns.
        let status = Status::from(unsafe { interface.call(f, &addresses) });
        // What was handed over is the callee's, whatever it answered; lent
        // trees go home, whatever it answered.
        let mut settled = Ok(());
        for p in pending {
            let one = match p {
                Pending::Moved(v) => {
                    core::mem::forget(v);
                    Ok(())
                }
                Pending::MovedMap(m) => {
                    core::mem::forget(m);
                    Ok(())
                }
                Pending::MovedList(l) => {
                    core::mem::forget(l);
                    Ok(())
                }
                Pending::Object(o) => {
                    o.into_raw();
                    Ok(())
                }
                Pending::LentValue(v, home) => lent_settle(v, home),
                Pending::LentMap(m, home) => lent_settle(m, home),
                Pending::LentList(l, home) => lent_settle(l, home),
                Pending::Nothing => Ok(()),
            };
            settled = settled.and(one);
        }
        if status != Status::GUATIAO_OK {
            let e = if s.fallible() {
                take_err_in(err, status, home)
            } else {
                drop(err);
                ProviderError::from(status)
            };
            // SAFETY: a refused call wrote no answer: the carrier owns nothing.
            unsafe { out.forget() };
            return Err(e);
        }
        drop(err);
        settled?;
        out.into_answer(home)
    }
}

/// The storage a call's answer lands in.
enum Out {
    Nothing,
    Bool(bool),
    I8(i8),
    I16(i16),
    I32(i32),
    I64(i64),
    Isize(isize),
    U8(u8),
    U16(u16),
    U32(u32),
    U64(u64),
    Usize(usize),
    F32(f32),
    F64(f64),
    Text(Text),
    Value(Value),
    Map(Map),
    List(List),
    Object(ObjectRaw),
}

impl Out {
    fn for_answer(ty: Option<&AnswerType>, home: Alloc) -> Result<Out, ProviderError> {
        Ok(match ty {
            None => Out::Nothing,
            Some(AnswerType::Scalar(s)) => match s {
                Scalar::Bool => Out::Bool(false),
                Scalar::I8 => Out::I8(0),
                Scalar::I16 => Out::I16(0),
                Scalar::I32 => Out::I32(0),
                Scalar::I64 => Out::I64(0),
                Scalar::Isize => Out::Isize(0),
                Scalar::U8 => Out::U8(0),
                Scalar::U16 => Out::U16(0),
                Scalar::U32 => Out::U32(0),
                Scalar::U64 => Out::U64(0),
                Scalar::Usize => Out::Usize(0),
                Scalar::F32 => Out::F32(0.0),
                Scalar::F64 => Out::F64(0.0),
                _ => return Err(ProviderError::from(Status::GUATIAO_ERR_UNSUPPORTED)),
            },
            Some(AnswerType::Text) => Out::Text(Text::new("")),
            Some(AnswerType::Tree(Tree::Value)) => Out::Value(Value::carrier(home)),
            Some(AnswerType::Tree(Tree::Map)) => Out::Map(Map::carrier(home)),
            Some(AnswerType::Tree(Tree::List)) => Out::List(List::carrier(home)),
            Some(AnswerType::Object { .. }) => Out::Object(ObjectRaw::null()),
        })
    }

    fn address(&mut self) -> Option<*mut c_void> {
        Some(match self {
            Out::Nothing => return None,
            Out::Bool(v) => (v as *mut bool).cast(),
            Out::I8(v) => (v as *mut i8).cast(),
            Out::I16(v) => (v as *mut i16).cast(),
            Out::I32(v) => (v as *mut i32).cast(),
            Out::I64(v) => (v as *mut i64).cast(),
            Out::Isize(v) => (v as *mut isize).cast(),
            Out::U8(v) => (v as *mut u8).cast(),
            Out::U16(v) => (v as *mut u16).cast(),
            Out::U32(v) => (v as *mut u32).cast(),
            Out::U64(v) => (v as *mut u64).cast(),
            Out::Usize(v) => (v as *mut usize).cast(),
            Out::F32(v) => (v as *mut f32).cast(),
            Out::F64(v) => (v as *mut f64).cast(),
            Out::Text(v) => (v as *mut Text).cast(),
            Out::Value(v) => (v as *mut Value).cast(),
            Out::Map(v) => (v as *mut Map).cast(),
            Out::List(v) => (v as *mut List).cast(),
            Out::Object(v) => (v as *mut ObjectRaw).cast(),
        })
    }

    /// Lets a carrier go unread after a refusal.
    ///
    /// # Safety
    ///
    /// The callee wrote nothing over it, as a refusing slot does not.
    unsafe fn forget(self) {
        core::mem::forget(self);
    }

    fn into_answer(self, home: Alloc) -> Result<Answer, ProviderError> {
        Ok(match self {
            Out::Nothing => Answer::Nothing,
            Out::Bool(b) => Answer::Bool(b),
            Out::I8(n) => Answer::Int(n.into()),
            Out::I16(n) => Answer::Int(n.into()),
            Out::I32(n) => Answer::Int(n.into()),
            Out::I64(n) => Answer::Int(n),
            Out::Isize(n) => Answer::Int(n as i64),
            Out::U8(n) => Answer::Uint(n.into()),
            Out::U16(n) => Answer::Uint(n.into()),
            Out::U32(n) => Answer::Uint(n.into()),
            Out::U64(n) => Answer::Uint(n),
            Out::Usize(n) => Answer::Uint(n as u64),
            Out::F32(f) => Answer::Float(f.into()),
            Out::F64(f) => Answer::Float(f),
            // A sensitive slot's text stays a value in the wiping
            // allocator: a `String` would be beyond any wipe.
            Out::Text(t) if home.is_wiping() => {
                Answer::Value(value_ret(Value::from(text_ret(t)?), home)?)
            }
            Out::Text(t) => Answer::Text(text_ret(t)?.to_string()),
            Out::Value(v) => Answer::Value(value_ret(v, home)?),
            Out::Map(m) => Answer::Map(map_ret(m, home)?),
            Out::List(l) => Answer::List(list_ret(l, home)?),
            // SAFETY: the callee handed this object over through `out`.
            Out::Object(o) => Answer::Object(unsafe { RawObject::from_raw(o) }),
        })
    }
}

/// A provider's table of a described kind, held as a [`Remote`] holds one:
/// its library stays loaded while this lives.
pub struct DescribedRemote {
    caller: Arc<Caller>,
    table: *const c_void,
    size: usize,
    ctx: *mut c_void,
    /// How many of the kind's generations the table declares.
    generations: usize,
    /// For a remote over an instance it built, what releases it once the
    /// last remote over it is dropped.
    built: Option<Arc<Built>>,
    _hold: Hold,
}

/// An instance a provider's `create` built, released through the
/// provider's `destroy` when the last [`DescribedRemote`] over it goes.
struct Built {
    /// The provider's own `ctx`, which `destroy` takes beside the instance.
    provider_ctx: *mut c_void,
    destroy: Option<DestroyFn>,
    instance: *mut c_void,
    _hold: Hold,
}

// SAFETY: an instance is the provider's to have released from any thread,
// as a `DescribedRemote` over it is called from any.
unsafe impl Send for Built {}
// SAFETY: as above.
unsafe impl Sync for Built {}

impl Drop for Built {
    fn drop(&mut self) {
        if let Some(destroy) = self.destroy {
            // SAFETY: the instance came from this provider's `create` and
            // is released once, here, while the hold keeps the library.
            unsafe { destroy(self.provider_ctx, self.instance) };
        }
    }
}

// SAFETY: a provider's table is the library's to have called from any
// thread, as a `Remote` is `Send + Sync`; the hold is an `Arc`.
unsafe impl Send for DescribedRemote {}
// SAFETY: as above.
unsafe impl Sync for DescribedRemote {}

impl core::fmt::Debug for DescribedRemote {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("DescribedRemote")
            .field("kind", &self.caller.kind().name())
            .finish()
    }
}

impl DescribedRemote {
    /// The provider's table for `caller`'s kind, checked as any door into
    /// a table checks it: present, its floor hash the description's, at
    /// least its floor in size. An object kind is never a provider's.
    pub fn new(view: &ProviderView, caller: Arc<Caller>) -> Result<DescribedRemote, KindMismatch> {
        let kind = caller.kind();
        if kind.object() {
            return Err(KindMismatch::ObjectKind);
        }
        let (table, size) = view
            .tables
            .iter()
            .find(|(k, t, _)| k == kind.name() && !t.is_null())
            .map(|&(_, t, s)| (t, s))
            .ok_or(KindMismatch::NoTable)?;
        if !(table as usize).is_multiple_of(align_of::<usize>()) {
            return Err(KindMismatch::Misaligned);
        }
        if size < kind.floor() {
            return Err(KindMismatch::BelowFloor {
                size,
                floor: kind.floor(),
            });
        }
        // SAFETY: a table the registry read under its checks, at least a
        // header long.
        let header = unsafe { table.cast::<KindHeader>().read_unaligned() };
        let size = size.min(header.struct_size as usize);
        if size < kind.floor() {
            return Err(KindMismatch::BelowFloor {
                size,
                floor: kind.floor(),
            });
        }
        if header.floor_hash != kind.floor_hash() {
            return Err(KindMismatch::HashMismatch {
                expected: kind.floor_hash(),
                found: header.floor_hash,
            });
        }
        // SAFETY: `size` readable bytes the registry read, at least the
        // floor, checked above.
        let generations = unsafe { generations_in(kind, &caller.words, table, size) }?;
        no_slot_is_data(
            kind.name(),
            view.not_code(kind.name()),
            size,
            kind.size(),
            &caller.words,
        )?;
        Ok(DescribedRemote {
            caller,
            table,
            size,
            ctx: view.ctx,
            generations,
            built: None,
            _hold: view.hold.clone(),
        })
    }

    /// An instance of the provider built from `config`, called through its
    /// table for `caller`'s kind: the run-time counterpart of
    /// [`Offer::instantiate`]. The table is checked as [`new`](Self::new)
    /// checks it before anything is built, `config` against the
    /// provider's schema when it can be read; dropping the remote releases
    /// the instance through the provider's `destroy`, once.
    pub fn instantiate(
        view: &ProviderView,
        caller: Arc<Caller>,
        config: &Value,
    ) -> Result<DescribedRemote, InstantiateError> {
        let mut remote = DescribedRemote::new(view, caller)
            .map_err(|why| ProviderError::new(Status::GUATIAO_ERR_WRONG_KIND, &why.to_string()))?;
        let instance = create_instance(view, config)?;
        remote.built = Some(Arc::new(Built {
            provider_ctx: view.ctx,
            destroy: view.destroy,
            instance,
            _hold: view.hold.clone(),
        }));
        remote.ctx = instance;
        Ok(remote)
    }

    /// A remote for another kind `view` serves, over the instance this one
    /// was built as ([`instantiate`](Self::instantiate)): one instance of a
    /// provider answers every kind it serves. The instance is released
    /// once the last remote over it is dropped.
    pub fn sibling(
        &self,
        view: &ProviderView,
        caller: Arc<Caller>,
    ) -> Result<DescribedRemote, KindMismatch> {
        let mut other = DescribedRemote::new(view, caller)?;
        other.ctx = self.ctx;
        other.built = self.built.clone();
        Ok(other)
    }

    /// The kind this remote calls.
    pub fn kind(&self) -> &Arc<KindDescription> {
        self.caller.kind()
    }

    /// How many of the kind's generations the provider's table declares,
    /// counting no further than the description's: as
    /// [`Remote::generations`].
    pub fn generations(&self) -> usize {
        self.generations
    }

    /// Whether the table fills slot `slot`: it reaches it and it is not
    /// null. A slot it leaves out, or one of a generation the table was
    /// built before, answers `GUATIAO_ERR_UNSUPPORTED` when called, so a
    /// caller that has a default for it runs that instead.
    pub fn implements(&self, slot: usize) -> bool {
        let kind = self.caller.kind();
        if slot >= kind.slots().len() {
            return false;
        }
        let word = kind.word_of(slot);
        if size_of::<KindHeader>() + (word + 1) * size_of::<usize>() > self.size {
            return false;
        }
        // SAFETY: the slot lies within the table's size, checked above; a
        // pointer-sized slot.
        let f = unsafe {
            self.table
                .cast::<u8>()
                .add(size_of::<KindHeader>() + word * size_of::<usize>())
                .cast::<Option<unsafe extern "C" fn()>>()
                .read_unaligned()
        };
        f.is_some()
    }

    /// Calls slot `slot` (an index into the kind's slots).
    pub fn call(&self, slot: usize, args: Vec<Arg<'_>>) -> Result<Answer, ProviderError> {
        // SAFETY: the table and `ctx` a registry offered, held loaded.
        unsafe {
            self.caller
                .call_raw(self.table, self.size, self.ctx, slot, args)
        }
    }

    /// Calls the slot named `name`.
    pub fn call_named(&self, name: &str, args: Vec<Arg<'_>>) -> Result<Answer, ProviderError> {
        let (slot, _) = self.caller.kind().slot(name).ok_or_else(|| {
            ProviderError::new(Status::GUATIAO_ERR_NOT_FOUND, "the kind has no such slot")
        })?;
        self.call(slot, args)
    }
}

#[cfg(test)]
#[path = "runtime_tests.rs"]
mod tests;
