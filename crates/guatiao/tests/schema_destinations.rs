// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A stored secret does not follow a changed destination: the shared
//! vectors of `vectors/destinations.json`, and what no error of it shows.

use guatiao::exports::schema::{guatiao_schema_destinations_changed, guatiao_schema_unredact};
use guatiao::schema::read::SchemaRef;
use guatiao::schema::{Bound, UnredactError, destinations_changed, inline_refs, unredact};
use guatiao::value::read::Dump;
use guatiao::{Alloc, List, Map, Status, Str, Tag, Value};
use serde_json::Value as Json;

#[path = "vectors/read.rs"]
mod vectors;

/// One case of the file, its trees built.
struct Case {
    name: String,
    schema: Value,
    stored: Value,
    submitted: Value,
    placeholder: String,
    changed: Vec<Bound>,
    expected: Result<Value, Vec<Bound>>,
}

fn bounds(list: &Json) -> Vec<Bound> {
    list.as_array()
        .expect("a list")
        .iter()
        .map(|b| Bound {
            key: b["key"].as_str().expect("a key").to_string(),
            by: b.get("by").map(|by| by.as_str().expect("text").to_string()),
        })
        .collect()
}

fn cases() -> Vec<Case> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/vectors/destinations.json"
    );
    let text = std::fs::read_to_string(path).expect("the vector file is readable");
    let doc: Json = serde_json::from_str(&text).expect("the vector file is JSON");
    let cases: Vec<Case> = doc["cases"]
        .as_array()
        .expect("cases")
        .iter()
        .map(|case| Case {
            name: case["name"].as_str().expect("a name").to_string(),
            schema: vectors::to_value(&case["schema"]),
            stored: vectors::to_value(&case["stored"]),
            submitted: vectors::to_value(&case["submitted"]),
            placeholder: case["placeholder"].as_str().expect("text").to_string(),
            changed: bounds(&case["changed"]),
            expected: match case.get("refused") {
                Some(list) => Err(bounds(list)),
                None => Ok(vectors::to_value(&case["value"])),
            },
        })
        .collect();
    assert!(cases.len() >= 80, "only {} cases", cases.len());
    cases
}

