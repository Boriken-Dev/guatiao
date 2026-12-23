// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `#[derive(RecordLayout)]`: a `repr(C)` struct's shape as a number.
//!
//! Each field is read by its spelling: an integer of a fixed size,
//! `usize`, `isize`, `f32`, `f64`, a raw pointer (`ptr`), an `Option` of an
//! `extern "C"` function (`fn`), an array of these, or, for any other
//! path, another record, whose own number the compiler supplies (and
//! whose `RecordLayout` bound refuses an enum or a struct that is none).
//! The number is computed by `const fn`s at compile time, so a nested
//! record's number need not be known here.

#![forbid(unsafe_code)]

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Data, DeriveInput, Fields, GenericArgument, PathArguments, Type};

/// Expands the derive, or a compile error at the offending span.
pub(crate) fn expand(input: TokenStream) -> TokenStream {
    match try_expand(input) {
        Ok(tokens) => tokens,
        Err(e) => e.to_compile_error(),
    }
}

/// How the struct is laid out.
#[derive(PartialEq)]
enum Repr {
    C,
    Transparent,
}

fn try_expand(input: TokenStream) -> syn::Result<TokenStream> {
    let input: DeriveInput = syn::parse2(input)?;
    let ident = &input.ident;
    if !input.generics.params.is_empty() || input.generics.where_clause.is_some() {
        return Err(syn::Error::new_spanned(
            &input.generics,
            "a record cannot be generic: its layout is one number, and it is `'static`",
        ));
    }
    let Data::Struct(data) = &input.data else {
        return Err(syn::Error::new_spanned(
            ident,
            "a record is a struct: a peer in C can write an enum's tag as no variant, and a \
             union's fields as any of them",
        ));
    };
    let repr = repr_of(&input)?;
    let Fields::Named(fields) = &data.fields else {
        if repr == Repr::Transparent
            && let Fields::Unnamed(fields) = &data.fields
        {
            return transparent(ident, fields.unnamed.iter().map(|f| &f.ty));
        }
        return Err(syn::Error::new_spanned(
            ident,
            "a `repr(C)` record names its fields: the layout number is made of their names",
        ));
    };
    if repr == Repr::Transparent {
        return transparent(ident, fields.named.iter().map(|f| &f.ty));
    }
    let mut steps = Vec::new();
    let mut first = true;
    for field in &fields.named {
        if is_phantom(&field.ty) {
            continue;
        }
        let name = field
            .ident
            .as_ref()
            .expect("a named field has a name")
            .to_string();
        let name = name.strip_prefix("r#").unwrap_or(&name).to_string();
        let head = if first {
            format!("{name}:")
        } else {
            format!(",{name}:")
        };
        first = false;
        steps.push(quote! { let h = ::guatiao::__private::record::text(h, #head); });
        spell(&field.ty, &mut steps)?;
    }
    Ok(quote! {
        impl ::guatiao::RecordLayout for #ident {
            const LAYOUT: u32 = {
                let h = ::guatiao::__private::record::start();
                #(#steps)*
                h
            };
        }
        // Computed here, so a pointer an alias hides is refused at the record.
        const _: u32 = <#ident as ::guatiao::RecordLayout>::LAYOUT;
    })
}

/// `#[repr(C)]` or `#[repr(transparent)]`, alone.
fn repr_of(input: &DeriveInput) -> syn::Result<Repr> {
    let mut found = None;
    for attr in input.attrs.iter().filter(|a| a.path().is_ident("repr")) {
        let mut items = Vec::new();
        attr.parse_nested_meta(|meta| {
            items.push(meta.path.clone());
            if meta.input.peek(syn::token::Paren) {
                // `align(8)`, `packed(2)`: read so the refusal below names it.
                let content;
                syn::parenthesized!(content in meta.input);
                let _: TokenStream = content.parse()?;
            }
            Ok(())
        })?;
        for path in items {
            let repr = if path.is_ident("C") {
                Repr::C
            } else if path.is_ident("transparent") {
                Repr::Transparent
            } else {
                return Err(syn::Error::new_spanned(
                    &path,
                    "a record is `repr(C)` or `repr(transparent)` and nothing else: `align` and \
                     `packed` change what the layout number does not describe",
                ));
            };
            if found.is_some() {
                return Err(syn::Error::new_spanned(
                    attr,
                    "a record names one `repr`: `C` or `transparent`",
                ));
            }
            found = Some(repr);
        }
    }
    found.ok_or_else(|| {
        syn::Error::new_spanned(
            &input.ident,
            "a record is `#[repr(C)]`, or `#[repr(transparent)]` over a record: Rust's own \
             layout is no peer's",
        )
    })
}

/// A `repr(transparent)` record: one field that is a record, beside any
/// `PhantomData`, and the number of the record inside.
fn transparent<'a>(
    ident: &syn::Ident,
    types: impl Iterator<Item = &'a Type>,
) -> syn::Result<TokenStream> {
    let inner: Vec<&Type> = types.filter(|t| !is_phantom(t)).collect();
    let [ty] = inner.as_slice() else {
        return Err(syn::Error::new_spanned(
            ident,
            "a `repr(transparent)` record holds one record, beside any `PhantomData`",
        ));
    };
    let mut steps = Vec::new();
    spell(ty, &mut steps)?;
    if !matches!(ty, Type::Path(_)) || steps.len() != 1 || scalar_name(ty).is_some() {
        return Err(syn::Error::new_spanned(
            ty,
            "a `repr(transparent)` record is over another record: write the field as a \
             `repr(C)` record of its own",
        ));
    }
    Ok(quote! {
        impl ::guatiao::RecordLayout for #ident {
            const LAYOUT: u32 = <#ty as ::guatiao::RecordLayout>::LAYOUT;
        }
    })
}

