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

/// What a document of each format reads back as after the wiping writer.
#[test]
fn what_the_wiping_writers_write_reads_back_the_same() {
    let _g = alone();
    let wiping = Alloc::wiping();
    let mut map = Map::new_in(wiping);
    for (key, text) in [
        ("plain", "a b"),
        (
            "quote\"d",
            "say \"hi\"\\ \n\t\u{1}\u{7f}\u{85}\u{2028} é ☕ 𝄞",
        ),
        ("", "empty key"),
        ("with space", ""),
    ] {
        map.set_in(key, Text::new_in(wiping, text).unwrap(), wiping)
            .unwrap();
    }
    map.set_in("int", 42i64, wiping).unwrap();
    map.set_in(
        "float",
        guatiao::Number::new_in(wiping, "1.5").unwrap(),
        wiping,
    )
    .unwrap();
    map.set_in("yes", true, wiping).unwrap();
    let mut list = List::new_in(wiping);
    list.push_in(1i64, wiping).unwrap();
    list.push_in(Text::new_in(wiping, "two").unwrap(), wiping)
        .unwrap();
    map.set_in("list", list, wiping).unwrap();
    let mut table = Map::new_in(wiping);
    table.set_in("k", 1i64, wiping).unwrap();
    map.set_in("table", table, wiping).unwrap();
    map.set_in("empty_table", Map::new_in(wiping), wiping)
        .unwrap();
    map.set_in("empty_list", List::new_in(wiping), wiping)
        .unwrap();
    let tree = Value::from(map);

    #[cfg(feature = "json")]
    {
        use guatiao_serde::text::json;
        let how = Presentation::new();
        let text = json::to_text(&tree, how, wiping).unwrap();
        assert_eq!(&*text, json::to_string(&tree, how).unwrap());
        let back = json::from_str(&text, Alloc::rust(), how).unwrap();
        assert_eq!(back, tree);
        let pretty = json::to_text_pretty(&tree, how, wiping).unwrap();
        assert_eq!(&*pretty, json::to_string_pretty(&tree, how).unwrap());
    }
    #[cfg(feature = "toml")]
    {
        use guatiao_serde::text::toml;
        let how = Presentation::new();
        let text = toml::to_text(&tree, how, wiping).unwrap();
        let back = toml::from_str(&text, Alloc::rust(), how).unwrap();
        assert_eq!(back, tree, "{}", &*text);
        let top = toml::to_text(&Value::from(1i64), how, wiping).unwrap_err();
        assert!(matches!(top, guatiao_serde::Error::Unsupported { .. }));
    }
    #[cfg(feature = "yaml")]
    {
        use guatiao_serde::text::yaml;
        let how = Presentation::new();
        let text = yaml::to_text(&tree, how, wiping).unwrap();
        let back = yaml::from_str(&text, Alloc::rust(), how).unwrap();
        assert_eq!(back, tree, "{}", &*text);
    }
}
