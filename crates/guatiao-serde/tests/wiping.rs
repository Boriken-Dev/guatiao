// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A secret written to a document, and read from one, leaves no unwiped
//! copy: this binary's global allocator looks at every block as it is
//! freed and counts those still holding the planted secret. The same call
//! through an ordinary allocator is the control, which shows the watcher
//! sees anything at all.
//!
//! Every block is allocated zeroed, so reading a freed block's spare
//! capacity reads initialised bytes. The tests share one counter and take a
//! lock around each count.

extern crate alloc;

use core::alloc::{GlobalAlloc, Layout};
use core::sync::atomic::{AtomicUsize, Ordering};
use std::alloc::System;
use std::sync::{Mutex, MutexGuard, OnceLock};

use guatiao::{Alloc, List, Map, Text, Value};
use guatiao_serde::Presentation;

/// Long enough that no short-string optimisation or stack copy hides it.
const SECRET: &str = "hunter2-SECRET-token";

struct Watching;

/// Blocks freed while still holding [`SECRET`], or its base64 spelling.
static SEEN: AtomicUsize = AtomicUsize::new(0);

/// The spelling a byte string takes in a document, set before it is looked
/// for.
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

/// Runs `f` and answers how many freed blocks held the secret; the caller
/// holds [`alone`].
fn seen(f: impl FnOnce()) -> usize {
    SEEN.store(0, Ordering::SeqCst);
    f();
    SEEN.load(Ordering::SeqCst)
}

/// A map of the secret under a key, in a list, and in a nested map, all
/// built through `alloc`. Keys and strings are free of anything an escape
/// would change.
fn tree(alloc: Alloc) -> Value {
    let mut inner = Map::new_in(alloc);
    inner
        .set_in("pin", Text::new_in(alloc, SECRET).unwrap(), alloc)
        .unwrap();
    let mut list = List::new_in(alloc);
    list.push_in(Text::new_in(alloc, SECRET).unwrap(), alloc)
        .unwrap();
    list.push_in(7i64, alloc).unwrap();
    let mut map = Map::new_in(alloc);
    map.set_in("token", Text::new_in(alloc, SECRET).unwrap(), alloc)
        .unwrap();
    map.set_in("nested", inner, alloc).unwrap();
    map.set_in("list", list, alloc).unwrap();
    Value::from(map)
}

/// The document `text` is, built in the wiping allocator so the document
/// itself is not what the watcher counts.
fn held(text: &str) -> Text {
    Text::new_in(Alloc::wiping(), text).unwrap()
}

macro_rules! format_tests {
    ($module:ident, $feature:literal, $write:ident, $read:ident) => {
        #[cfg(feature = $feature)]
        mod $module {
            use super::*;
            use guatiao_serde::text::$module as format;

            #[test]
            fn writing_a_secret_leaves_no_unwiped_copy() {
                let _g = alone();
                let wiping = Alloc::wiping();
                let tree = tree(wiping);
                assert!(tree.is_sensitive());
                let n = seen(|| {
                    let text = format::$write(&tree, Presentation::new(), wiping).unwrap();
                    assert!(text.contains(SECRET));
                    drop(text);
                });
                assert_eq!(n, 0, "every freed block holding the secret was zeroed");

                // The control: the ordinary writer.
                let control = seen(|| {
                    let text = format::to_string(&tree, Presentation::new()).unwrap();
                    assert!(text.contains(SECRET));
                });
                assert!(
                    control >= 1,
                    "the watcher sees an ordinary write: {control}"
                );
            }

            #[test]
            fn writing_a_secret_into_an_ordinary_allocator_wipes_what_it_holds() {
                let _g = alone();
                let tree = tree(Alloc::wiping());
                let rust = Alloc::rust();
                // The document is the caller's, in Rust's allocator; only
                // what was held on the way is checked, by taking the
                // document out of the count.
                let how = Presentation::new().wiping();
                let mut keep = None;
                let n = seen(|| {
                    keep = Some(format::$write(&tree, how, rust).unwrap());
                });
                assert_eq!(n, 0);
                assert!(keep.unwrap().contains(SECRET));
            }

            #[test]
            fn reading_a_secret_leaves_no_unwiped_copy() {
                let _g = alone();
                let wiping = Alloc::wiping();
                let document =
                    held(&format::$write(&tree(wiping), Presentation::new(), wiping).unwrap());
                let n = seen(|| {
                    let read = format::$read(&document, wiping, Presentation::new()).unwrap();
                    assert!(read.is_sensitive());
                    drop(read);
                });
                assert_eq!(n, 0);
            }
        }
    };
}