fn is_phantom(ty: &Type) -> bool {
    matches!(ty, Type::Path(p) if p.qself.is_none()
        && p.path.segments.last().is_some_and(|s| s.ident == "PhantomData"))
}

/// The name an integer or a float is spelled by, for a plain one.
fn scalar_name(ty: &Type) -> Option<&'static str> {
    let Type::Path(p) = ty else { return None };
    if p.qself.is_some() || p.path.segments.len() != 1 {
        return None;
    }
    let seg = &p.path.segments[0];
    if !seg.arguments.is_none() {
        return None;
    }
    [
        "i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64", "usize", "isize", "f32", "f64",
    ]
    .into_iter()
    .find(|n| seg.ident == n)
}

fn refuse(ty: &Type, why: &str) -> syn::Error {
    syn::Error::new_spanned(ty, why)
}

/// Appends the steps spelling one field's type.
fn spell(ty: &Type, steps: &mut Vec<TokenStream>) -> syn::Result<()> {
    let text = |steps: &mut Vec<TokenStream>, t: &str| {
        steps.push(quote! { let h = ::guatiao::__private::record::text(h, #t); });
    };
    match ty {
        Type::Paren(p) => spell(&p.elem, steps),
        Type::Group(g) => spell(&g.elem, steps),
        Type::Ptr(p) => {
            if is_wide(&p.elem) {
                return Err(refuse(
                    ty,
                    "a pointer to a slice, a `str` or a `dyn` trait is two words, a length or a \
                     table beside the address, which a peer in C can write as neither; hold a \
                     pointer to the first element and a `usize`, or a pointer to a sized type",
                ));
            }
            text(steps, "ptr");
            // An alias may still name a wide one, which only its size shows.
            steps.push(quote! { ::guatiao::__private::record::thin::<#ty>(); });
            Ok(())
        }
        Type::Array(a) => {
            let len = &a.len;
            text(steps, "[");
            steps.push(quote! { let h = ::guatiao::__private::record::decimal(h, #len); });
            text(steps, "]");
            spell(&a.elem, steps)
        }
        Type::Reference(_) => Err(refuse(
            ty,
            "a record cannot hold a reference: a peer may write any address, and a reference \
             promises one; hold a raw pointer",
        )),
        Type::BareFn(f) => Err(refuse(
            ty,
            if is_c_abi(f) {
                "a record cannot hold a bare `extern \"C\" fn`, which cannot be null, and an \
                 empty record or a peer may leave it so: hold `Option<extern \"C\" fn(..)>`"
            } else {
                "a function in a record is `Option<extern \"C\" fn(..)>`: a peer calls it, and \
                 only the C ABI is one both sides know"
            },
        )),
        Type::Slice(_) | Type::Tuple(_) | Type::TraitObject(_) | Type::ImplTrait(_) => Err(refuse(
            ty,
            "a record's field is an integer, a float, a raw pointer, an `Option` of an `extern \
             \"C\"` function, an array of these, or another record",
        )),
        Type::Path(p) if p.qself.is_none() => {
            if let Some(name) = scalar_name(ty) {
                text(steps, name);
                return Ok(());
            }
            let last = p.path.segments.last().expect("a path has a segment");
            let single = p.path.segments.len() == 1 && last.arguments.is_none();
            if single {
                let refused = match last.ident.to_string().as_str() {
                    "bool" => Some(
                        "a record cannot hold a `bool`: a peer in C can write a byte that is \
                         neither `true` nor `false`; hold a `u8`",
                    ),
                    "char" => Some(
                        "a record cannot hold a `char`: a peer in C can write a number that is \
                         no character; hold a `u32`",
                    ),
                    "i128" | "u128" => Some(
                        "a record cannot hold a 128-bit integer: C has none both sides agree \
                         on; hold two 64-bit halves",
                    ),
                    _ => None,
                };
                if let Some(why) = refused {
                    return Err(refuse(ty, why));
                }
            }
            if last.ident == "Option" {
                let PathArguments::AngleBracketed(args) = &last.arguments else {
                    return Err(refuse(
                        ty,
                        "an `Option` in a record holds an `extern \"C\" fn`",
                    ));
                };
                return match args.args.first() {
                    Some(GenericArgument::Type(Type::BareFn(f))) if args.args.len() == 1 => {
                        if is_c_abi(f) {
                            text(steps, "fn");
                            Ok(())
                        } else {
                            Err(refuse(
                                ty,
                                "a function in a record is `Option<extern \"C\" fn(..)>`: a \
                                 peer calls it, and only the C ABI is one both sides know",
                            ))
                        }
                    }
                    _ => Err(refuse(
                        ty,
                        "an `Option` in a record holds an `extern \"C\" fn` and nothing else: \
                         a peer in C can write any tag beside any other value",
                    )),
                };
            }
            steps.push(quote! {
                let h = ::guatiao::__private::record::nested(
                    h,
                    <#ty as ::guatiao::RecordLayout>::LAYOUT,
                );
            });
            Ok(())
        }
        _ => Err(refuse(
            ty,
            "a record's field is an integer, a float, a raw pointer, an `Option` of an `extern \
             \"C\"` function, an array of these, or another record",
        )),
    }
}

/// Whether a pointer to `ty` carries a length or a table beside its address,
/// by its spelling.
fn is_wide(ty: &Type) -> bool {
    match ty {
        Type::Slice(_) | Type::TraitObject(_) => true,
        Type::Paren(p) => is_wide(&p.elem),
        Type::Group(g) => is_wide(&g.elem),
        Type::Path(p) => {
            p.qself.is_none()
                && p.path
                    .segments
                    .last()
                    .is_some_and(|s| s.ident == "str" && s.arguments.is_none())
        }
        _ => false,
    }
}

/// `extern "C"` (or `unsafe extern "C"`), the one ABI a peer calls.
fn is_c_abi(f: &syn::TypeBareFn) -> bool {
    f.abi
        .as_ref()
        .and_then(|abi| abi.name.as_ref())
        .is_some_and(|name| name.value() == "C")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refusal(input: TokenStream) -> String {
        try_expand(input).expect_err("refused").to_string()
    }

    fn expanded(input: TokenStream) -> String {
        try_expand(input).expect("accepted").to_string()
    }

    #[test]
    fn each_field_is_spelled_in_order() {
        let out = expanded(quote! {
            #[repr(C)]
            struct Unit {
                parts: [Part; 4],
                start: i64,
                r#type: u8,
                owner: *const Table,
                release: Option<unsafe extern "C" fn(*mut Unit)>,
                _marker: PhantomData<*mut u8>,
            }
        });
        for piece in [
            "\"parts:\"",
            "\"[\"",
            "decimal (h , 4)",
            "\"]\"",
            "< Part as :: guatiao :: RecordLayout > :: LAYOUT",
            "\",start:\"",
            "\"i64\"",
            "\",type:\"",
            "\",owner:\"",
            "\"ptr\"",
            "\",release:\"",
            "\"fn\"",
        ] {
            assert!(out.contains(piece), "{piece} in {out}");
        }
        assert!(!out.contains("_marker"), "PhantomData spells nothing");
    }

    #[test]
    fn a_transparent_record_is_the_record_inside() {
        let out = expanded(quote! {
            #[repr(transparent)]
            struct Owned(Unit, PhantomData<u8>);
        });
        assert!(
            out.contains("const LAYOUT : u32 = < Unit as :: guatiao :: RecordLayout > :: LAYOUT")
        );
        let out = refusal(quote! {
            #[repr(transparent)]
            struct Owned(u64);
        });
        assert!(out.contains("over another record"), "{out}");
    }

    #[test]
    fn each_refused_field_is_refused_by_name() {
        for (ty, why) in [
            (quote!(bool), "`bool`"),
            (quote!(char), "`char`"),
            (quote!(u128), "128-bit"),
            (quote!(&'static u8), "reference"),
            (quote!(extern "C" fn()), "cannot be null"),
            (quote!(Option<fn()>), "only the C ABI"),
            (quote!(Option<extern "system" fn()>), "only the C ABI"),
            (quote!(Option<u8>), "any tag"),
            (quote!((u8, u8)), "another record"),
            (quote!([bool; 2]), "`bool`"),
            (quote!(*const dyn Send), "two words"),
            (quote!(*mut (dyn Send + Sync)), "two words"),
            (quote!(*const [u8]), "two words"),
            (quote!([*const str; 2]), "two words"),
        ] {
            let out = refusal(quote! {
                #[repr(C)]
                struct R { f: #ty }
            });
            assert!(out.contains(why), "{ty}: {out}");
        }
    }

    #[test]
    fn the_shape_is_refused_before_the_fields() {
        let cases = [
            (quote! { struct R { a: u8 } }, "`#[repr(C)]`"),
            (quote! { #[repr(C, packed)] struct R { a: u8 } }, "`packed`"),
            (
                quote! { #[repr(C)] #[repr(align(8))] struct R { a: u8 } },
                "`align`",
            ),
            (quote! { #[repr(C)] struct R<T> { a: T } }, "generic"),
            (quote! { #[repr(C)] enum R { A } }, "struct"),
            (quote! { #[repr(C)] struct R(u8); }, "names its fields"),
        ];
        for (input, why) in cases {
            let out = refusal(input.clone());
            assert!(out.contains(why), "{input}: {out}");
        }
    }
}
