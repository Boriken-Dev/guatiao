// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A refusal names the keyword that refused and that keyword's limit,
//! copied from the schema: in Rust as [`Refusal`], across the C surface as
//! the `keyword` and `limit` of `guatiao_schema_validate`'s map. Nothing of
//! the refused value is ever in either.

use guatiao::exports::schema::guatiao_schema_validate;
use guatiao::schema::read::SchemaRef;
use guatiao::schema::validate::{read_text, validate_text};
use guatiao::schema::{PATTERNS_ENFORCED, Refusal, ValidationError, validate_map};
use guatiao::value::convert::TryAsRef;
use guatiao::value::read::Dump;
use guatiao::value::status::Status;
use guatiao::{Alloc, List, Map, Number, Value};
use serde_json::json;

#[path = "vectors/read.rs"]
mod vectors;

/// A schema of one field `f` declared as `field`, refusing undeclared keys.
fn one_field(field: serde_json::Value) -> Value {
    vectors::to_value(&json!({
        "type": "object",
        "properties": {"f": field},
        "additionalProperties": false
    }))
}

fn refusal_of(schema: &Value, value: &Value) -> ValidationError {
    validate_map(SchemaRef::new(schema).expect("a schema"), value)
        .err()
        .unwrap_or_else(|| panic!("{:?} refuses {:?}", Dump(schema), Dump(value)))
}

/// The map `guatiao_schema_validate` writes for `value`.
fn c_map(schema: &Value, value: &Value) -> Value {
    let mut error = Value::absent();
    // SAFETY: both are well-formed values and `error` is writable.
    let status =
        unsafe { guatiao_schema_validate(schema, value, Alloc::rust().as_raw(), &mut error) };
    assert_eq!(status, Status::GUATIAO_ERR_BAD_VALUE, "refused");
    error
}

fn text(s: &str) -> Value {
    Value::from(s)
}

fn texts(names: &[&str]) -> Value {
    let mut list = List::new();
    for name in names {
        list.push(Value::from(*name));
    }
    list.into()
}

fn number(n: &str) -> Value {
    Value::from(Number::new(n).expect("a number"))
}

/// `value` under `f`.
fn at_f(value: serde_json::Value) -> Value {
    vectors::to_value(&json!({ "f": value }))
}

/// The key, keyword and limit `error` carries.
fn parts(error: &ValidationError) -> (String, Option<&'static str>, Option<Value>) {
    match error {
        ValidationError::BadValue { key, refusal, .. } => (
            key.clone(),
            refusal.as_ref().map(Refusal::keyword),
            refusal.as_ref().and_then(|r| r.limit().cloned()),
        ),
        other => panic!("a refused value, not {other:?}"),
    }
}

fn check(
    field: serde_json::Value,
    value: serde_json::Value,
    key: &str,
    keyword: Option<&str>,
    limit: Option<Value>,
) {
    let schema = one_field(field.clone());
    let error = refusal_of(&schema, &at_f(value.clone()));
    let (got_key, got_keyword, got_limit) = parts(&error);
    let what = format!("{field} against {value}");
    assert_eq!(got_key, key, "{what}");
    assert_eq!(got_keyword, keyword, "{what}");
    assert_eq!(
        got_limit,
        limit,
        "{what}: {:?}",
        got_limit.as_ref().map(Dump)
    );

    let map = c_map(&schema, &at_f(value));
    let map = TryAsRef::<Map>::try_as_ref(&map).expect("a map");
    assert_eq!(
        map.get("keyword").and_then(TryAsRef::<str>::try_as_ref),
        keyword,
        "{what}: the C map's keyword"
    );
    assert_eq!(
        map.get("limit"),
        limit.as_ref(),
        "{what}: the C map's limit"
    );
}

