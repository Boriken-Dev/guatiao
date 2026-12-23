// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `#[derive(RecordLayout)]`: the number is FNV-1a over the fields in
//! order, each `name:type`, so it follows every field type and nesting,
//! and moves with a name, an order and a type.

#![cfg(feature = "provider")]
#![allow(dead_code)]

use core::marker::PhantomData;

use guatiao::RecordLayout;
use guatiao::library::kind::fnv1a;

fn layout<R: RecordLayout>() -> u32 {
    R::LAYOUT
}

#[derive(guatiao::RecordLayout)]
#[repr(C)]
struct Every {
    a: i8,
    b: i16,
    c: i32,
    d: i64,
    e: u8,
    f: u16,
    g: u32,
    h: u64,
    i: usize,
    j: isize,
    k: f32,
    l: f64,
    m: *const u8,
    n: *mut Every,
    o: Option<extern "C" fn()>,
    p: Option<unsafe extern "C" fn(*mut Every) -> u32>,
    _q: PhantomData<*mut u8>,
}

#[test]
fn every_field_type_is_spelled_by_its_name() {
    assert_eq!(
        layout::<Every>(),
        fnv1a(
            "a:i8,b:i16,c:i32,d:i64,e:u8,f:u16,g:u32,h:u64,i:usize,j:isize,k:f32,l:f64,\
             m:ptr,n:ptr,o:fn,p:fn"
        )
    );
}

#[derive(guatiao::RecordLayout)]
#[repr(C)]
struct Part {
    at: *const u8,
    len: usize,
}

const PARTS: usize = 2;

#[derive(guatiao::RecordLayout)]
#[repr(C)]
struct Nested {
    parts: [Part; 4],
    more: [Part; PARTS],
    grid: [[u16; 3]; 2],
    one: Part,
}

#[derive(guatiao::RecordLayout)]
#[repr(transparent)]
struct Wrapped(Nested, PhantomData<*mut u8>);

#[derive(guatiao::RecordLayout)]
#[repr(transparent)]
struct Named {
    inner: Nested,
}

#[test]
fn a_nested_record_is_its_own_number_and_an_array_its_length() {
    let part = fnv1a("at:ptr,len:usize");
    assert_eq!(layout::<Part>(), part);
    assert_eq!(
        layout::<Nested>(),
        fnv1a(&format!(
            "parts:[4]{{{part:08x}}},more:[2]{{{part:08x}}},grid:[2][3]u16,one:{{{part:08x}}}"
        ))
    );
    assert_eq!(layout::<Wrapped>(), layout::<Nested>());
    assert_eq!(layout::<Named>(), layout::<Nested>());
}

mod one {
    #[derive(guatiao::RecordLayout)]
    #[repr(C)]
    pub struct R {
        pub a: u32,
        pub b: u64,
    }
}
mod renamed {
    #[derive(guatiao::RecordLayout)]
    #[repr(C)]
    pub struct R {
        pub a: u32,
        pub c: u64,
    }
}
mod reordered {
    #[derive(guatiao::RecordLayout)]
    #[repr(C)]
    pub struct R {
        pub b: u64,
        pub a: u32,
    }
}
mod retyped {
    #[derive(guatiao::RecordLayout)]
    #[repr(C)]
    pub struct R {
        pub a: u32,
        pub b: i64,
    }
}
mod same_under_another_name {
    #[derive(guatiao::RecordLayout)]
    #[repr(C)]
    pub struct Other {
        pub a: u32,
        pub b: u64,
    }
}

#[test]
fn the_number_moves_with_a_name_an_order_and_a_type() {
    let base = layout::<one::R>();
    assert_ne!(base, layout::<renamed::R>(), "a field's name");
    assert_ne!(base, layout::<reordered::R>(), "the order");
    assert_ne!(base, layout::<retyped::R>(), "a field's type");
    assert_eq!(
        base,
        layout::<same_under_another_name::Other>(),
        "the record's own name is not hashed"
    );
}

#[test]
fn a_pointer_is_a_pointer_whatever_it_points_at() {
    #[derive(guatiao::RecordLayout)]
    #[repr(C)]
    struct A {
        p: *const u8,
    }
    #[derive(guatiao::RecordLayout)]
    #[repr(C)]
    struct B {
        p: *mut Part,
    }
    assert_eq!(layout::<A>(), layout::<B>());
}
