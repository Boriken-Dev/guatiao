// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A secret flattened into a store of text, and read back out of one,
//! leaves no unwiped copy through the C surface: this binary's global
//! allocator looks at every block as it is freed and counts those still
//! holding the planted secret, as text, as base64 or inside JSON. The same
//! calls through an ordinary allocator are the control.

extern crate alloc;

use core::alloc::{GlobalAlloc, Layout};
use core::sync::atomic::{AtomicUsize, Ordering};
use std::alloc::System;
use std::sync::{Mutex, MutexGuard, OnceLock};

use guatiao::schema::build::{FieldBuilder, KindBuilder, SchemaBuilder};
use guatiao::value::status::Status;
use guatiao::value::types::Str;
use guatiao::{Alloc, Buffer, Map, Text, Value};
use guatiao_intake::exports_flat::{
    guatiao_intake_flatten, guatiao_intake_unflatten, guatiao_intake_validate_texts,
};

const SECRET: &str = "hunter2-SECRET-token";

struct Watching;

/// Blocks freed while still holding [`SECRET`] or its base64 spelling.
static SEEN: AtomicUsize = AtomicUsize::new(0);

/// The spelling a byte string takes in a store of text.
static SPELLED: OnceLock<Vec<u8>> = OnceLock::new();

// SAFETY: every block comes from `System` with the layout it is released
// with. A block aligned to 1 is zeroed when allocated, so it holds only
// initialised bytes, and is read once, as it is released.
unsafe impl GlobalAlloc for Watching {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's contract, passed on.
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() && layout.align() == 1 {
            // SAFETY: a fresh block of `layout.size()` bytes.
            unsafe { p.write_bytes(0, layout.size()) };
        }
        p
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if layout.align() == 1 {
            // SAFETY: a live block of `layout.size()` bytes, zeroed when
            // allocated and written only as bytes.
            let block = unsafe { core::slice::from_raw_parts(ptr, layout.size()) };
            let holds = |needle: &[u8]| block.windows(needle.len()).any(|w| w == needle);
            if holds(SECRET.as_bytes()) || SPELLED.get().is_some_and(|b64| holds(b64)) {
                SEEN.fetch_add(1, Ordering::SeqCst);
            }
        }
        // SAFETY: the caller's contract, passed on.
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL: Watching = Watching;

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn alone() -> MutexGuard<'static, ()> {
    ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner())
}

fn seen(f: impl FnOnce()) -> usize {
    SEEN.store(0, Ordering::SeqCst);
    f();
    SEEN.load(Ordering::SeqCst)
}

fn schema() -> Value {
    let alloc = Alloc::rust();
    SchemaBuilder::new_in(alloc)
        .field(FieldBuilder::new_in(alloc, "password", KindBuilder::string_in(alloc)).sensitive())
        .field(FieldBuilder::new_in(
            alloc,
            "blob",
            KindBuilder::bytes_in(alloc),
        ))
        .field(FieldBuilder::new_in(
            alloc,
            "extra",
            KindBuilder::any_in(alloc),
        ))
        .finish()
        .expect("a schema this small builds")
}

