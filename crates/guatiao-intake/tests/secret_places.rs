// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `schema::secret_places` spells each place as a path of this crate: read
//! by it, the secret is found, over the core's shared vectors.

use guatiao::schema::read::SchemaRef;
use guatiao::schema::{inline_refs, secret_places};
use guatiao::{List, Map, Value};
use guatiao_intake::path;
use serde_json::Value as Json;

fn to_value(v: &Json) -> Value {
    match v {
        Json::Null => Value::null(),
        Json::Bool(b) => Value::from(*b),
        Json::Number(n) => Value::from(n.as_i64().expect("a whole number")),
        Json::String(s) => Value::from(s.as_str()),
        Json::Array(items) => items.iter().map(to_value).collect::<List>().into(),
        Json::Object(entries) => {
            let mut map = Map::new();
            for (key, item) in entries {
                map.set(key, to_value(item));
            }
            map.into()
        }
    }
}

#[test]
fn every_place_is_read_by_its_path() {
    let mut seen = 0;
    for (file, side) in [
        ("secret_places.json", "value"),
        ("destinations.json", "stored"),
    ] {
        let path = format!(
            "{}/../guatiao/tests/vectors/{file}",
            env!("CARGO_MANIFEST_DIR")
        );
        let text = std::fs::read_to_string(path).expect("the vector file is readable");
        let doc: Json = serde_json::from_str(&text).expect("the vector file is JSON");
        for case in doc["cases"].as_array().expect("cases") {
            let schema = inline_refs(&to_value(&case["schema"])).unwrap();
            let value = to_value(&case[side]);
            for place in secret_places(SchemaRef::new(&schema).unwrap(), &value).unwrap() {
                // The whole value has no path.
                let there = match place.key.as_str() {
                    "" => Some(&value),
                    key => path::get(&value, path::parse(key).expect("a path")),
                };
                assert!(
                    there.is_some_and(|there| core::ptr::eq(there, place.value)),
                    "{}: {}",
                    case["name"],
                    place.key
                );
                seen += 1;
            }
        }
    }
    assert!(seen > 200, "only {seen} places");
}