#[test]
fn every_keyword_names_itself_and_its_limit() {
    check(
        json!({"type": "string", "minLength": 20}),
        json!("short"),
        "f",
        Some("minLength"),
        Some(number("20")),
    );
    check(
        json!({"type": "string", "maxLength": 3}),
        json!("longer"),
        "f",
        Some("maxLength"),
        Some(number("3")),
    );
    check(
        json!({"type": "integer"}),
        json!("x"),
        "f",
        Some("type"),
        Some(text("integer")),
    );
    check(
        json!({"type": "number"}),
        json!(true),
        "f",
        Some("type"),
        Some(text("number")),
    );
    check(
        json!({"type": "boolean"}),
        json!(1),
        "f",
        Some("type"),
        Some(text("boolean")),
    );
    check(
        json!({"type": "string"}),
        json!(1),
        "f",
        Some("type"),
        Some(text("string")),
    );
    check(
        json!({"type": "integer", "multipleOf": 5}),
        json!(7),
        "f",
        Some("multipleOf"),
        Some(number("5")),
    );
    check(
        json!({"type": "number", "exclusiveMinimum": 0}),
        json!(0),
        "f",
        Some("exclusiveMinimum"),
        Some(number("0")),
    );
    check(
        json!({"type": "number", "exclusiveMaximum": 1}),
        json!(1),
        "f",
        Some("exclusiveMaximum"),
        Some(number("1")),
    );
    check(
        json!({"type": "string", "enum": ["a", "b"]}),
        json!("c"),
        "f",
        Some("enum"),
        Some(texts(&["a", "b"])),
    );
    check(
        json!({"type": "string", "enum": ["a", "b"]}),
        json!(1),
        "f",
        Some("type"),
        Some(text("string")),
    );
    check(
        json!({"const": "x"}),
        json!("y"),
        "f",
        Some("const"),
        Some(text("x")),
    );
    check(
        json!({"oneOf": [{"const": "a", "title": "A"}, {"const": "b", "title": "B"}]}),
        json!("c"),
        "f",
        Some("oneOf"),
        None,
    );
    check(
        json!({"type": "integer", "not": {"enum": [0]}}),
        json!(0),
        "f",
        Some("not"),
        None,
    );
    check(
        json!({"anyOf": [{"type": "integer"}, {"type": "boolean"}]}),
        json!("x"),
        "f",
        Some("anyOf"),
        None,
    );
    check(
        json!({"type": "array", "items": {"type": "string"}, "minItems": 2}),
        json!([]),
        "f",
        Some("minItems"),
        Some(number("2")),
    );
    check(
        json!({"type": "array", "items": {"type": "string"}, "maxItems": 1}),
        json!(["a", "b"]),
        "f",
        Some("maxItems"),
        Some(number("1")),
    );
    check(
        json!({"type": "array", "items": {"type": "string"}}),
        json!("a"),
        "f",
        Some("type"),
        Some(text("array")),
    );
    check(
        json!({"type": "array", "items": {"type": "integer"}, "uniqueItems": true}),
        json!([1, 1]),
        "f[1]",
        Some("uniqueItems"),
        Some(Value::from(true)),
    );
    check(
        json!({"type": "array", "prefixItems": [{"type": "integer"}], "items": false}),
        json!([1, 2]),
        "f",
        Some("items"),
        None,
    );
    check(
        json!({"type": "object", "properties": {"a": {"type": "integer"}}, "additionalProperties": false}),
        json!({"b": 1}),
        "f.b",
        Some("additionalProperties"),
        Some(Value::from(false)),
    );
    check(
        json!({"type": "object", "properties": {"a": {"type": "integer"}}, "required": ["a"]}),
        json!({}),
        "f.a",
        Some("required"),
        Some(text("a")),
    );
    check(
        json!({"type": "object", "additionalProperties": {"type": "integer"}, "propertyNames": {"type": "string", "maxLength": 1}}),
        json!({"long": 1}),
        "f[long]",
        Some("propertyNames"),
        None,
    );
    check(
        json!({"type": "object", "properties": {}}),
        json!(1),
        "f",
        Some("type"),
        Some(text("object")),
    );
    check(
        json!({"type": "null"}),
        json!(1),
        "f",
        Some("type"),
        Some(text("null")),
    );
}

