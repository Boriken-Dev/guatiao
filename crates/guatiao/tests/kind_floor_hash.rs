// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `guatiao_kind_floor_hash`, the floor hash a binding asks for when it
//! describes a kind born in its own language: the shared vectors the
//! derive expands as traits, and the committed documents, hash as they
//! say; what is not a kind is refused where it goes wrong.

use guatiao::exports::kind::{guatiao_kind_floor_hash, guatiao_kind_generation_hash};
use guatiao::value::status::Status;
use guatiao::value::types::Str;
use guatiao::{Alloc, TryAsRef, Value};

const VECTORS: &str = include_str!("../../guatiao-derive/tests/vectors/floor_hash.json");

const DOCUMENTS: [&str; 2] = [
    include_str!("../../../examples/greeter_kind/include/greeter_kind.kinds.json"),
    include_str!("../../../examples/tally_kind/include/tally_kind.kinds.json"),
];

fn hash(text: &str) -> (Status, u32, Value) {
    let (mut out, mut why) = (0u32, Value::absent());
    // SAFETY: the text is readable, the allocator ours, the slots writable.
    let status = unsafe {
        guatiao_kind_floor_hash(Str::new(text), Alloc::rust().as_raw(), &mut out, &mut why)
    };
    (status, out, why)
}

/// Each kind of `{"vectors"|"kinds": [...]}` with its floor hash.
fn kinds(text: &str, key: &str) -> Vec<(String, serde_json::Value)> {
    let doc: serde_json::Value = serde_json::from_str(text).expect("JSON");
    doc[key]
        .as_array()
        .expect("a list")
        .iter()
        .map(|k| (k["name"].as_str().unwrap().to_string(), k.clone()))
        .collect()
}

fn generation_hash(text: &str, generation: u32) -> (Status, u32, Value) {
    let (mut out, mut why) = (0u32, Value::absent());
    // SAFETY: the text is readable, the allocator ours, the slots writable.
    let status = unsafe {
        guatiao_kind_generation_hash(
            Str::new(text),
            generation,
            Alloc::rust().as_raw(),
            &mut out,
            &mut why,
        )
    };
    (status, out, why)
}

#[test]
fn every_vector_hashes_as_the_trait_it_pairs_with() {
    let vectors = kinds(VECTORS, "vectors");
    assert!(vectors.len() >= 6);
    for (name, v) in vectors {
        let (status, got, why) = hash(&v.to_string());
        assert_eq!(status, Status::GUATIAO_OK, "{name}: {why:?}");
        assert_eq!(u64::from(got), v["floor_hash"].as_u64().unwrap(), "{name}");
    }
}

/// What no kind may declare is refused by the reader every binding
/// reaches; a name only a binding's own code has is not the reader's.
#[test]
fn every_refused_vector_is_refused_by_the_reader_alone_when_it_says() {
    let refused = kinds(VECTORS, "refused");
    assert!(refused.len() >= 2);
    for (name, v) in refused {
        let (status, _, why) = hash(&v.to_string());
        if v["by"] == "every reader" {
            assert_eq!(status, Status::GUATIAO_ERR_BAD_VALUE, "{name}");
            let why: &str = TryAsRef::try_as_ref(&why).expect("why is a string");
            assert!(why.contains(v["why"].as_str().unwrap()), "{name}: {why}");
        } else {
            assert_eq!(status, Status::GUATIAO_OK, "{name}: {why:?}");
        }
    }
}

#[test]
fn a_committed_document_hashes_as_it_says() {
    for text in DOCUMENTS {
        for (name, kind) in kinds(text, "kinds") {
            let (status, got, why) = hash(&kind.to_string());
            assert_eq!(status, Status::GUATIAO_OK, "{name}: {why:?}");
            assert_eq!(
                u64::from(got),
                kind["floor_hash"].as_u64().unwrap(),
                "{name}"
            );
        }
    }
}

