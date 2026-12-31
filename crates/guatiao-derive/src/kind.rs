// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `#[guatiao::kind]`: a provider kind declared as a trait.
//!
//! The trait is emitted with one provided method added beside each one
//! answering a `Value`, `Map` or `List`: `<method>_in`, the same call
//! naming the allocator the caller wants the answer in, which is what a
//! shim calls (the caller's allocator arrives in the out slot as an empty
//! container, a carrier). Beside the trait:
//!
//! - `<Trait>Vtable`, a `repr(C)` table: a `KindHeader`, then one slot per
//!   method in declaration order, each a monomorphised shim;
//! - `<Trait>Vtable::of::<T>()`, a `const fn` filling the table for an
//!   implementation;
//! - `impl Kind for dyn Trait`, naming the table, its floor and its hash;
//! - `impl Trait for Remote<dyn Trait>`, the proxy that calls through a
//!   table it was handed;
//! - `From<Remote<dyn Trait>>` for `Box<dyn Trait>` (`Box` is the one
//!   fundamental type the orphan rule allows; `Kind::shared` makes an `Arc`);
//! - for a provider kind, `impl Trait for Instance<dyn Trait>` and its
//!   `From` for `Box<dyn Trait>`, so a configured instance is stored like
//!   any implementation and released with its last owner.
//!
//! Every `unsafe` the shims and the proxy need is a call into
//! `::guatiao::library::kind`; this file writes tokens and never runs any.
//!
//! # What may cross
//!
//! A method takes `&self` and the trait names `Send + Sync`. Arguments:
//! integers, floats, `bool`, `&str`, `&[u8]`, `&Value`, `Option<&Value>`,
//! `&Map`, `&List`; `Value`, `Map` and `List` by value, which cross as a move (a
//! pointer to the caller's node, which the callee then owns); `&mut
//! Value`, `&mut Map` and `&mut List`, lent for the call (a pointer to the
//! caller's node, which the callee may change and grow; once it returns,
//! the proxy moves whatever the callee built in another allocator into the
//! one the tree records); and any other type by value, which crosses as a
//! value through `ToValue`. Returns: `()`, the scalars, `Value`, `Map`, `List`, `String`,
//! and any other type through `FromValue` — each optionally inside
//! `Result<_, ProviderError>`. A method converting through `ToValue` or
//! `FromValue` must return a `Result`, because the conversion can fail.
//!
//! # Object kinds
//!
//! `#[guatiao::kind(object)]` declares a kind whose instances are
//! **handles one caller owns** — a session, a scan, a stream — rather
//! than providers a registry offers. The trait names `Send` (not
//! necessarily `Sync`); its methods may take `&mut self`; a `&mut [u8]`
//! argument crosses as an out-buffer (`BytesMut`); and the table carries
//! a `destroy` slot right after the header, which dropping the handle
//! calls. The trait gains `into_object(self) -> Object<dyn Trait>`, the
//! way a Rust implementation becomes a handle. Any kind's method may
//! return `Object<dyn K>` for an object kind `K`, or take one as an
//! argument (ownership crosses with it) — a host implementing an object
//! kind and handing it in is how a callback crosses.
//!
//! Or **lend** one for the call: an argument `&mut dyn K` (or `&dyn K`,
//! when `K` has a `&self` method) crosses as a pointer to an `ObjectRaw`
//! on the caller's stack, its `ctx` the address of the caller's own
//! `*mut dyn K` and its table the kind's lent table (`lent_mut()`,
//! `lent()`), whose slots call through that pointer and whose `destroy`
//! does nothing. The callee gets a `BorrowedMut`/`Borrowed`, which has no
//! `Drop`. Nothing is allocated and nothing is owed back. Lent shared, a
//! slot whose method takes `&mut self` answers `GUATIAO_ERR_UNSUPPORTED`.
//!
//! # Slots
//!
//! Slots follow declaration order. A method **with a default body** is an
//! optional slot, wherever it is declared: a provider may leave it null,
//! and the proxy then runs the default. A table smaller than the kind's is refused,
//! and the header's hash covers every method's name and signature, in
//! table order, so a table built from a different declaration is refused
//! rather than called with the wrong ABI.
//!
//! # Generations
//!
//! A kind grows by appending: a method marked `#[guatiao(since = N)]`
//! belongs to generation `N`, numbered from 1 in the order of the methods,
//! none left out, and has a default body, since a table built before it
//! has no slot for it. Each later generation starts with a word holding
//! its hash (`<kind>_generation_<N>`, set to `<KIND>_GENERATION_<N>`), the
//! FNV-1a of the header's hash carried on over its slots; the header's
//! hash covers generation 0 alone, so it does not change when the kind
//! grows. The trait gains `has_slot`, which asks whether the other side
//! offers a slot named by `<Trait>Slot`.
//!
//! # Wrappers
//!
//! `#[guatiao::kind(wrapper)]` moves `has_slot` into `<Trait>Offers`, a
//! supertrait, so an implementation says which slots it offers by
//! implementing one more trait, and adds `<Trait>Wrapper` for one passing
//! calls on to `inner`, with blanket impls of both traits over it. Each slot
//! of the wrapper trait passes the call on up to the generation its `KNOWS`
//! names and runs the kind's default body over the wrapper after it, and
//! `<method>_in` there calls the wrapper's own `<method>`. Rust's side
//! alone: the table, its hashes and the description are the same without it.
//!
//! The signatures are hashed as **spelled**, after one canonical rewrite
//! (`crate::spelling`): `std`/`core`/`alloc` paths of `Vec`, `String`,
//! `Option`, `Result` and `Box`, and `guatiao` paths (or the `crate =`
//! root's) of `Value`, `Map`, `List`, `Text`, `ProviderError`, `Object`
//! and `Status`, become the bare name; a leading `::`, a reference's
//! lifetime and parentheses go. Anything else is hashed as written,
//! because a proc macro has no type information: renaming a model type, or
//! naming it through an alias or another module path, changes the hash
//! even where the wire shape does not.

#![forbid(unsafe_code)]

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::ext::IdentExt;
use syn::{
    Block, FnArg, GenericArgument, Ident, ItemTrait, PathArguments, ReturnType, TraitItem,
    TraitItemFn, Type, TypeReference,
};

use crate::spelling::Roots;

/// Expands `#[kind(...)]` over a trait, or emits a compile error at the
/// user's span.
pub(crate) fn expand(attr: TokenStream, item: TokenStream) -> TokenStream {
    match try_expand(attr, item) {
        Ok(tokens) => tokens,
        Err(e) => e.to_compile_error(),
    }
}

fn try_expand(attr: TokenStream, item: TokenStream) -> syn::Result<TokenStream> {
    let tr: ItemTrait = syn::parse2(item)?;
    let attr = parse_attr(attr, &tr.ident)?;
    check_trait(&tr, attr.object)?;
    let methods = plan_methods(
        &tr,
        attr.object,
        &attr.records,
        Roots::new(attr.krate.as_ref()),
    )?;
    if attr.wrapper
        && let Some(m) = methods
            .iter()
            .find(|m| matches!(m.ident.unraw().to_string().as_str(), "inner" | "inner_mut"))
    {
        return Err(syn::Error::new_spanned(
            &m.ident,
            format!(
                "a kind method cannot be named `{}` on a `wrapper` kind: the attribute adds \
                 `inner` and `inner_mut` to `{}Wrapper`, the implementation calls are passed on \
                 to; give the method another name",
                m.ident.unraw(),
                tr.ident.unraw()
            ),
        ));
    }
    if let Some(unused) = attr.records.iter().find(|r| {
        !methods
            .iter()
            .flat_map(|m| &m.args)
            .any(|a| a.kind.record() == Some(&r.name))
    }) {
        return Err(syn::Error::new_spanned(
            &unused.path,
            format!(
                "`records({} = ..)` names a record no slot takes as `&mut [{}]`",
                unused.name, unused.name
            ),
        ));
    }
    Ok(crate::krate::reroot(
        emit(&tr, &attr, &methods),
        attr.krate.as_ref(),
    ))
}

// --- what the attribute takes ---------------------------------------------

/// What `#[kind(...)]` was given.
struct KindAttr {
    /// The kind's name in a descriptor.
    name: String,
    /// `object`: a handle one caller owns, not a provider.
    object: bool,
    /// `crate = <path>`: where the expansion finds `guatiao`.
    krate: Option<syn::Path>,
    /// `records(Name = 0x...)`: each record a slot lends, and its layout.
    records: Vec<RecordDecl>,
    /// `wrapper`: `has_slot` in a trait of its own, and a trait for an
    /// implementation passing calls on to another.
    wrapper: bool,
}

/// One record `records(..)` names: the path as written, its name (the
/// path's last segment, which C names it by) and the layout number.
struct RecordDecl {
    path: syn::Path,
    name: String,
    layout: u32,
}

/// `#[kind]`, or any of `name = "..."`, `object`, `wrapper`, `crate = <path>` and
/// `records(..)`.
/// The name defaults to the trait's ident in snake case.
fn parse_attr(attr: TokenStream, ident: &Ident) -> syn::Result<KindAttr> {
    let mut name = None;
    let mut object = false;
    let mut wrapper = false;
    let mut krate = None;
    let mut records: Vec<RecordDecl> = Vec::new();
    if !attr.is_empty() {
        let parser = syn::meta::parser(|meta| {
            if meta.path.is_ident("name") {
                let lit: syn::LitStr = meta.value()?.parse()?;
                if lit.value().is_empty() {
                    return Err(meta.error("a kind's name cannot be empty"));
                }
                name = Some(lit.value());
                Ok(())
            } else if meta.path.is_ident("object") {
                if meta.input.peek(syn::Token![=]) {
                    return Err(meta.error("`object` takes no value; write `#[kind(object)]`"));
                }
                object = true;
                Ok(())
            } else if meta.path.is_ident("wrapper") {
                if !meta.input.is_empty() && !meta.input.peek(syn::Token![,]) {
                    return Err(meta.error("`wrapper` takes no value; write `#[kind(wrapper)]`"));
                }
                wrapper = true;
                Ok(())
            } else if meta.path.is_ident("crate") {
                krate = Some(meta.value()?.parse()?);
                Ok(())
            } else if meta.path.is_ident("records") {
                meta.parse_nested_meta(|record| {
                    let path = record.path.clone();
                    let lit: syn::LitInt = record.value()?.parse()?;
                    let layout = lit.base10_parse::<u32>()?;
                    let name = path
                        .segments
                        .last()
                        .expect("a path has a segment")
                        .ident
                        .unraw()
                        .to_string();
                    if records.iter().any(|r| r.name == name) {
                        return Err(record.error(format!(
                            "`records` names `{name}` twice: C names a record by its last segment"
                        )));
                    }
                    records.push(RecordDecl { path, name, layout });
                    Ok(())
                })
            } else {
                Err(meta.error(
                    "#[kind] takes only `name = \"...\"`, `object`, `wrapper`, `crate = <path>` \
                     and `records(Name = 0x...)`",
                ))
            }
        });
        syn::parse::Parser::parse2(parser, attr)?;
    }
    if !object && let Some(first) = records.first() {
        return Err(syn::Error::new_spanned(
            &first.path,
            "records are lent on an object kind's slots only: `#[kind(object, records(..))]`",
        ));
    }
    Ok(KindAttr {
        name: name.unwrap_or_else(|| snake_case(&ident.to_string())),
        object,
        krate,
        records,
        wrapper,
    })
}