/// A variant's tag naming no arm, and a member its arm requires.
#[test]
fn a_variant_names_its_arms_and_their_required_members() {
    let arm = |name: &str| {
        json!({
            "type": "object",
            "properties": {"kind": {"const": name}, "x": {"type": "integer"}},
            "required": ["kind", "x"],
            "additionalProperties": false
        })
    };
    let variant = json!({"type": "object", "x-variant-tag": "kind", "oneOf": [arm("a"), arm("b")]});
    check(
        variant.clone(),
        json!({"kind": "z"}),
        "f",
        Some("x-variant-tag"),
        Some(texts(&["a", "b"])),
    );
    check(
        variant.clone(),
        json!({"kind": "a"}),
        "f.x",
        Some("required"),
        Some(text("x")),
    );
    check(
        variant.clone(),
        json!({"kind": "a", "y": 1}),
        "f.y",
        Some("additionalProperties"),
        Some(Value::from(false)),
    );
    check(variant, json!(1), "f", Some("type"), Some(text("object")));
}

/// Of two bounds read together, the one broken is named, and the sentence
/// stays the one sentence it is.
#[test]
fn of_two_bounds_the_broken_one_is_named() {
    let range = json!({"type": "integer", "minimum": 10, "maximum": 20});
    check(
        range.clone(),
        json!(5),
        "f",
        Some("minimum"),
        Some(number("10")),
    );
    check(
        range.clone(),
        json!(25),
        "f",
        Some("maximum"),
        Some(number("20")),
    );
    let schema = one_field(range);
    for value in [json!(5), json!(25)] {
        match refusal_of(&schema, &at_f(value)) {
            ValidationError::BadValue { expected, .. } => {
                assert_eq!(expected, "a number between 10 and 20")
            }
            other => panic!("{other:?}"),
        }
    }
    let lengths = json!({"type": "string", "minLength": 2, "maxLength": 4});
    check(
        lengths.clone(),
        json!("a"),
        "f",
        Some("minLength"),
        Some(number("2")),
    );
    check(
        lengths,
        json!("abcde"),
        "f",
        Some("maxLength"),
        Some(number("4")),
    );
    // A minus sign below a minimum of zero is the minimum's refusal.
    let schema = one_field(json!({"type": "integer", "minimum": 0}));
    let mut value = Map::new();
    value.set("f", number("-0"));
    let (_, keyword, limit) = parts(&refusal_of(&schema, &Value::from(value)));
    assert_eq!((keyword, limit), (Some("minimum"), Some(number("0"))));
}

/// A number in `limit` is the text that declared it, in Rust and in C.
#[test]
fn a_limit_keeps_the_exact_text_of_its_number() {
    let mut field = Map::new();
    field.set("type", Value::from("number"));
    field.set("minimum", number("1.50"));
    let mut properties = Map::new();
    properties.set("f", Value::from(field));
    let mut root = Map::new();
    root.set("type", Value::from("object"));
    root.set("properties", Value::from(properties));
    let schema = Value::from(root);
    let value = at_f(json!(1));
    let (_, keyword, limit) = parts(&refusal_of(&schema, &value));
    assert_eq!(keyword, Some("minimum"));
    let limit = limit.expect("a limit");
    assert_eq!(
        TryAsRef::<Number>::try_as_ref(&limit).map(AsRef::<str>::as_ref),
        Some("1.50")
    );
    let map = c_map(&schema, &value);
    let written = TryAsRef::<Map>::try_as_ref(&map).and_then(|m| m.get("limit"));
    assert_eq!(
        written
            .and_then(TryAsRef::<Number>::try_as_ref)
            .map(AsRef::<str>::as_ref),
        Some("1.50")
    );
}

/// `required` at the root, and the C map's keys in their order.
#[test]
fn the_c_map_holds_keyword_and_limit_after_expected() {
    let schema = vectors::to_value(&json!({
        "type": "object",
        "properties": {"name": {"type": "string", "minLength": 20}},
        "required": ["name"]
    }));
    let (key, keyword, limit) = parts(&refusal_of(&schema, &vectors::to_value(&json!({}))));
    assert_eq!((key.as_str(), keyword), ("name", Some("required")));
    assert_eq!(limit, Some(text("name")));

    let map = c_map(&schema, &vectors::to_value(&json!({"name": "short"})));
    let map = TryAsRef::<Map>::try_as_ref(&map).expect("a map");
    let keys: Vec<&str> = map.into_iter().map(|e| e.key()).collect();
    assert_eq!(keys, ["key", "expected", "keyword", "limit", "message"]);
    assert_eq!(
        map.get("expected").and_then(TryAsRef::<str>::try_as_ref),
        Some("text of at least 20 characters")
    );
}