#[test]
fn an_optional_slot_is_hashed_with_the_rest() {
    let kind = |shout: &str| {
        format!(
            r#"{{"object": false, "slots": [
                {{"name": "greet", "required": true, "fallible": true,
                  "args": [{{"name": "name", "type": "str"}}], "answer": {{"type": "map"}}}},
                {{"name": "shout", "required": false, "fallible": false,
                  "args": [{{"name": "name", "type": "{shout}"}}], "answer": {{"type": "text"}}}}]}}"#
        )
    };
    let (_, str_arg, _) = hash(&kind("str"));
    let (_, bytes_arg, _) = hash(&kind("bytes"));
    assert_ne!(str_arg, bytes_arg);
    // `floor_hash` and `name` are not read.
    let (status, again, _) =
        hash(&kind("str").replacen('{', r#"{"floor_hash": 7, "name": "x", "#, 1));
    assert_eq!((status, again), (Status::GUATIAO_OK, str_arg));
}

#[test]
fn what_is_not_a_kind_is_refused_where_it_goes_wrong() {
    for (text, says) in [
        ("{", "`byte 1`"),
        (r#"{"slots": []}"#, "`object` is missing"),
        (
            r#"{"object": false, "slots": [{"name": "x", "required": true, "fallible": false, "args": [{"name": "a", "type": "u256"}]}]}"#,
            "`slots[0].args[0].type`",
        ),
        (
            r#"{"object": true, "slots": [{"name": "destroy", "required": true, "fallible": false, "args": []}]}"#,
            "`slots[0]`",
        ),
    ] {
        let (status, out, why) = hash(text);
        assert_eq!((status, out), (Status::GUATIAO_ERR_BAD_VALUE, 0), "{text}");
        let why: &str = TryAsRef::try_as_ref(&why).expect("why is a string");
        assert!(why.contains(says), "{text}: {why}");
    }
    // `why` may be null; `out` may not.
    let mut out = 0u32;
    // SAFETY: as above, with no slot for why.
    let status = unsafe {
        guatiao_kind_floor_hash(
            Str::new("nope"),
            Alloc::rust().as_raw(),
            &mut out,
            core::ptr::null_mut(),
        )
    };
    assert_eq!(status, Status::GUATIAO_ERR_BAD_VALUE);
    // SAFETY: a null `out` is refused before anything is read.
    let status = unsafe {
        guatiao_kind_floor_hash(
            Str::new("{}"),
            Alloc::rust().as_raw(),
            core::ptr::null_mut(),
            core::ptr::null_mut(),
        )
    };
    assert_eq!(status, Status::GUATIAO_ERR_NULL);
}

/// A kind that grew: its floor hash is generation 0's alone, and each
/// later generation's hash is the one its vector and its trait give.
#[test]
fn every_generation_of_a_kind_that_grew_hashes_as_its_vector_says() {
    let grown = kinds(VECTORS, "generations");
    assert!(grown.len() >= 2);
    assert!(
        grown.iter().any(|(_, v)| v["object"] == true),
        "an object kind among them"
    );
    for (name, v) in grown {
        let text = v.to_string();
        let (status, floor, why) = hash(&text);
        assert_eq!(status, Status::GUATIAO_OK, "{name}: {why:?}");
        assert_eq!(
            u64::from(floor),
            v["floor_hash"].as_u64().unwrap(),
            "{name}"
        );
        let later = v["generations"].as_array().expect("a list of hashes");
        let mut each = vec![v["floor_hash"].clone()];
        each.extend(later.iter().cloned());
        for (n, want) in each.iter().enumerate() {
            let (status, got, why) = generation_hash(&text, n as u32);
            assert_eq!(status, Status::GUATIAO_OK, "{name}[{n}]: {why:?}");
            assert_eq!(u64::from(got), want.as_u64().unwrap(), "{name}[{n}]");
        }
        let past = each.len() as u32;
        let (status, _, why) = generation_hash(&text, past);
        assert_eq!(status, Status::GUATIAO_ERR_NOT_FOUND, "{name}");
        let why: &str = TryAsRef::try_as_ref(&why).expect("why is a string");
        assert!(
            why.contains(&format!("generations 0 to {}", past - 1)),
            "{name}: {why}"
        );
        // Read as a document, a kind that grew says so and writes it back.
        let document = format!(r#"{{"kinds": [{text}]}}"#);
        let read =
            guatiao::library::kind::KindDescription::document_json(&document).expect("a document");
        let read = &read[0];
        let hashes: Vec<u64> = later.iter().map(|h| h.as_u64().unwrap()).collect();
        assert_eq!(
            read.generations()
                .iter()
                .map(|&h| u64::from(h))
                .collect::<Vec<_>>(),
            hashes,
            "{name}"
        );
        let written = guatiao::ToValue::to_value(read).expect("written");
        assert_eq!(
            guatiao::library::kind::KindDescription::from_value(&written).as_ref(),
            Ok(read),
            "{name}: read back as it was"
        );
    }
}

/// A kind that grew wrongly is refused by the reader, with its words.
#[test]
fn every_kind_that_grew_wrongly_is_refused_with_its_words() {
    let refused = kinds(VECTORS, "generations_refused");
    assert!(refused.len() >= 3);
    for (name, v) in refused {
        let (status, _, why) = hash(&v.to_string());
        assert_eq!(status, Status::GUATIAO_ERR_BAD_VALUE, "{name}");
        let why: &str = TryAsRef::try_as_ref(&why).expect("why is a string");
        assert!(why.contains(v["why"].as_str().unwrap()), "{name}: {why}");
    }
}

/// Each hash of a later generation covers what came before it, and a
/// change in any earlier generation's slot changes it.
#[test]
fn a_later_generation_s_hash_covers_every_earlier_slot() {
    let kind = |first: &str| {
        format!(
            r#"{{"object": false, "slots": [
                {{"name": "a", "required": true, "fallible": false, "args": [], "answer": {{"type": "{first}"}}}},
                {{"name": "b", "required": false, "fallible": false, "since": 1, "args": [], "answer": {{"type": "i64"}}}}]}}"#
        )
    };
    let (_, one, _) = generation_hash(&kind("i64"), 1);
    let (_, other, _) = generation_hash(&kind("u64"), 1);
    assert_ne!(one, other);
    // A slot that says `since` is not in the floor hash.
    let (_, floor, _) = hash(&kind("i64"));
    let born = r#"{"object": false, "slots": [
        {"name": "a", "required": true, "fallible": false, "args": [], "answer": {"type": "i64"}}]}"#;
    assert_eq!(hash(born).1, floor);
}