format_tests!(json, "json", to_text, from_str);
format_tests!(toml, "toml", to_text, from_str);
format_tests!(yaml, "yaml", to_text, from_str);

/// What a parser's own scratch holds while it unescapes a string (a
/// `\n` in the secret) is the format crate's, which this crate cannot
/// reach. What it hands over owned is this crate's, and is wiped.
#[test]
fn an_owned_string_a_format_hands_over_is_wiped() {
    use guatiao_serde::ValueSeed;
    use serde::de::DeserializeSeed;
    use serde::de::value::{Error, MapDeserializer, StringDeserializer};

    let _g = alone();
    let secret = || String::from(SECRET);
    for (alloc, wiped) in [(Alloc::wiping(), true), (Alloc::rust(), false)] {
        let n = seen(|| {
            let read = ValueSeed::new(alloc)
                .deserialize(StringDeserializer::<Error>::new(secret()))
                .unwrap();
            drop(read);
        });
        assert_eq!(n == 0, wiped, "a string as the whole document: {n}");

        // A map's key and its value, both owned.
        let n = seen(|| {
            let map = MapDeserializer::<_, Error>::new([(secret(), secret())].into_iter());
            let read = ValueSeed::new(alloc).deserialize(map).unwrap();
            drop(read);
        });
        assert_eq!(n == 0, wiped, "an owned key and value: {n}");
    }
}

/// A map with more keys than a small one tracks in place, its keys naming
/// a secret: the buffer the reader tracks them in grows by hand and is wiped.
#[cfg(feature = "json")]
#[test]
fn the_keys_a_reader_tracks_in_a_large_map_are_wiped() {
    use guatiao_serde::text::json;

    let _g = alone();
    let mut document = String::from("{");
    for i in 0..200 {
        if i > 0 {
            document.push(',');
        }
        document.push_str(&format!("\"{SECRET}-{i:03}\": {i}"));
    }
    document.push('}');
    let document = held(&document);
    for (alloc, wiped) in [(Alloc::wiping(), true), (Alloc::rust(), false)] {
        let n = seen(|| drop(json::from_str(&document, alloc, Presentation::new()).unwrap()));
        assert_eq!(n == 0, wiped, "{n}");
    }
}

/// A number a format cannot hold is refused without quoting it when it
/// may be a secret.
#[cfg(feature = "yaml")]
#[test]
fn a_refused_number_is_not_quoted_for_a_secret() {
    use guatiao_serde::text::yaml;

    let _g = alone();
    let wiping = Alloc::wiping();
    let mut map = Map::new_in(wiping);
    map.set_in(
        "pin",
        guatiao::Number::new_in(wiping, "7351e999").unwrap(),
        wiping,
    )
    .unwrap();
    let tree = Value::from(map);
    let quoted = yaml::to_string(&tree, Presentation::new()).unwrap_err();
    assert!(quoted.to_string().contains("7351e999"), "{quoted}");
    let kept = yaml::to_text(&tree, Presentation::new(), wiping).unwrap_err();
    assert!(!kept.to_string().contains("7351"), "{kept}");
}