/// A refusal no keyword stands behind carries neither key, and an unknown
/// key keeps its own shape.
#[test]
fn a_refusal_with_no_keyword_has_neither_key() {
    // Elements whose schema declares no kind.
    let schema = one_field(json!({"type": "array", "items": 5}));
    let (_, keyword, limit) = parts(&refusal_of(&schema, &at_f(json!([1]))));
    assert_eq!((keyword, limit), (None, None));
    let map = c_map(&schema, &at_f(json!([1])));
    let map = TryAsRef::<Map>::try_as_ref(&map).expect("a map");
    assert!(map.get("keyword").is_none() && map.get("limit").is_none());

    // A tree nested past the depth bound.
    let mut deep = json!(1);
    let mut nested = json!({"type": "integer"});
    for _ in 0..(guatiao::MAX_DEPTH + 2) {
        deep = json!([deep]);
        nested = json!({"type": "array", "items": nested});
    }
    let (_, keyword, _) = parts(&refusal_of(&one_field(nested), &at_f(deep)));
    assert_eq!(keyword, None, "nested too deep is no keyword's");

    // An undeclared key at the root.
    let schema = one_field(json!({"type": "integer"}));
    let map = c_map(&schema, &vectors::to_value(&json!({"g": 1})));
    let map = TryAsRef::<Map>::try_as_ref(&map).expect("a map");
    let keys: Vec<&str> = map.into_iter().map(|e| e.key()).collect();
    assert_eq!(keys, ["key", "known", "message"]);
}

/// The text form names the same keywords.
#[test]
fn the_text_form_names_the_same_keywords() {
    let schema = one_field(json!({"type": "integer", "minimum": 10, "maximum": 20}));
    let schema = SchemaRef::new(&schema).unwrap();
    let field = schema.find("f").unwrap();
    let keyword = |e: ValidationError| parts(&e).1;
    assert_eq!(
        keyword(validate_text(field, "5").unwrap_err()),
        Some("minimum")
    );
    assert_eq!(
        keyword(validate_text(field, "25").unwrap_err()),
        Some("maximum")
    );
    assert_eq!(
        keyword(validate_text(field, "x").unwrap_err()),
        Some("type")
    );
    assert_eq!(
        keyword(read_text(field, "x", Alloc::rust()).unwrap_err()),
        Some("type")
    );

    let schema = one_field(json!({"type": "string", "enum": ["a", "b"]}));
    let schema = SchemaRef::new(&schema).unwrap();
    let field = schema.find("f").unwrap();
    let (_, keyword, limit) = parts(&read_text(field, "c", Alloc::rust()).unwrap_err());
    assert_eq!((keyword, limit), (Some("enum"), Some(texts(&["a", "b"]))));
    assert_eq!(
        parts(&validate_text(field, "c").unwrap_err()).1,
        Some("enum")
    );

    let schema = one_field(json!({"type": "bytes"}));
    let schema = SchemaRef::new(&schema).unwrap();
    let field = schema.find("f").unwrap();
    let (_, keyword, limit) = parts(&read_text(field, "%%", Alloc::rust()).unwrap_err());
    assert_eq!((keyword, limit), (Some("type"), Some(text("bytes"))));
}

/// A pattern names itself and its text, where this build enforces one.
#[test]
fn a_pattern_names_its_text() {
    if !PATTERNS_ENFORCED {
        return;
    }
    check(
        json!({"type": "string", "pattern": "^[a-z]+$"}),
        json!("ABC"),
        "f",
        Some("pattern"),
        Some(text("^[a-z]+$")),
    );
}

const MARK: &str = "hunter2MARK";