/// What each field holds, built through `alloc`.
fn values(alloc: Alloc) -> [(&'static str, Value); 3] {
    let mut inner = Map::new_in(alloc);
    inner
        .set_in("token", Text::new_in(alloc, SECRET).unwrap(), alloc)
        .unwrap();
    [
        ("password", Text::new_in(alloc, SECRET).unwrap().into()),
        (
            "blob",
            Buffer::new_in(alloc, SECRET.as_bytes()).unwrap().into(),
        ),
        ("extra", inner.into()),
    ]
}

/// Flattens each field into a store, reads each back and checks the
/// store, through the exports and `alloc`; answers what came back.
fn round_trip(schema: &Value, alloc: Alloc, values: &[(&str, Value)]) -> Vec<Value> {
    let mut back = Vec::new();
    for (key, value) in values {
        let mut flat = Value::absent();
        // SAFETY: every pointer addresses what its type says.
        let status = unsafe {
            guatiao_intake_flatten(schema, Str::new(key), value, alloc.as_raw(), &mut flat)
        };
        assert_eq!(status, Status::GUATIAO_OK, "{key}");
        let mut read = Value::absent();
        // SAFETY: as above.
        let status = unsafe {
            guatiao_intake_unflatten(schema, Str::new(key), &flat, alloc.as_raw(), &mut read)
        };
        assert_eq!(status, Status::GUATIAO_OK, "{key}");
        // SAFETY: as above, the error left unwanted.
        let status = unsafe {
            guatiao_intake_validate_texts(schema, &flat, alloc.as_raw(), core::ptr::null_mut())
        };
        assert_eq!(status, Status::GUATIAO_OK, "{key}");
        back.push(read);
        back.push(flat);
    }
    back
}

#[test]
fn a_secret_flattened_and_read_back_leaves_no_unwiped_copy() {
    let _g = alone();
    let _ = SPELLED.set(base64(SECRET.as_bytes()).into_bytes());
    let schema = schema();
    let wiping = Alloc::wiping();
    let values = values(wiping);

    let mut back = Vec::new();
    let n = seen(|| back = round_trip(&schema, wiping, &values));
    assert_eq!(n, 0, "flattening and reading back a secret");
    assert_eq!(back.len(), 6);
    for read in &back {
        assert!(read.is_sensitive());
    }
    let n = seen(|| drop(back));
    assert_eq!(n, 0, "and dropping what came back");

    // A secret flattened into an ordinary allocator: the caller's store is
    // theirs, what the library held on the way is not.
    let rust = Alloc::rust();
    let mut kept = Vec::new();
    let n = seen(|| {
        for (key, value) in &values {
            let mut flat = Value::absent();
            // SAFETY: every pointer addresses what its type says.
            let status = unsafe {
                guatiao_intake_flatten(&schema, Str::new(key), value, rust.as_raw(), &mut flat)
            };
            assert_eq!(status, Status::GUATIAO_OK, "{key}");
            kept.push(flat);
        }
    });
    assert_eq!(
        n, 0,
        "a sensitive value flattened into an ordinary allocator"
    );
    drop(kept);

    // The control: the same text, ordinary throughout.
    let plain = self::values(rust);
    let control = seen(|| drop(round_trip(&schema, rust, &plain)));
    assert!(
        control >= 1,
        "the watcher sees an ordinary store: {control}"
    );
}

/// A store a refusal comes out of leaves no copy either: a document that is
/// malformed, or repeats a key, partway through a secret, and a map that is
/// not a store of text after it has copied a secret.
#[test]
fn a_refused_store_of_a_secret_leaves_no_unwiped_copy() {
    let _g = alone();
    let schema = schema();
    let wiping = Alloc::wiping();
    let store = |pairs: &[(&str, Value)]| {
        let mut map = Map::new_in(wiping);
        for (key, value) in pairs {
            map.set_in(key, value.clone_in(wiping).unwrap(), wiping)
                .unwrap();
        }
        Value::from(map)
    };
    let text = |t: &str| Value::from(Text::new_in(wiping, t).unwrap());
    let cases = [
        (
            "an unterminated string",
            store(&[("extra", text(&format!("{{\"k\": \"{SECRET}")))]),
            Status::GUATIAO_ERR_BAD_VALUE,
        ),
        (
            "a key repeated",
            store(&[(
                "extra",
                text(&format!("{{\"{SECRET}\": 1, \"{SECRET}\": 2}}")),
            )]),
            Status::GUATIAO_ERR_BAD_VALUE,
        ),
        (
            "a map that is not text",
            store(&[("password", text(SECRET)), ("blob", Value::from(7i64))]),
            Status::GUATIAO_ERR_WRONG_KIND,
        ),
    ];
    for (what, flat, expected) in &cases {
        let n = seen(|| {
            // SAFETY: every pointer addresses what its type says.
            let status = unsafe {
                guatiao_intake_validate_texts(&schema, flat, wiping.as_raw(), core::ptr::null_mut())
            };
            assert_eq!(status, *expected, "{what}");
        });
        assert_eq!(n, 0, "{what}");
    }
}

/// Standard padded base64, for the needle.
fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, b)| n | u32::from(*b) << (16 - 8 * i));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(char::from(ALPHABET[(n >> (18 - 6 * i) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}