#[test]
fn every_vector_gives_its_list_and_its_value() {
    let mut wrong = Vec::new();
    for case in cases() {
        let inlined = inline_refs(&case.schema).unwrap();
        let schema = SchemaRef::new(&inlined).unwrap();
        let (submitted, stored) = (&case.submitted, &case.stored);
        let changed = destinations_changed(schema, submitted, stored, &case.placeholder).unwrap();
        if changed != case.changed {
            wrong.push(format!("{}: changed is {changed:?}", case.name));
        }
        let got = match unredact(schema, submitted, stored, &case.placeholder) {
            Ok(value) => Ok(value),
            Err(UnredactError::Refused(list)) => Err(list),
            Err(e) => panic!("{}: {e}", case.name),
        };
        if got != case.expected {
            let refused = got.err();
            wrong.push(format!("{}: refused is {refused:?}", case.name));
        }
        // What is refused is always listed as changed too.
        for bound in case.expected.err().unwrap_or_default() {
            assert!(case.changed.contains(&bound), "{}: {bound}", case.name);
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Every secret in the file starts with `s3cret`; an error names places.
#[test]
fn no_error_shows_a_secret() {
    let mut seen = 0;
    for case in cases() {
        let inlined = inline_refs(&case.schema).unwrap();
        let schema = SchemaRef::new(&inlined).unwrap();
        let (submitted, stored) = (&case.submitted, &case.stored);
        let changed = destinations_changed(schema, submitted, stored, &case.placeholder).unwrap();
        let mut shown = format!("{changed:?}");
        if let Err(e) = unredact(schema, submitted, stored, &case.placeholder) {
            shown.push_str(&format!("{e:?} {e:#?} {e}"));
            seen += 1;
        }
        assert!(!shown.contains("s3cret"), "{}: {shown}", case.name);
    }
    assert!(seen > 30, "only {seen} refusals");
}

/// The C list `[{key, by}]`, holding nothing but those two.
fn read_list(list: &Value) -> Vec<Bound> {
    let list = <&List>::try_from(list).expect("a list");
    list.iter()
        .map(|item| {
            let map = <&Map>::try_from(item).expect("a map");
            let text = |key| {
                map.get(key)
                    .map(|v| <&str>::try_from(v).unwrap().to_string())
            };
            assert_eq!(map.len(), 1 + usize::from(map.contains_key("by")));
            Bound {
                key: text("key").expect("a key"),
                by: text("by"),
            }
        })
        .collect()
}

/// The same vectors through the C functions, which follow `$ref`s
/// themselves.
#[test]
fn every_vector_crosses_the_c_surface() {
    let alloc = Alloc::rust();
    for case in cases() {
        let name = &case.name;
        let placeholder = Str::new(&case.placeholder);
        let (mut out, mut error) = (Value::from(true), Value::from(true));
        // SAFETY: well-formed values, a readable view, writable slots.
        let status = unsafe {
            guatiao_schema_unredact(
                &case.schema,
                &case.submitted,
                &case.stored,
                placeholder,
                alloc.as_raw(),
                &mut out,
                &mut error,
            )
        };
        match &case.expected {
            Ok(value) => {
                assert_eq!(status, Status::GUATIAO_OK, "{name}");
                assert_eq!(&out, value, "{name}");
                assert_eq!(error.tag(), Ok(Tag::GUATIAO_ABSENT), "{name}");
            }
            Err(refused) => {
                assert_eq!(status, Status::GUATIAO_ERR_BAD_VALUE, "{name}");
                assert_eq!(out.tag(), Ok(Tag::GUATIAO_ABSENT), "{name}");
                assert_eq!(&read_list(&error), refused, "{name}");
                assert!(!format!("{:?}", Dump(&error)).contains("s3cret"), "{name}");
            }
        }
        let mut changed = Value::from(true);
        // SAFETY: as above.
        let status = unsafe {
            guatiao_schema_destinations_changed(
                &case.schema,
                &case.submitted,
                &case.stored,
                placeholder,
                alloc.as_raw(),
                &mut changed,
            )
        };
        assert_eq!(status, Status::GUATIAO_OK, "{name}");
        assert_eq!(read_list(&changed), case.changed, "{name}");
    }
}

/// A caller that wants no list passes null, and a schema that is no map
/// leaves the list absent.
#[test]
fn the_list_is_optional_and_only_for_a_refusal() {
    let case = cases()
        .into_iter()
        .find(|case| case.expected.is_err())
        .expect("a refusal");
    let alloc = Alloc::rust();
    let unredact = |schema: &Value, error: *mut Value| {
        let mut out = Value::from(true);
        // SAFETY: well-formed values, a readable view, a writable `out`, and
        // a null or writable `error`.
        let status = unsafe {
            guatiao_schema_unredact(
                schema,
                &case.submitted,
                &case.stored,
                Str::new(&case.placeholder),
                alloc.as_raw(),
                &mut out,
                error,
            )
        };
        assert_eq!(out.tag(), Ok(Tag::GUATIAO_ABSENT));
        status
    };
    let refused = unredact(&case.schema, core::ptr::null_mut());
    assert_eq!(refused, Status::GUATIAO_ERR_BAD_VALUE);
    let mut error = Value::from(true);
    let status = unredact(&Value::from("no map"), &mut error);
    assert_eq!(status, Status::GUATIAO_ERR_WRONG_KIND);
    assert_eq!(error.tag(), Ok(Tag::GUATIAO_ABSENT));
}

/// A page may hand a marked table back with its keys in another order.
#[test]
fn a_destination_whose_keys_moved_has_not_changed() {
    let schema = vectors::to_value(&serde_json::json!({
        "type": "object",
        "properties": {
            "server": {"type": "object", "x-destination": true},
            "password": {"type": "string", "x-sensitive": true},
        },
    }));
    let settings = |server: [(&str, &str); 2], password: &str| {
        let mut settings = Map::new();
        settings.set("server", server.into_iter().collect::<Map>());
        settings.set("password", password);
        Value::from(settings)
    };
    let stored = settings([("host", "a.example"), ("ca", "one")], "stored");
    let moved = settings([("ca", "one"), ("host", "a.example")], "****");
    let changed = settings([("ca", "one"), ("host", "b.example")], "****");
    let schema = SchemaRef::new(&schema).expect("a schema");
    let restored = unredact(schema, &moved, &stored, "****").expect("nothing changed");
    assert!(restored.same_pairs(&stored));
    assert!(matches!(
        unredact(schema, &changed, &stored, "****"),
        Err(UnredactError::Refused(_))
    ));
}