/// Every refusal with a marked value: the mark is nowhere in the map.
#[test]
fn no_refusal_carries_anything_of_the_value() {
    let marked = || json!(MARK);
    let cases = [
        (json!({"type": "string", "minLength": 40}), marked()),
        (json!({"type": "string", "maxLength": 3}), marked()),
        (json!({"type": "string", "enum": ["a"]}), marked()),
        (json!({"const": "a"}), marked()),
        (json!({"type": "integer"}), marked()),
        (json!({"type": "boolean"}), marked()),
        (json!({"type": "bytes"}), marked()),
        (json!({"type": "null"}), marked()),
        (
            json!({"not": {"type": "string"}, "type": "string"}),
            marked(),
        ),
        (json!({"anyOf": [{"type": "integer"}]}), marked()),
        (
            json!({"type": "array", "items": {"type": "integer"}}),
            json!([marked()]),
        ),
        (
            json!({"type": "array", "items": {"type": "string"}, "maxItems": 0}),
            json!([marked()]),
        ),
        (
            json!({"type": "array", "items": {"type": "string"}, "uniqueItems": true}),
            json!([marked(), marked()]),
        ),
        (
            json!({"type": "array", "prefixItems": [{"type": "string"}], "items": false}),
            json!([marked(), marked()]),
        ),
        (
            json!({"type": "object", "properties": {}, "additionalProperties": false}),
            json!({"a": marked()}),
        ),
        (
            json!({"type": "object", "additionalProperties": {"type": "integer"}}),
            json!({"a": marked()}),
        ),
        (
            json!({"type": "object", "properties": {"kind": {"const": "a"}}, "required": ["kind"]}),
            json!({"x": marked()}),
        ),
        (
            json!({"type": "object", "x-variant-tag": "kind", "oneOf": [
                {"type": "object", "properties": {"kind": {"const": "a"}}, "additionalProperties": false}
            ]}),
            json!({"kind": marked()}),
        ),
        (
            json!({"type": "integer", "maximum": 10}),
            json!(4_242_424_242_i64),
        ),
    ];
    let pattern = (json!({"type": "string", "pattern": "^[0-9]+$"}), marked());
    let enforced = PATTERNS_ENFORCED.then_some(pattern);
    for (field, value) in cases.into_iter().chain(enforced) {
        let schema = one_field(field.clone());
        let map = c_map(&schema, &at_f(value.clone()));
        let printed = format!("{:?}", Dump(&map));
        assert!(!printed.contains(MARK), "{field}: {printed}");
        assert!(!printed.contains("4242424242"), "{field}: {printed}");
        let error = refusal_of(&schema, &at_f(value));
        assert!(!format!("{error:?}").contains(MARK), "{field}: {error:?}");
    }
}

/// `vectors/refusals.json`, the cases every language's suite runs: the
/// map `guatiao_schema_validate` writes, without its `message`.
#[test]
fn every_vector_is_refused_as_written() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/vectors/refusals.json");
    let doc: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).expect("readable")).expect("JSON");
    let cases = doc["cases"].as_array().expect("cases");
    assert!(cases.len() >= 30);
    for case in cases {
        let name = case["name"].as_str().expect("a name");
        let schema = vectors::to_value(&case["schema"]);
        let value = vectors::to_value(&case["value"]);
        let mut error = Value::absent();
        // SAFETY: both are well-formed values and `error` is writable.
        let status =
            unsafe { guatiao_schema_validate(&schema, &value, Alloc::rust().as_raw(), &mut error) };
        if case["refusal"].is_null() {
            assert_eq!(status, Status::GUATIAO_OK, "{name}");
            continue;
        }
        assert_eq!(status, Status::GUATIAO_ERR_BAD_VALUE, "{name}");
        let got = TryAsRef::<Map>::try_as_ref(&error).expect("a map");
        let want = case["refusal"].as_object().expect("a map");
        let mut keys: Vec<&str> = got.into_iter().map(|e| e.key()).collect();
        keys.retain(|k| *k != "message");
        let mut wanted: Vec<&str> = want.keys().map(String::as_str).collect();
        keys.sort_unstable();
        wanted.sort_unstable();
        assert_eq!(keys, wanted, "{name}");
        for (key, expected) in want {
            assert_eq!(
                got.get(key),
                Some(&vectors::to_value(expected)),
                "{name}: {key} is {:?}",
                got.get(key).map(Dump)
            );
        }
    }
}
