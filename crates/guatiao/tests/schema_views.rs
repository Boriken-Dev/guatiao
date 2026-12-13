// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The read views: iterators that borrow only the schema, `format` and
//! the declared `type` on any field, and `values()` on a declared object.

use guatiao::schema::read::{FieldRef, Kind, SchemaRef};
use guatiao::{List, Map, Number, Value};

fn tree(json: &serde_json::Value) -> Value {
    match json {
        serde_json::Value::Null => Value::null(),
        serde_json::Value::Bool(b) => Value::from(*b),
        serde_json::Value::Number(n) => Value::from(Number::new(&n.to_string()).unwrap()),
        serde_json::Value::String(s) => Value::from(s.as_str()),
        serde_json::Value::Array(items) => {
            let mut list = List::new();
            for item in items {
                list.push(tree(item));
            }
            list.into()
        }
        serde_json::Value::Object(entries) => {
            let mut map = Map::new();
            for (key, item) in entries {
                map.set(key, tree(item));
            }
            map.into()
        }
    }
}

fn schema(json: &str) -> Value {
    tree(&serde_json::from_str(json).expect("JSON"))
}

fn field(schema: &Value) -> FieldRef<'_> {
    FieldRef::new("f", schema).expect("a field")
}

/// What the borrow fix is for: a closure that returns the iterator of the
/// handle it was given.
fn every<'a>(s: impl Iterator<Item = SchemaRef<'a>>) -> impl Iterator<Item = FieldRef<'a>> {
    s.flat_map(|s| s.fields())
}

#[test]
fn an_iterator_borrows_the_schema_and_not_the_handle() {
    let a =
        schema(r#"{"type":"object","properties":{"x":{"type":"string"},"y":{"type":"integer"}}}"#);
    let b = schema(r#"{"type":"object","properties":{"z":{"type":"boolean"}}}"#);
    let views = [SchemaRef::new(&a).unwrap(), SchemaRef::new(&b).unwrap()];
    let keys: Vec<&str> = every(views.into_iter()).map(|f| f.key()).collect();
    assert_eq!(keys, ["x", "y", "z"]);

    let extras =
        schema(r#"{"type":"object","x-a":1,"properties":{"p":{"x-b":2,"examples":["q"]}}}"#);
    let root = SchemaRef::new(&extras).unwrap();
    let got: Vec<&str> = core::iter::once(root)
        .flat_map(|s| s.extras())
        .map(|(k, _)| k)
        .collect();
    assert_eq!(got, ["x-a"]);
    let p = root.find("p").unwrap();
    assert_eq!(core::iter::once(p).flat_map(|f| f.extras()).count(), 1);
    assert_eq!(core::iter::once(p).flat_map(|f| f.suggestions()).count(), 1);
}

#[test]
fn format_is_read_on_every_kind() {
    for (json, want) in [
        (r#"{"type":"integer","format":"int32"}"#, Some("int32")),
        (r#"{"type":"number","format":"double"}"#, Some("double")),
        (r#"{"type":"object","format":"point"}"#, Some("point")),
        (r#"{"type":["string","null"],"format":"uri"}"#, Some("uri")),
        (
            r#"{"anyOf":[{"type":"integer","format":"int64"},{"type":"null"}]}"#,
            Some("int64"),
        ),
        (r#"{"type":"integer"}"#, None),
        (r#"{"type":"integer","format":3}"#, None),
    ] {
        let s = schema(json);
        assert_eq!(field(&s).format(), want, "{json}");
    }
}

#[test]
fn declared_type_says_whether_type_sits_beside_an_enum() {
    for (json, want) in [
        (r#"{"enum":["a","b"]}"#, None),
        (r#"{"type":"string","enum":["a","b"]}"#, Some("string")),
        (
            r#"{"type":["string","null"],"enum":["a",null]}"#,
            Some("string"),
        ),
        (r#"{"type":["integer","null"]}"#, Some("integer")),
        (r#"{"type":["integer","string"]}"#, None),
        (r#"{"description":"anything"}"#, None),
        (
            r#"{"anyOf":[{"type":"integer"},{"type":"null"}]}"#,
            Some("integer"),
        ),
    ] {
        let s = schema(json);
        assert_eq!(field(&s).declared_type(), want, "{json}");
    }
}

fn values_of(json: &str) -> String {
    let s = schema(json);
    let kind = field(&s).kind();
    let shape = match kind {
        Kind::Map(_) => "map",
        Kind::MapOf(_) => "map_of",
        _ => "other",
    };
    let values = match kind.values() {
        Kind::Unknown(_) => "unknown".to_string(),
        Kind::Missing => "missing".to_string(),
        other => other.name().to_string(),
    };
    format!("{shape}:{values}")
}

#[test]
fn values_on_a_declared_object_reads_additional_properties() {
    let props = r#""properties":{"a":{"type":"string"}}"#;
    assert_eq!(
        values_of(&format!(r#"{{"type":"object",{props}}}"#)),
        "map:unknown"
    );
    assert_eq!(
        values_of(&format!(
            r#"{{"type":"object",{props},"additionalProperties":true}}"#
        )),
        "map:unknown"
    );
    assert_eq!(
        values_of(&format!(
            r#"{{"type":"object",{props},"additionalProperties":false}}"#
        )),
        "map:missing"
    );
    assert_eq!(
        values_of(&format!(
            r#"{{"type":"object",{props},"additionalProperties":{{"type":"integer"}}}}"#
        )),
        "map:integer"
    );
}

#[test]
fn values_on_an_open_map_and_on_other_kinds_is_as_before() {
    assert_eq!(
        values_of(r#"{"type":"object","additionalProperties":{"type":"string"}}"#),
        "map_of:string"
    );
    assert_eq!(values_of(r#"{"type":"string"}"#), "other:missing");
}