/// The event sink reads keys and values a format hands
/// over owned, past the first key of a map, and overwrite them when told.
#[test]
fn owned_keys_and_values_read_by_the_walk_and_the_sink_are_wiped() {
    use guatiao::value::visit::TreeSink;
    use guatiao_serde::deserialize_into;
    use serde::de::value::{Error, MapDeserializer};

    let _g = alone();
    let secret = || String::from(SECRET);
    let pairs = || {
        [
            ("first".to_string(), secret()),
            (secret(), secret()),
            ("third".to_string(), "x".to_string()),
        ]
    };
    for (how, wiped) in [
        (Presentation::new().wiping(), true),
        (Presentation::new(), false),
    ] {
        let owned = seen(|| {
            let de = MapDeserializer::<_, Error>::new(pairs().into_iter());
            let mut sink = TreeSink::new_in(Alloc::wiping());
            deserialize_into(de, &mut sink, how).unwrap();
            drop(sink.into_value().unwrap());
        });
        assert_eq!(owned == 0, wiped, "{wiped}: the sink read: {owned}");
    }
}

/// The spelling of a byte string and the bytes a data URI decodes to.
#[cfg(feature = "json")]
#[test]
fn a_byte_string_spelled_into_a_document_and_read_back_leaves_no_copy() {
    use guatiao::Buffer;
    use guatiao_serde::text::json;
    use guatiao_serde::{Bytes, Presentation};

    let _g = alone();
    let _ = SPELLED.set(guatiao_serde::base64(SECRET.as_bytes()).into_bytes());
    let wiping = Alloc::wiping();
    let mut map = Map::new_in(wiping);
    map.set_in(
        "blob",
        Buffer::new_in(wiping, SECRET.as_bytes()).unwrap(),
        wiping,
    )
    .unwrap();
    let tree = Value::from(map);
    for bytes in [Bytes::DataUri, Bytes::Base64] {
        let how = Presentation::new().bytes(bytes);
        let n = seen(|| drop(json::to_text(&tree, how, wiping).unwrap()));
        assert_eq!(n, 0, "{bytes:?}");
        let control = seen(|| drop(json::to_string(&tree, how).unwrap()));
        assert!(control >= 1, "{bytes:?}: the watcher sees the spelling");
    }

    // And back: the decoded bytes are held only in the tree.
    let document = held(&json::to_string(&tree, Presentation::new()).unwrap());
    for (alloc, wiped) in [(wiping, true), (Alloc::rust(), false)] {
        let how = Presentation::new().reading_data_uris();
        let n = seen(|| drop(json::from_str(&document, alloc, how).unwrap()));
        assert_eq!(n == 0, wiped, "{n}");
    }
}

/// The C surface: a sensitive tree written, and a document read, through
/// the exports, whichever allocator the caller names.
#[cfg(feature = "json")]
#[test]
fn the_c_exports_leave_no_unwiped_copy() {
    use guatiao::Status;
    use guatiao::value::types::Str;
    use guatiao_serde::exports::{guatiao_json_emit, guatiao_json_parse};

    let _g = alone();
    let wiping = Alloc::wiping();
    let tree = tree(wiping);
    let mut out = Value::absent();
    let n = seen(|| {
        // SAFETY: a well-formed value, the wiping allocator, writable out.
        let status = unsafe { guatiao_json_emit(&tree, 0, wiping.as_raw(), &mut out) };
        assert_eq!(status, Status::GUATIAO_OK);
    });
    assert_eq!(n, 0, "writing through the wiping allocator");
    let n = seen(|| drop(out));
    assert_eq!(n, 0);

    // A sensitive tree written into an ordinary allocator: the caller's
    // document is theirs, what the library held on the way is not.
    let mut out = Value::absent();
    let rust = Alloc::rust();
    let mut keep = None;
    let n = seen(|| {
        // SAFETY: as above, with the ordinary allocator.
        let status = unsafe { guatiao_json_emit(&tree, 0, rust.as_raw(), &mut out) };
        assert_eq!(status, Status::GUATIAO_OK);
        keep = Some(out);
    });
    assert_eq!(
        n, 0,
        "writing a sensitive tree through an ordinary allocator"
    );
    drop(keep);

    let document = held(&format!("{{\"token\": \"{SECRET}\"}}"));
    let mut read = Value::absent();
    let n = seen(|| {
        // SAFETY: readable text, the wiping allocator, writable out.
        let status =
            unsafe { guatiao_json_parse(Str::new(&document), 0, wiping.as_raw(), &mut read) };
        assert_eq!(status, Status::GUATIAO_OK);
    });
    assert_eq!(n, 0);
    drop(read);
}

