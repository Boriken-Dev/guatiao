// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Where the secrets of a value stand: the shared vectors of
//! `vectors/secret_places.json`, and that `redact` hides those places and
//! nothing else, over every value of `vectors/destinations.json` too.

use guatiao::exports::schema::guatiao_schema_secret_places;
use guatiao::schema::read::SchemaRef;
use guatiao::schema::{SecretPlace, inline_refs, redact, secret_places};
use guatiao::value::convert::TryAsRef;
use guatiao::{Alloc, List, Map, Status, Value};
use serde_json::Value as Json;

#[path = "vectors/read.rs"]
mod vectors;

fn cases(file: &str) -> Vec<Json> {
    let path = format!("{}/tests/vectors/{file}", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(path).expect("the vector file is readable");
    let doc: Json = serde_json::from_str(&text).expect("the vector file is JSON");
    doc["cases"].as_array().expect("cases").clone()
}

fn text<'j>(case: &'j Json, key: &str) -> &'j str {
    case[key].as_str().expect("text")
}

/// The value with `placeholder` at each place, found by its address.
fn put(value: &Value, places: &[SecretPlace<'_>], placeholder: &str) -> Value {
    if places.iter().any(|p| core::ptr::eq(p.value, value)) {
        return Value::from(placeholder);
    }
    if let Some(map) = TryAsRef::<Map>::try_as_ref(value) {
        let mut out = Map::new();
        for entry in map {
            out.set(entry.key(), put(entry.value(), places, placeholder));
        }
        return out.into();
    }
    if let Some(list) = TryAsRef::<List>::try_as_ref(value) {
        let mut out = List::new();
        for element in list.iter() {
            out.push(put(element, places, placeholder));
        }
        return out.into();
    }
    value.clone()
}

fn expected(case: &Json) -> Vec<(String, bool)> {
    let places = case["places"].as_array().expect("places");
    places
        .iter()
        .map(|p| {
            let declared = p["declared"].as_bool().expect("a boolean");
            (text(p, "key").to_string(), declared)
        })
        .collect()
}

#[test]
fn every_vector_gives_its_places_and_its_redaction() {
    let cases = cases("secret_places.json");
    assert!(cases.len() >= 15, "only {} cases", cases.len());
    for case in &cases {
        let name = text(case, "name");
        let schema = inline_refs(&vectors::to_value(&case["schema"])).unwrap();
        let schema = SchemaRef::new(&schema).unwrap();
        let value = vectors::to_value(&case["value"]);
        let places = secret_places(schema, &value).unwrap();
        let found: Vec<_> = places.iter().map(|p| (p.key.clone(), p.declared)).collect();
        assert_eq!(found, expected(case), "{name}");
        let shown = redact(schema, &value, text(case, "placeholder")).unwrap();
        assert!(
            shown == vectors::to_value(&case["redacted"]),
            "{name}: the redaction"
        );
        assert!(!format!("{places:?} {places:#?}").contains("s3cret"));
    }
}

/// The C list holds `key` and `declared`, and no value. References are
/// followed by the function.
#[test]
fn every_vector_crosses_the_c_surface() {
    let alloc = Alloc::rust();
    for case in &cases("secret_places.json") {
        let schema = vectors::to_value(&case["schema"]);
        let value = vectors::to_value(&case["value"]);
        let mut out = Value::from(true);
        // SAFETY: well-formed values and a writable slot.
        let status =
            unsafe { guatiao_schema_secret_places(&schema, &value, alloc.as_raw(), &mut out) };
        assert_eq!(status, Status::GUATIAO_OK);
        let list = <&List>::try_from(&out).expect("a list");
        let found: Vec<(String, bool)> = list
            .iter()
            .map(|place| {
                let map = <&Map>::try_from(place).expect("a map");
                assert_eq!(map.len(), 2);
                let key = <&str>::try_from(map.get("key").expect("a key")).unwrap();
                let declared = TryAsRef::<bool>::try_as_ref(map.get("declared").expect("a flag"));
                (key.to_string(), *declared.expect("a boolean"))
            })
            .collect();
        assert_eq!(found, expected(case), "{}", text(case, "name"));
    }
}

#[test]
fn redact_hides_exactly_the_places() {
    let mut seen = 0;
    for case in &cases("destinations.json") {
        let schema = inline_refs(&vectors::to_value(&case["schema"])).unwrap();
        let schema = SchemaRef::new(&schema).unwrap();
        for side in ["stored", "submitted"] {
            let value = vectors::to_value(&case[side]);
            let places = secret_places(schema, &value).unwrap();
            let shown = redact(schema, &value, "[hidden]").unwrap();
            assert!(
                put(&value, &places, "[hidden]") == shown,
                "{}: {side}",
                text(case, "name")
            );
            seen += places.len();
        }
    }
    assert!(seen > 300, "only {seen} places");
}
