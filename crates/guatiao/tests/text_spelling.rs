// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! One spelling per kind in a store of text: `text_for` writes it,
//! `read_text` reads it, and `validate_text` accepts exactly what reads.

use guatiao::schema::read::FieldRef;
use guatiao::schema::validate::{read_text, text_for, text_of, validate_text};
use guatiao::{Alloc, Buffer, List, Map, Number, TryAsRef, Value};

fn tree(json: &serde_json::Value) -> Value {
    match json {
        serde_json::Value::Null => Value::null(),
        serde_json::Value::Bool(b) => Value::from(*b),
        serde_json::Value::Number(n) => number(&n.to_string()),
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

fn read(schema: &Value, text: &str) -> Option<Value> {
    read_text(field(schema), text, Alloc::rust()).ok()
}

fn number(text: &str) -> Value {
    Value::from(Number::new(text).unwrap())
}

#[test]
fn a_valid_value_reads_back_as_itself_for_every_kind() {
    let cases: Vec<(&str, Value)> = vec![
        (r#"{"type":"string"}"#, Value::from("hello there")),
        (r#"{"type":"string"}"#, Value::from("")),
        (r#"{"type":"boolean"}"#, Value::from(true)),
        (r#"{"type":"boolean"}"#, Value::from(false)),
        (r#"{"type":"integer"}"#, number("5900")),
        (r#"{"type":"integer"}"#, number("-3")),
        (r#"{"type":"number"}"#, number("1.10")),
        (r#"{"type":"number"}"#, number("-2.5e3")),
        (r#"{"enum":["a","b"]}"#, Value::from("b")),
        (r#"{"enum":[1,"a"]}"#, number("1")),
        (r#"{"type":"bytes"}"#, Value::from(Buffer::new(b""))),
        (r#"{"type":"bytes"}"#, Value::from(Buffer::new(b"\xff"))),
        (
            r#"{"type":"bytes"}"#,
            Value::from(Buffer::new(&[0xff, 0x00])),
        ),
        (r#"{}"#, Value::from("on")),
        (r#"{}"#, Value::from("{not json}")),
        (r#"{}"#, Value::from("")),
        (r#"{}"#, Value::from(true)),
        (r#"{}"#, number("7")),
        (
            r#"{"anyOf":[{"type":"integer"},{"type":"string"}]}"#,
            number("3"),
        ),
        (
            r#"{"anyOf":[{"type":"integer"},{"type":"string"}]}"#,
            Value::from("x"),
        ),
    ];
    for (json, value) in cases {
        let schema = schema(json);
        let text = text_for(field(&schema), &value)
            .unwrap_or_else(|| panic!("{json}: {value} has a spelling"));
        assert_eq!(
            validate_text(field(&schema), &text),
            Ok(()),
            "{json} {text:?}"
        );
        assert_eq!(read(&schema, &text), Some(value), "{json} {text:?}");
    }
}

#[test]
fn an_open_value_holding_a_list_or_a_map_round_trips() {
    let schema = schema("{}");
    let mut list = List::new();
    list.push(1);
    list.push("a\"b/c");
    let mut inner = Map::new();
    inner.set("k", Value::null());
    list.push(inner);
    let mut map = Map::new();
    map.set("items", list);
    map.set("empty", Map::new());
    let value = Value::from(map);
    let text = text_for(field(&schema), &value).unwrap();
    assert_eq!(text, r#"{"items":[1,"a\"b/c",{"k":null}],"empty":{}}"#);
    assert_eq!(read(&schema, &text), Some(value));
}

#[test]
fn an_open_values_text_is_json_or_a_plain_string() {
    let schema = schema("{}");
    // Plain text stays a string as written; JSON reads as itself.
    assert_eq!(read(&schema, "on"), Some(Value::from("on")));
    assert_eq!(read(&schema, "\"on\""), Some(Value::from("on")));
    assert_eq!(read(&schema, "12"), Some(number("12")));
    assert_eq!(read(&schema, "true"), Some(Value::from(true)));
    assert_eq!(read(&schema, "1.10 x"), Some(Value::from("1.10 x")));
    // A text that starts like a document must be one.
    for text in [
        r#"{"a":"#,
        "[1,",
        r#""open"#,
        r#"{"a":1,"a":2}"#,
        r#"[{"b":1,"b":1}]"#,
    ] {
        assert_eq!(read(&schema, text), None, "{text:?}");
        assert!(validate_text(field(&schema), text).is_err(), "{text:?}");
    }
    // Plain text is accepted by the check as well.
    assert_eq!(validate_text(field(&schema), "on"), Ok(()));
}

#[test]
fn an_open_value_with_no_spelling_has_none() {
    let schema = schema("{}");
    let mut map = Map::new();
    map.set("k", Buffer::new(b"x"));
    assert_eq!(text_for(field(&schema), &Value::from(map)), None);
    assert_eq!(
        text_for(field(&schema), &Value::from(Buffer::new(b"x"))),
        None
    );
    assert_eq!(text_for(field(&schema), &Value::absent()), None);
    // Null is an absent key, never a stored text.
    assert_eq!(text_for(field(&schema), &Value::null()), None);
}

#[test]
fn a_container_under_a_declared_container_has_no_one_text() {
    let list = schema(r#"{"type":"array","items":{"type":"string"}}"#);
    let mut value = List::new();
    value.push("a");
    assert_eq!(text_for(field(&list), &Value::from(value)), None);
    assert_eq!(read(&list, "a"), None);
    let object = schema(r#"{"type":"object","properties":{"a":{"type":"string"}}}"#);
    assert_eq!(text_for(field(&object), &Value::from(Map::new())), None);
    assert_eq!(read(&object, "{}"), None);
    assert_eq!(read(&schema(r#"{"type":"null"}"#), "null"), None);
}

#[test]
fn bytes_are_padded_standard_base64_and_nothing_else() {
    let schema = schema(r#"{"type":"bytes"}"#);
    for (raw, text) in [
        (&b""[..], ""),
        (b"f", "Zg=="),
        (b"fo", "Zm8="),
        (b"foo", "Zm9v"),
        (&[0xfb, 0xff, 0xfe], "+//+"),
        (&[0xff, 0x00], "/wA="),
    ] {
        assert_eq!(text_of(&Value::from(Buffer::new(raw))), text);
        let read = read(&schema, text).unwrap();
        assert_eq!(TryAsRef::<[u8]>::try_as_ref(&read), Some(raw));
        assert_eq!(validate_text(field(&schema), text), Ok(()));
    }
    for text in [
        "Zg", "Zg=", "Z===", "Zg==Zm9v", "Zm=v", "Zm9v\n", "Zm9-", "Zm9_", "!!",
    ] {
        assert_eq!(read(&schema, text), None, "{text:?}");
        assert!(validate_text(field(&schema), text).is_err(), "{text:?}");
    }
}

#[test]
fn reading_is_by_the_kinds_spelling_and_not_its_constraints() {
    let port = schema(r#"{"type":"integer","minimum":1,"maximum":65535}"#);
    assert_eq!(read(&port, "70000"), Some(number("70000")));
    assert!(validate_text(field(&port), "70000").is_err());
    assert_eq!(read(&port, "abc"), None);
    assert_eq!(read(&port, "1.0"), None);
    assert_eq!(read(&port, "+1"), None);
    let real = schema(r#"{"type":"number"}"#);
    assert_eq!(read(&real, "1.10"), Some(number("1.10")));
    assert_eq!(read(&real, "NaN"), None);
    assert_eq!(read(&real, "1e999"), None);
    let flag = schema(r#"{"type":"boolean"}"#);
    for (text, expected) in [
        ("yes", true),
        ("no", false),
        ("1", true),
        ("0", false),
        ("", true),
    ] {
        assert_eq!(read(&flag, text), Some(Value::from(expected)), "{text:?}");
    }
    assert_eq!(read(&flag, "maybe"), None);
}

#[test]
fn a_choice_reads_as_its_first_member_whose_text_it_is() {
    let mixed = schema(r#"{"enum":[1,"1","a"]}"#);
    assert_eq!(read(&mixed, "1"), Some(number("1")));
    assert_eq!(read(&mixed, "a"), Some(Value::from("a")));
    assert_eq!(read(&mixed, "b"), None);
}

#[test]
fn a_union_reads_its_scalar_alternatives_in_declared_order() {
    let union = schema(
        r#"{"anyOf":[{"type":"integer"},{"type":"boolean"},{"type":"string"},{"type":"array","items":{"type":"string"}}]}"#,
    );
    assert_eq!(read(&union, "5"), Some(number("5")));
    assert_eq!(read(&union, "yes"), Some(Value::from(true)));
    assert_eq!(read(&union, "other"), Some(Value::from("other")));
}

#[test]
fn a_refusal_names_the_key_and_never_the_text() {
    let port = schema(r#"{"type":"integer"}"#);
    let err = read_text(field(&port), "hunter2", Alloc::rust()).unwrap_err();
    let shown = err.to_string();
    assert!(shown.contains("'f'"), "{shown}");
    assert!(!shown.contains("hunter2"), "{shown}");
    let open = schema("{}");
    let err = read_text(field(&open), "{\"password\":", Alloc::rust()).unwrap_err();
    assert!(!err.to_string().contains("password"), "{err}");
}

#[test]
fn what_reads_validates_for_every_kind() {
    let kinds = [
        r#"{"type":"string"}"#,
        r#"{"type":"integer"}"#,
        r#"{"type":"number"}"#,
        r#"{"type":"boolean"}"#,
        r#"{"enum":["a",2]}"#,
        r#"{"type":"bytes"}"#,
        r#"{}"#,
        r#"{"anyOf":[{"type":"integer"},{"type":"bytes"}]}"#,
    ];
    let texts = [
        "",
        "a",
        "2",
        "-1",
        "1.5",
        "1e2",
        "true",
        "no",
        "{}",
        "[1]",
        "\"q\"",
        "{\"a\":",
        "[1,",
        "Zg==",
        "Zg",
        "!!",
        "NaN",
        "00",
        "{\"a\":1,\"a\":2}",
        " 7 ",
    ];
    for json in kinds {
        let schema = schema(json);
        for text in texts {
            if read(&schema, text).is_some() {
                // Everything a kind reads, its check names or accepts: the
                // two never disagree about spelling. (A bound is the check's
                // alone, and none of these kinds has one.)
                assert_eq!(
                    validate_text(field(&schema), text),
                    Ok(()),
                    "{json} {text:?}"
                );
            } else {
                assert!(
                    validate_text(field(&schema), text).is_err(),
                    "{json} {text:?}"
                );
            }
        }
    }
}