/// The trees the wiping writers are checked on: each is written by the
/// wiping writer and by the ordinary one, and what a reader makes of the
/// two documents must be the same.
fn round_trip_trees(alloc: Alloc, toml_only: bool) -> Vec<(&'static str, Value)> {
    let w = alloc;
    let text = |t: &str| Text::new_in(w, t).unwrap();
    let mut trees = Vec::new();

    let mut strings = Map::new_in(w);
    for (key, value) in [
        ("plain", "a b"),
        (
            "quote\"d",
            "say \"hi\"\\ \n\t\u{1}\u{7f}\u{85}\u{2028} é ☕ 𝄞",
        ),
        ("", "empty key"),
        ("with space", ""),
        ("a.b", "dotted key"),
        ("ключ", "cyrillic key"),
        ("tab\tkey", "a tab in a key"),
        ("fffe", "a\u{fffe}b\u{ffff}c"),
        (
            "edges",
            "\u{0}\u{1f}\u{80}\u{9f}\u{a0}\u{feff}\u{2029}\u{10000}\u{10ffff}",
        ),
        ("date", "2024-05-06T07:08:09Z"),
        ("looks like a number", "1234"),
        ("looks like a bool", "true"),
        ("looks like null", "null"),
    ] {
        strings.set_in(key, text(value), w).unwrap();
    }
    trees.push(("strings", Value::from(strings)));

    let mut scalars = Map::new_in(w);
    scalars.set_in("int", 42i64, w).unwrap();
    scalars.set_in("negative", -7i64, w).unwrap();
    scalars
        .set_in("float", guatiao::Number::new_in(w, "1.5").unwrap(), w)
        .unwrap();
    scalars.set_in("yes", true, w).unwrap();
    scalars.set_in("no", false, w).unwrap();
    scalars
        .set_in(
            "max_i64",
            guatiao::Number::new_in(w, "9223372036854775807").unwrap(),
            w,
        )
        .unwrap();
    scalars
        .set_in(
            "past_i64",
            guatiao::Number::new_in(w, "9223372036854775808").unwrap(),
            w,
        )
        .unwrap();
    scalars
        .set_in(
            "max_u64",
            guatiao::Number::new_in(w, "18446744073709551615").unwrap(),
            w,
        )
        .unwrap();
    scalars
        .set_in(
            "past_u64",
            guatiao::Number::new_in(w, "123456789012345678901234567890").unwrap(),
            w,
        )
        .unwrap();
    trees.push(("scalars", Value::from(scalars)));

    let mut shapes = Map::new_in(w);
    let mut tables = List::new_in(w);
    for n in 0..3i64 {
        let mut t = Map::new_in(w);
        t.set_in("n", n, w).unwrap();
        t.set_in("name", text(&format!("table {n}")), w).unwrap();
        tables.push_in(t, w).unwrap();
    }
    shapes.set_in("tables", tables, w).unwrap();
    shapes.set_in("empty_table", Map::new_in(w), w).unwrap();
    shapes.set_in("empty_list", List::new_in(w), w).unwrap();
    let mut nested = List::new_in(w);
    nested.push_in(List::new_in(w), w).unwrap();
    nested.push_in(Map::new_in(w), w).unwrap();
    shapes.set_in("nested_empties", nested, w).unwrap();
    // Forty containers deep, maps and lists alternately.
    let mut deep: Value = text("bottom").into();
    for level in 0..40 {
        deep = if level % 2 == 0 {
            let mut m = Map::new_in(w);
            m.set_in("down", deep, w).unwrap();
            m.into()
        } else {
            let mut l = List::new_in(w);
            l.push_in(deep, w).unwrap();
            l.into()
        };
    }
    shapes.set_in("deep", deep, w).unwrap();
    trees.push(("shapes", Value::from(shapes)));

    let mut bytes = Map::new_in(w);
    bytes
        .set_in(
            "blob",
            guatiao::Buffer::new_in(w, &[0xde, 0xad, 0, 255]).unwrap(),
            w,
        )
        .unwrap();
    trees.push(("bytes", Value::from(bytes)));

    if !toml_only {
        // TOML has no null.
        let mut nulls = Map::new_in(w);
        nulls.set_in("nothing", Value::null(), w).unwrap();
        let mut list = List::new_in(w);
        list.push_in(Value::null(), w).unwrap();
        nulls.set_in("list", list, w).unwrap();
        trees.push(("null", Value::from(nulls)));
    }
    trees
}

