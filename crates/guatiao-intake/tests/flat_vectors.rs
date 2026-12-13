// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The flat store's shared vectors (`tests/vectors/flat.json`): a field's
//! value as `key -> text` and back. Every list is run, and none may be
//! empty, so a vector file that stops being read fails here.

extern crate alloc;

use alloc::collections::BTreeMap;

use guatiao::schema::read::SchemaRef;
use guatiao::{Alloc, Buffer, List, Map, Number, Value};
use guatiao_intake::{flatten, unflatten, validate_texts};
use serde_json::Value as Json;

fn doc() -> Json {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/vectors/flat.json");
    let text = std::fs::read_to_string(path).expect("the vector file is readable");
    serde_json::from_str(&text).expect("the vector file is JSON")
}

fn list<'a>(doc: &'a Json, form: &str) -> &'a [Json] {
    let cases = doc[form]
        .as_array()
        .unwrap_or_else(|| panic!("{form} is a list"));
    assert!(!cases.is_empty(), "{form} holds no vector");
    cases
}

fn name(case: &Json) -> &str {
    case["name"].as_str().expect("a name")
}

fn hex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).expect("hex"))
        .collect()
}

/// A tree of the vector files (`[tag]` or `[tag, x]`) as the value it names.
fn tree(t: &Json) -> Value {
    let parts = t.as_array().expect("a tree is a list");
    let tag = parts[0].as_str().expect("a tree starts with its tag");
    let arg = parts.get(1);
    let text = || arg.and_then(Json::as_str).expect("text");
    match tag {
        "absent" => Value::absent(),
        "null" => Value::null(),
        "bool" => Value::from(arg.and_then(Json::as_bool).expect("a bool")),
        "number" => Value::from(Number::new(text()).expect("a number")),
        "string" => Value::from(text()),
        "bytes" => Value::from(Buffer::new(&hex(text()))),
        "list" => {
            let mut list = List::new();
            for item in arg.and_then(Json::as_array).expect("items") {
                list.push(tree(item));
            }
            list.into()
        }
        "map" => {
            let mut map = Map::new();
            for pair in arg.and_then(Json::as_array).expect("pairs") {
                map.set(pair[0].as_str().expect("a key"), tree(&pair[1]));
            }
            map.into()
        }
        other => panic!("unknown tag {other}"),
    }
}

/// A schema, written as JSON, as the value it is.
fn schema(json: &Json) -> Value {
    match json {
        Json::Null => Value::null(),
        Json::Bool(b) => Value::from(*b),
        Json::Number(n) => Value::from(Number::new(&n.to_string()).expect("a number")),
        Json::String(s) => Value::from(s.as_str()),
        Json::Array(items) => {
            let mut list = List::new();
            for item in items {
                list.push(schema(item));
            }
            list.into()
        }
        Json::Object(entries) => {
            let mut map = Map::new();
            for (key, item) in entries {
                map.set(key, schema(item));
            }
            map.into()
        }
    }
}

fn store(json: &Json) -> BTreeMap<String, String> {
    json.as_object()
        .expect("a store is an object")
        .iter()
        .map(|(k, v)| (k.clone(), v.as_str().expect("text").to_string()))
        .collect()
}

#[test]
fn flatten_writes_the_store_and_unflatten_reads_the_tree_back() {
    let doc = doc();
    for case in list(&doc, "cases") {
        let schema = schema(&case["schema"]);
        let field = SchemaRef::new(&schema)
            .and_then(|s| s.find(case["key"].as_str().expect("a key")))
            .unwrap_or_else(|| panic!("{}: the key names a field", name(case)));
        let value = tree(&case["tree"]);
        let mut written = BTreeMap::new();
        assert!(flatten(field, &value, &mut written), "{}", name(case));
        assert_eq!(written, store(&case["store"]), "{}", name(case));
        let back = unflatten(Alloc::rust(), field, &written);
        assert_eq!(back.as_ref(), Some(&value), "{}", name(case));
    }
}

#[test]
fn unflatten_reads_what_a_store_holds() {
    let doc = doc();
    for case in list(&doc, "reads") {
        let schema = schema(&case["schema"]);
        let field = SchemaRef::new(&schema)
            .and_then(|s| s.find(case["key"].as_str().expect("a key")))
            .unwrap_or_else(|| panic!("{}: the key names a field", name(case)));
        let expected = match &case["tree"] {
            Json::Null => None,
            t => Some(tree(t)),
        };
        let read = unflatten(Alloc::rust(), field, &store(&case["store"]));
        assert_eq!(read, expected, "{}", name(case));
    }
}

#[test]
fn flatten_refuses_what_has_no_spelling() {
    let doc = doc();
    for case in list(&doc, "refused") {
        let schema = schema(&case["schema"]);
        let field = SchemaRef::new(&schema)
            .and_then(|s| s.find(case["key"].as_str().expect("a key")))
            .unwrap_or_else(|| panic!("{}: the key names a field", name(case)));
        let mut written = BTreeMap::from([(case["key"].as_str().unwrap().to_string(), "x".into())]);
        assert!(
            !flatten(field, &tree(&case["tree"]), &mut written),
            "{}",
            name(case)
        );
        assert!(
            written.is_empty(),
            "{}: what the field held is cleared and nothing written: {written:?}",
            name(case)
        );
    }
}

#[test]
fn validate_texts_names_the_entry_it_refuses() {
    let doc = doc();
    for case in list(&doc, "texts") {
        let schema = schema(&case["schema"]);
        let s = SchemaRef::new(&schema).expect("a schema");
        let answer = validate_texts(s, &store(&case["store"]));
        match case["error"].get("key").and_then(Json::as_str) {
            None => assert_eq!(answer, Ok(()), "{}", name(case)),
            Some(key) => match answer {
                Err(
                    guatiao::schema::ValidationError::BadValue { key: at, .. }
                    | guatiao::schema::ValidationError::UnknownOption { key: at, .. },
                ) => assert_eq!(at, key, "{}", name(case)),
                other => panic!("{}: {other:?}", name(case)),
            },
        }
    }
}

#[test]
fn a_store_flatten_wrote_is_one_validate_texts_accepts() {
    let doc = doc();
    for case in list(&doc, "cases") {
        let schema = schema(&case["schema"]);
        let s = SchemaRef::new(&schema).expect("a schema");
        assert_eq!(
            validate_texts(s, &store(&case["store"])),
            Ok(()),
            "{}",
            name(case)
        );
    }
}