/// `Greeter` → `greeter`, `SessionBackend` → `session_backend`.
pub(crate) fn snake_case(ident: &str) -> String {
    let mut out = String::with_capacity(ident.len() + 4);
    let chars: Vec<char> = ident.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        if c.is_uppercase() {
            let prev_lower =
                i > 0 && (chars[i - 1].is_lowercase() || chars[i - 1].is_ascii_digit());
            let next_lower = i + 1 < chars.len() && chars[i + 1].is_lowercase();
            if i > 0 && (prev_lower || next_lower) {
                out.push('_');
            }
            out.extend(c.to_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

// --- what the trait may look like ----------------------------------------

fn check_trait(tr: &ItemTrait, object: bool) -> syn::Result<()> {
    if let Some(u) = &tr.unsafety {
        return Err(syn::Error::new_spanned(
            u,
            "a kind cannot be an `unsafe trait`; the proxy implements it in safe code",
        ));
    }
    if tr.generics.params.iter().next().is_some() {
        return Err(syn::Error::new_spanned(
            &tr.generics,
            "a kind cannot be generic: one trait is one table, and a table has one layout",
        ));
    }
    if let Some(w) = &tr.generics.where_clause {
        return Err(syn::Error::new_spanned(
            w,
            "a kind cannot carry a `where` clause; the proxy implements it for every table",
        ));
    }
    let names_send = tr.supertraits.iter().any(|b| bound_is(b, "Send"));
    let names_sync = tr.supertraits.iter().any(|b| bound_is(b, "Sync"));
    if object {
        if !names_send {
            return Err(syn::Error::new_spanned(
                &tr.ident,
                "an object kind must name `Send` as a supertrait: a handle is handed to another \
                 thread",
            ));
        }
    } else if !(names_send && names_sync) {
        return Err(syn::Error::new_spanned(
            &tr.ident,
            "a kind must name `Send + Sync` as supertraits: a provider is called from any thread",
        ));
    }
    Ok(())
}

fn bound_is(bound: &syn::TypeParamBound, name: &str) -> bool {
    match bound {
        syn::TypeParamBound::Trait(t) => t.path.segments.last().is_some_and(|s| s.ident == name),
        _ => false,
    }
}

// --- the plan for each method ---------------------------------------------

/// How an argument crosses.
#[derive(Clone)]
enum ArgKind {
    /// By value, the same type on both sides.
    Scalar(Type),
    /// `&str`, as a `Str` view.
    Str,
    /// `&[u8]`, as a `Bytes` view.
    Bytes,
    /// `&Value`, as a pointer that must not be null.
    ValueRef,
    /// `Option<&Value>`, as a pointer that may be null.
    ValueOpt,
    /// `&Map`, as a pointer that must not be null.
    MapRef,
    /// `&List`, as a pointer that must not be null.
    ListRef,
    /// `Value` by value: a pointer to the caller's node, which the callee
    /// owns once called and the caller never frees.
    ValueOwned,
    /// `Map` by value, as [`ArgKind::ValueOwned`].
    MapOwned,
    /// `List` by value, as [`ArgKind::ValueOwned`].
    ListOwned,
    /// `&mut Value`: a pointer to the caller's node, lent for the call.
    /// The callee may change and grow it, never free it or keep it.
    ValueMut,
    /// `&mut Map`, as [`ArgKind::ValueMut`].
    MapMut,
    /// `&mut List`, as [`ArgKind::ValueMut`].
    ListMut,
    /// Any other type by value, built into a value with `ToValue` and
    /// read back with `FromValue`.
    Owned(Type),
    /// `&mut [u8]` on an object kind, as a writable `BytesMut` view.
    BytesMut,
    /// `&mut [R]` on an object kind, `R` a record `records(..)` names: the
    /// caller's records, lent for the call as `guatiao_records_<R>`.
    Records {
        /// The element type, as the method spells it.
        elem: Type,
        /// The record's name, which C knows it by.
        name: String,
        /// Its layout number, as `records(..)` writes it.
        layout: u32,
    },
    /// `Object<dyn K>`: an object kind's handle, ownership crossing with
    /// it. Holds the `dyn K` inside.
    Object(Type),
    /// `&mut dyn K` (`K` an object kind): the caller's object, lent for the
    /// call as a pointer to an `ObjectRaw` on its stack; nothing is owed.
    /// Holds the `dyn K`.
    BorrowMut(Type),
    /// `&dyn K`: the same, shared.
    Borrow(Type),
}

/// How a return crosses.
#[derive(Clone)]
enum RetKind {
    Unit,
    Scalar(Type),
    Value,
    Map,
    List,
    /// `String`, as an owned `Text`.
    Text,
    /// Any other type, as a value through `FromValue`.
    Owned(Type),
    /// `Object<dyn K>`, as an `ObjectRaw` the caller then owns. Holds the
    /// `dyn K` inside.
    Object(Type),
}

struct ArgPlan {
    ident: Ident,
    kind: ArgKind,
    ty: Type,
    /// The pattern as declared (`mut spec`), for a copy of the default body.
    pat: syn::Pat,
}

struct MethodPlan {
    ident: Ident,
    args: Vec<ArgPlan>,
    ret: RetKind,
    /// The declared return type, verbatim, for the proxy's signature.
    ret_ty: ReturnType,
    fallible: bool,
    /// `&mut self` (object kinds only).
    mutable: bool,
    default: Option<Block>,
    /// The normalised signature the hash covers.
    signature: String,
    /// The method's doc comment, for the kind's description.
    doc: Option<String>,
    /// `#[sensitive]`: the proxy names the wiping allocator for the answer
    /// and builds the arguments it converts there; not hashed.
    sensitive: bool,
    /// `#[guatiao(since = N)]`: the generation the slot came in, 0 for one
    /// the kind was born with.
    since: u32,
}

fn plan_methods(
    tr: &ItemTrait,
    object: bool,
    records: &[RecordDecl],
    roots: Roots<'_>,
) -> syn::Result<Vec<MethodPlan>> {
    let mut plans = Vec::new();
    for item in &tr.items {
        let f = match item {
            TraitItem::Fn(f) => f,
            TraitItem::Const(c) => {
                return Err(syn::Error::new_spanned(
                    c,
                    "a kind cannot declare an associated const; a table holds functions only",
                ));
            }
            TraitItem::Type(t) => {
                return Err(syn::Error::new_spanned(
                    t,
                    "a kind cannot declare an associated type; a table holds functions only",
                ));
            }
            other => {
                return Err(syn::Error::new_spanned(
                    other,
                    "a kind may contain only methods",
                ));
            }
        };
        plans.push(plan_method(f, object, records, roots)?);
    }
    if plans.is_empty() {
        return Err(syn::Error::new_spanned(
            &tr.ident,
            "a kind needs at least one method; an empty table serves nothing",
        ));
    }
    check_generations(tr, &plans)?;
    for m in plans.iter().filter(|m| m.answers_tree()) {
        let added = in_ident(&m.ident).to_string();
        if let Some(clash) = plans.iter().find(|p| p.ident.unraw() == added) {
            return Err(syn::Error::new_spanned(
                &clash.ident,
                format!(
                    "the attribute adds `{added}` beside `{}`, which answers a tree, so a method \
                     cannot have that name; give it another",
                    m.ident.unraw()
                ),
            ));
        }
    }
    Ok(plans)
}

impl ArgKind {
    /// The record a `Records` argument lends, by name.
    fn record(&self) -> Option<&String> {
        match self {
            ArgKind::Records { name, .. } => Some(name),
            _ => None,
        }
    }

    /// `&mut Value`, `&mut Map` or `&mut List`: the caller's tree, lent.
    fn is_lent_tree(&self) -> bool {
        matches!(self, ArgKind::ValueMut | ArgKind::MapMut | ArgKind::ListMut)
    }
}

impl MethodPlan {
    /// Whether the answer is a `Value`, `Map` or `List`: a tree the caller
    /// wants in its own allocator, which the trait's `<method>_in` builds.
    fn answers_tree(&self) -> bool {
        matches!(self.ret, RetKind::Value | RetKind::Map | RetKind::List)
    }

    /// The name `<method>_in`'s allocator takes: `alloc`, unless an
    /// argument already has it.
    fn alloc_param(&self) -> Ident {
        if self.args.iter().any(|a| a.ident.unraw() == "alloc") {
            format_ident!("alloc_")
        } else {
            format_ident!("alloc")
        }
    }
}

/// `<method>_in`: the method with the caller's allocator, which a shim
/// calls for a tree answer.
fn in_ident(method: &Ident) -> Ident {
    format_ident!("{}_in", method)
}

/// The generations of `plans` follow one another from 1, none left out, a
/// later slot has a default body, the kind is born with a slot, and no
/// method or variant takes a name the expansion writes for them.
fn check_generations(tr: &ItemTrait, plans: &[MethodPlan]) -> syn::Result<()> {
    if let Some(first) = plans.first()
        && first.since > 0
    {
        return Err(syn::Error::new_spanned(
            &first.ident,
            format!(
                "`{}` is the first method and is of generation {}: a kind is born with at least \
                 one slot, of generation 0, which takes no `since`",
                first.ident.unraw(),
                first.since
            ),
        ));
    }
    let mut last = 0;
    for m in plans {
        let name = m.ident.unraw();
        if m.since < last {
            return Err(syn::Error::new_spanned(
                &m.ident,
                format!(
                    "`{name}` is of generation {}, after a slot of generation {last}: a \
                     generation's slots come after every earlier generation's, so mark it \
                     `#[guatiao(since = {last})]` or later, or move it up",
                    m.since
                ),
            ));
        }
        if m.since > last + 1 {
            return Err(syn::Error::new_spanned(
                &m.ident,
                format!(
                    "`#[guatiao(since = {})]` on `{name}` follows generation {last}: generations \
                     are numbered from 1 with none left out",
                    m.since
                ),
            ));
        }
        if m.since > 0 && m.default.is_none() {
            return Err(syn::Error::new_spanned(
                &m.ident,
                format!(
                    "`{name}` is of generation {} and has no default body: a slot added after a \
                     kind was born may be absent, since a table built before it has none, so it \
                     needs a default body, which a caller runs when the other side does not \
                     offer it",
                    m.since
                ),
            ));
        }
        last = m.since;
    }
    let word = generation_prefix(&tr.ident);
    for m in plans {
        let name = m.ident.unraw().to_string();
        if let Some(n) = name.strip_prefix(&word)
            && n.parse::<u32>().is_ok_and(|n| (1..=last).contains(&n))
        {
            return Err(syn::Error::new_spanned(
                &m.ident,
                format!(
                    "a kind method cannot be named `{name}`: the table of a kind that grew holds \
                     the word starting a generation under that name; give the method another name"
                ),
            ));
        }
    }
    let mut variants: Vec<(String, &Ident)> = Vec::new();
    for m in plans {
        let variant = slot_variant(&m.ident).to_string();
        if let Some((_, other)) = variants.iter().find(|(v, _)| *v == variant) {
            return Err(syn::Error::new_spanned(
                &m.ident,
                format!(
                    "`{}` and `{}` are both `{}Slot::{variant}`, which names a slot for \
                     `has_slot`; give one of them another name",
                    other.unraw(),
                    m.ident.unraw(),
                    tr.ident.unraw()
                ),
            ));
        }
        variants.push((variant, &m.ident));
    }
    Ok(())
}

/// `pages_generation_`: the field of a word starting a generation, before
/// its number.
fn generation_prefix(trait_ident: &Ident) -> String {
    format!(
        "{}_generation_",
        snake_case(&trait_ident.unraw().to_string())
    )
}

/// The field holding the word that starts generation `n`.
fn generation_field(trait_ident: &Ident, n: u32) -> Ident {
    format_ident!("{}{n}", generation_prefix(trait_ident))
}

/// `PAGES_GENERATION_<n>`: the constant generation `n`'s word holds, which
/// a C header renders as a macro of that name.
fn generation_const(trait_ident: &Ident, n: u32) -> Ident {
    format_ident!(
        "{}_GENERATION_{n}",
        snake_case(&trait_ident.unraw().to_string()).to_uppercase()
    )
}

/// `<Trait>Slot`: the enum naming each slot for `has_slot`.
fn slot_enum(trait_ident: &Ident) -> Ident {
    format_ident!("{}Slot", trait_ident.unraw())
}

/// A method's variant in `<Trait>Slot`: its name in camel case
/// (`fresh_page` is `FreshPage`), its leading underscores kept (`_x` is
/// `_X`).
fn slot_variant(method: &Ident) -> Ident {
    let name = method.unraw().to_string();
    let rest = name.trim_start_matches('_');
    let mut out = "_".repeat(name.len() - rest.len());
    let mut up = true;
    for c in rest.chars() {
        if c == '_' {
            up = true;
        } else if up {
            out.extend(c.to_uppercase());
            up = false;
        } else {
            out.push(c);
        }
    }
    if out == "Self" {
        out.push('_');
    }
    format_ident!("{out}", span = method.span())
}

/// The generation `#[guatiao(since = N)]` puts a method in: 0 without one.
fn since_mark(attrs: &[syn::Attribute]) -> syn::Result<u32> {
    let mut since = None;
    for attr in attrs.iter().filter(|a| a.path().is_ident("guatiao")) {
        attr.parse_nested_meta(|meta| {
            if !meta.path.is_ident("since") {
                return Err(meta.error(
                    "`#[guatiao(..)]` on a kind method takes only `since = N`, the generation \
                     the slot came in",
                ));
            }
            if since.is_some() {
                return Err(meta.error("`since` is given once"));
            }
            let lit: syn::LitInt = meta.value()?.parse()?;
            let n = lit.base10_parse::<u32>()?;
            if n == 0 {
                return Err(syn::Error::new_spanned(
                    &lit,
                    "`since = 0` is a slot the kind was born with: leave `since` out",
                ));
            }
            since = Some(n);
            Ok(())
        })?;
    }
    Ok(since.unwrap_or(0))
}

fn plan_method(
    f: &TraitItemFn,
    object: bool,
    records: &[RecordDecl],
    roots: Roots<'_>,
) -> syn::Result<MethodPlan> {
    let sig = &f.sig;
    if let Some(a) = &sig.asyncness {
        return Err(syn::Error::new_spanned(
            a,
            "an `async fn` cannot cross a C boundary; make it blocking",
        ));
    }
    if let Some(u) = &sig.unsafety {
        return Err(syn::Error::new_spanned(
            u,
            "an `unsafe fn` cannot be a kind method; the proxy calls it from safe code",
        ));
    }
    if sig.generics.params.iter().next().is_some() || sig.generics.where_clause.is_some() {
        return Err(syn::Error::new_spanned(
            &sig.generics,
            "a kind method cannot be generic: a slot is one monomorphised function",
        ));
    }
    if let Some(v) = &sig.variadic {
        return Err(syn::Error::new_spanned(
            v,
            "a kind method cannot be variadic",
        ));
    }
    let reserved = match sig.ident.unraw().to_string().as_str() {
        "header" => Some("the table's first field is its `header`"),
        "has_slot" => {
            Some("the attribute adds `has_slot`, which asks whether the other side offers a slot")
        }
        "destroy" if object => Some("an object kind's table carries its own `destroy` slot"),
        "into_object" if object => Some("the attribute adds `into_object` to an object kind"),
        _ => None,
    };
    if let Some(why) = reserved {
        return Err(syn::Error::new_spanned(
            &sig.ident,
            format!(
                "a kind method cannot be named `{}`: {why}; give the method another name",
                sig.ident
            ),
        ));
    }
    let mutable = match sig.receiver() {
        Some(r) if r.reference.is_some() && r.mutability.is_none() => false,
        Some(r) if r.reference.is_some() && object => true,
        Some(r) => {
            return Err(syn::Error::new_spanned(
                r,
                "a kind method takes `&self`: a provider is shared between callers, so `&mut \
                 self` and `self` cannot cross; only an object kind (`#[kind(object)]`, a handle \
                 one caller owns) may take `&mut self`",
            ));
        }
        None => {
            return Err(syn::Error::new_spanned(
                &sig.ident,
                "a kind method takes `&self`; an associated function has no provider to call",
            ));
        }
    };

    let mut args = Vec::new();
    for input in sig.inputs.iter().skip(1) {
        let FnArg::Typed(pat) = input else {
            continue;
        };
        let ident = match &*pat.pat {
            syn::Pat::Ident(p) => p.ident.clone(),
            other => {
                return Err(syn::Error::new_spanned(
                    other,
                    "a kind method's arguments are named, not destructured",
                ));
            }
        };
        if ident.to_string().starts_with("__") {
            return Err(syn::Error::new_spanned(
                &ident,
                "a kind method's argument cannot start with `__`: those names are the generated \
                 glue's",
            ));
        }
        if args
            .iter()
            .any(|a: &ArgPlan| a.ident.unraw() == ident.unraw())
        {
            return Err(syn::Error::new_spanned(
                &ident,
                format!(
                    "a kind method's arguments are named once each: this names `{}` a second \
                     time",
                    ident.unraw()
                ),
            ));
        }
        let kind = arg_kind(&pat.ty, object, records, roots)?;
        args.push(ArgPlan {
            ident,
            kind,
            ty: (*pat.ty).clone(),
            pat: (*pat.pat).clone(),
        });
    }

    let (ret, fallible) = ret_kind(&sig.output, roots)?;
    let objects = args.iter().any(|a| {
        matches!(
            a.kind,
            ArgKind::Object(_) | ArgKind::BorrowMut(_) | ArgKind::Borrow(_)
        )
    }) || matches!(ret, RetKind::Object(_));
    if objects && !fallible {
        return Err(syn::Error::new_spanned(
            &sig.ident,
            "an object (`Object<dyn K>`, `&mut dyn K`, `&dyn K`) crosses on a fallible slot only: \
             a method passing or answering one returns `Result<_, ProviderError>`, since the \
             object's table is checked where it arrives",
        ));
    }
    if args.iter().any(|a| a.kind.record().is_some()) && !(fallible && mutable) {
        return Err(syn::Error::new_spanned(
            &sig.ident,
            "records (`&mut [R]`) cross on a fallible slot taking `&mut self`, one returning \
             `Result<_, ProviderError>`: the slice is lent for the call, as a lent object is, \
             and a refused one is answered as an error",
        ));
    }
    let converts = args.iter().any(|a| matches!(a.kind, ArgKind::Owned(_)))
        || matches!(ret, RetKind::Owned(_));
    if converts && !fallible {
        return Err(syn::Error::new_spanned(
            &sig.ident,
            "a method converting an argument or its return through `ToValue`/`FromValue` must \
             return `Result<_, ProviderError>`, because the conversion or the validation can fail",
        ));
    }

    // NOT refused here: an infallible method taking `&str`, `&Value` or
    // `&Map`. It looks like the reachable case -- the shim checks each of
    // those where it arrives, and an infallible method has nowhere to put
    // the refusal, so the proxy panics in the HOST. Measured 2026-09-25,
    // it cannot fire: the proxy is the only caller that a panic can reach
    // back to, and what it sends is already checked. `Str::new(&str)` is
    // UTF-8 by type; a `&Value`/`&Map` pointer comes from a live
    // reference, so never null; and a `&Map` a Rust host holds arrived
    // through `checked_arm!(Map, ..)`, whose keys are UTF-8. When the
    // caller is C instead, it reads the status the shim returns and there
    // is no proxy to panic.
    //
    // What IS reachable is a provider -- a C one, or a hand-written table
    // -- answering non-OK for an infallible slot for its own reasons, and
    // no signature rule can prevent that. It is documented in the kind
    // section of the shipped `AGENTS.md` instead, and pinned by
    // `tests/kind_glue_probes.rs`.

    let sensitive = sensitive_mark(&f.attrs)?;
    if sensitive {
        sensitive_answer(&ret, &sig.output, roots)?;
    }
    let since = since_mark(&f.attrs)?;
    let signature = normalised_signature(sig, &args, roots);
    Ok(MethodPlan {
        ident: sig.ident.clone(),
        args,
        ret,
        ret_ty: sig.output.clone(),
        fallible,
        mutable,
        default: f.default.clone(),
        signature,
        doc: doc_text(&f.attrs),
        sensitive,
        since,
    })
}

/// Whether a method carries `#[sensitive]`, which takes no arguments.
fn sensitive_mark(attrs: &[syn::Attribute]) -> syn::Result<bool> {
    let mut marked = false;
    for attr in attrs.iter().filter(|a| a.path().is_ident("sensitive")) {
        if !matches!(attr.meta, syn::Meta::Path(_)) {
            return Err(syn::Error::new_spanned(
                attr,
                "`#[sensitive]` takes no arguments",
            ));
        }
        if marked {
            return Err(syn::Error::new_spanned(
                attr,
                "`#[sensitive]` is given once",
            ));
        }
        marked = true;
    }
    Ok(marked)
}

/// The allocator a proxy builds in for a slot: the wiping one for a
/// `#[sensitive]` slot, this side's own otherwise.
fn proxy_alloc(m: &MethodPlan) -> TokenStream {
    if m.sensitive {
        quote!(::guatiao::Alloc::wiping())
    } else {
        quote!(::guatiao::Alloc::rust())
    }
}

/// The `dyn K` inside an `Object<dyn K>` path, `None` for any other
/// type, or a refusal for `other::Object<dyn K>`: that shape is only ever
/// guatiao's handle, which the attribute cannot tell it is.
fn object_inner(ty: &Type, roots: Roots<'_>) -> syn::Result<Option<Type>> {
    let Type::Path(p) = ty else {
        return Ok(None);
    };
    if p.qself.is_some() {
        return Ok(None);
    }
    let last = p.path.segments.last().expect("a path has a segment");
    let PathArguments::AngleBracketed(a) = &last.arguments else {
        return Ok(None);
    };
    let Some(GenericArgument::Type(inner)) = a.args.first() else {
        return Ok(None);
    };
    if roots.guatiao(&p.path) == Some("Object") {
        return Ok(Some(inner.clone()));
    }
    if roots.unrecognised(&p.path) == Some("Object") && matches!(inner, Type::TraitObject(_)) {
        return Err(roots.refusal(ty, "Object"));
    }
    Ok(None)
}

/// Which of the types the glue treats specially `ty` names — guatiao's
/// `Value`, `Map`, `List`, `Text`, `ProviderError`, `Object`, `Status`
/// or the standard `String`, `Vec`, `Option`, `Result`, `Box` — or
/// `None`. Used where a type is borrowed, returned or named as the error:
/// there a path ending in `Value`, `Map`, `List`, `String`,
/// `ProviderError` or `Object` under a root the attribute does not read
/// can only be meant as guatiao's or the standard one, so it is refused
/// rather than misread. An argument by value reads [`special_by_value`].
fn special(ty: &Type, roots: Roots<'_>) -> syn::Result<Option<&'static str>> {
    let name = special_by_value(ty, roots);
    if name.is_some() {
        return Ok(name);
    }
    let Type::Path(p) = ty else {
        return Ok(None);
    };
    if p.qself.is_some() {
        return Ok(None);
    }
    match roots.unrecognised(&p.path) {
        Some(name @ ("Value" | "Map" | "List" | "String" | "ProviderError" | "Object")) => {
            Err(roots.refusal(ty, name))
        }
        _ => Ok(None),
    }
}

/// [`special`] for an argument taken by value: a path the attribute does
/// not read is an ordinary type of the caller's whatever its last
/// segment, crossing through `ToValue`/`FromValue` (`proto::String`).
fn special_by_value(ty: &Type, roots: Roots<'_>) -> Option<&'static str> {
    let Type::Path(p) = ty else {
        return None;
    };
    if p.qself.is_some() {
        return None;
    }
    roots.guatiao(&p.path).or_else(|| roots.std(&p.path))
}

/// The last path segment's ident, for a plain path type.
fn last_ident(ty: &Type) -> Option<&Ident> {
    match ty {
        Type::Path(p) if p.qself.is_none() => p.path.segments.last().map(|s| &s.ident),
        _ => None,
    }
}

fn is_scalar(ident: &Ident) -> bool {
    matches!(
        ident.to_string().as_str(),
        "bool"
            | "i8"
            | "i16"
            | "i32"
            | "i64"
            | "i128"
            | "isize"
            | "u8"
            | "u16"
            | "u32"
            | "u64"
            | "u128"
            | "usize"
            | "f32"
            | "f64"
    )
}

/// `&mut dyn K` or `&dyn K`: whether it is mutable, and the `dyn K`.
/// `None` for a reference to anything else.
fn lent_inner(r: &TypeReference) -> Option<syn::Result<(bool, Type)>> {
    let mut elem = &*r.elem;
    while let Type::Paren(syn::TypeParen { elem: inner, .. })
    | Type::Group(syn::TypeGroup { elem: inner, .. }) = elem
    {
        elem = inner;
    }
    let Type::TraitObject(t) = elem else {
        return None;
    };
    let mut bounds = t.bounds.iter();
    let (Some(syn::TypeParamBound::Trait(bound)), None) = (bounds.next(), bounds.next()) else {
        return Some(Err(syn::Error::new_spanned(
            elem,
            "lend an object as `&mut dyn K` or `&dyn K`, naming the kind's trait alone: the \
             table is the kind's, and another bound or a lifetime has none",
        )));
    };
    let path = &bound.path;
    Some(Ok((r.mutability.is_some(), syn::parse_quote!(dyn #path))))
}

fn arg_kind(
    ty: &Type,
    object: bool,
    records: &[RecordDecl],
    roots: Roots<'_>,
) -> syn::Result<ArgKind> {
    if let Type::Reference(TypeReference {
        mutability: Some(_),
        elem,
        ..
    }) = ty
        && let Type::Slice(slice) = &**elem
        && !last_ident(&slice.elem).is_some_and(|i| i == "u8")
    {
        let named = last_ident(&slice.elem).map(|i| i.unraw().to_string());
        let decl = named
            .as_ref()
            .and_then(|n| records.iter().find(|r| &r.name == n));
        return match decl {
            Some(decl) => Ok(ArgKind::Records {
                elem: (*slice.elem).clone(),
                name: decl.name.clone(),
                layout: decl.layout,
            }),
            None if !object => Err(syn::Error::new_spanned(
                ty,
                "a `&mut` slice crosses on an object kind only: as bytes (`&mut [u8]`), or as \
                 records a `#[kind(object, records(R = 0x...))]` names",
            )),
            None => Err(syn::Error::new_spanned(
                &slice.elem,
                format!(
                    "a `&mut` slice of `{}` crosses as records: derive `RecordLayout` on it, \
                     implement `Record`, and name its layout in the attribute, \
                     `records({} = 0x...)`",
                    named.as_deref().unwrap_or("this type"),
                    named.as_deref().unwrap_or("R"),
                ),
            )),
        };
    }
    if let Some(inner) = object_inner(ty, roots)? {
        return Ok(ArgKind::Object(inner));
    }
    if let Type::Reference(r) = ty
        && let Some(lent) = lent_inner(r)
    {
        let (mutable, inner) = lent?;
        return Ok(if mutable {
            ArgKind::BorrowMut(inner)
        } else {
            ArgKind::Borrow(inner)
        });
    }
    match ty {
        Type::Reference(TypeReference {
            mutability: Some(_),
            elem,
            ..
        }) if object
            && matches!(&**elem, Type::Slice(s) if last_ident(&s.elem).is_some_and(|i| i == "u8")) =>
        {
            Ok(ArgKind::BytesMut)
        }
        Type::Reference(TypeReference {
            mutability: Some(_),
            elem,
            ..
        }) if matches!(&**elem, Type::Path(_))
            && matches!(special(elem, roots)?, Some("Value" | "Map" | "List")) =>
        {
            Ok(match special(elem, roots)? {
                Some("Value") => ArgKind::ValueMut,
                Some("Map") => ArgKind::MapMut,
                _ => ArgKind::ListMut,
            })
        }
        Type::Reference(TypeReference {
            mutability: Some(m),
            ..
        }) => Err(syn::Error::new_spanned(
            m,
            "a `&mut` argument of this type cannot cross: the callee would write into memory the \
             caller still describes. `&mut Map`, `&mut List` and `&mut Value` are lent for the \
             call, as trees the callee may change and grow; and `&mut [u8]` crosses as an \
             out-buffer, on an object kind only",
        )),
        Type::Reference(TypeReference { elem, .. }) => match &**elem {
            Type::Path(_) if last_ident(elem).is_some_and(|i| i == "str") => Ok(ArgKind::Str),
            Type::Slice(s) if last_ident(&s.elem).is_some_and(|i| i == "u8") => Ok(ArgKind::Bytes),
            Type::Path(_) if special(elem, roots)? == Some("Value") => Ok(ArgKind::ValueRef),
            Type::Path(_) if special(elem, roots)? == Some("Map") => Ok(ArgKind::MapRef),
            Type::Path(_) if special(elem, roots)? == Some("List") => Ok(ArgKind::ListRef),
            _ => Err(syn::Error::new_spanned(
                ty,
                "a borrowed argument of this type cannot cross; `&str`, `&[u8]`, `&Value`, \
                 `&Map` and `&List` can, or take it by value and it crosses through `ToValue`",
            )),
        },
        Type::ImplTrait(_) => Err(syn::Error::new_spanned(
            ty,
            "an `impl Trait` argument cannot cross a C boundary",
        )),
        Type::BareFn(_) => Err(syn::Error::new_spanned(
            ty,
            "a function argument cannot cross; a callback is a kind of its own",
        )),
        Type::Path(p) => {
            let last = p.path.segments.last().expect("a path has a segment");
            if is_scalar(&last.ident) && last.arguments.is_none() {
                return Ok(ArgKind::Scalar(ty.clone()));
            }
            if special_by_value(ty, roots) == Some("Option")
                && let PathArguments::AngleBracketed(a) = &last.arguments
                && let Some(GenericArgument::Type(Type::Reference(r))) = a.args.first()
                && r.mutability.is_some()
            {
                return Err(syn::Error::new_spanned(
                    ty,
                    "an `Option<&mut T>` argument cannot cross: lend `&mut Value`, which can hold \
                     null, or an empty `&mut Map` or `&mut List`",
                ));
            }
            if special_by_value(ty, roots) == Some("Option")
                && let PathArguments::AngleBracketed(a) = &last.arguments
                && let Some(GenericArgument::Type(Type::Reference(r))) = a.args.first()
                && special(&r.elem, roots)? == Some("Value")
            {
                return Ok(ArgKind::ValueOpt);
            }
            match special_by_value(ty, roots) {
                Some("Value") => return Ok(ArgKind::ValueOwned),
                Some("Map") => return Ok(ArgKind::MapOwned),
                Some("List") => return Ok(ArgKind::ListOwned),
                Some("Text") => {
                    return Err(syn::Error::new_spanned(
                        ty,
                        "a `Text` cannot cross by value; take `&str`, or a `Value` holding it",
                    ));
                }
                _ if last.ident == "Buffer" => {
                    return Err(syn::Error::new_spanned(
                        ty,
                        "a `Buffer` cannot cross by value; take `&[u8]`, or a `Value` holding it",
                    ));
                }
                _ => {}
            }
            Ok(ArgKind::Owned(ty.clone()))
        }
        _ => Err(syn::Error::new_spanned(
            ty,
            "an argument of this shape cannot cross a C boundary",
        )),
    }
}

fn ret_kind(output: &ReturnType, roots: Roots<'_>) -> syn::Result<(RetKind, bool)> {
    let ty = match output {
        ReturnType::Default => return Ok((RetKind::Unit, false)),
        ReturnType::Type(_, ty) => &**ty,
    };
    // `Result<X, ProviderError>` unwraps to X, fallible.
    if let Type::Path(p) = ty
        && let Some(last) = p.path.segments.last()
        && last.ident == "Result"
    {
        let PathArguments::AngleBracketed(a) = &last.arguments else {
            return Err(syn::Error::new_spanned(
                ty,
                "spell the error type: `Result<_, ProviderError>`",
            ));
        };
        let mut it = a.args.iter();
        let (Some(GenericArgument::Type(ok)), Some(GenericArgument::Type(err))) =
            (it.next(), it.next())
        else {
            return Err(syn::Error::new_spanned(
                ty,
                "spell the error type: `Result<_, ProviderError>`",
            ));
        };
        if special(err, roots)? != Some("ProviderError") {
            return Err(syn::Error::new_spanned(
                err,
                "the error of a kind method is `ProviderError`, the one error type both sides \
                 of the table share",
            ));
        }
        return Ok((plain_ret(ok, roots)?, true));
    }
    Ok((plain_ret(ty, roots)?, false))
}

/// Refuses an answer a `#[sensitive]` slot's caller could not wipe: only
/// `Secret<_>`, a `Value`, `Map`, `List` or `Text` (which live in the carrier
/// named), a scalar or nothing, or a `Result` of one, is answered.
fn sensitive_answer(ret: &RetKind, output: &ReturnType, roots: Roots<'_>) -> syn::Result<()> {
    let refused = match ret {
        RetKind::Unit | RetKind::Scalar(_) | RetKind::Value | RetKind::Map | RetKind::List => {
            return Ok(());
        }
        RetKind::Owned(ty) => match ty {
            Type::Path(p)
                if p.qself.is_none()
                    && (roots.names_guatiao(&p.path, "Secret")
                        || roots.guatiao(&p.path) == Some("Text")) =>
            {
                return Ok(());
            }
            _ => quote!(#ty).to_string(),
        },
        RetKind::Text => String::from("String"),
        RetKind::Object(_) => String::from("an object"),
    };
    Err(syn::Error::new_spanned(
        output,
        format!(
            "a `#[sensitive]` slot cannot answer `{refused}`: its caller would hold a copy \
             nothing wipes. It answers a `Secret<_>` (`Result<Secret<String>, ProviderError>`), \
             a `Value`, `Map`, `List` or `Text` built through the carrier, a number, a `bool` or \
             nothing, or a `Result` of one"
        ),
    ))
}

/// The type a method answers, as spelled: `()` for none, `X` of a
/// `Result<X, _>`, else the return type.
fn answer_type(output: &ReturnType) -> Type {
    let ty = match output {
        ReturnType::Default => return syn::parse_quote!(()),
        ReturnType::Type(_, ty) => &**ty,
    };
    if let Type::Path(p) = ty
        && let Some(last) = p.path.segments.last()
        && last.ident == "Result"
        && let PathArguments::AngleBracketed(a) = &last.arguments
        && let Some(GenericArgument::Type(ok)) = a.args.first()
    {
        return ok.clone();
    }
    ty.clone()
}

/// For each `#[sensitive]` method, a check that its answer's type is one
/// the caller can wipe ([`sensitive_answer`] read its spelling; this
/// reads the type, which an alias or a type of the caller's shares a
/// spelling with).
fn sensitive_checks(methods: &[MethodPlan]) -> TokenStream {
    let tys: Vec<Type> = methods
        .iter()
        .filter(|m| m.sensitive)
        .map(|m| answer_type(&m.ret_ty))
        .collect();
    if tys.is_empty() {
        return TokenStream::new();
    }
    quote! {
        const _: () = {
            #(::guatiao::__private::sensitive_answer::<#tys>();)*
        };
    }
}

fn plain_ret(ty: &Type, roots: Roots<'_>) -> syn::Result<RetKind> {
    if let Some(inner) = object_inner(ty, roots)? {
        return Ok(RetKind::Object(inner));
    }
    match ty {
        Type::Tuple(t) if t.elems.is_empty() => Ok(RetKind::Unit),
        Type::Reference(_) => Err(syn::Error::new_spanned(
            ty,
            "a borrowed return cannot cross: nothing on this side owns what it would borrow. \
             Return it by value",
        )),
        Type::ImplTrait(_) => Err(syn::Error::new_spanned(
            ty,
            "an `impl Trait` return cannot cross a C boundary",
        )),
        Type::Path(p) => {
            let last = p.path.segments.last().expect("a path has a segment");
            if is_scalar(&last.ident) && last.arguments.is_none() {
                return Ok(RetKind::Scalar(ty.clone()));
            }
            Ok(match special(ty, roots)? {
                Some("Value") => RetKind::Value,
                Some("Map") => RetKind::Map,
                Some("List") => RetKind::List,
                Some("String") => RetKind::Text,
                _ => RetKind::Owned(ty.clone()),
            })
        }
        _ => Err(syn::Error::new_spanned(
            ty,
            "a return of this shape cannot cross a C boundary",
        )),
    }
}

/// `name(ty,ty)->ret`, each type in its canonical spelling with every
/// space removed: a re-typed or reordered slot changes the hash,
/// and a reformatted one, or one naming a standard or `guatiao` type by
/// another path, does not. See [`Roots::canonical`] for what is
/// recognised; any other spelling is hashed as written.
fn normalised_signature(sig: &syn::Signature, plans: &[ArgPlan], roots: Roots<'_>) -> String {
    let spelled = |ty: &Type| {
        let ty = roots.canonical(ty);
        strip(&quote!(#ty))
    };
    // A record is spelled by its name and layout, so a table built for
    // another layout of it is refused when it is bound.
    let args: Vec<String> = sig
        .inputs
        .iter()
        .skip(1)
        .filter_map(|a| match a {
            FnArg::Typed(t) => Some(t),
            FnArg::Receiver(_) => None,
        })
        .zip(plans)
        .map(|(t, plan)| match &plan.kind {
            ArgKind::Records { name, layout, .. } => format!("&mut[{name}#{layout:08x}]"),
            _ => spelled(&t.ty),
        })
        .collect();
    let ret = match &sig.output {
        ReturnType::Default => "()".to_string(),
        ReturnType::Type(_, ty) => spelled(ty),
    };
    format!("{}({})->{}", sig.ident, args.join(","), ret)
}

fn strip(tokens: &TokenStream) -> String {
    tokens
        .to_string()
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect()
}

// --- the expansion ---------------------------------------------------------

fn emit(tr: &ItemTrait, attr: &KindAttr, methods: &[MethodPlan]) -> TokenStream {
    let trait_ident = &tr.ident;
    let vis = &tr.vis;
    let name = &attr.name;
    let object = attr.object;
    let table = format_ident!("{}Vtable", trait_ident);
    // `<Trait>Slot`, naming a slot for `has_slot`.
    let slot_enum = slot_enum(trait_ident);

    // An object kind's hash names the shape, so a provider table and an
    // object table with the same methods can never pass for each other.
    // Every slot is hashed, optional ones too: the floor is the whole table
    // of a kind that never grew. Each generation's hash covers the input up
    // to its last slot, so the first is the floor hash.
    //
    // Computed HERE and written as literals, not left to the runtime's
    // `fnv1a` at compile time: a C header generator renders a constant
    // only when its value is a literal, and the hashes are what a C
    // implementation writes into its table.
    let hashes = generation_hashes(object, methods);
    let description = description_fn(tr, attr, methods, &hashes);
    let floor_hash = syn::LitInt::new(&hashes[0].to_string(), proc_macro2::Span::call_site());
    let grown = hashes.len() > 1;
    // Each later generation: its number, the field of its word and the
    // constant the word holds.
    let generations: Vec<(u32, Ident, Ident)> = (1..hashes.len() as u32)
        .map(|n| {
            (
                n,
                generation_field(trait_ident, n),
                generation_const(trait_ident, n),
            )
        })
        .collect();
    let generation_consts = generations.iter().map(|(n, _, konst)| {
        let hash = syn::LitInt::new(
            &hashes[*n as usize].to_string(),
            proc_macro2::Span::call_site(),
        );
        let lines = [
            format!(" What the word starting generation {n} of `{name}` holds in a"),
            " table that offers it: FNV-1a over the shape and every slot up to".to_string(),
            " that generation's last.".to_string(),
        ];
        quote! {
            #(#[doc = #lines])*
            #vis const #konst: u32 = #hash;
        }
    });
    // The words, as each table built here fills them.
    let generation_inits: Vec<TokenStream> = generations
        .iter()
        .map(|(_, field, konst)| quote! { #field: #konst as ::guatiao::library::kind::GenerationWord, })
        .collect();

    // Counts the objects this image made and has not seen destroyed.
    let live = format_ident!("__GUATIAO_LIVE_{}", trait_ident.to_string().to_uppercase());
    // An object kind's table starts with `destroy`, right after the header.
    let destroy_field = object.then(|| {
        quote! { pub destroy: ::core::option::Option<unsafe extern "C" fn(ctx: *mut ::core::ffi::c_void)>, }
    });
    let destroy_init = object.then(|| {
        quote! { destroy: ::core::option::Option::Some(Self::__guatiao_destroy::<__T>), }
    });
    let destroy_items = object.then(|| {
        quote! {
            /// # Safety
            ///
            /// `ctx` is null or the cell `into_object` boxed for a `__T`,
            /// not used again.
            #[doc(hidden)]
            pub unsafe extern "C" fn __guatiao_destroy<__T: #trait_ident>(ctx: *mut ::core::ffi::c_void) {
                ::guatiao::library::kind::catch(|| {
                    if !ctx.is_null() {
                        #live.fetch_sub(1, ::core::sync::atomic::Ordering::Release);
                    }
                    // SAFETY: the caller's contract.
                    unsafe { ::guatiao::library::kind::destroy_object::<Self, __T>(ctx) };
                    ::guatiao::Status::GUATIAO_OK
                });
            }
        }
    });
    let destroy_required = object.then(|| {
        quote! { ("destroy", ::core::mem::offset_of!(#table, destroy) + ::core::mem::size_of::<usize>()), }
    });

    // A slot lending a tree says which argument, so a C reader can tell it
    // from one handed over: both are a pointer without `const`. A word
    // starts each generation after the first.
    let slot_fields = methods.iter().enumerate().map(|(i, m)| {
        let ident = &m.ident;
        let ty = slot_type(m, trait_ident);
        let lent: Vec<String> = m
            .args
            .iter()
            .filter(|a| a.kind.is_lent_tree())
            .map(|a| format!("`{}`", c_param(m, &a.ident)))
            .collect();
        let doc = (!lent.is_empty()).then(|| {
            let line = format!(" Lent for the call, not handed over: {}.", lent.join(", "));
            quote! { #[doc = #line] }
        });
        let word = (i > 0 && methods[i - 1].since != m.since).then(|| {
            let (n, field, konst) = &generations[m.since as usize - 1];
            let lines = [
                format!(" Generation {n} starts here: `{konst}` in a table that offers it,"),
                " else 0 with every slot of the generation null. In C, fill the".to_string(),
                format!(" table with designated initialisers, `.{field} = {konst}`,"),
                " so a table naming neither this word nor the slots after it".to_string(),
                " leaves them zero, and no slot shifts.".to_string(),
            ];
            quote! {
                #(#[doc = #lines])*
                pub #field: ::guatiao::library::kind::GenerationWord,
            }
        });
        quote! {
            #word
            #doc
            pub #ident: ::core::option::Option<#ty>,
        }
    });
    let slot_inits = methods.iter().map(|m| {
        let ident = &m.ident;
        let shim = shim_ident(&m.ident);
        quote! { #ident: ::core::option::Option::Some(Self::#shim::<__T>), }
    });
    let receiver = if object {
        Receiver::Cell
    } else {
        Receiver::Provider
    };
    let shims = methods
        .iter()
        .map(|m| emit_shim(trait_ident, &table, receiver, m));
    let required_slots = methods.iter().filter(|m| m.default.is_none()).map(|m| {
        let name = m.ident.to_string();
        let ident = &m.ident;
        quote! { (#name, ::core::mem::offset_of!(#table, #ident) + ::core::mem::size_of::<usize>()), }
    });
    let proxies = methods.iter().map(|m| emit_proxy(&table, trait_ident, m));

    // An object kind's lent tables: one whose slots reach the lender's
    // `*mut dyn Trait`, and, when the kind has a `&self` method, one over
    // a `*const dyn Trait` whose `&mut self` slots refuse. `destroy` does
    // nothing in either: a lent object stays its lender's.
    let shared_methods = methods.iter().any(|m| !m.mutable);
    let lent_items = object.then(|| {
        let lent_mut_shims = methods
            .iter()
            .map(|m| emit_shim(trait_ident, &table, Receiver::LentMut, m));
        let lent_mut_inits = methods.iter().map(|m| {
            let ident = &m.ident;
            let shim = lent_mut_shim_ident(&m.ident);
            quote! { #ident: ::core::option::Option::Some(Self::#shim), }
        });
        let shared = shared_methods.then(|| {
            let lent_shims = methods
                .iter()
                .map(|m| emit_shim(trait_ident, &table, Receiver::Lent, m));
            let lent_inits = methods.iter().map(|m| {
                let ident = &m.ident;
                let shim = lent_shim_ident(&m.ident);
                quote! { #ident: ::core::option::Option::Some(Self::#shim), }
            });
            quote! {
                /// The table a value is lent through as `&dyn` for one call.
                #[doc(hidden)]
                pub const fn lent() -> Self {
                    Self {
                        header: ::guatiao::library::KindHeader::new(
                            ::core::mem::size_of::<Self>(),
                            <dyn #trait_ident as ::guatiao::library::Kind>::FLOOR_HASH,
                        ),
                        destroy: ::core::option::Option::Some(Self::__guatiao_lent_destroy),
                        #(#lent_inits)*
                        #(#generation_inits)*
                    }
                }

                #(#lent_shims)*
            }
        });
        quote! {
            /// The table a value is lent through as `&mut dyn` for one call.
            #[doc(hidden)]
            pub const fn lent_mut() -> Self {
                Self {
                    header: ::guatiao::library::KindHeader::new(
                        ::core::mem::size_of::<Self>(),
                        <dyn #trait_ident as ::guatiao::library::Kind>::FLOOR_HASH,
                    ),
                    destroy: ::core::option::Option::Some(Self::__guatiao_lent_destroy),
                    #(#lent_mut_inits)*
                    #(#generation_inits)*
                }
            }

            /// # Safety
            ///
            /// None needed: a lent object is its lender's, so this frees
            /// nothing, whoever calls it.
            #[doc(hidden)]
            pub unsafe extern "C" fn __guatiao_lent_destroy(_ctx: *mut ::core::ffi::c_void) {}

            #(#lent_mut_shims)*

            #shared
        }
    });
    // Every kind is `Lend`, so a lent argument of a provider kind meets the
    // sentence below rather than a missing impl; only an object kind's
    // carries tables.
    let lent_consts = object.then(|| {
        let shared = shared_methods.then(|| {
            quote! {
                const LENT: ::core::option::Option<&'static #table> = {
                    const __LENT: #table = #table::lent();
                    ::core::option::Option::Some(&__LENT)
                };
            }
        });
        quote! {
            const LENT_MUT: ::core::option::Option<&'static #table> = {
                const __LENT: #table = #table::lent_mut();
                ::core::option::Option::Some(&__LENT)
            };
            #shared
        }
    });

    // A lent argument names an object kind that can be lent that way,
    // checked where the kind's impl is visible: at compile time, with a
    // sentence, rather than as a null table refused at run time.
    let lent_checks = methods
        .iter()
        .flat_map(|m| &m.args)
        .filter_map(|a| match &a.kind {
            ArgKind::BorrowMut(inner) => Some(quote! {
                const _: () = ::core::assert!(
                    <#inner as ::guatiao::library::kind::Lend>::LENT_MUT.is_some(),
                    "a `&mut dyn K` argument lends an object kind (`#[guatiao::kind(object)]`); a \
                     provider kind is shared and offered, never lent",
                );
            }),
            ArgKind::Borrow(inner) => Some(quote! {
                const _: () = ::core::assert!(
                    <#inner as ::guatiao::library::kind::Lend>::LENT.is_some(),
                    "a `&dyn K` argument lends an object kind with a `&self` method; this one has \
                     none to call, or is a provider kind: take `&mut dyn K`, or give the kind one",
                );
            }),
            _ => None,
        });
    // Each record a slot lends crosses as `guatiao_records_<Name>`, the
    // struct C knows; written in a module of the kind's, which reaches the
    // record as the trait's own scope does.
    let records_items = (!attr.records.is_empty()).then(|| {
        let module = records_module(trait_ident);
        let structs = attr.records.iter().map(|r| {
            let ty = records_struct(&r.name);
            let path = from_child(&r.path);
            let doc = format!(
                " `{}` records lent for one call: `len` initialised records at `ptr`, which the \
                 callee may overwrite, dropping what a slot held, and never keeps.",
                r.name
            );
            quote! {
                #[doc = #doc]
                #[repr(C)]
                pub struct #ty<'a> {
                    /// The first record, aligned for it; may be null when `len` is 0.
                    pub ptr: *mut #path,
                    /// How many records.
                    pub len: usize,
                    /// What the slice borrows, for the compiler; nothing in C.
                    pub _borrows: ::core::marker::PhantomData<&'a mut [#path]>,
                }
            }
        });
        quote! {
            #[doc(hidden)]
            #[allow(non_snake_case, non_camel_case_types)]
            #vis mod #module {
                #[allow(unused_imports)]
                use super::*;
                #(#structs)*
            }
        }
    });
    // The layout `records(..)` writes is the record's, checked where both
    // are visible; a wrong one stops the build naming the right one.
    let record_checks = attr.records.iter().map(|r| {
        let path = &r.path;
        let name = &r.name;
        let layout = proc_macro2::Literal::u32_unsuffixed(r.layout);
        quote! {
            const _: () = ::guatiao::__private::record::check(
                #name,
                #layout,
                <#path as ::guatiao::RecordLayout>::LAYOUT,
            );
            const _: () = ::guatiao::__private::record::is_record::<#path>();
        }
    });

    // Set once records cross a slot of this kind in this image: what its
    // library's `unload` answers busy on from then on, since the code that
    // releases a record may be this image's, on any thread.
    let records_static = (!attr.records.is_empty()).then(|| {
        let flag = records_flag(trait_ident);
        quote! {
            #[doc(hidden)]
            static #flag: ::core::sync::atomic::AtomicBool =
                ::core::sync::atomic::AtomicBool::new(false);
        }
    });

    // A provider kind's instance is the trait as well, so a host stores it
    // as `Arc<dyn Trait>` or `Box<dyn Trait>` and it is released with the
    // last owner. An object kind has no instances.
    let instance_impl = (!object).then(|| {
        let forwards = methods.iter().map(emit_forward);
        let instance_has_slot = quote! {
            fn has_slot(&self, slot: #slot_enum) -> bool {
                (**self).has_slot(slot)
            }
        };
        let (instance_has_slot, instance_offers) = if attr.wrapper {
            let offers = offers_trait(trait_ident);
            let offers_impl = quote! {
                impl #offers for ::guatiao::library::Instance<dyn #trait_ident> {
                    #instance_has_slot
                }
            };
            (None, Some(offers_impl))
        } else {
            (Some(instance_has_slot), None)
        };
        quote! {
            impl #trait_ident for ::guatiao::library::Instance<dyn #trait_ident> {
                #(#forwards)*

                #instance_has_slot
            }

            #instance_offers

            impl ::core::convert::From<::guatiao::library::Instance<dyn #trait_ident>>
                for ::guatiao::__private::alloc::boxed::Box<dyn #trait_ident>
            {
                fn from(instance: ::guatiao::library::Instance<dyn #trait_ident>) -> Self {
                    ::guatiao::__private::alloc::boxed::Box::new(instance)
                }
            }
        }
    });

    // Objects this image made and has not seen destroyed, and the kinds
    // this one's methods hand back, which a library answers for as well.
    let live_static = object.then(|| {
        quote! {
            #[doc(hidden)]
            static #live: ::core::sync::atomic::AtomicUsize =
                ::core::sync::atomic::AtomicUsize::new(0);
        }
    });
    let own_live = if object {
        quote! { #live.load(::core::sync::atomic::Ordering::Acquire) }
    } else {
        quote! { 0usize }
    };
    let mut returned: Vec<Type> = Vec::new();
    for m in methods.iter() {
        if let RetKind::Object(inner) = &m.ret {
            let spelled = quote!(#inner).to_string();
            if !returned.iter().any(|t| quote!(#t).to_string() == spelled) {
                returned.push(inner.clone());
            }
        }
    }
    // Every object kind a slot takes or answers, each once: what a
    // provider's document describes beside this kind.
    let mut reached: Vec<Type> = Vec::new();
    for m in methods.iter() {
        let answered = match &m.ret {
            RetKind::Object(inner) => Some(inner),
            _ => None,
        };
        let taken = m.args.iter().filter_map(|arg| match &arg.kind {
            ArgKind::Object(inner) | ArgKind::BorrowMut(inner) | ArgKind::Borrow(inner) => {
                Some(inner)
            }
            _ => None,
        });
        for inner in taken.chain(answered) {
            let spelled = quote!(#inner).to_string();
            if !reached.iter().any(|t| quote!(#t).to_string() == spelled) {
                reached.push(inner.clone());
            }
        }
    }

    // Records crossing this kind's slots, or those of a kind it reaches.
    let records_crossed = (!attr.records.is_empty() || !reached.is_empty()).then(|| {
        let own = if attr.records.is_empty() {
            quote!(false)
        } else {
            let flag = records_flag(trait_ident);
            quote!(#flag.load(::core::sync::atomic::Ordering::Relaxed))
        };
        quote! {
            fn records_crossed(seen: &mut ::guatiao::__private::alloc::vec::Vec<&'static str>) -> bool {
                if seen.contains(&#name) {
                    return false;
                }
                seen.push(#name);
                #own #(|| <#reached as ::guatiao::library::Kind>::records_crossed(seen))*
            }
        }
    });

    // What pairs an object cell's table with its value by type: the table
    // for `__T` is `of::<__T>()`, and only for a `__T` of this kind.
    let table_for = object.then(|| {
        quote! {
            // SAFETY: `of::<__T>()` is this kind's table for `__T`: its
            // slots read `ctx` as an `ObjectCell<Self, __T>` and its
            // `destroy` frees one.
            unsafe impl<__T: #trait_ident> ::guatiao::library::kind::TableFor<__T> for #table {
                type Kind = dyn #trait_ident;
                fn table() -> Self {
                    Self::of::<__T>()
                }
            }
        }
    });

    // A provider kind's table for `__T`. Not an object kind: those slots
    // read an `ObjectCell`, which `TableFor` names, and these read a `&__T`.
    let serves_for = (!object).then(|| {
        quote! {
            // SAFETY: `of::<__T>()` is this kind's table for `__T`: its
            // slots read `ctx` as a `&__T`.
            unsafe impl<__T: #trait_ident> ::guatiao::library::kind::Serves<__T> for #table {
                type Kind = dyn #trait_ident;
                const TABLE: Self = Self::of::<__T>();
            }
        }
    });

    // What a C provider of a table with a tree answer needs to know.
    let carrier_doc = methods
        .iter()
        .any(|m| {
            matches!(
                m.ret,
                RetKind::Value | RetKind::Map | RetKind::List | RetKind::Owned(_)
            )
        })
        .then(|| {
            quote! {
                ///
                /// A slot answering a value, a map or a list finds its out
                /// slot holding a carrier, which owns nothing: an empty map
                /// or list, or an ABSENT value, whose `alloc` (the map
                /// arm's, for a value) names the allocator the caller wants
                /// the answer in, or is null. Build the answer through it
                /// and the caller keeps it as it is; built anywhere else,
                /// the caller copies it. Either way, write the answer over
                /// the carrier without freeing it.
            }
        });

    // What a C provider of a table taking a tree by value, or lent, needs
    // to know.
    let lends = methods
        .iter()
        .any(|m| m.args.iter().any(|a| a.kind.is_lent_tree()));
    let moved_doc = methods
        .iter()
        .any(|m| {
            m.args.iter().any(|a| {
                matches!(
                    a.kind,
                    ArgKind::ValueOwned | ArgKind::MapOwned | ArgKind::ListOwned
                )
            })
        })
        .then(|| {
            if lends {
                quote! {
                    ///
                    /// A `guatiao_value *`, `guatiao_map *` or `guatiao_list *`
                    /// argument that is not `const`, and that its slot's comment
                    /// does not call lent, is a tree the caller hands over with
                    /// the call: the slot owns it from then on, on every path,
                    /// and frees or keeps it; the caller never frees it. It lives
                    /// in the caller's allocators.
                }
            } else {
                quote! {
                    ///
                    /// A `guatiao_value *`, `guatiao_map *` or `guatiao_list *`
                    /// argument that is not `const` is a tree the caller hands
                    /// over with the call: the slot owns it from then on, on
                    /// every path, and frees or keeps it; the caller never frees
                    /// it. It lives in the caller's allocators.
                }
            }
        });
    let lent_doc = lends.then(|| {
        quote! {
            ///
            /// A `guatiao_value *`, `guatiao_map *` or `guatiao_list *`
            /// argument its slot's comment calls lent is the caller's tree,
            /// for the call only: read it, change it, grow it, but never free
            /// it or keep the pointer. Build what goes into it through the
            /// allocator it records (`alloc`, the map arm's for a value); a
            /// Rust caller moves anything built elsewhere there once the call
            /// returns.
        }
    });

    // The trait, with `into_object` appended for an object kind: the way
    // an implementation becomes a handle. `where Self: Sized` keeps it off
    // the trait object, so it is not a slot.
    let supertraits = tr.supertraits.clone();
    let mut tr = tr.clone();
    for item in &mut tr.items {
        if let TraitItem::Fn(f) = item {
            f.attrs
                .retain(|a| !a.path().is_ident("sensitive") && !a.path().is_ident("guatiao"));
        }
    }
    if object {
        let into_object: TraitItem = syn::parse_quote! {
            /// This implementation as a handle: boxed beside its table,
            /// destroyed when the handle is dropped.
            fn into_object(self) -> ::guatiao::library::Object<dyn #trait_ident>
            where
                Self: ::core::marker::Sized + ::core::marker::Send + 'static,
            {
                let cell = ::guatiao::__private::alloc::boxed::Box::new(
                    ::guatiao::library::kind::ObjectCell::<#table, Self>::new(self),
                );
                let object = ::guatiao::library::Object::<dyn #trait_ident>::from_cell(cell)
                    .expect("a table the kind attribute built fits its own kind");
                #live.fetch_add(1, ::core::sync::atomic::Ordering::Relaxed);
                object
            }
        };
        tr.items.push(into_object);
    }
    // And `<method>_in` beside every method answering a tree: what a shim
    // calls, naming the caller's allocator. Provided, so an implementation
    // that does not build there still compiles and is copied.
    for m in methods.iter().filter(|m| m.answers_tree()) {
        let method = &m.ident;
        let in_method = in_ident(method);
        let alloc = m.alloc_param();
        let receiver = if m.mutable {
            quote!(&mut self)
        } else {
            quote!(&self)
        };
        let params = m.args.iter().map(|a| {
            let ident = &a.ident;
            let ty = &a.ty;
            quote!(#ident: #ty)
        });
        let names = m.args.iter().map(|a| &a.ident);
        let ret_ty = &m.ret_ty;
        let summary = format!(" `{}`, its answer built through `{alloc}`.", method.unraw());
        let item: TraitItem = syn::parse_quote! {
            #[doc = #summary]
            ///
            /// What a call through the kind's table runs, naming the
            /// allocator the caller wants the answer in. Build the answer
            /// there, with the `_in` forms, and it crosses without a copy.
            /// The default answers the method itself, which the caller
            /// then copies into `alloc`.
            #[allow(unused_variables)]
            fn #in_method(#receiver #(, #params)*, #alloc: ::guatiao::Alloc) #ret_ty {
                self.#method(#(#names),*)
            }
        };
        tr.items.push(item);
    }

    let variants: Vec<Ident> = methods.iter().map(|m| slot_variant(&m.ident)).collect();
    let has_slot: TraitItem = syn::parse_quote! {
        /// Whether the other side offers `slot`. Through a table, whether
        /// it fills the slot: a table built before the slot's generation,
        /// or one leaving an optional slot null, does not, and calling the
        /// method then runs its default body. An implementation in this
        /// program answers `true`; one passing calls on to another may
        /// answer what that one answers.
        ///
        /// Ask before calling a slot whose absence the caller must tell
        /// from its answer.
        fn has_slot(&self, slot: #slot_enum) -> bool {
            let _ = slot;
            true
        }
    };
    let offers = offers_trait(trait_ident);
    let offers_item = if attr.wrapper {
        tr.supertraits.insert(0, syn::parse_quote!(#offers));
        tr.colon_token.get_or_insert_with(Default::default);
        Some(emit_offers(trait_ident, vis, &slot_enum))
    } else {
        tr.items.push(has_slot);
        None
    };
    let variant_docs = methods.iter().map(|m| match m.since {
        0 => format!(" `{}`.", m.ident.unraw()),
        n => format!(" `{}`, of generation {n}.", m.ident.unraw()),
    });
    let slot_names = methods.iter().map(|m| m.ident.unraw().to_string());
    let slot_since = methods.iter().map(|m| m.since);
    let slot_offsets = methods.iter().map(|m| {
        let ident = &m.ident;
        quote!(::core::mem::offset_of!(#table, #ident))
    });
    let asked_of = if attr.wrapper { &offers } else { trait_ident };
    let enum_doc = format!(" A slot of the kind `{name}`, as `{asked_of}::has_slot` names it.");
    let slot_enum_item = quote! {
        #[doc = #enum_doc]
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        #[non_exhaustive]
        #vis enum #slot_enum {
            #(
                #[doc = #variant_docs]
                #variants,
            )*
        }

        impl #slot_enum {
            /// The slot's name, as the kind's description and header spell it.
            pub const fn name(self) -> &'static str {
                match self {
                    #(Self::#variants => #slot_names,)*
                }
            }

            /// The generation the slot came in: 0 for one the kind was born
            /// with.
            pub const fn since(self) -> u32 {
                match self {
                    #(Self::#variants => #slot_since,)*
                }
            }
        }
    };
    let proxy_has_slot = quote! {
        fn has_slot(&self, slot: #slot_enum) -> bool {
            self.offers(match slot {
                #(#slot_enum::#variants => #slot_offsets,)*
            })
        }
    };
    let (proxy_has_slot, proxy_offers) = if attr.wrapper {
        let offers_impl = quote! {
            impl #offers for ::guatiao::library::Remote<dyn #trait_ident> {
                #proxy_has_slot
            }
        };
        (None, Some(offers_impl))
    } else {
        (Some(proxy_has_slot), None)
    };
    let wrapper_items = attr
        .wrapper
        .then(|| emit_wrapper(trait_ident, vis, &supertraits, &slot_enum, methods));

    let sensitive_checks = sensitive_checks(methods);

    let floor_hash_doc = if grown {
        quote! {
            /// FNV-1a over the shape and the signature of every slot the
            /// kind was born with, as a literal, so a C header generator
            /// can render it: what a C implementation writes into the
            /// table's header.
        }
    } else {
        quote! {
            /// FNV-1a over the shape and every slot's signature, as a
            /// literal, so a C header generator can render it: what a C
            /// implementation writes into the table's header.
        }
    };
    let floor_fn = match generations.first() {
        None => quote! {
            /// The smallest table a reader accepts: every slot.
            #[doc(hidden)]
            pub const fn floor() -> usize {
                ::core::mem::size_of::<Self>()
            }
        },
        Some((_, field, _)) => quote! {
            /// The smallest table a reader accepts: every slot the kind was
            /// born with, generation 0.
            #[doc(hidden)]
            pub const fn floor() -> usize {
                ::core::mem::offset_of!(Self, #field)
            }
        },
    };
    let generation_words = grown.then(|| {
        let words = generations.iter().map(|(_, field, konst)| {
            quote! { (::core::mem::offset_of!(#table, #field), #konst), }
        });
        quote! {
            const GENERATIONS: &'static [(usize, u32)] = &[ #(#words)* ];
        }
    });

    quote! {
        #live_static

        #offers_item

        #tr

        #slot_enum_item

        #(#generation_consts)*

        #sensitive_checks

        /// The kind's function table: a header, then one slot per method,
        /// in declaration order.
        #carrier_doc
        #moved_doc
        #lent_doc
        #[repr(C)]
        #[doc(hidden)]
        #[allow(non_snake_case)]
        #vis struct #table {
            pub header: ::guatiao::library::KindHeader,
            #destroy_field
            #(#slot_fields)*
        }

        #[allow(non_snake_case, clippy::missing_safety_doc)]
        impl #table {
            /// The table for one implementation of the kind.
            #[doc(hidden)]
            pub const fn of<__T: #trait_ident>() -> Self {
                Self {
                    header: ::guatiao::library::KindHeader::new(
                        ::core::mem::size_of::<Self>(),
                        <dyn #trait_ident as ::guatiao::library::Kind>::FLOOR_HASH,
                    ),
                    #destroy_init
                    #(#slot_inits)*
                    #(#generation_inits)*
                }
            }

            #floor_fn

            #floor_hash_doc
            pub const FLOOR_HASH: u32 = #floor_hash;

            #description

            #destroy_items

            #(#shims)*

            #lent_items
        }

        #(#lent_checks)*

        #records_items

        #records_static

        #(#record_checks)*

        impl ::guatiao::library::Kind for dyn #trait_ident {
            const NAME: &'static str = #name;
            type Vtable = #table;
            const FLOOR: usize = #table::floor();
            #generation_words
            const FLOOR_HASH: u32 = #table::FLOOR_HASH;
            const REQUIRED: &'static [(&'static str, usize)] = &[ #destroy_required #(#required_slots)* ];
            const OBJECT: bool = #object;

            fn live_objects(seen: &mut ::guatiao::__private::alloc::vec::Vec<&'static str>) -> usize {
                if seen.contains(&#name) {
                    return 0;
                }
                seen.push(#name);
                #own_live #(+ <#returned as ::guatiao::library::Kind>::live_objects(seen))*
            }

            #records_crossed

            fn describe(
                seen: &mut ::guatiao::__private::alloc::vec::Vec<&'static str>,
                out: &mut ::guatiao::__private::alloc::vec::Vec<::guatiao::__private::alloc::string::String>,
            ) {
                if seen.contains(&#name) {
                    return;
                }
                seen.push(#name);
                out.push(#table::description());
                #(<#reached as ::guatiao::library::Kind>::describe(seen, out);)*
            }

            fn as_dyn(remote: &::guatiao::library::Remote<Self>) -> &Self {
                remote
            }
            fn as_dyn_mut(remote: &mut ::guatiao::library::Remote<Self>) -> &mut Self {
                remote
            }
            fn boxed(remote: ::guatiao::library::Remote<Self>) -> ::guatiao::__private::alloc::boxed::Box<Self> {
                ::guatiao::__private::alloc::boxed::Box::new(remote)
            }
            fn shared(remote: ::guatiao::library::Remote<Self>) -> ::guatiao::__private::alloc::sync::Arc<Self> {
                ::guatiao::__private::alloc::sync::Arc::new(remote)
            }
        }

        // SAFETY: the tables are this kind's `lent_mut()` and `lent()`,
        // whose slots read `ctx` as the lender's pointer, shared for a
        // `&self` method, and whose `destroy` frees nothing.
        unsafe impl ::guatiao::library::kind::Lend for dyn #trait_ident {
            #lent_consts
        }

        #table_for

        #serves_for

        #[allow(non_snake_case, clippy::needless_question_mark, clippy::redundant_closure_call)]
        impl #trait_ident for ::guatiao::library::Remote<dyn #trait_ident> {
            #(#proxies)*

            #proxy_has_slot
        }

        #proxy_offers

        impl ::core::convert::From<::guatiao::library::Remote<dyn #trait_ident>>
            for ::guatiao::__private::alloc::boxed::Box<dyn #trait_ident>
        {
            fn from(remote: ::guatiao::library::Remote<dyn #trait_ident>) -> Self {
                ::guatiao::__private::alloc::boxed::Box::new(remote)
            }
        }

        #instance_impl

        #wrapper_items
    }
}

// --- the description -------------------------------------------------------

/// A kind's description being written: JSON text known here, and the
/// names of the object kinds it refers to, which only their own `Kind`
/// impls know (a `#[kind(name = ..)]` elsewhere).
#[derive(Default)]
struct Json(Vec<Piece>);

enum Piece {
    Text(String),
    /// `<#ty as Kind>::NAME`, quoted.
    KindName(Type),
}

impl Json {
    fn text(&mut self, text: &str) {
        match self.0.last_mut() {
            Some(Piece::Text(t)) => t.push_str(text),
            _ => self.0.push(Piece::Text(text.to_string())),
        }
    }

    fn string(&mut self, text: &str) {
        self.text(&json_string(text));
    }

    fn kind_name(&mut self, ty: &Type) {
        self.0.push(Piece::KindName(ty.clone()));
    }
}

/// `text` as a JSON string, quotes included.
fn json_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A doc comment as its lines, each without the one space `///` leaves,
/// blank lines kept between paragraphs; `None` for none.
fn doc_text(attrs: &[syn::Attribute]) -> Option<String> {
    let mut lines = Vec::new();
    for attr in attrs {
        if !attr.path().is_ident("doc") {
            continue;
        }
        if let syn::Meta::NameValue(syn::MetaNameValue {
            value:
                syn::Expr::Lit(syn::ExprLit {
                    lit: syn::Lit::Str(text),
                    ..
                }),
            ..
        }) = &attr.meta
        {
            // `split`, not `lines`: a blank `///` is an empty string, and
            // `lines` would drop the paragraph break it is.
            for line in text.value().split('\n') {
                lines.push(
                    line.strip_prefix(' ')
                        .unwrap_or(line)
                        .trim_end()
                        .to_string(),
                );
            }
        }
    }
    let text = lines.join("\n");
    let text = text.trim_matches('\n');
    (!text.is_empty()).then(|| text.to_string())
}

/// A scalar's name in a description: the Rust primitive's, which is also
/// the width and signedness of the C type the header gives it.
fn scalar_name(ty: &Type) -> String {
    last_ident(ty).map_or_else(|| strip(&quote!(#ty)), |i| i.to_string())
}

/// An argument's name in a description: without the underscores Rust puts
/// before the name of one a default body does not use, unless another
/// argument has that name.
fn described_name(arg: &ArgPlan, args: &[ArgPlan]) -> String {
    let name = arg.ident.unraw().to_string();
    let bare = name.trim_start_matches('_');
    let taken = args.iter().any(|a| {
        a.ident != arg.ident && a.ident.unraw().to_string().trim_start_matches('_') == bare
    });
    let names = bare.starts_with(|c: char| !c.is_ascii_digit());
    if names && !taken {
        bare.to_string()
    } else {
        name
    }
}

fn describe_arg(json: &mut Json, arg: &ArgPlan, args: &[ArgPlan]) {
    json.text("{\"name\":");
    json.string(&described_name(arg, args));
    json.text(",\"type\":");
    let tree = |json: &mut Json, ty: &str, pass: &str| {
        json.text(&format!("\"{ty}\",\"pass\":\"{pass}\""));
    };
    match &arg.kind {
        ArgKind::Scalar(ty) => json.string(&scalar_name(ty)),
        ArgKind::Str => json.string("str"),
        ArgKind::Bytes => json.string("bytes"),
        ArgKind::BytesMut => json.string("bytes_mut"),
        ArgKind::Records { name, layout, .. } => {
            json.string("records");
            json.text(",\"record\":");
            json.string(name);
            json.text(&format!(",\"layout\":{layout}"));
        }
        ArgKind::ValueRef | ArgKind::Owned(_) => tree(json, "value", "borrowed"),
        ArgKind::ValueOpt => {
            tree(json, "value", "borrowed");
            json.text(",\"nullable\":true");
        }
        ArgKind::MapRef => tree(json, "map", "borrowed"),
        ArgKind::ListRef => tree(json, "list", "borrowed"),
        ArgKind::ValueOwned => tree(json, "value", "taken"),
        ArgKind::MapOwned => tree(json, "map", "taken"),
        ArgKind::ListOwned => tree(json, "list", "taken"),
        ArgKind::ValueMut => tree(json, "value", "lent"),
        ArgKind::MapMut => tree(json, "map", "lent"),
        ArgKind::ListMut => tree(json, "list", "lent"),
        ArgKind::Object(inner) | ArgKind::BorrowMut(inner) | ArgKind::Borrow(inner) => {
            json.text("\"object\",\"kind\":");
            json.kind_name(inner);
            let pass = if matches!(arg.kind, ArgKind::Object(_)) {
                "taken"
            } else {
                "lent"
            };
            json.text(&format!(",\"pass\":\"{pass}\""));
        }
    }
    json.text("}");
}

fn describe_answer(json: &mut Json, ret: &RetKind) {
    let simple =
        |json: &mut Json, ty: &str| json.text(&format!(",\"answer\":{{\"type\":\"{ty}\"}}"));
    match ret {
        RetKind::Unit => {}
        RetKind::Scalar(ty) => simple(json, &scalar_name(ty)),
        RetKind::Value | RetKind::Owned(_) => simple(json, "value"),
        RetKind::Map => simple(json, "map"),
        RetKind::List => simple(json, "list"),
        RetKind::Text => simple(json, "text"),
        RetKind::Object(inner) => {
            json.text(",\"answer\":{\"type\":\"object\",\"kind\":");
            json.kind_name(inner);
            json.text("}");
        }
    }
}

/// The hash of each generation: FNV-1a over the shape, then every slot's
/// signature up to the generation's last, joined by `;`. The first is the
/// floor hash.
fn generation_hashes(object: bool, methods: &[MethodPlan]) -> Vec<u32> {
    let mut input = String::from(if object { "object" } else { "provider" });
    let mut hashes = Vec::new();
    for (i, m) in methods.iter().enumerate() {
        input.push(';');
        input.push_str(&m.signature);
        if methods.get(i + 1).is_none_or(|next| next.since != m.since) {
            hashes.push(fnv1a(&input));
        }
    }
    hashes
}

/// `<Trait>Vtable::description()`: the kind as data, in the format
/// `docs/encodings.md` states, for a binding to load or a generator to
/// read.
fn description_fn(
    tr: &ItemTrait,
    attr: &KindAttr,
    methods: &[MethodPlan],
    hashes: &[u32],
) -> TokenStream {
    let mut json = Json::default();
    json.text("{\"name\":");
    json.string(&attr.name);
    json.text(&format!(",\"floor_hash\":{}", hashes[0]));
    if let Some(later) = hashes.get(1..).filter(|later| !later.is_empty()) {
        let later: Vec<String> = later.iter().map(u32::to_string).collect();
        json.text(&format!(",\"generations\":[{}]", later.join(",")));
    }
    json.text(&format!(",\"object\":{}", attr.object));
    if let Some(doc) = doc_text(&tr.attrs) {
        json.text(",\"doc\":");
        json.string(&doc);
    }
    json.text(",\"slots\":[");
    for (i, m) in methods.iter().enumerate() {
        if i > 0 {
            json.text(",");
        }
        json.text("{\"name\":");
        json.string(&m.ident.unraw().to_string());
        json.text(&format!(
            ",\"required\":{},\"fallible\":{}",
            m.default.is_none(),
            m.fallible
        ));
        if m.since > 0 {
            json.text(&format!(",\"since\":{}", m.since));
        }
        json.text(",\"args\":[");
        for (j, arg) in m.args.iter().enumerate() {
            if j > 0 {
                json.text(",");
            }
            describe_arg(&mut json, arg, &m.args);
        }
        json.text("]");
        describe_answer(&mut json, &m.ret);
        if m.sensitive {
            json.text(",\"sensitive\":true");
        }
        if let Some(doc) = &m.doc {
            json.text(",\"doc\":");
            json.string(doc);
        }
        json.text("}");
    }
    json.text("]}");
    let pushes = json.0.iter().map(|piece| match piece {
        Piece::Text(text) => quote! { out.push_str(#text); },
        Piece::KindName(ty) => quote! {
            out.push('"');
            for c in <#ty as ::guatiao::library::Kind>::NAME.chars() {
                if c == '"' || c == '\\' {
                    out.push('\\');
                }
                out.push(c);
            }
            out.push('"');
        },
    });
    quote! {
        /// The kind as data, compact JSON: its name, floor hash, and each
        /// slot in table order with its arguments and answer, as the
        /// header declares them, and whether it is required and fallible.
        /// What a binding loads instead of declaring the kind again.
        pub fn description() -> ::guatiao::__private::alloc::string::String {
            let mut out = ::guatiao::__private::alloc::string::String::new();
            #(#pushes)*
            out
        }
    }
}

/// FNV-1a, 32-bit: the same function as `guatiao::library::kind::fnv1a`,
/// which a proc macro cannot call. The two agree by test, on both sides.
pub(crate) fn fnv1a(s: &str) -> u32 {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in s.bytes() {
        hash ^= byte as u32;
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash
}

fn shim_ident(method: &Ident) -> Ident {
    format_ident!("__guatiao_shim_{}", method)
}

/// The `&mut` lent table's shim. Its prefix and [`lent_shim_ident`]'s
/// differ before either ends, so no two methods' shims share a name, `x`
/// and `mut_x` included.
fn lent_mut_shim_ident(method: &Ident) -> Ident {
    format_ident!("__guatiao_lentmut__{}", method)
}

/// The shared lent table's shim.
fn lent_shim_ident(method: &Ident) -> Ident {
    format_ident!("__guatiao_lent__{}", method)
}

/// The flag a kind lending records sets in this image once any have
/// crossed one of its slots, served or called.
fn records_flag(trait_ident: &Ident) -> Ident {
    format_ident!(
        "__GUATIAO_RECORDS_{}",
        trait_ident.to_string().to_uppercase()
    )
}

/// Notes, for this image's `unload`, that records cross: written where a
/// slot lending them is served or called, once its slice is checked.
fn records_note(trait_ident: &Ident, m: &MethodPlan) -> Option<TokenStream> {
    m.args.iter().any(|a| a.kind.record().is_some()).then(|| {
        let flag = records_flag(trait_ident);
        quote! { #flag.store(true, ::core::sync::atomic::Ordering::Relaxed); }
    })
}

/// The module a kind's records structs are written in, beside the trait.
fn records_module(trait_ident: &Ident) -> Ident {
    format_ident!("__guatiao_records_{}", trait_ident)
}

/// The struct a record crosses as: `guatiao_records_<Name>`, its name in C.
fn records_struct(name: &str) -> Ident {
    format_ident!("guatiao_records_{}", name)
}

/// `path` as a module one level down reaches it: `self::` becomes
/// `super::`, and `super::` gains another.
fn from_child(path: &syn::Path) -> syn::Path {
    let mut path = path.clone();
    if path.leading_colon.is_none()
        && let Some(first) = path.segments.first_mut()
    {
        if first.ident == "self" {
            first.ident = format_ident!("super", span = first.ident.span());
        } else if first.ident == "super" {
            path.segments.insert(0, syn::parse_quote!(super));
        }
    }
    path
}

/// The C type of one argument.
fn arg_c_type(kind: &ArgKind, trait_ident: &Ident) -> TokenStream {
    match kind {
        ArgKind::Scalar(ty) => quote!(#ty),
        ArgKind::Str => quote!(::guatiao::Str),
        ArgKind::Bytes => quote!(::guatiao::value::types::Bytes),
        ArgKind::ValueRef | ArgKind::ValueOpt | ArgKind::Owned(_) => {
            quote!(*const ::guatiao::Value)
        }
        ArgKind::MapRef => quote!(*const ::guatiao::Map),
        ArgKind::ListRef => quote!(*const ::guatiao::List),
        ArgKind::ValueOwned | ArgKind::ValueMut => quote!(*mut ::guatiao::Value),
        ArgKind::MapOwned | ArgKind::MapMut => quote!(*mut ::guatiao::Map),
        ArgKind::ListOwned | ArgKind::ListMut => quote!(*mut ::guatiao::List),
        ArgKind::BytesMut => quote!(::guatiao::library::BytesMut),
        ArgKind::Records { name, .. } => {
            let module = records_module(trait_ident);
            let ty = records_struct(name);
            quote!(#module::#ty)
        }
        ArgKind::Object(_) => quote!(::guatiao::library::ObjectRaw),
        ArgKind::BorrowMut(_) | ArgKind::Borrow(_) => {
            quote!(*const ::guatiao::library::ObjectRaw)
        }
    }
}

/// The C type of the out-pointer a return crosses through, or `None`
/// for `()`.
fn ret_c_type(ret: &RetKind) -> Option<TokenStream> {
    match ret {
        RetKind::Unit => None,
        RetKind::Scalar(ty) => Some(quote!(*mut #ty)),
        RetKind::Value | RetKind::Owned(_) => Some(quote!(*mut ::guatiao::Value)),
        RetKind::Map => Some(quote!(*mut ::guatiao::Map)),
        RetKind::List => Some(quote!(*mut ::guatiao::List)),
        RetKind::Text => Some(quote!(*mut ::guatiao::Text)),
        RetKind::Object(_) => Some(quote!(*mut ::guatiao::library::ObjectRaw)),
    }
}

/// An argument's name in the slot's type, which a C header renders: one
/// named `ctx`, `out` or `err` gains `_` until no argument of `m` has the
/// name, so no two parameters of the prototype share one.
fn c_param(m: &MethodPlan, ident: &Ident) -> Ident {
    let name = ident.unraw().to_string();
    if !matches!(name.as_str(), "ctx" | "out" | "err") {
        return ident.clone();
    }
    let mut renamed = format!("{name}_");
    while m.args.iter().any(|a| a.ident.unraw() == renamed) {
        renamed.push('_');
    }
    format_ident!("{}", renamed, span = ident.span())
}

/// The slot's function-pointer type.
fn slot_type(m: &MethodPlan, trait_ident: &Ident) -> TokenStream {
    let args = m.args.iter().map(|a| {
        let ident = c_param(m, &a.ident);
        let ty = arg_c_type(&a.kind, trait_ident);
        quote!(#ident: #ty)
    });
    let out = ret_c_type(&m.ret).map(|ty| quote!(, out: #ty));
    let err = m
        .fallible
        .then(|| quote!(, err: *mut ::guatiao::library::ProviderError));
    quote! {
        unsafe extern "C" fn(ctx: *mut ::core::ffi::c_void #(, #args)* #out #err) -> ::guatiao::Status
    }
}

/// What a shim's `ctx` is, and so how it reaches the implementation.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Receiver {
    /// A provider's `&T`; the shim is generic over `T`.
    Provider,
    /// The `ObjectCell` an object was boxed in; generic over `T`.
    Cell,
    /// The address of a lender's `*mut dyn Trait`, for one call.
    LentMut,
    /// The address of a lender's `*const dyn Trait`, for one call: a
    /// `&mut self` method refuses.
    Lent,
}

/// The shim: reads its arguments, calls the implementation, writes the
/// answer. Every `unsafe` is a call into the runtime.
fn emit_shim(
    trait_ident: &Ident,
    table: &Ident,
    receiver: Receiver,
    m: &MethodPlan,
) -> TokenStream {
    let shim = match receiver {
        Receiver::Provider | Receiver::Cell => shim_ident(&m.ident),
        Receiver::LentMut => lent_mut_shim_ident(&m.ident),
        Receiver::Lent => lent_shim_ident(&m.ident),
    };
    let generics = match receiver {
        Receiver::Provider | Receiver::Cell => quote!(<__T: #trait_ident>),
        Receiver::LentMut | Receiver::Lent => quote!(),
    };
    let method = &m.ident;
    let params = m.args.iter().map(|a| {
        let ident = &a.ident;
        let ty = arg_c_type(&a.kind, trait_ident);
        quote!(#ident: #ty)
    });
    let out_param = ret_c_type(&m.ret).map(|ty| quote!(, __out: #ty));
    let err_param = m
        .fallible
        .then(|| quote!(, __err: *mut ::guatiao::library::ProviderError));

    // A conversion failure inside a fallible method is an error the
    // caller sees; the plan refuses conversions in infallible ones.
    let fail = |status: TokenStream| {
        if m.fallible {
            quote! {
                // SAFETY: the proxy passes a writable error slot.
                return unsafe { ::guatiao::library::kind::write_err(__err, ::core::convert::Into::into(#status)) };
            }
        } else {
            quote! { return #status; }
        }
    };

    // An object argument is OWNED the moment the call is made: whatever
    // happens next, this side must destroy it. So objects are taken first,
    // before `ctx` is checked and before any other argument can fail —
    // once bound, an early `return` drops the handle and that runs the
    // destroy. A provider with no instance (`ctx` null) refusing a call
    // must not leak what it was handed.
    let object_reads = m.args.iter().filter_map(|a| {
        let ident = &a.ident;
        let ArgKind::Object(inner) = &a.kind else {
            return None;
        };
        // Always fallible: the plan requires `Result` for an object.
        Some(quote! {
            // SAFETY: the proxy passes an object it handed across.
            let #ident = match unsafe { ::guatiao::library::kind::object_arg::<#inner>(#ident) } {
                ::core::result::Result::Ok(__v) => __v,
                // SAFETY: the proxy passes a writable error slot.
                ::core::result::Result::Err(__e) => {
                    return unsafe { ::guatiao::library::kind::write_err(__err, __e) };
                }
            };
        })
    });

    // A tree by value is owned from the call on, so it is taken before
    // anything can return early: held in a `Result`, it is freed by any
    // `return` that follows, and only a null pointer, which owns nothing,
    // or a map whose keys are refused (freed on the spot) is an `Err`.
    let tree_takes: Vec<TokenStream> = m
        .args
        .iter()
        .filter_map(|a| {
            let ident = &a.ident;
            let take = match &a.kind {
                ArgKind::ValueOwned => quote!(value_owned),
                ArgKind::MapOwned => quote!(map_owned),
                ArgKind::ListOwned => quote!(list_owned),
                _ => return None,
            };
            Some(quote! {
                // SAFETY: the proxy hands the tree over with the call.
                let #ident = unsafe { ::guatiao::library::kind::#take(#ident) };
            })
        })
        .collect();

    let reads = m.args.iter().map(|a| {
        let ident = &a.ident;
        match &a.kind {
            ArgKind::Scalar(_) | ArgKind::Object(_) => quote!(),
            ArgKind::ValueOwned | ArgKind::MapOwned | ArgKind::ListOwned => {
                let f = fail(quote!(__s));
                quote! {
                    let #ident = match #ident {
                        ::core::result::Result::Ok(__v) => __v,
                        ::core::result::Result::Err(__s) => { #f }
                    };
                }
            }
            ArgKind::Str => {
                let f = fail(quote!(::guatiao::Status::from(__e)));
                quote! {
                    // The caller may be C: checked where it arrives.
                    let #ident = match ::core::str::from_utf8(::core::convert::Into::into(#ident)) {
                        ::core::result::Result::Ok(__v) => __v,
                        ::core::result::Result::Err(__e) => { #f }
                    };
                }
            }
            ArgKind::Bytes => {
                quote! {
                    let #ident: &[u8] = ::core::convert::From::from(#ident);
                }
            }
            ArgKind::ValueRef => {
                let f = fail(quote!(__s));
                quote! {
                    // SAFETY: the proxy passes a well-formed value.
                    let #ident = match unsafe { ::guatiao::library::kind::value_arg(#ident) } {
                        ::core::result::Result::Ok(__v) => __v,
                        ::core::result::Result::Err(__s) => { #f }
                    };
                }
            }
            ArgKind::ValueOpt => quote! {
                // SAFETY: the proxy passes null or a well-formed value.
                let #ident = unsafe { ::guatiao::library::kind::value_opt(#ident) };
            },
            ArgKind::MapRef => {
                let f = fail(quote!(__s));
                quote! {
                    // SAFETY: the proxy passes a well-formed map.
                    let #ident = match unsafe { ::guatiao::library::kind::map_arg(#ident) } {
                        ::core::result::Result::Ok(__v) => __v,
                        ::core::result::Result::Err(__s) => { #f }
                    };
                }
            }
            ArgKind::ListRef => {
                let f = fail(quote!(__s));
                quote! {
                    // SAFETY: the proxy passes a well-formed list.
                    let #ident = match unsafe { ::guatiao::library::kind::list_arg(#ident) } {
                        ::core::result::Result::Ok(__v) => __v,
                        ::core::result::Result::Err(__s) => { #f }
                    };
                }
            }
            ArgKind::ValueMut | ArgKind::MapMut | ArgKind::ListMut => {
                let f = fail(quote!(__s));
                let read = match &a.kind {
                    ArgKind::ValueMut => quote!(value_mut_arg),
                    ArgKind::MapMut => quote!(map_mut_arg),
                    _ => quote!(list_mut_arg),
                };
                quote! {
                    // SAFETY: the proxy lends a well-formed tree for the call,
                    // reached through nothing else until it returns.
                    let #ident = match unsafe { ::guatiao::library::kind::#read(#ident) } {
                        ::core::result::Result::Ok(__v) => __v,
                        ::core::result::Result::Err(__s) => { #f }
                    };
                }
            }
            ArgKind::Owned(ty) => {
                let f = fail(quote!(::guatiao::library::ProviderError::new(
                    ::guatiao::Status::GUATIAO_ERR_BAD_VALUE,
                    &::guatiao::__private::alloc::string::ToString::to_string(&__e),
                )));
                let f2 = fail(quote!(__s));
                quote! {
                    // SAFETY: the proxy passes a well-formed value.
                    let #ident = match unsafe { ::guatiao::library::kind::value_arg(#ident) } {
                        ::core::result::Result::Ok(__v) => __v,
                        ::core::result::Result::Err(__s) => { #f2 }
                    };
                    let #ident: #ty = match <#ty as ::guatiao::FromValue>::from_value(#ident) {
                        ::core::result::Result::Ok(__v) => __v,
                        ::core::result::Result::Err(__e) => { #f }
                    };
                }
            }
            ArgKind::BytesMut => {
                quote! {
                    let #ident: &mut [u8] = ::core::convert::From::from(#ident);
                }
            }
            // Always fallible: the plan requires `Result` for records. Only
            // the pointer and the length are checked; no record is read.
            ArgKind::Records { elem, .. } => quote! {
                // SAFETY: the caller lends `len` records at `ptr` for the
                // call; null, misalignment and length are checked here.
                let #ident = unsafe {
                    ::guatiao::library::RecordsMut::<#elem>::from_raw_parts(#ident.ptr, #ident.len)
                };
                let #ident: &mut [#elem] = match ::core::convert::TryFrom::try_from(#ident) {
                    ::core::result::Result::Ok(__v) => __v,
                    // SAFETY: the proxy passes a writable error slot.
                    ::core::result::Result::Err(__e) => {
                        return unsafe { ::guatiao::library::kind::write_err(__err, __e) };
                    }
                };
            },
            // Always fallible: the plan requires `Result` for a lent object.
            // Nothing is owned, so a refusal destroys nothing.
            ArgKind::BorrowMut(inner) => quote! {
                // SAFETY: the proxy passes an object lent for the call.
                let mut #ident = match unsafe { ::guatiao::library::kind::borrowed_mut_arg::<#inner>(#ident) } {
                    ::core::result::Result::Ok(__v) => __v,
                    // SAFETY: the proxy passes a writable error slot.
                    ::core::result::Result::Err(__e) => {
                        return unsafe { ::guatiao::library::kind::write_err(__err, __e) };
                    }
                };
            },
            ArgKind::Borrow(inner) => quote! {
                // SAFETY: the proxy passes an object lent for the call.
                let #ident = match unsafe { ::guatiao::library::kind::borrowed_arg::<#inner>(#ident) } {
                    ::core::result::Result::Ok(__v) => __v,
                    // SAFETY: the proxy passes a writable error slot.
                    ::core::result::Result::Err(__e) => {
                        return unsafe { ::guatiao::library::kind::write_err(__err, __e) };
                    }
                };
            },
        }
    });

    let call_args = m.args.iter().map(|a| {
        let ident = &a.ident;
        match &a.kind {
            ArgKind::BorrowMut(_) => quote!(&mut *#ident),
            ArgKind::Borrow(_) => quote!(&*#ident),
            _ => quote!(#ident),
        }
    });
    // A tree is built in the allocator the caller's carrier names, through
    // `<method>_in`; any other answer through the method itself.
    let call = if m.answers_tree() {
        let in_method = in_ident(method);
        quote!(__this.#in_method(#(#call_args,)* __alloc))
    } else {
        quote!(__this.#method(#(#call_args),*))
    };
    let alloc_read = matches!(
        m.ret,
        RetKind::Value | RetKind::Map | RetKind::List | RetKind::Owned(_)
    )
    .then(|| {
        let read = if m.sensitive {
            quote!(::guatiao::library::kind::return_alloc_or(
                __out,
                ::guatiao::Alloc::wiping()
            ))
        } else {
            quote!(::guatiao::library::kind::return_alloc(__out))
        };
        quote! {
            // SAFETY: the proxy passes an initialised out slot, and the
            // allocator a carrier names outlives what is built through it.
            let __alloc = unsafe { #read };
        }
    });

    // Who `ctx` is: a provider's `&T`, the cell an object was boxed in, or
    // the address of a lender's pointer.
    let this = match receiver {
        Receiver::Cell if m.mutable => quote! {
            // SAFETY: the table was built for `__T` and an object's `ctx`
            // is the cell `into_object` boxed; a `&mut self` slot is
            // reached through `&mut` to the one handle.
            let ::core::option::Option::Some(__this) =
                (unsafe { ::guatiao::library::kind::object_mut::<#table, __T>(__ctx) })
            else {
                return ::guatiao::Status::GUATIAO_ERR_NULL;
            };
        },
        Receiver::Cell => quote! {
            // SAFETY: the table was built for `__T` and an object's `ctx`
            // is the cell `into_object` boxed; a `&self` slot is reached
            // through a shared borrow, shared across threads only when the
            // kind is `Sync`.
            let ::core::option::Option::Some(__this) =
                (unsafe { ::guatiao::library::kind::object_ref::<#table, __T>(__ctx) })
            else {
                return ::guatiao::Status::GUATIAO_ERR_NULL;
            };
        },
        Receiver::Provider => quote! {
            // SAFETY: the table was built for `__T` and the descriptor's
            // `ctx` is a `&__T`.
            let ::core::option::Option::Some(__this) =
                (unsafe { ::guatiao::library::kind::ctx_ref::<__T>(__ctx) })
            else {
                return ::guatiao::Status::GUATIAO_ERR_NULL;
            };
        },
        Receiver::LentMut if m.mutable => quote! {
            // SAFETY: a table `lent_mut()` built is lent with `ctx` the
            // address of the lender's `*mut dyn` for the call; a `&mut self`
            // slot is reached through `&mut` to the one `BorrowedMut`.
            let ::core::option::Option::Some(__this) =
                (unsafe { ::guatiao::library::kind::lent_mut::<dyn #trait_ident>(__ctx) })
            else {
                return ::guatiao::Status::GUATIAO_ERR_NULL;
            };
        },
        Receiver::LentMut => quote! {
            // SAFETY: a table `lent_mut()` built is lent with `ctx` the
            // address of the lender's `*mut dyn`, read here as a `*const
            // dyn`; a `&self` slot is reached through a shared borrow of the
            // `BorrowedMut`, shared across threads only when the kind is
            // `Sync`.
            let ::core::option::Option::Some(__this) =
                (unsafe { ::guatiao::library::kind::lent_ref::<dyn #trait_ident>(__ctx) })
            else {
                return ::guatiao::Status::GUATIAO_ERR_NULL;
            };
        },
        Receiver::Lent => quote! {
            // SAFETY: a table `lent()` built is lent with `ctx` the address
            // of the lender's `*const dyn` for the call; shared across
            // threads only when the kind is `Sync`.
            let ::core::option::Option::Some(__this) =
                (unsafe { ::guatiao::library::kind::lent_ref::<dyn #trait_ident>(__ctx) })
            else {
                return ::guatiao::Status::GUATIAO_ERR_NULL;
            };
        },
    };

    // A tree is written once it lives in the carrier's allocator: a default
    // `<method>_in`, or one that ignores `alloc`, built it in this side's.
    let err_slot = if m.fallible {
        quote!(__err)
    } else {
        quote!(::core::ptr::null_mut())
    };
    let tree_out = |moved: TokenStream, answer: TokenStream| {
        quote! {
            match ::guatiao::library::kind::#moved(#answer, __alloc) {
                // SAFETY: the proxy passes a writable out slot.
                ::core::result::Result::Ok(__v) => unsafe { ::guatiao::library::kind::write_out(__out, __v) },
                // SAFETY: the proxy passes a writable error slot, or none.
                ::core::result::Result::Err(__e) => unsafe { ::guatiao::library::kind::write_err(#err_slot, __e) },
            }
        }
    };

    // What the implementation answered, as the status the shim returns.
    let write = |answer: TokenStream| match &m.ret {
        RetKind::Unit => quote! { { let _ = #answer; ::guatiao::Status::GUATIAO_OK } },
        RetKind::Value => tree_out(quote!(value_ret), answer),
        RetKind::Map => tree_out(quote!(map_ret), answer),
        RetKind::List => tree_out(quote!(list_ret), answer),
        RetKind::Scalar(_) => quote! {
            // SAFETY: the proxy passes a writable out slot.
            unsafe { ::guatiao::library::kind::write_out(__out, #answer) }
        },
        RetKind::Text => quote! {
            // SAFETY: the proxy passes a writable out slot.
            unsafe { ::guatiao::library::kind::write_out(__out, ::guatiao::Text::new(&#answer)) }
        },
        RetKind::Owned(ty) => quote! {
            match <#ty as ::guatiao::ToValue>::to_value_in(&#answer, __alloc) {
                // SAFETY: the proxy passes a writable out slot.
                ::core::result::Result::Ok(__v) => unsafe { ::guatiao::library::kind::write_out(__out, __v) },
                // SAFETY: the proxy passes a writable error slot.
                ::core::result::Result::Err(__e) => unsafe {
                    ::guatiao::library::kind::write_err(__err, <::guatiao::library::ProviderError as ::core::convert::From<_>>::from(__e))
                },
            }
        },
        RetKind::Object(inner) => quote! {
            // SAFETY: the proxy passes a writable out slot.
            unsafe { ::guatiao::library::kind::object_out::<#inner>(__out, #answer) }
        },
    };
    let body = if m.fallible {
        let ok = write(quote!(__answer));
        quote! {
            match #call {
                ::core::result::Result::Ok(__answer) => { #ok }
                // SAFETY: the proxy passes a writable error slot.
                ::core::result::Result::Err(__e) => unsafe { ::guatiao::library::kind::write_err(__err, __e) },
            }
        }
    } else {
        write(call)
    };

    // Lent as `&dyn`, a `&mut self` method has no receiver it may use: the
    // slot refuses, after taking any object it was handed.
    if receiver == Receiver::Lent && m.mutable {
        let message = format!(
            "lent as `&dyn {trait_ident}`, which cannot call `{method}`: it takes `&mut self`"
        );
        let refuse = if m.fallible {
            quote! {
                // SAFETY: the caller passes a writable error slot.
                unsafe {
                    ::guatiao::library::kind::write_err(
                        __err,
                        ::guatiao::library::ProviderError::new(
                            ::guatiao::Status::GUATIAO_ERR_UNSUPPORTED,
                            #message,
                        ),
                    )
                }
            }
        } else {
            quote!(::guatiao::Status::GUATIAO_ERR_UNSUPPORTED)
        };
        return quote! {
            /// # Safety
            ///
            /// Called through the table `lent()` built.
            #[doc(hidden)]
            #[allow(unused_variables)]
            pub unsafe extern "C" fn #shim(
                __ctx: *mut ::core::ffi::c_void
                #(, #params)*
                #out_param
                #err_param
            ) -> ::guatiao::Status {
                ::guatiao::library::kind::catch(|| {
                    #(#tree_takes)*
                    #(#object_reads)*
                    #refuse
                })
            }
        };
    }

    let note = records_note(trait_ident, m);
    let safety = match receiver {
        Receiver::Provider => quote! {
            /// Called through the table `of::<__T>()` built, with the `ctx`
            /// that table's provider declared: a `&__T`.
        },
        Receiver::Cell => quote! {
            /// Called through the table `of::<__T>()` built, with the `ctx`
            /// `into_object` boxed for a `__T`.
        },
        Receiver::LentMut | Receiver::Lent => quote! {
            /// Called through the lent table, with `ctx` the address of the
            /// lender's pointer, for the call.
        },
    };
    quote! {
        /// # Safety
        ///
        #safety
        #[doc(hidden)]
        pub unsafe extern "C" fn #shim #generics(
            __ctx: *mut ::core::ffi::c_void
            #(, #params)*
            #out_param
            #err_param
        ) -> ::guatiao::Status {
            ::guatiao::library::kind::catch(|| {
                #(#tree_takes)*
                #(#object_reads)*
                #this
                #(#reads)*
                #note
                #alloc_read
                #body
            })
        }
    }
}

/// The proxy method: reads its slot, marshals the arguments, calls, and
/// converts the answer back.
fn emit_proxy(table: &Ident, trait_ident: &Ident, m: &MethodPlan) -> TokenStream {
    let method = &m.ident;
    let slot_ty = slot_type(m, trait_ident);
    let ret_ty = &m.ret_ty;
    let params: Vec<TokenStream> = m
        .args
        .iter()
        .map(|a| {
            let ident = &a.ident;
            let ty = &a.ty;
            quote!(#ident: #ty)
        })
        .collect();

    // An error on the proxy side: `Err` for a fallible method, a panic
    // for one that cannot fail (the failure is then a broken table or a
    // provider bug, which in-process would also have been a panic).
    let name = method.to_string();
    let fail = |e: TokenStream| {
        if m.fallible {
            quote! { return ::core::result::Result::Err(#e); }
        } else {
            quote! {
                ::core::panic!(
                    "guatiao: the provider failed `{}`, which cannot fail: {}",
                    #name, #e
                );
            }
        }
    };

    let handed_over = |a: &&ArgPlan| {
        matches!(
            a.kind,
            ArgKind::ValueOwned | ArgKind::MapOwned | ArgKind::ListOwned
        )
    };
    let in_order = m
        .args
        .iter()
        .filter(|a| !handed_over(a))
        .chain(m.args.iter().filter(handed_over));
    let marshals = in_order.map(|a| {
        let ident = &a.ident;
        let name = format_ident!("__arg_{}", ident);
        match &a.kind {
            ArgKind::Scalar(_) => quote! { let #name = #ident; },
            ArgKind::Str => quote! { let #name = ::guatiao::Str::new(#ident); },
            ArgKind::Bytes => quote! {
                let #name = ::guatiao::value::types::Bytes::new(#ident);
            },
            ArgKind::ValueRef => quote! { let #name = #ident as *const ::guatiao::Value; },
            ArgKind::MapRef => quote! { let #name = #ident as *const ::guatiao::Map; },
            ArgKind::ListRef => quote! { let #name = #ident as *const ::guatiao::List; },
            // Handed over with the call: the callee frees it, so this side
            // forgets it. Marshalled after every argument that can fail.
            ArgKind::ValueOwned | ArgKind::MapOwned | ArgKind::ListOwned => {
                let held = format_ident!("__own_{}", ident);
                let ty = match &a.kind {
                    ArgKind::ValueOwned => quote!(::guatiao::Value),
                    ArgKind::MapOwned => quote!(::guatiao::Map),
                    _ => quote!(::guatiao::List),
                };
                quote! {
                    let mut #held = ::core::mem::ManuallyDrop::new(#ident);
                    let #name = &mut *#held as *mut #ty;
                }
            }
            // Lent for the call: the allocator it records now is where
            // whatever the callee adds is moved once it returns.
            ArgKind::ValueMut | ArgKind::MapMut | ArgKind::ListMut => {
                let home = format_ident!("__home_{}", ident);
                let ty = match &a.kind {
                    ArgKind::ValueMut => quote!(::guatiao::Value),
                    ArgKind::MapMut => quote!(::guatiao::Map),
                    _ => quote!(::guatiao::List),
                };
                quote! {
                    let #home = ::guatiao::library::kind::lent_home(&*#ident);
                    let #name = &mut *#ident as *mut #ty;
                }
            }
            ArgKind::ValueOpt => quote! {
                let #name = #ident.map_or(::core::ptr::null(), |__v| __v as *const ::guatiao::Value);
            },
            ArgKind::Owned(ty) => {
                let f = fail(quote!(<::guatiao::library::ProviderError as ::core::convert::From<_>>::from(__e)));
                let alloc = proxy_alloc(m);
                quote! {
                    let #name = match <#ty as ::guatiao::ToValue>::to_value_in(&#ident, #alloc) {
                        ::core::result::Result::Ok(__v) => __v,
                        ::core::result::Result::Err(__e) => { #f }
                    };
                    let #name = &#name as *const ::guatiao::Value;
                }
            }
            ArgKind::BytesMut => quote! {
                let #name = ::guatiao::library::BytesMut::new(#ident);
            },
            ArgKind::Records { name: record, .. } => {
                let module = records_module(trait_ident);
                let ty = records_struct(record);
                quote! {
                    let #name = ::guatiao::library::RecordsMut::new(#ident);
                    let #name = #module::#ty {
                        ptr: #name.ptr(),
                        len: #name.len(),
                        _borrows: ::core::marker::PhantomData,
                    };
                }
            }
            // Ownership crosses with the call: the callee destroys it.
            ArgKind::Object(_) => quote! { let #name = #ident.into_raw(); },
            // Lent for the call: the lent table's slots read `ctx` as the
            // address of this pointer, and both stay on this stack.
            ArgKind::BorrowMut(inner) => {
                let slot = format_ident!("__lent_{}", ident);
                let raw = format_ident!("__raw_{}", ident);
                quote! {
                    let #slot: *mut _ = #ident;
                    let #raw = ::guatiao::library::kind::lend_mut::<#inner>(
                        ::core::ptr::addr_of!(#slot).cast_mut().cast(),
                    );
                    let #name = &#raw as *const ::guatiao::library::ObjectRaw;
                }
            }
            ArgKind::Borrow(inner) => {
                let slot = format_ident!("__lent_{}", ident);
                let raw = format_ident!("__raw_{}", ident);
                quote! {
                    let #slot: *const _ = #ident;
                    let #raw = ::guatiao::library::kind::lend::<#inner>(
                        ::core::ptr::addr_of!(#slot).cast_mut().cast(),
                    );
                    let #name = &#raw as *const ::guatiao::library::ObjectRaw;
                }
            }
        }
    });
    let arg_names = m.args.iter().map(|a| format_ident!("__arg_{}", a.ident));

    // A tree crosses through a carrier: an empty container recording the
    // allocator the answer is wanted in, which the shim builds into.
    let carrier = |ty: TokenStream| {
        quote! {
            let mut __out = <#ty as ::guatiao::library::kind::Carrier>::carrier(__alloc);
        }
    };
    let out_init = match &m.ret {
        RetKind::Unit => quote!(),
        RetKind::Scalar(ty) => quote! { let mut __out: #ty = ::core::default::Default::default(); },
        RetKind::Value | RetKind::Owned(_) => carrier(quote!(::guatiao::Value)),
        RetKind::Map => carrier(quote!(::guatiao::Map)),
        RetKind::List => carrier(quote!(::guatiao::List)),
        RetKind::Text => quote! { let mut __out = ::guatiao::Text::new(""); },
        RetKind::Object(_) => quote! { let mut __out = ::guatiao::library::ObjectRaw::null(); },
    };
    let out_arg = if matches!(m.ret, RetKind::Unit) {
        quote!()
    } else {
        quote!(, &mut __out)
    };
    let err_init = m
        .fallible
        .then(|| quote! { let mut __err = ::guatiao::library::ProviderError::none(); });
    let err_arg = m.fallible.then(|| quote!(, &mut __err));

    let on_status = if m.fallible && m.sensitive {
        // A sensitive slot's message may quote the secret: it is moved
        // into the wiping allocator, as the answer is.
        quote! {
            if __status != ::guatiao::Status::GUATIAO_OK {
                return ::core::result::Result::Err(::guatiao::library::kind::take_err_in(
                    __err,
                    __status,
                    ::guatiao::Alloc::wiping(),
                ));
            }
        }
    } else if m.fallible {
        quote! {
            if __status != ::guatiao::Status::GUATIAO_OK {
                return ::core::result::Result::Err(::guatiao::library::kind::take_err(__err, __status));
            }
        }
    } else {
        let f = fail(quote!(::core::format_args!("{:?}", __status)));
        quote! {
            if __status != ::guatiao::Status::GUATIAO_OK {
                #f
            }
        }
    };

    let answer = match &m.ret {
        // A unit answer in an infallible method is the block's own end;
        // spelling `()` there is what clippy calls an unneeded unit.
        RetKind::Unit if !m.fallible => quote!(),
        RetKind::Unit => quote!(()),
        RetKind::Scalar(_) => quote!(__out),
        // A tree the library built is moved into this side's allocator
        // before the caller sees it, so nothing it holds needs the
        // library's allocator once the library is gone.
        RetKind::Value | RetKind::Map | RetKind::List => {
            let f = fail(quote!(__e));
            let ret = match &m.ret {
                RetKind::Value => quote!(value_ret),
                RetKind::Map => quote!(map_ret),
                _ => quote!(list_ret),
            };
            quote! {
                match ::guatiao::library::kind::#ret(__out, __alloc) {
                    ::core::result::Result::Ok(__v) => __v,
                    ::core::result::Result::Err(__e) => { #f }
                }
            }
        }
        RetKind::Text => {
            let f = fail(quote!(__e));
            quote! {
                match ::guatiao::library::kind::text_ret(__out) {
                    ::core::result::Result::Ok(__v) => ::guatiao::__private::alloc::string::ToString::to_string(&*__v),
                    ::core::result::Result::Err(__e) => { #f }
                }
            }
        }
        RetKind::Owned(ty) => {
            let f = fail(quote!(::guatiao::library::ProviderError::new(
                ::guatiao::Status::GUATIAO_ERR_BAD_VALUE,
                &::guatiao::__private::alloc::string::ToString::to_string(&__e),
            )));
            quote! {
                match <#ty as ::guatiao::FromValue>::from_value(&__out) {
                    ::core::result::Result::Ok(__v) => __v,
                    ::core::result::Result::Err(__e) => { #f }
                }
            }
        }
        RetKind::Object(inner) => {
            // The object holds what this proxy holds on the library that
            // made it, through a shared borrow of the receiver.
            let from = if m.mutable {
                quote!(&*self)
            } else {
                quote!(self)
            };
            // Always fallible: the plan requires `Result` for an object.
            quote! {
                // SAFETY: the shim wrote an object it handed across, or left
                // the slot null.
                match unsafe { ::guatiao::library::kind::object_ret::<#inner, _>(__out, #from) } {
                    ::core::result::Result::Ok(__v) => __v,
                    ::core::result::Result::Err(__e) => { return ::core::result::Result::Err(__e); }
                }
            }
        }
    };
    let answer = if m.fallible {
        quote!(::core::result::Result::Ok(#answer))
    } else {
        answer
    };

    // The allocator the answer is wanted in: the one `<method>_in` was
    // handed for a tree, this side's own for a value decoded on arrival.
    let alloc_param = m.alloc_param();
    let alloc_init = if m.answers_tree() {
        Some(quote! { let __alloc = #alloc_param; })
    } else {
        let alloc = proxy_alloc(m);
        matches!(m.ret, RetKind::Owned(_)).then(|| quote! { let __alloc = #alloc; })
    };
    // A tree lent mutably is settled after the call, OK or not: whatever
    // the callee put into it is moved into the allocator it recorded, so
    // nothing in it needs the callee's. A refused call's own error wins.
    let lent: Vec<&ArgPlan> = m.args.iter().filter(|a| a.kind.is_lent_tree()).collect();
    let settle = (!lent.is_empty()).then(|| {
        let settles = lent.iter().map(|a| {
            let ident = &a.ident;
            let home = format_ident!("__home_{}", ident);
            quote! { .and(::guatiao::library::kind::lent_settle(&mut *#ident, #home)) }
        });
        quote! {
            let __settled: ::core::result::Result<(), ::guatiao::library::ProviderError> =
                ::core::result::Result::Ok(()) #(#settles)*;
        }
    });
    let settled = (!lent.is_empty()).then(|| {
        let f = fail(quote!(__e));
        quote! {
            if let ::core::result::Result::Err(__e) = __settled {
                #f
            }
        }
    });
    let note = records_note(trait_ident, m);
    let call = quote! {
        #(#marshals)*
        #note
        #out_init
        #err_init
        // SAFETY: the slot's own signature, within the table validation
        // sized; every pointer is a live local or a borrowed argument.
        let __status = unsafe { __f(self.ctx() #(, #arg_names)* #out_arg #err_arg) };
        #settle
        #on_status
        #settled
        #answer
    };

    let body = match &m.default {
        // A required slot: validation established it is present.
        None => quote! {
            // SAFETY: the slot at that offset has this type in `#table`.
            let __f: #slot_ty = unsafe { self.slot(::core::mem::offset_of!(#table, #method)) }
                .expect("validated: a required slot is present and non-null");
            #call
        },
        // An optional slot: null when the provider leaves it out, so the
        // default body runs, exactly as it would on a type implementing the
        // trait, and a tree it answers is moved into the allocator asked for.
        Some(block) => {
            let fallback = if m.answers_tree() {
                let ret = match &m.ret {
                    RetKind::Value => quote!(value_ret),
                    RetKind::Map => quote!(map_ret),
                    _ => quote!(list_ret),
                };
                let rehome = if m.fallible {
                    quote!(__out.and_then(|__v| ::guatiao::library::kind::#ret(__v, __alloc)))
                } else {
                    let f = fail(quote!(__e));
                    quote! {
                        match ::guatiao::library::kind::#ret(__out, __alloc) {
                            ::core::result::Result::Ok(__v) => __v,
                            ::core::result::Result::Err(__e) => { #f }
                        }
                    }
                };
                quote! {{
                    let __out = (|| #ret_ty #block)();
                    #rehome
                }}
            } else {
                quote!(#block)
            };
            quote! {
                // SAFETY: the slot at that offset has this type in `#table`.
                match unsafe { self.slot::<#slot_ty>(::core::mem::offset_of!(#table, #method)) } {
                    ::core::option::Option::Some(__f) => { #call }
                    ::core::option::Option::None => #fallback
                }
            }
        }
    };

    let receiver = if m.mutable {
        quote!(&mut self)
    } else {
        quote!(&self)
    };
    if !m.answers_tree() {
        return quote! {
            fn #method(#receiver #(, #params)*) #ret_ty {
                #alloc_init
                #body
            }
        };
    }
    // A tree: the call with the caller's allocator, and the method itself
    // asking for this side's.
    let in_method = in_ident(method);
    let names = m.args.iter().map(|a| &a.ident);
    let home = proxy_alloc(m);
    quote! {
        fn #in_method(#receiver #(, #params)*, #alloc_param: ::guatiao::Alloc) #ret_ty {
            #alloc_init
            #body
        }

        fn #method(#receiver #(, #params)*) #ret_ty {
            self.#in_method(#(#names,)* #home)
        }
    }
}

/// `<Trait>Offers`: the trait `has_slot` leaves the kind's for, on a
/// `wrapper` kind.
fn offers_trait(trait_ident: &Ident) -> Ident {
    format_ident!("{}Offers", trait_ident.unraw())
}

/// `<Trait>Wrapper`: the trait an implementation passing calls on to
/// another implements in place of the kind's.
fn wrapper_trait(trait_ident: &Ident) -> Ident {
    format_ident!("{}Wrapper", trait_ident.unraw())
}

/// What the compiler prints for an implementation of a `wrapper` kind that
/// implements neither `<Trait>Offers` nor `<Trait>Wrapper`. On both traits:
/// rustc names whichever bound it reports, the blanket impl's included.
fn unsaid_offers(trait_ident: &Ident) -> TokenStream {
    let kind = trait_ident.unraw();
    let message = format!("`{{Self}}` does not say which slots of `{kind}` it offers");
    let label = format!("does not say which slots of `{kind}` it offers");
    let note = format!(
        "one that answers by itself writes `impl {kind}Offers for {{Self}} {{{{}}}}`; one that \
         passes calls on to another `{kind}` implements `{kind}Wrapper` in place of `{kind}`"
    );
    quote! {
        #[diagnostic::on_unimplemented(message = #message, label = #label, note = #note)]
    }
}

/// `<Trait>Offers` and its `has_slot`, a supertrait of a `wrapper` kind's.
fn emit_offers(trait_ident: &Ident, vis: &syn::Visibility, slot_enum: &Ident) -> TokenStream {
    let offers = offers_trait(trait_ident);
    let kind = trait_ident.unraw();
    let lines = [
        format!(" Which slots of `{kind}` an implementation offers: a supertrait of `{kind}`."),
        String::new(),
        format!(" An implementation answering every slot itself writes `impl {offers} for"),
        " Mine {}`, keeping the provided `has_slot`. One passing calls on to another".to_string(),
        format!(" implements `{kind}Wrapper` in place of `{kind}`, which implements this."),
    ];
    let unsaid = unsaid_offers(trait_ident);
    quote! {
        #(#[doc = #lines])*
        #unsaid
        #vis trait #offers {
            /// Whether the other side offers `slot`. Through a table, whether
            /// it fills the slot: a table built before the slot's generation,
            /// or one leaving an optional slot null, does not, and calling the
            /// method then runs its default body. An implementation in this
            /// program answers `true`.
            ///
            /// Ask before calling a slot whose absence the caller must tell
            /// from its answer.
            fn has_slot(&self, slot: #slot_enum) -> bool {
                let _ = slot;
                true
            }
        }
    }
}

/// `<Trait>Wrapper` and the blanket impls making each of its
/// implementations the kind: every slot passed on to `inner` up to the
/// generation `KNOWS` names, a later one running the kind's default body.
fn emit_wrapper(
    trait_ident: &Ident,
    vis: &syn::Visibility,
    supertraits: &syn::punctuated::Punctuated<syn::TypeParamBound, syn::Token![+]>,
    slot_enum: &Ident,
    methods: &[MethodPlan],
) -> TokenStream {
    let wrapper = wrapper_trait(trait_ident);
    let offers = offers_trait(trait_ident);
    let kind = trait_ident.unraw();
    let receiver = |m: &MethodPlan| {
        if m.mutable {
            (quote!(&mut self), quote!(self.inner_mut()), "inner_mut")
        } else {
            (quote!(&self), quote!(self.inner()), "inner")
        }
    };
    let typed = |a: &ArgPlan| {
        let ident = &a.ident;
        let ty = &a.ty;
        quote!(#ident: #ty)
    };
    let slots = methods.iter().map(|m| {
        let method = &m.ident;
        let ret_ty = &m.ret_ty;
        let (receiver, inner, through) = receiver(m);
        let names = m.args.iter().map(|a| &a.ident);
        let passed = quote!(#inner.#method(#(#names),*));
        if m.since == 0 {
            let params = m.args.iter().map(typed);
            let doc = format!(" `{}`, passed on to `{through}`.", method.unraw());
            return quote! {
                #[doc = #doc]
                fn #method(#receiver #(, #params)*) #ret_ty {
                    #passed
                }
            };
        }
        // The default body is the kind's, as declared: its own patterns
        // (`mut spec`) come with it, and `self` is this wrapper.
        let params = m.args.iter().map(|a| {
            let pat = &a.pat;
            let ty = &a.ty;
            quote!(#pat: #ty)
        });
        let default = m
            .default
            .as_ref()
            .expect("a slot of a later generation has a default body");
        let since = proc_macro2::Literal::u32_unsuffixed(m.since);
        let lines = [
            format!(
                " `{}`, of generation {}: passed on to `{through}` when `KNOWS` is {} or",
                method.unraw(),
                m.since,
                m.since
            ),
            " more; else the kind's default body, run over this wrapper.".to_string(),
        ];
        quote! {
            #(#[doc = #lines])*
            fn #method(#receiver #(, #params)*) #ret_ty {
                if #since <= Self::KNOWS {
                    #passed
                } else #default
            }
        }
    });
    let ins = methods.iter().filter(|m| m.answers_tree()).map(|m| {
        let method = &m.ident;
        let in_method = in_ident(method);
        let alloc = m.alloc_param();
        let ret_ty = &m.ret_ty;
        let (receiver, _, _) = receiver(m);
        let params = m.args.iter().map(typed);
        let names = m.args.iter().map(|a| &a.ident);
        let summary = format!(" `{}`, its answer built through `{alloc}`.", method.unraw());
        let lines = [
            format!(
                " What a call through a table runs: this wrapper's own `{}`, never",
                method.unraw()
            ),
            format!(
                " `inner`'s `{in_method}`, so a wrapper changing `{}` is",
                method.unraw()
            ),
            " not bypassed. The answer is then copied into `alloc`; write this".to_string(),
            " method too to build it there.".to_string(),
        ];
        quote! {
            #[doc = #summary]
            ///
            #(#[doc = #lines])*
            #[allow(unused_variables)]
            fn #in_method(#receiver #(, #params)*, #alloc: ::guatiao::Alloc) #ret_ty {
                self.#method(#(#names),*)
            }
        }
    });
    let forwards = methods.iter().map(|m| {
        let method = &m.ident;
        let ret_ty = &m.ret_ty;
        let (receiver, _, _) = receiver(m);
        let params = m.args.iter().map(typed);
        let names: Vec<&Ident> = m.args.iter().map(|a| &a.ident).collect();
        let in_forward = m.answers_tree().then(|| {
            let in_method = in_ident(method);
            let alloc = m.alloc_param();
            let params = m.args.iter().map(typed);
            quote! {
                fn #in_method(#receiver #(, #params)*, #alloc: ::guatiao::Alloc) #ret_ty {
                    <__W as #wrapper>::#in_method(self #(, #names)*, #alloc)
                }
            }
        });
        quote! {
            fn #method(#receiver #(, #params)*) #ret_ty {
                <__W as #wrapper>::#method(self #(, #names)*)
            }

            #in_forward
        }
    });
    let inner_mut = methods.iter().any(|m| m.mutable).then(|| {
        quote! {
            /// The implementation a slot taking `&mut self` is passed on to:
            /// the one `inner` answers.
            fn inner_mut(&mut self) -> &mut dyn #trait_ident;
        }
    });
    let lines = [
        format!(" `{kind}` for an implementation passing calls on to another, `inner`:"),
        format!(" implement this in place of `{kind}` and `{offers}`, writing only the"),
        " slots it changes.".to_string(),
        String::new(),
        " A slot of a generation after `KNOWS` is not passed on: its method runs the".to_string(),
        " kind's default body over this wrapper, and `has_slot` says no, so a slot the".to_string(),
        " kind gains later does not slip past a wrapper written before it. A slot".to_string(),
        " answering a tree is called through a table as `<slot>_in`, which here calls".to_string(),
        " this wrapper's `<slot>` and copies the answer.".to_string(),
    ];
    let unsaid = unsaid_offers(trait_ident);
    quote! {
        #(#[doc = #lines])*
        #unsaid
        #vis trait #wrapper: #supertraits {
            /// The kind's newest generation this wrapper was written against:
            /// a slot of a later one is not passed on. The number for a
            /// wrapper that checks, changes or measures what a call carries;
            /// `u32::MAX`, every slot to come, for one that passes each call
            /// on as it came.
            const KNOWS: u32;

            /// The slots this wrapper answers by itself, which `has_slot`
            /// offers whatever `inner` offers.
            const OWN: &'static [#slot_enum] = &[];

            /// The implementation calls are passed on to.
            fn inner(&self) -> &dyn #trait_ident;

            #inner_mut

            #(#slots)*

            #(#ins)*

            /// Whether this wrapper offers `slot`: one `OWN` names, or one of a
            /// generation up to `KNOWS` that `inner` offers.
            fn has_slot(&self, slot: #slot_enum) -> bool {
                Self::OWN.contains(&slot)
                    || (slot.since() <= Self::KNOWS && #offers::has_slot(self.inner(), slot))
            }
        }

        impl<__W: #wrapper> #offers for __W {
            fn has_slot(&self, slot: #slot_enum) -> bool {
                <__W as #wrapper>::has_slot(self, slot)
            }
        }

        impl<__W: #wrapper> #trait_ident for __W {
            #(#forwards)*
        }
    }
}

/// One method of the trait on an `Instance`: the same call on the proxy
/// the instance derefs to.
fn emit_forward(m: &MethodPlan) -> TokenStream {
    let method = &m.ident;
    let ret_ty = &m.ret_ty;
    let params = m.args.iter().map(|a| {
        let ident = &a.ident;
        let ty = &a.ty;
        quote!(#ident: #ty)
    });
    let names: Vec<&Ident> = m.args.iter().map(|a| &a.ident).collect();
    let in_forward = m.answers_tree().then(|| {
        let in_method = in_ident(method);
        let alloc = m.alloc_param();
        let params = m.args.iter().map(|a| {
            let ident = &a.ident;
            let ty = &a.ty;
            quote!(#ident: #ty)
        });
        quote! {
            fn #in_method(&self #(, #params)*, #alloc: ::guatiao::Alloc) #ret_ty {
                (**self).#in_method(#(#names,)* #alloc)
            }
        }
    });
    quote! {
        fn #method(&self #(, #params)*) #ret_ty {
            (**self).#method(#(#names),*)
        }

        #in_forward
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn expand_str(attr: &str, item: &str) -> Result<String, String> {
        let attr: TokenStream = attr.parse().unwrap();
        let item: TokenStream = item.parse().unwrap();
        match try_expand(attr, item) {
            Ok(t) => Ok(t.to_string()),
            Err(e) => Err(e.to_string()),
        }
    }

    const GREETER: &str = r#"
        pub trait Greeter: Send + Sync {
            fn greet(&self, name: &str) -> Result<String, ProviderError>;
            fn count(&self, bytes: &[u8], flag: bool) -> i64 { bytes.len() as i64 }
        }
    "#;

    const RUN: &str = r#"
        pub trait Run: Send {
            fn pull(&mut self, output: u32, units: &mut [Unit]) -> Result<u64, ProviderError>;
        }
    "#;

    /// A record lent as `&mut [R]` is spelled with its layout in the hash,
    /// described with it, crosses as `guatiao_records_<R>` and is checked
    /// against the record's own number where both are visible.
    #[test]
    fn a_records_slot_carries_its_layout_everywhere() {
        let out = expand_str("object, records(Unit = 0x8f21_03ab)", RUN).expect("expands");
        let hash = fnv1a("object;pull(u32,&mut[Unit#8f2103ab])->Result<u64,ProviderError>");
        assert!(out.contains(&format!("FLOOR_HASH : u32 = {hash}")), "{out}");
        assert!(
            out.contains(r#"\"type\":\"records\",\"record\":\"Unit\",\"layout\":2401305515"#),
            "{out}"
        );
        assert!(out.contains("mod __guatiao_records_Run"), "{out}");
        assert!(
            out.contains("pub struct guatiao_records_Unit < 'a >"),
            "{out}"
        );
        assert!(
            out.contains("units : __guatiao_records_Run :: guatiao_records_Unit"),
            "{out}"
        );
        assert!(
            out.contains(
                "record :: check (\"Unit\" , 2401305515 , < Unit as :: guatiao :: RecordLayout > :: LAYOUT ,)"
            ),
            "{out}"
        );
        assert!(out.contains("record :: is_record :: < Unit > ()"), "{out}");
    }

    /// What a records slot refuses, each with its sentence.
    #[test]
    fn a_records_slot_is_refused_where_it_cannot_cross() {
        for (attr, item, why) in [
            (
                "records(Unit = 1)",
                "pub trait G: Send + Sync { fn f(&self) -> i64; }",
                "records are lent on an object kind's slots only",
            ),
            (
                "object",
                RUN,
                "a `&mut` slice of `Unit` crosses as records: derive `RecordLayout` on it, \
                 implement `Record`, and name its layout in the attribute, `records(Unit = 0x...)`",
            ),
            (
                "",
                "pub trait G: Send + Sync { fn f(&self, u: &mut [Unit]) -> i64; }",
                "a `&mut` slice crosses on an object kind only",
            ),
            (
                "object, records(Unit = 1)",
                "pub trait G: Send { fn f(&self, u: &mut [Unit]) -> Result<u64, ProviderError>; }",
                "records (`&mut [R]`) cross on a fallible slot taking `&mut self`",
            ),
            (
                "object, records(Unit = 1)",
                "pub trait G: Send { fn f(&mut self, u: &mut [Unit]) -> u64; }",
                "records (`&mut [R]`) cross on a fallible slot taking `&mut self`",
            ),
            (
                "object, records(Unit = 1, Other = 2)",
                RUN,
                "`records(Other = ..)` names a record no slot takes",
            ),
            (
                "object, records(Unit = 1, raw::Unit = 2)",
                RUN,
                "`records` names `Unit` twice",
            ),
        ] {
            let err = expand_str(attr, item).expect_err(why);
            assert!(err.contains(why), "{attr}: {err}");
        }
    }

    /// A record reached as `self::` or `super::` from the trait is reached
    /// one level further from the module its struct is written in.
    #[test]
    fn a_record_path_is_read_from_the_records_module() {
        for (written, reached) in [
            ("Unit", "Unit"),
            ("self::Unit", "super :: Unit"),
            ("super::Unit", "super :: super :: Unit"),
            ("crate::raw::Unit", "crate :: raw :: Unit"),
            ("::other::Unit", ":: other :: Unit"),
        ] {
            let path: syn::Path = syn::parse_str(written).unwrap();
            let child = from_child(&path);
            assert_eq!(quote!(#child).to_string(), reached, "{written}");
        }
    }

    /// `#[sensitive]` leaves the trait it marks, takes no arguments and is
    /// given once; a slot it marks builds through the wiping allocator.
    #[test]
    fn a_sensitive_mark_is_taken_off_the_trait_and_read_once() {
        let marked = r#"
            pub trait Vault: Send + Sync {
                #[sensitive]
                fn read(&self, key: &str) -> Result<Value, ProviderError>;
            }
        "#;
        let out = expand_str("", marked).expect("expands");
        assert!(!out.contains("# [sensitive]"), "{out}");
        assert!(out.contains("Alloc :: wiping ()"), "{out}");
        assert!(out.contains(r#"\"sensitive\":true"#), "{out}");
        // The answer's type, not only its spelling, is checked.
        assert!(out.contains("sensitive_answer :: < Value > ()"), "{out}");
        let unmarked = expand_str("", &marked.replace("#[sensitive]", "")).expect("expands");
        assert!(!unmarked.contains("sensitive_answer"), "{unmarked}");
        for (item, why) in [
            (
                "pub trait V: Send + Sync { #[sensitive(yes)] fn read(&self) -> Result<Value, ProviderError>; }",
                "takes no arguments",
            ),
            (
                "pub trait V: Send + Sync { #[sensitive] #[sensitive] fn read(&self) -> Result<Value, ProviderError>; }",
                "is given once",
            ),
            (
                "pub trait V: Send + Sync { #[sensitive] fn pin(&self) -> String; }",
                "cannot answer `String`",
            ),
            (
                "pub trait V: Send + Sync { #[sensitive] fn pin(&self) -> Result<String, ProviderError>; }",
                "Secret<String>",
            ),
            (
                "pub trait V: Send + Sync { #[sensitive] fn pin(&self) -> Result<Option<String>, ProviderError>; }",
                "cannot answer `Option < String >`",
            ),
            (
                "pub trait V: Send + Sync { #[sensitive] fn pin(&self) -> Result<Vec<u8>, ProviderError>; }",
                "cannot answer `Vec < u8 >`",
            ),
            (
                "pub trait V: Send + Sync { #[sensitive] fn pin(&self) -> Result<Login, ProviderError>; }",
                "cannot answer `Login`",
            ),
            (
                "pub trait V: Send + Sync { #[sensitive] fn pin(&self) -> Result<other::Secret<String>, ProviderError>; }",
                "cannot answer `other :: Secret < String >`",
            ),
        ] {
            let err = expand_str("", item).expect_err(item);
            assert!(err.contains(why), "{item}: {err}");
        }
        for item in [
            "pub trait V: Send + Sync { #[sensitive] fn pin(&self) -> Result<Secret<String>, ProviderError>; }",
            "pub trait V: Send + Sync { #[sensitive] fn pin(&self) -> Result<::guatiao::Secret<Vec<u8>>, ProviderError>; }",
            "pub trait V: Send + Sync { #[sensitive] fn pin(&self) -> Result<Text, ProviderError>; }",
            "pub trait V: Send + Sync { #[sensitive] fn pin(&self) -> Map; }",
            "pub trait V: Send + Sync { #[sensitive] fn pin(&self) -> List; }",
            "pub trait V: Send + Sync { #[sensitive] fn pin(&self) -> u32; }",
            "pub trait V: Send + Sync { #[sensitive] fn pin(&self) -> bool; }",
            "pub trait V: Send + Sync { #[sensitive] fn pin(&self, v: Secret<String>) -> Result<(), ProviderError>; }",
        ] {
            expand_str("", item).expect(item);
        }
    }

    #[test]
    fn a_two_method_trait_expands_to_parseable_items() {
        let out = expand_str("", GREETER).expect("expands");
        let file: syn::File = syn::parse_str(&out).expect("the expansion parses as Rust");
        let names: Vec<String> = file
            .items
            .iter()
            .filter_map(|i| match i {
                syn::Item::Trait(t) => Some(format!("trait {}", t.ident)),
                syn::Item::Enum(e) => Some(format!("enum {}", e.ident)),
                syn::Item::Struct(s) => Some(format!("struct {}", s.ident)),
                syn::Item::Impl(i) => Some(format!(
                    "impl {}",
                    i.trait_
                        .as_ref()
                        .map(|(_, p, _)| quote!(#p).to_string())
                        .unwrap_or_else(|| "inherent".to_string())
                )),
                _ => None,
            })
            .collect();
        assert_eq!(
            names,
            [
                "trait Greeter",
                "enum GreeterSlot",
                "impl inherent",
                "struct GreeterVtable",
                "impl inherent",
                "impl :: guatiao :: library :: Kind",
                "impl :: guatiao :: library :: kind :: Lend",
                "impl :: guatiao :: library :: kind :: Serves < __T >",
                "impl Greeter",
                "impl :: core :: convert :: From < :: guatiao :: library :: Remote < dyn Greeter > >",
                "impl Greeter",
                "impl :: core :: convert :: From < :: guatiao :: library :: Instance < dyn Greeter > >",
            ]
        );
        // The second `impl Greeter` is the instance's, forwarding every
        // method, the defaulted one included, to the proxy it derefs to.
        assert!(out.contains("for :: guatiao :: library :: Instance < dyn Greeter >"));
        assert!(out.contains("(* * self) . greet (name)"), "{out}");
        assert!(out.contains("(* * self) . count (bytes , flag)"), "{out}");
        assert!(out.contains("const NAME : & 'static str = \"greeter\""));
        // Both methods are hashed, the defaulted one too, normalised,
        // behind the shape -- and written as a literal on the table, where
        // a C header generator can read it.
        let literal =
            fnv1a("provider;greet(&str)->Result<String,ProviderError>;count(&[u8],bool)->i64");
        assert!(
            out.contains(&format!("pub const FLOOR_HASH : u32 = {literal} ;")),
            "{out}"
        );
        assert!(out.contains("const FLOOR_HASH : u32 = GreeterVtable :: FLOOR_HASH ;"));
        assert!(out.contains(
            "(\"greet\" , :: core :: mem :: offset_of ! (GreeterVtable , greet) + :: core :: mem :: size_of :: < usize > ())"
        ), "{out}");
        assert!(out.contains("const OBJECT : bool = false"));
        assert!(
            !out.contains("destroy"),
            "a provider kind has no destroy slot"
        );
    }

    const CONVERSATION: &str = r#"
        pub trait Conversation: Send {
            fn say(&mut self, what: &str) -> Result<(), ProviderError>;
            fn read(&mut self, dst: &mut [u8]) -> i64;
            fn turns(&self) -> i64 { 0 }
        }
    "#;

    #[test]
    fn an_object_kind_carries_destroy_first_and_gains_into_object() {
        let out = expand_str("object", CONVERSATION).expect("expands");
        let file: syn::File = syn::parse_str(&out).expect("the expansion parses as Rust");
        // The trait was emitted with `into_object` appended, off the table.
        let tr = file
            .items
            .iter()
            .find_map(|i| match i {
                syn::Item::Trait(t) => Some(t),
                _ => None,
            })
            .expect("the trait");
        let names: Vec<String> = tr
            .items
            .iter()
            .filter_map(|i| match i {
                syn::TraitItem::Fn(f) => Some(f.sig.ident.to_string()),
                _ => None,
            })
            .collect();
        assert_eq!(names, ["say", "read", "turns", "into_object", "has_slot"]);
        // The table: header, destroy, then the slots in order.
        let table = file
            .items
            .iter()
            .find_map(|i| match i {
                syn::Item::Struct(s) if s.ident == "ConversationVtable" => Some(s),
                _ => None,
            })
            .expect("the table");
        let fields: Vec<String> = table
            .fields
            .iter()
            .map(|f| f.ident.as_ref().unwrap().to_string())
            .collect();
        assert_eq!(fields, ["header", "destroy", "say", "read", "turns"]);
        assert!(out.contains("const OBJECT : bool = true"));
        assert!(!out.contains("Instance"), "an object kind has no instances");
        assert!(out.contains(
            "(\"destroy\" , :: core :: mem :: offset_of ! (ConversationVtable , destroy) + :: core :: mem :: size_of :: < usize > ())"
        ), "{out}");
        let literal =
            fnv1a("object;say(&str)->Result<(),ProviderError>;read(&mut[u8])->i64;turns()->i64");
        assert!(
            out.contains(&format!("pub const FLOOR_HASH : u32 = {literal} ;")),
            "{out}"
        );
        // The known FNV-1a vectors, so the constant here matches the
        // runtime's (which `kind_roundtrip` checks from the other side).
        assert_eq!(fnv1a(""), 0x811c_9dc5);
        assert_eq!(fnv1a("a"), 0xe40c_292c);
        // `&mut self` reaches the proxy; the out-buffer crosses as BytesMut.
        assert!(out.contains("fn say (& mut self , what : & str)"));
        assert!(out.contains("dst : :: guatiao :: library :: BytesMut"));
        assert!(out.contains("destroy_object :: < Self , __T >"));
        // A `&mut self` slot takes the value exclusively, a `&self` one
        // shared: an object of a `Sync` kind is shared between threads.
        assert!(
            shim_body(&out, "__guatiao_shim_say")
                .contains("object_mut :: < ConversationVtable , __T >")
        );
        let turns = shim_body(&out, "__guatiao_shim_turns");
        assert!(
            turns.contains("object_ref :: < ConversationVtable , __T >"),
            "{turns}"
        );
        assert!(!turns.contains("object_mut"), "{turns}");
    }

    #[test]
    fn an_object_crosses_as_an_argument_and_as_a_return() {
        let out = expand_str(
            "",
            "pub trait Greeter: Send + Sync { fn start(&self, listener: Object<dyn Listener>) -> Result<Object<dyn Conversation>, ProviderError>; }",
        )
        .expect("expands");
        assert!(out.contains("listener : :: guatiao :: library :: ObjectRaw"));
        assert!(out.contains("out : * mut :: guatiao :: library :: ObjectRaw"));
        assert!(out.contains("object_arg :: < dyn Listener >"));
        assert!(out.contains("object_out :: < dyn Conversation >"));
        assert!(
            out.contains("object_ret :: < dyn Conversation , _ > (__out , self)"),
            "the returned object holds what the proxy holds: {out}"
        );
        assert!(out.contains("let __arg_listener = listener . into_raw ()"));

        // From a `&mut self` method, through a shared reborrow.
        let out = expand_str(
            "object",
            "pub trait Session: Send { fn fork(&mut self) -> Result<Object<dyn Session>, ProviderError>; }",
        )
        .expect("expands");
        assert!(
            out.contains("object_ret :: < dyn Session , _ > (__out , & * self)"),
            "{out}"
        );
    }

    #[test]
    fn an_argument_named_as_the_slots_own_parameters_is_renamed_past_every_other() {
        let out = expand_str(
            "",
            "pub trait G: Send + Sync { fn f(&self, ctx: i64, ctx_: i64, out: i64, err: i64) -> i64; }",
        )
        .expect("expands");
        assert!(
            out.contains(
                "unsafe extern \"C\" fn (ctx : * mut :: core :: ffi :: c_void , ctx__ : i64 , \
                 ctx_ : i64 , out_ : i64 , err_ : i64 , out : * mut i64)"
            ),
            "{out}"
        );
    }

    #[test]
    fn a_lent_object_crosses_as_a_pointer_to_its_raw_form() {
        let out = expand_str(
            "",
            "pub trait Greeter: Send + Sync { fn f(&self, l: &mut dyn Listener, g: &(dyn Gauge)) -> Result<(), ProviderError>; }",
        )
        .expect("expands");
        // In C, a `const guatiao_object *` on the caller's stack.
        assert!(
            out.contains("l : * const :: guatiao :: library :: ObjectRaw"),
            "{out}"
        );
        assert!(
            out.contains("g : * const :: guatiao :: library :: ObjectRaw"),
            "{out}"
        );
        // The shim borrows it, owning nothing, and lends it on.
        assert!(
            out.contains("borrowed_mut_arg :: < dyn Listener >"),
            "{out}"
        );
        assert!(out.contains("borrowed_arg :: < dyn Gauge >"), "{out}");
        assert!(out.contains("__this . f (& mut * l , & * g)"), "{out}");
        // The proxy lends from its own stack.
        assert!(out.contains("let __lent_l : * mut _ = l ;"), "{out}");
        assert!(out.contains("lend_mut :: < dyn Listener >"), "{out}");
        assert!(out.contains("lend :: < dyn Gauge >"), "{out}");
        // And the shape is checked where the lent kind's impl is visible.
        assert!(
            out.contains(
                "< dyn Listener as :: guatiao :: library :: kind :: Lend > :: LENT_MUT . is_some ()"
            ),
            "{out}"
        );
        assert!(
            out.contains(
                "< dyn Gauge as :: guatiao :: library :: kind :: Lend > :: LENT . is_some ()"
            ),
            "{out}"
        );
        // Hashed as spelled, canonically.
        assert_eq!(
            floor_hash(
                "",
                "pub trait Greeter: Send + Sync { fn f(&self, l: &mut dyn Listener, g: &(dyn Gauge)) -> Result<(), ProviderError>; }"
            ),
            fnv1a("provider;f(&mutdynListener,&dynGauge)->Result<(),ProviderError>")
        );
    }

    #[test]
    fn an_object_kind_carries_its_lent_tables() {
        let out = expand_str("object", CONVERSATION).expect("expands");
        assert!(out.contains("pub const fn lent_mut () -> Self"), "{out}");
        assert!(
            out.contains("pub unsafe extern \"C\" fn __guatiao_lent_destroy"),
            "{out}"
        );
        // Lent `&mut`, a `&mut self` slot takes the lender's object
        // exclusively and a `&self` one shared.
        let say = shim_body(&out, "__guatiao_lentmut__say");
        assert!(
            say.contains("lent_mut :: < dyn Conversation > (__ctx)"),
            "{say}"
        );
        let turns = shim_body(&out, "__guatiao_lentmut__turns");
        assert!(
            turns.contains("lent_ref :: < dyn Conversation > (__ctx)"),
            "{turns}"
        );
        assert!(!turns.contains("lent_mut ::"), "{turns}");
        // `turns(&self)`: it can be lent shared, and there `say` refuses.
        assert!(out.contains("pub const fn lent () -> Self"), "{out}");
        let turns = shim_body(&out, "__guatiao_lent__turns");
        assert!(
            turns.contains("lent_ref :: < dyn Conversation > (__ctx)"),
            "{turns}"
        );
        let say = shim_body(&out, "__guatiao_lent__say");
        assert!(say.contains("GUATIAO_ERR_UNSUPPORTED"), "{say}");
        assert!(
            out.contains("unsafe impl :: guatiao :: library :: kind :: Lend for dyn Conversation"),
            "{out}"
        );
        assert!(out.contains("const LENT_MUT :"), "{out}");
        assert!(out.contains("const LENT :"), "{out}");
        // Every method `&mut self`: nothing to call through `&dyn`.
        let out = expand_str("object", "pub trait W: Send { fn w(&mut self) -> i64; }").unwrap();
        assert!(out.contains("const LENT_MUT :"), "{out}");
        assert!(!out.contains("const LENT :"), "{out}");
        assert!(!out.contains("fn lent ()"), "{out}");
        // A provider kind is never lent: it is `Lend` with no tables, so a
        // lent argument of one meets the assertion's sentence.
        let out = expand_str("", GREETER).unwrap();
        assert!(!out.contains("LENT"), "{out}");
        assert!(
            out.contains("unsafe impl :: guatiao :: library :: kind :: Lend for dyn Greeter { }"),
            "{out}"
        );
    }

    /// The text of one generated shim, from its name to the next item.
    fn shim_body<'a>(out: &'a str, name: &str) -> &'a str {
        let start = out
            .find(&format!("fn {name}"))
            .unwrap_or_else(|| panic!("no shim `{name}` in {out}"));
        let rest = &out[start..];
        let end = rest[1..].find("pub ").map_or(rest.len(), |i| i + 1);
        &rest[..end]
    }

    /// Every function the table's inherent impl defines, by name.
    fn table_fns(out: &str, table: &str) -> Vec<String> {
        let file: syn::File = syn::parse_str(out).expect("the expansion parses as Rust");
        file.items
            .iter()
            .filter_map(|i| match i {
                syn::Item::Impl(imp) if imp.trait_.is_none() => match &*imp.self_ty {
                    Type::Path(p) if p.path.is_ident(table) => Some(imp),
                    _ => None,
                },
                _ => None,
            })
            .flat_map(|imp| &imp.items)
            .filter_map(|item| match item {
                syn::ImplItem::Fn(f) => Some(f.sig.ident.to_string()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn no_two_methods_generate_the_same_name() {
        // `x` lent `&mut` and `mut_x` lent shared, and every other pair
        // whose names a plain `_` join would run together.
        let out = expand_str(
            "object",
            "pub trait Pair: Send { fn x(&self) -> i64; fn mut_x(&mut self) -> i64; \
             fn lent_x(&self) -> i64; fn shim_x(&self) -> i64; fn _x(&self) -> i64; }",
        )
        .expect("expands");
        let mut fns = table_fns(&out, "PairVtable");
        let all = fns.len();
        fns.sort();
        fns.dedup();
        assert_eq!(fns.len(), all, "a name is generated twice: {fns:?}");
        assert!(fns.contains(&"__guatiao_lentmut__x".to_string()), "{fns:?}");
        assert!(
            fns.contains(&"__guatiao_lent__mut_x".to_string()),
            "{fns:?}"
        );
    }

    #[test]
    fn a_provider_kind_may_name_a_method_destroy() {
        // Only an object kind's table has a `destroy` slot of its own.
        let out = expand_str(
            "",
            "pub trait Pool: Send + Sync { fn destroy(&self) -> i64; }",
        )
        .expect("expands");
        assert!(
            out.contains("pub destroy : :: core :: option :: Option"),
            "{out}"
        );
        assert!(!out.contains("__guatiao_destroy"), "{out}");
        assert!(
            out.contains("(\"destroy\" , :: core :: mem :: offset_of ! (PoolVtable , destroy) + :: core :: mem :: size_of :: < usize > ())"),
            "{out}"
        );
    }

    #[test]
    fn a_type_of_the_callers_crosses_by_value_whatever_its_last_name() {
        for ty in [
            "proto::String",
            "foreign::Map",
            "model::Value",
            "model::List",
            "mine::ProviderError",
            "json::Object",
            "json::Object<String>",
        ] {
            let out = expand_str(
                "",
                &format!(
                    "pub trait Echo: Send + Sync {{ fn take(&self, s: {ty}) -> Result<i64, ProviderError>; }}"
                ),
            )
            .unwrap_or_else(|e| panic!("{ty} is refused: {e}"));
            let read: Type = syn::parse_str(ty).unwrap();
            let read = quote!(#read).to_string();
            assert!(
                out.contains(&format!("< {read} as :: guatiao :: FromValue >")),
                "{ty}: {out}"
            );
        }
        // Borrowed, returned or as the error, such a path can only be
        // meant as guatiao's or the standard type, and is still refused
        // (`kind_rejects_by_name`); so is `other::Object<dyn K>`.
    }

    /// With `crate = <path>` nothing is rooted at `::guatiao`: a consumer
    /// reaching the crate through a re-export has no such name.
    #[test]
    fn a_crate_path_reroots_every_generated_path() {
        // Every way an argument and a return can cross.
        const EVERYTHING: &str = "pub trait Greeter: Send + Sync { \
            fn a(&self, s: &str, b: &[u8], v: &Value, o: Option<&Value>, m: &Map, l: &List, n: i64, \
                c: Config, t: Value, u: Map, w: List, x: &mut Map, y: &mut List, \
                z: &mut Value) -> Result<Map, ProviderError>; \
            fn b(&self) -> Result<List, ProviderError>; \
            fn c(&self) -> Result<Value, ProviderError>; \
            fn d(&self) -> Result<Reply, ProviderError>; \
            fn e(&self, l: Object<dyn Listener>) \
                -> Result<Object<dyn Conversation>, ProviderError>; \
            fn f(&self) -> i64; \
            fn h(&self, l: &mut dyn Listener, c: &dyn Conversation) -> Result<(), ProviderError>; \
            fn g(&self) -> String { String::new() } }";
        for (attr, item) in [
            ("crate = ::kinds::guatiao", EVERYTHING),
            ("object, crate = ::kinds::guatiao", CONVERSATION),
        ] {
            let out = expand_str(attr, item).expect("expands");
            assert!(out.contains(":: kinds :: guatiao ::"), "{out}");
            let rest = out.replace(":: kinds :: guatiao", "");
            assert!(
                !rest.contains(":: guatiao"),
                "a path is still rooted at `::guatiao`: {rest}"
            );
        }
    }

    /// The expansion of `item`, against `src/snapshots/<name>.expected.rs`;
    /// on a difference, the new one is written beside it as
    /// `<name>.actual.rs`.
    fn matches_snapshot(name: &str, item: &str, expected: &str) {
        matches_snapshot_with(name, "", item, expected);
    }

    /// [`matches_snapshot`], for `item` under `#[kind(<attr>)]`.
    fn matches_snapshot_with(name: &str, attr: &str, item: &str, expected: &str) {
        let out = expand_str(attr, item).expect("expands");
        let file: syn::File = syn::parse_str(&out).unwrap();
        let pretty = prettyplease::unparse(&file);
        if pretty != expected {
            let path = format!(
                "{}/src/snapshots/{name}.actual.rs",
                env!("CARGO_MANIFEST_DIR")
            );
            std::fs::write(path, &pretty).unwrap();
            panic!(
                "the expansion changed; compare src/snapshots/{name}.actual.rs with {name}.expected.rs and move it over if the change is intended"
            );
        }
    }

    #[test]
    fn the_expansion_matches_the_snapshot() {
        matches_snapshot(
            "greeter",
            GREETER,
            include_str!("snapshots/greeter.expected.rs"),
        );
    }

    /// Every tree answer: `<method>_in` on the trait, a shim building in
    /// the carried allocator, a proxy writing the carrier, and an appended
    /// slot's default moved into the allocator asked for.
    #[test]
    fn a_tree_answer_expands_to_its_snapshot() {
        const TREES: &str = r#"
            pub trait Trees: Send + Sync {
                fn map(&self, name: &str) -> Result<Map, ProviderError>;
                fn value(&self) -> Value;
                fn list(&self) -> List { List::new() }
            }
        "#;
        matches_snapshot("trees", TREES, include_str!("snapshots/trees.expected.rs"));
    }

    /// Trees by value: taken before anything can return in the shim,
    /// handed over last and forgotten in the proxy.
    #[test]
    fn a_tree_argument_expands_to_its_snapshot() {
        const MOVES: &str = r#"
            pub trait Moves: Send + Sync {
                fn keep(&self, v: Value, name: &str, m: Map) -> Result<i64, ProviderError>;
                fn take(&self, l: List) -> i64;
            }
        "#;
        matches_snapshot("moves", MOVES, include_str!("snapshots/moves.expected.rs"));
    }

    /// Trees lent mutably: the shim borrows the caller's node, the proxy
    /// reads where the tree lives before the call and moves whatever the
    /// callee built elsewhere there after it.
    #[test]
    fn a_lent_tree_expands_to_its_snapshot() {
        const LENDS: &str = r#"
            pub trait Lends: Send + Sync {
                fn check(&self, config: &mut Map) -> Result<bool, ProviderError>;
                fn fill(&self, v: &mut Value, l: &mut List, name: &str) -> i64;
            }
        "#;
        matches_snapshot("lends", LENDS, include_str!("snapshots/lends.expected.rs"));
    }

    #[test]
    fn a_lent_tree_crosses_as_a_pointer_without_const_and_hashes_apart() {
        let out = expand_str(
            "",
            "pub trait G: Send + Sync { fn check(&self, config: &mut Map) -> Result<bool, ProviderError>; }",
        )
        .expect("expands");
        assert!(out.contains("config : * mut :: guatiao :: Map"), "{out}");
        assert!(out.contains("map_mut_arg (config)"), "{out}");
        assert!(out.contains("lent_home (& * config)"), "{out}");
        assert!(
            out.contains("lent_settle (& mut * config , __home_config)"),
            "{out}"
        );
        // The slot says so, for a C reader: a handed-over tree is the
        // same pointer type.
        assert!(
            out.contains("Lent for the call, not handed over: `config`."),
            "{out}"
        );
        let hash = |ty: &str| {
            floor_hash(
                "",
                &format!(
                    "pub trait G: Send + Sync {{ fn check(&self, config: {ty}) -> Result<bool, ProviderError>; }}"
                ),
            )
        };
        assert_eq!(
            hash("&mut Map"),
            fnv1a("provider;check(&mutMap)->Result<bool,ProviderError>")
        );
        assert_eq!(hash("&mut ::guatiao::Map"), hash("&mut Map"));
        assert_ne!(hash("&mut Map"), hash("&Map"));
        assert_ne!(hash("&mut Map"), hash("Map"));
        // On an object kind too: the borrow is of the argument, not of
        // `self`, and the lent tables carry it.
        let out = expand_str(
            "object",
            "pub trait S: Send { fn fill(&mut self, v: &mut Value) -> i64; }",
        )
        .expect("expands");
        assert!(
            shim_body(&out, "__guatiao_lentmut__fill").contains("value_mut_arg (v)"),
            "{out}"
        );
    }

    #[test]
    fn a_method_named_like_an_added_one_is_refused() {
        let why = expand_str(
            "",
            "pub trait T: Send + Sync { fn map(&self) -> Map; fn map_in(&self) -> i64; }",
        )
        .expect_err("refused");
        assert!(why.contains("adds `map_in` beside `map`"), "{why}");
        // Not a tree: nothing is added, so the name is free.
        expand_str(
            "",
            "pub trait T: Send + Sync { fn count(&self) -> i64; fn count_in(&self) -> i64; }",
        )
        .expect("expands");
        // An argument named `alloc` leaves the added parameter `alloc_`.
        let out = expand_str(
            "",
            "pub trait T: Send + Sync { fn map(&self, alloc: i64) -> Map; }",
        )
        .expect("expands");
        assert!(out.contains("alloc_ : :: guatiao :: Alloc"), "{out}");
    }

    const PAGES: &str = r#"
        pub trait Pages: Send + Sync {
            fn page(&self, at: u64) -> Result<Value, ProviderError>;
            /// A page as it is now, not as a cache holds it.
            #[guatiao(since = 1)]
            fn fresh_page(&self, at: u64) -> Result<Value, ProviderError> {
                self.page(at)
            }
        }
    "#;

    /// A kind that grew: a word before its later generation in every table
    /// built here, the floor its generation 0, its hashes as literals.
    #[test]
    fn a_kind_that_grew_expands_to_its_snapshot() {
        matches_snapshot("grown", PAGES, include_str!("snapshots/grown.expected.rs"));
    }

    const WRAPPED: &str = r#"
        pub trait Pages: Send + Sync {
            fn page(&self, at: u64) -> Result<Value, ProviderError>;
            fn count(&self) -> u64 { 0 }
            #[guatiao(since = 1)]
            fn fresh_page(&self, mut at: u64) -> Result<Value, ProviderError> {
                at += 0;
                self.page(at)
            }
        }
    "#;

    /// A `wrapper` kind that grew, with an optional slot and tree answers:
    /// `has_slot` in `PagesOffers`, the proxy and the instance implementing
    /// it, and `PagesWrapper` with its blanket impls.
    #[test]
    fn a_wrapper_kind_expands_to_its_snapshot() {
        matches_snapshot_with(
            "wrapper",
            "wrapper",
            WRAPPED,
            include_str!("snapshots/wrapper.expected.rs"),
        );
    }

    /// `wrapper` changes Rust's side alone: the table, the hashes and the
    /// description are those of the same kind without it.
    #[test]
    fn a_wrapper_kind_keeps_its_table_hashes_and_description() {
        let file = |attr: &str| -> syn::File {
            syn::parse_str(&expand_str(attr, WRAPPED).expect("expands")).expect("parses")
        };
        let plain = file("");
        let wrapped = file("wrapper");
        let named = |f: &syn::File, name: &str| -> String {
            f.items
                .iter()
                .find_map(|item| match item {
                    syn::Item::Struct(s) if s.ident == name => Some(quote!(#s).to_string()),
                    syn::Item::Impl(i)
                        if i.trait_.is_none()
                            && matches!(&*i.self_ty, Type::Path(p) if p.path.is_ident(name)) =>
                    {
                        Some(quote!(#i).to_string())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("{name}"))
        };
        for name in ["PagesVtable", "PagesSlot"] {
            assert_eq!(named(&plain, name), named(&wrapped, name), "{name}");
        }
        let pages = expand_str("", WRAPPED).unwrap();
        let wrapped_text = expand_str("wrapper", WRAPPED).unwrap();
        assert!(!pages.contains("PagesOffers"), "{pages}");
        assert!(!pages.contains("PagesWrapper"), "{pages}");
        assert!(
            wrapped_text.contains("pub trait Pages : PagesOffers + Send + Sync"),
            "{wrapped_text}"
        );
        // `has_slot` is `PagesOffers`'s, not the trait's.
        let kind = wrapped
            .items
            .iter()
            .find_map(|item| match item {
                syn::Item::Trait(t) if t.ident == "Pages" => Some(t),
                _ => None,
            })
            .expect("the trait");
        assert!(
            !kind
                .items
                .iter()
                .any(|i| matches!(i, syn::TraitItem::Fn(f) if f.sig.ident == "has_slot"))
        );
        // A later slot's default keeps its patterns; `inner_mut` only where a
        // slot takes `&mut self`.
        assert!(wrapped_text.contains("mut at : u64"), "{wrapped_text}");
        assert!(!wrapped_text.contains("inner_mut"), "{wrapped_text}");
        let object = expand_str(
            "object, wrapper",
            "pub trait Bin: Send { fn put(&mut self, x: i64) -> i64; fn len(&self) -> i64; }",
        )
        .expect("expands");
        assert!(
            object.contains("fn inner_mut (& mut self) -> & mut dyn Bin ;"),
            "{object}"
        );
        assert!(
            object
                .contains("fn put (& mut self , x : i64) -> i64 { self . inner_mut () . put (x) }"),
            "{object}"
        );
        assert!(
            object.contains("fn len (& self) -> i64 { self . inner () . len () }"),
            "{object}"
        );
    }

    /// The fields of the table struct `name` in `out`, in order.
    fn table_fields(out: &str, name: &str) -> Vec<String> {
        let file: syn::File = syn::parse_str(out).expect("the expansion parses");
        file.items
            .iter()
            .find_map(|item| match item {
                syn::Item::Struct(s) if s.ident == name => Some(
                    s.fields
                        .iter()
                        .map(|f| f.ident.as_ref().unwrap().to_string())
                        .collect(),
                ),
                _ => None,
            })
            .expect("the table struct")
    }

    #[test]
    fn a_word_starts_each_later_generation_of_every_table() {
        let out = expand_str(
            "object",
            "pub trait Feed: Send { fn put(&mut self, x: i64) -> Result<(), ProviderError>; \
             fn len(&self) -> i64 { 0 } \
             #[guatiao(since = 1)] fn flush(&mut self) -> i64 { 0 } \
             #[guatiao(since = 2)] fn a(&self) -> i64 { 0 } \
             #[guatiao(since = 2)] fn b(&self) -> i64 { 0 } }",
        )
        .expect("expands");
        assert_eq!(
            table_fields(&out, "FeedVtable"),
            [
                "header",
                "destroy",
                "put",
                "len",
                "feed_generation_1",
                "flush",
                "feed_generation_2",
                "a",
                "b"
            ]
        );
        // Each table built here fills them: `of`, `lent_mut` and `lent`.
        let filled = out
            .matches("feed_generation_1 : FEED_GENERATION_1 as :: guatiao :: library :: kind :: GenerationWord")
            .count();
        assert_eq!(filled, 3, "{out}");
        assert!(
            out.contains("pub const fn floor () -> usize { :: core :: mem :: offset_of ! (Self , feed_generation_1) }"),
            "{out}"
        );
        assert!(
            out.contains("const GENERATIONS : & 'static [(usize , u32)] = & [(:: core :: mem :: offset_of ! (FeedVtable , feed_generation_1) , FEED_GENERATION_1) , (:: core :: mem :: offset_of ! (FeedVtable , feed_generation_2) , FEED_GENERATION_2) ,] ;"),
            "{out}"
        );
        // `#[guatiao(..)]` leaves the trait it marks.
        assert!(!out.contains("guatiao (since"), "{out}");
        // A kind that never grew has no word and names no generations.
        let out = expand_str("", GREETER).expect("expands");
        assert_eq!(
            table_fields(&out, "GreeterVtable"),
            ["header", "greet", "count"]
        );
        assert!(!out.contains("GENERATION"), "{out}");
        assert!(!out.contains("generations"), "{out}");
    }

    /// An argument a default body does not use is described without its
    /// underscore, and keeps it where another has the name.
    #[test]
    fn an_unused_argument_is_described_by_its_name() {
        let out = expand_str(
            "",
            "trait T: Send + Sync { fn a(&self, _x: u64, y: u64); fn b(&self, _x: u64, x: u64); }",
        )
        .expect("a kind");
        let named = |name: &str| out.matches(&format!(r#"\"name\":\"{name}\""#)).count();
        assert_eq!((named("x"), named("_x"), named("y")), (2, 1, 1), "{out}");
    }

    /// `tests/vectors/floor_hash.json`'s kinds that grew: each generation's
    /// hash as the vector spells it, and each kind that grew wrongly
    /// refused with the reader's words.
    #[test]
    fn the_generation_vectors_hold_for_the_trait() {
        let text = include_str!("../tests/vectors/floor_hash.json");
        let doc: serde_json::Value = serde_json::from_str(text).expect("the vectors are JSON");
        let grown = doc["generations"].as_array().expect("a list of vectors");
        assert!(grown.len() >= 2);
        for v in grown {
            let name = v["name"].as_str().unwrap();
            let attr = vector_attr(v);
            let out = expand_str(&attr, v["trait"].as_str().unwrap()).expect(name);
            let spelled: Vec<&str> = v["spelled"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| s.as_str().unwrap())
                .collect();
            let mut hashes = vec![v["floor_hash"].as_u64().unwrap()];
            hashes.extend(
                v["generations"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|h| h.as_u64().unwrap()),
            );
            assert_eq!(spelled.len(), hashes.len(), "{name}");
            for (n, (input, hash)) in spelled.iter().zip(&hashes).enumerate() {
                assert_eq!(
                    u64::from(fnv1a(input)),
                    *hash,
                    "{name}[{n}]: the spelled input"
                );
            }
            assert_eq!(
                u64::from(floor_hash(&attr, v["trait"].as_str().unwrap())),
                hashes[0],
                "{name}: the floor"
            );
            let upper = name.to_uppercase();
            for (n, hash) in hashes.iter().enumerate().skip(1) {
                let literal = format!("const {upper}_GENERATION_{n} : u32 = {hash}");
                assert!(out.contains(&literal), "{name}: {literal}\n{out}");
            }
            let later: Vec<String> = hashes[1..].iter().map(u64::to_string).collect();
            let described = format!(r#"\"generations\":[{}]"#, later.join(","));
            assert!(out.contains(&described), "{name}: {described}\n{out}");
            // Each slot's `since`, as the vector's description says it.
            for slot in v["slots"].as_array().unwrap() {
                if let Some(since) = slot["since"].as_u64() {
                    let said = format!(
                        r#"{{\"name\":\"{}\",\"required\":false,\"fallible\":{},\"since\":{since},"#,
                        slot["name"].as_str().unwrap(),
                        slot["fallible"]
                    );
                    assert!(out.contains(&said), "{name}: {said}");
                }
            }
        }
        let refused = doc["generations_refused"]
            .as_array()
            .expect("a list of refusals");
        assert!(refused.len() >= 3);
        for v in refused {
            let why = v["why"].as_str().unwrap();
            let err = expand_str(&vector_attr(v), v["trait"].as_str().unwrap())
                .expect_err(v["name"].as_str().unwrap());
            assert!(err.contains(why), "{}: {err}", v["name"]);
        }
    }

    /// What `#[guatiao(since = N)]` and the names the expansion adds
    /// refuse, each with its sentence.
    #[test]
    fn a_generation_marked_wrongly_is_refused_with_words() {
        for (item, why) in [
            (
                "pub trait G: Send + Sync { fn a(&self) -> i64; #[guatiao(since = 0)] fn b(&self) -> i64 { 0 } }",
                "`since = 0` is a slot the kind was born with: leave `since` out",
            ),
            (
                "pub trait G: Send + Sync { fn a(&self) -> i64; #[guatiao(since = 1, since = 1)] fn b(&self) -> i64 { 0 } }",
                "`since` is given once",
            ),
            (
                "pub trait G: Send + Sync { fn a(&self) -> i64; #[guatiao(after = 1)] fn b(&self) -> i64 { 0 } }",
                "takes only `since = N`",
            ),
            (
                "pub trait G: Send + Sync { #[guatiao(since = 1)] fn a(&self) -> i64 { 0 } }",
                "a kind is born with at least one slot, of generation 0",
            ),
            (
                "pub trait G: Send + Sync { fn a(&self) -> i64; #[guatiao(since = 1)] fn b(&self) -> i64; }",
                "needs a default body, which a caller runs when the other side does not offer it",
            ),
            (
                "pub trait G: Send + Sync { fn a(&self) -> i64; #[guatiao(since = 1)] fn g_generation_1(&self) -> i64 { 0 } }",
                "holds the word starting a generation under that name",
            ),
            (
                "pub trait G: Send + Sync { fn a(&self) -> i64; fn has_slot(&self) -> i64 { 0 } }",
                "the attribute adds `has_slot`",
            ),
            (
                "pub trait G: Send + Sync { fn foo_bar(&self) -> i64; fn foo__bar(&self) -> i64; }",
                "`foo_bar` and `foo__bar` are both `GSlot::FooBar`",
            ),
        ] {
            let err = expand_str("", item).expect_err(why);
            assert!(err.contains(why), "{item}: {err}");
        }
        // A kind that never grew may name a slot after a word it has none of.
        expand_str(
            "",
            "pub trait G: Send + Sync { fn g_generation_1(&self) -> i64; }",
        )
        .expect("no generation 1, no word");
    }

    /// Every kind gains `has_slot` and `<Trait>Slot`; the proxy answers it
    /// from the table, an instance from its proxy.
    #[test]
    fn every_kind_asks_whether_a_slot_is_offered() {
        let out = expand_str("", GREETER).expect("expands");
        for said in [
            "fn has_slot (& self , slot : GreeterSlot) -> bool { let _ = slot ; true }",
            "pub enum GreeterSlot",
            "Self :: Greet => \"greet\" , Self :: Count => \"count\" ,",
            "Self :: Greet => 0u32 , Self :: Count => 0u32 ,",
            "self . offers (match slot { GreeterSlot :: Greet => :: core :: mem :: offset_of ! (GreeterVtable , greet) , GreeterSlot :: Count => :: core :: mem :: offset_of ! (GreeterVtable , count) , })",
            "fn has_slot (& self , slot : GreeterSlot) -> bool { (* * self) . has_slot (slot) }",
        ] {
            assert!(out.contains(said), "{said}\n{out}");
        }
        let out = expand_str("", PAGES).expect("expands");
        assert!(out.contains("Self :: FreshPage => 1u32"), "{out}");
    }

    /// The literal the expansion writes as the table's hash.
    fn floor_hash(attr: &str, item: &str) -> u32 {
        let out = expand_str(attr, item).expect("expands");
        let (_, rest) = out
            .split_once("pub const FLOOR_HASH : u32 = ")
            .expect("the hash literal");
        rest.split_once(' ').unwrap().0.parse().unwrap()
    }

    #[test]
    fn the_hash_reads_std_and_guatiao_paths_as_their_bare_names() {
        let spelled = |ret: &str| {
            floor_hash(
                "",
                &format!("pub trait P: Send + Sync {{ fn channels(&self) -> {ret}; }}"),
            )
        };
        let bare = spelled("Result<Vec<Channel>, ProviderError>");
        assert_eq!(
            bare,
            fnv1a("provider;channels()->Result<Vec<Channel>,ProviderError>")
        );
        for ret in [
            "Result<std::vec::Vec<Channel>, ProviderError>",
            "Result<Vec<Channel>, guatiao::library::ProviderError>",
            "::core::result::Result<::alloc::vec::Vec<Channel>, ::guatiao::library::ProviderError>",
        ] {
            assert_eq!(spelled(ret), bare, "{ret}");
        }
        // A type of the caller's is hashed as written: a proc macro cannot
        // see that two names describe one wire shape.
        assert_ne!(spelled("Result<Vec<RenamedChannel>, ProviderError>"), bare);
        assert_ne!(spelled("Result<Vec<model::Channel>, ProviderError>"), bare);
        // The `crate =` root is guatiao's too.
        assert_eq!(
            floor_hash(
                "crate = ::kinds::guatiao",
                "pub trait P: Send + Sync { fn channels(&self) -> Result<Vec<Channel>, ::kinds::guatiao::library::ProviderError>; }",
            ),
            bare
        );
        // Arguments as well as returns, and a lifetime is not part of it.
        assert_eq!(
            floor_hash(
                "",
                "pub trait P: Send + Sync { fn f(&self, v: &'static ::guatiao::Value, m: &guatiao::Map) -> i64; }"
            ),
            fnv1a("provider;f(&Value,&Map)->i64")
        );
    }

    /// `tests/vectors/floor_hash.json` pairs each trait with the hash input
    /// and floor hash every binding computes for a kind born outside Rust:
    /// a change to how a type is spelled for the hash fails here first.
    /// The attribute a vector's trait is declared with: `object`, and the
    /// layout of each record it lends.
    fn vector_attr(v: &serde_json::Value) -> String {
        let mut parts = Vec::new();
        if v["object"].as_bool().unwrap() {
            parts.push("object".to_string());
        }
        if let Some(records) = v["records"].as_object() {
            let named: Vec<String> = records
                .iter()
                .map(|(name, layout)| format!("{name} = {}", layout.as_u64().unwrap()))
                .collect();
            parts.push(format!("records({})", named.join(", ")));
        }
        parts.join(", ")
    }

    #[test]
    fn the_floor_hash_vectors_hold_for_the_trait() {
        let text = include_str!("../tests/vectors/floor_hash.json");
        let doc: serde_json::Value = serde_json::from_str(text).expect("the vectors are JSON");
        let vectors = doc["vectors"].as_array().expect("a list of vectors");
        assert!(vectors.len() >= 6);
        for v in vectors {
            let name = v["name"].as_str().unwrap();
            let attr = vector_attr(v);
            let attr = attr.as_str();
            let want = u32::try_from(v["floor_hash"].as_u64().unwrap()).unwrap();
            assert_eq!(
                fnv1a(v["spelled"].as_str().unwrap()),
                want,
                "{name}: the spelled input"
            );
            assert_eq!(
                floor_hash(attr, v["trait"].as_str().unwrap()),
                want,
                "{name}: the trait"
            );
        }
        // What no kind may declare: the trait the vector pairs with is refused.
        let refused = doc["refused"].as_array().expect("a list of refusals");
        let mut traits = 0;
        for v in refused.iter().filter(|v| v["by"] == "every reader") {
            let attr = vector_attr(v);
            let attr = attr.as_str();
            let why = v["why"].as_str().unwrap();
            let err = expand_str(attr, v["trait"].as_str().unwrap())
                .expect_err(&format!("{}: refused", v["name"]));
            assert!(err.contains(why), "{}: {err}", v["name"]);
            traits += 1;
        }
        assert!(traits >= 1);
    }

    /// The shim's own parameters are `__ctx`, `__out` and `__err`, so an
    /// argument may take any of the plain names; in the slot's type, which
    /// a C header renders, such an argument gains a `_`.
    #[test]
    fn arguments_named_like_the_glue_s_parameters_cross() {
        let out = expand_str(
            "",
            "pub trait G: Send + Sync { fn f(&self, ctx: i64, out: &str, err: bool) -> Result<String, ProviderError>; }",
        )
        .expect("expands");
        assert!(out.contains("__ctx : * mut :: core :: ffi :: c_void , ctx : i64 , out : :: guatiao :: Str , err : bool , __out"), "{out}");
        assert!(
            out.contains("ctx_ : i64 , out_ : :: guatiao :: Str , err_ : bool , out : * mut"),
            "{out}"
        );
        // Every spelling of guatiao's and the standard types is read.
        for (spelled, shape) in [
            ("&::guatiao::Value", "value_arg"),
            ("&guatiao::value::types::Map", "map_arg"),
            ("::core::option::Option<&guatiao::Value>", "value_opt"),
        ] {
            let out = expand_str(
                "",
                &format!("pub trait G: Send + Sync {{ fn f(&self, v: {spelled}) -> Result<std::string::String, ::guatiao::library::ProviderError>; }}"),
            )
            .expect("expands");
            assert!(out.contains(shape), "{spelled}: {out}");
            assert!(out.contains("text_ret"), "{spelled}: {out}");
        }
        // Under a `crate =` root too.
        let out = expand_str(
            "crate = ::kinds::guatiao",
            "pub trait G: Send + Sync { fn f(&self, v: &kinds::guatiao::Value) -> Result<kinds::guatiao::Map, kinds::guatiao::library::ProviderError>; }",
        )
        .expect("expands");
        assert!(out.contains("value_arg"), "{out}");
        assert!(out.contains("map_ret"), "{out}");
        // A type of the caller's that merely ends in `Text` crosses by value.
        let out = expand_str(
            "",
            "pub trait G: Send + Sync { fn f(&self, t: proto::Text) -> Result<(), ProviderError>; }",
        )
        .expect("expands");
        assert!(
            out.contains("< proto :: Text as :: guatiao :: FromValue >"),
            "{out}"
        );
    }

    #[test]
    fn the_name_defaults_to_snake_case_and_can_be_given() {
        assert_eq!(snake_case("Greeter"), "greeter");
        assert_eq!(snake_case("SessionBackend"), "session_backend");
        assert_eq!(snake_case("HTTPServer"), "http_server");
        assert_eq!(snake_case("Codec2"), "codec2");
        let out = expand_str(
            "name = \"hello\"",
            "pub trait Greeter: Send + Sync { fn greet(&self) -> i64; }",
        )
        .unwrap();
        assert!(out.contains("const NAME : & 'static str = \"hello\""));
        let out = expand_str(
            "",
            "pub trait SessionBackend: Send + Sync { fn open(&self) -> i64; }",
        )
        .unwrap();
        assert!(out.contains("\"session_backend\""));
    }

    /// The description: the attribute's name, doc text escaped as JSON, a
    /// value that may be null, and the referenced kind's name left to its
    /// own `Kind` impl.
    #[test]
    fn the_description_is_json_naming_every_shape() {
        let out = expand_str(
            "name = \"codec.v2\"",
            r#"
            /// Says "hi"	(tab).
            ///
            /// Second paragraph.
            pub trait Codec: Send + Sync {
                fn open(&self, config: Option<&Value>, tags: List, seen: &List, into: &mut Value, cb: Object<dyn Sink>) -> Result<(), ProviderError>;
                /// Optional.
                fn close(&self) -> u32 { 0 }
            }
            "#,
        )
        .unwrap();
        let file: syn::File = syn::parse_str(&out).unwrap();
        let pretty = prettyplease::unparse(&file);
        for expected in [
            r#"{\"name\":\"codec.v2\",\"floor_hash\":"#,
            r#"\"doc\":\"Says \\\"hi\\\"\\t(tab).\\n\\nSecond paragraph.\""#,
            r#"{\"name\":\"config\",\"type\":\"value\",\"pass\":\"borrowed\",\"nullable\":true}"#,
            r#"{\"name\":\"tags\",\"type\":\"list\",\"pass\":\"taken\"}"#,
            r#"{\"name\":\"seen\",\"type\":\"list\",\"pass\":\"borrowed\"}"#,
            r#"{\"name\":\"into\",\"type\":\"value\",\"pass\":\"lent\"}"#,
            r#"{\"name\":\"cb\",\"type\":\"object\",\"kind\":"#,
            "<dyn Sink as ::guatiao::library::Kind>::NAME",
            r#"{\"name\":\"close\",\"required\":false,\"fallible\":false,\"args\":[],\"answer\":{\"type\":\"u32\"},\"doc\":\"Optional.\"}"#,
        ] {
            assert!(pretty.contains(expected), "missing {expected} in {pretty}");
        }
    }

    /// A required method may follow one with a default body: the slots
    /// keep declaration order, each saying whether it is required.
    #[test]
    fn a_required_method_may_follow_an_optional_one() {
        let out = expand_str(
            "",
            "pub trait G: Send + Sync { fn a(&self) -> i64; fn b(&self) -> i64 { 0 } fn c(&self) -> i64; }",
        )
        .expect("expands");
        let file: syn::File = syn::parse_str(&out).unwrap();
        let pretty = prettyplease::unparse(&file);
        let at = |slot: &str| {
            pretty
                .find(&format!(r#"{{\"name\":\"{slot}\",\"required\":"#))
                .unwrap_or_else(|| panic!("no slot {slot} in {pretty}"))
        };
        assert!(at("a") < at("b") && at("b") < at("c"));
        assert!(pretty.contains(r#"{\"name\":\"b\",\"required\":false"#));
        assert!(pretty.contains(r#"{\"name\":\"c\",\"required\":true"#));
    }

    /// Every refusal, pinned by text so a message cannot drift into
    /// something that points into the expansion.
    #[test]
    fn kind_rejects_by_name() {
        let cases: &[(&str, &str, &str)] = &[
            (
                "",
                "pub trait G { fn f(&self) -> i64; }",
                "a kind must name `Send + Sync` as supertraits",
            ),
            (
                "",
                "pub trait G<T>: Send + Sync { fn f(&self) -> i64; }",
                "a kind cannot be generic",
            ),
            (
                "",
                "pub unsafe trait G: Send + Sync { fn f(&self) -> i64; }",
                "a kind cannot be an `unsafe trait`",
            ),
            (
                "",
                "pub trait G: Send + Sync {}",
                "a kind needs at least one method",
            ),
            (
                "",
                "pub trait G: Send + Sync { fn f(&self, r#n: u32, n: u32) -> u32; }",
                "names `n` a second time",
            ),
            (
                "",
                "pub trait G: Send + Sync { const N: usize; fn f(&self) -> i64; }",
                "a kind cannot declare an associated const",
            ),
            (
                "",
                "pub trait G: Send + Sync { type T; fn f(&self) -> i64; }",
                "a kind cannot declare an associated type",
            ),
            (
                "",
                "pub trait G: Send + Sync { async fn f(&self) -> i64; }",
                "an `async fn` cannot cross a C boundary",
            ),
            (
                "",
                "pub trait G: Send + Sync { fn f<T>(&self) -> i64; }",
                "a kind method cannot be generic",
            ),
            (
                "",
                "pub trait G: Send + Sync { fn f(&mut self) -> i64; }",
                "a kind method takes `&self`",
            ),
            (
                "",
                "pub trait G: Send + Sync { fn f(self) -> i64; }",
                "a kind method takes `&self`",
            ),
            (
                "",
                "pub trait G: Send + Sync { fn f() -> i64; }",
                "an associated function has no provider to call",
            ),
            (
                "",
                "pub trait G: Send + Sync { fn f(&self) -> &str; }",
                "a borrowed return cannot cross",
            ),
            (
                "",
                "pub trait G: Send + Sync { fn f(&self) -> impl Iterator<Item = i64>; }",
                "an `impl Trait` return cannot cross",
            ),
            (
                "",
                "pub trait G: Send + Sync { fn f(&self, x: impl Fn()) -> i64; }",
                "an `impl Trait` argument cannot cross",
            ),
            (
                "",
                "pub trait G: Send + Sync { fn f(&self, x: &mut String) -> i64; }",
                "a `&mut` argument of this type cannot cross",
            ),
            (
                "",
                "pub trait G: Send + Sync { fn f(&self, x: &mut Text) -> i64; }",
                "`&mut Map`, `&mut List` and `&mut Value` are lent for the call",
            ),
            (
                "",
                "pub trait G: Send + Sync { fn f(&self, x: Option<&mut Map>) -> i64; }",
                "an `Option<&mut T>` argument cannot cross",
            ),
            (
                "",
                "pub trait G: Send + Sync { fn f(&self, x: Option<&mut Value>) -> i64; }",
                "lend `&mut Value`, which can hold null",
            ),
            (
                "",
                "pub trait G: Send + Sync { fn f(&self, m: &mut foreign::Map) -> i64; }",
                "this type ends in `Map`",
            ),
            (
                "",
                "pub trait G: Send + Sync { fn f(&self, x: &Vec<u8>) -> i64; }",
                "a borrowed argument of this type cannot cross",
            ),
            (
                "",
                "pub trait G: Send + Sync { fn f(&self, x: Text) -> i64; }",
                "a `Text` cannot cross by value",
            ),
            (
                "",
                "pub trait G: Send + Sync { fn f(&self, x: Buffer) -> i64; }",
                "a `Buffer` cannot cross by value",
            ),
            (
                "",
                "pub trait G: Send + Sync { fn f(&self) -> Result<i64, String>; }",
                "the error of a kind method is `ProviderError`",
            ),
            (
                "",
                "pub trait G: Send + Sync { fn f(&self, x: Config) -> i64; }",
                "must return `Result<_, ProviderError>`, because the conversion or the validation can fail",
            ),
            (
                "",
                "pub trait G: Send + Sync { fn f(&self) -> Config; }",
                "must return `Result<_, ProviderError>`, because the conversion or the validation can fail",
            ),
            (
                "",
                "pub trait G: Send + Sync { fn f(&self) -> Object<dyn K>; }",
                "an object (`Object<dyn K>`, `&mut dyn K`, `&dyn K`) crosses on a fallible slot only",
            ),
            (
                "",
                "pub trait G: Send + Sync { fn f(&self, dst: &mut [u8]) -> i64; }",
                "`&mut [u8]` crosses as an out-buffer, on an object kind only",
            ),
            (
                "",
                "pub trait G: Send + Sync { fn f(&self, l: &mut dyn Listener) -> i64; }",
                "on a fallible slot only",
            ),
            (
                "",
                "pub trait G: Send + Sync { fn f(&self, l: Object<dyn Listener>) -> i64; }",
                "on a fallible slot only",
            ),
            (
                "",
                "pub trait G: Send + Sync { fn f(&self, l: &mut (dyn Listener + Send)) -> Result<(), ProviderError>; }",
                "naming the kind's trait alone",
            ),
            (
                "",
                "pub trait G: Send + Sync { fn f(&self) -> &mut dyn Listener; }",
                "a borrowed return cannot cross",
            ),
            (
                "object",
                "pub trait G: Send { fn f(&mut self, dst: &mut Vec<u8>) -> i64; }",
                "a `&mut` argument of this type cannot cross",
            ),
            (
                "object",
                "pub trait G { fn f(&mut self) -> i64; }",
                "an object kind must name `Send` as a supertrait",
            ),
            (
                "object = 1",
                "pub trait G: Send { fn f(&mut self) -> i64; }",
                "`object` takes no value",
            ),
            (
                "nam = \"x\"",
                "pub trait G: Send + Sync { fn f(&self) -> i64; }",
                "#[kind] takes only `name = \"...\"`",
            ),
            (
                "wrapper = true",
                "pub trait G: Send + Sync { fn f(&self) -> i64; }",
                "`wrapper` takes no value; write `#[kind(wrapper)]`",
            ),
            (
                "wrapper(yes)",
                "pub trait G: Send + Sync { fn f(&self) -> i64; }",
                "`wrapper` takes no value; write `#[kind(wrapper)]`",
            ),
            (
                "wrapper",
                "pub trait G: Send + Sync { fn inner(&self) -> i64; }",
                "a kind method cannot be named `inner` on a `wrapper` kind: the attribute adds \
                 `inner` and `inner_mut` to `GWrapper`",
            ),
            (
                "object, wrapper",
                "pub trait G: Send { fn f(&self) -> i64; fn r#inner_mut(&mut self) -> i64; }",
                "a kind method cannot be named `inner_mut` on a `wrapper` kind",
            ),
            (
                "",
                "pub trait G: Send + Sync { fn header(&self) -> i64; }",
                "a kind method cannot be named `header`",
            ),
            (
                "object",
                "pub trait G: Send { fn destroy(&mut self) -> i64; }",
                "a kind method cannot be named `destroy`",
            ),
            (
                "object",
                "pub trait G: Send { fn into_object(&self) -> i64; }",
                "a kind method cannot be named `into_object`",
            ),
            (
                "",
                "pub trait G: Send + Sync { fn f(&self, __out: i64) -> i64; }",
                "cannot start with `__`",
            ),
            (
                "",
                "pub trait G: Send + Sync { fn f(&self, v: &foreign::Value) -> Result<i64, ProviderError>; }",
                "this type ends in `Value` under a path the kind attribute does not read",
            ),
            (
                "",
                "pub trait G: Send + Sync { fn f(&self, v: Option<&foreign::Value>) -> i64; }",
                "guatiao's `Value` is spelled `Value`, or under `guatiao::`, `::guatiao::` or the `crate =` root",
            ),
            (
                "",
                "pub trait G: Send + Sync { fn f(&self, m: &foreign::Map) -> Result<foreign::Map, ProviderError>; }",
                "this type ends in `Map`",
            ),
            (
                "",
                "pub trait G: Send + Sync { fn f(&self) -> Result<foreign::String, ProviderError>; }",
                "the standard `String` is spelled `String` or under `std::`, `core::` or `alloc::`",
            ),
            (
                "",
                "pub trait G: Send + Sync { fn f(&self) -> Result<model::List, ProviderError>; }",
                "this type ends in `List`",
            ),
            (
                "",
                "pub trait G: Send + Sync { fn f(&self, o: other::Object<dyn K>) -> Result<(), ProviderError>; }",
                "this type ends in `Object`",
            ),
            (
                "",
                "pub trait G: Send + Sync { fn f(&self) -> Result<i64, mine::ProviderError>; }",
                "this type ends in `ProviderError`",
            ),
            (
                "name = \"\"",
                "pub trait G: Send + Sync { fn f(&self) -> i64; }",
                "a kind's name cannot be empty",
            ),
        ];
        for (attr, item, expected) in cases {
            let err = expand_str(attr, item).expect_err(&format!("{item} must be refused"));
            assert!(
                err.contains(expected),
                "for `{item}` expected a message containing `{expected}`, got `{err}`"
            );
        }
    }
}