/// Whether two trees are the same, a map's keys in any order: the ordinary
/// TOML writer puts a table's plain values before its tables, the wiping
/// one keeps the order the map had.
fn same(a: &Value, b: &Value) -> bool {
    use guatiao::value::convert::TryAsRef;
    match (
        TryAsRef::<Map>::try_as_ref(a),
        TryAsRef::<Map>::try_as_ref(b),
        TryAsRef::<List>::try_as_ref(a),
        TryAsRef::<List>::try_as_ref(b),
    ) {
        (Some(x), Some(y), _, _) => {
            x.entries().len() == y.entries().len()
                && x.entries()
                    .iter()
                    .all(|e| y.get(e.key()).is_some_and(|v| same(e.value(), v)))
        }
        (_, _, Some(x), Some(y)) => {
            x.len() == y.len() && x.iter().zip(y.iter()).all(|(p, q)| same(p, q))
        }
        _ => a == b,
    }
}

macro_rules! round_trip_test {
    ($name:ident, $feature:literal, $module:ident, $toml_only:expr) => {
        #[cfg(feature = $feature)]
        #[test]
        fn $name() {
            use guatiao_serde::text::$module as format;
            let _g = alone();
            let wiping = Alloc::wiping();
            for how in [
                Presentation::new().reading_data_uris(),
                Presentation::new()
                    .bytes(guatiao_serde::Bytes::Base64)
                    .reading_data_uris(),
                Presentation::new().bytes(guatiao_serde::Bytes::Array),
            ] {
                for (name, tree) in round_trip_trees(wiping, $toml_only) {
                    let ordinary = format::to_string(&tree, how);
                    let secret = format::to_text(&tree, how, wiping);
                    match (ordinary, secret) {
                        (Ok(ordinary), Ok(secret)) => {
                            let a = format::from_str(&ordinary, Alloc::rust(), how)
                                .unwrap_or_else(|e| panic!("{name}: ordinary: {e}"));
                            let b = format::from_str(&secret, Alloc::rust(), how)
                                .unwrap_or_else(|e| panic!("{name}: wiping: {e}\n{}", &*secret));
                            assert!(
                                same(&a, &b),
                                "{name}: {}
ordinary {}
wiping   {}",
                                &*secret,
                                guatiao_serde::text::json::to_string(&a, Presentation::new())
                                    .unwrap(),
                                guatiao_serde::text::json::to_string(&b, Presentation::new())
                                    .unwrap()
                            );
                        }
                        (Err(_), Err(_)) => {}
                        (ordinary, secret) => panic!(
                            "{name}: the writers disagree: {:?} against {:?}",
                            ordinary.map(|_| ()),
                            secret.map(|_| ())
                        ),
                    }
                }
            }
        }
    };
}

round_trip_test!(
    json_wiping_writes_read_back_as_the_ordinary_ones_do,
    "json",
    json,
    false
);
round_trip_test!(
    toml_wiping_writes_read_back_as_the_ordinary_ones_do,
    "toml",
    toml,
    true
);
round_trip_test!(
    yaml_wiping_writes_read_back_as_the_ordinary_ones_do,
    "yaml",
    yaml,
    false
);
