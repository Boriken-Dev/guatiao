// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A stored secret does not follow a changed destination: the shared
//! vectors of `vectors/destinations.json`, and what no error of it shows.

use guatiao::Value;
use guatiao::schema::read::SchemaRef;
use guatiao::schema::{Bound, UnredactError, destinations_changed, inline_refs, unredact};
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
