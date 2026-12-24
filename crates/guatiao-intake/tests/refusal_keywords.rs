// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! What refused, through intake: a store of text and a form's condition
//! pass on the keyword and limit of the core's refusal, and name their own
//! where the store's path is what refused. Never anything of the text.

extern crate alloc;

use alloc::collections::BTreeMap;

use guatiao::schema::read::SchemaRef;
use guatiao::schema::{ArmBuilder, FieldBuilder, KindBuilder, SchemaBuilder, ValidationError};
use guatiao::value::convert::TryAsRef;
use guatiao::value::read::Dump;
use guatiao::value::status::Status;
use guatiao::{Alloc, List, Map, Number, Text, Value};
use guatiao_intake::exports::guatiao_intake_check;
use guatiao_intake::exports_flat::guatiao_intake_validate_texts;
use guatiao_intake::validate_texts;
use guatiao_intake::{Form, FormError, FormRef, Hints, check};

fn schema() -> Value {
    SchemaBuilder::new()
        .field(FieldBuilder::new("port", KindBuilder::int_range(10, 20)).required())
        .field(FieldBuilder::new(
            "agent",
            KindBuilder::list(KindBuilder::map(vec![FieldBuilder::new(
                "name",
                KindBuilder::string().min_length(3),
            )])),
        ))
        .field(FieldBuilder::new(
            "auth",
            KindBuilder::variant(
                "auth",
                vec![
                    ArmBuilder::new("ambient", "Ambient"),
                    ArmBuilder::new("userpass", "Username and password")
                        .field(FieldBuilder::new("username", KindBuilder::string())),
                ],
            ),
        ))
        .finish()
        .expect("a schema this small builds")
}

fn store(entries: &[(&str, &str)]) -> BTreeMap<String, String> {
    entries
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

fn number(n: &str) -> Value {
    Value::from(Number::new(n).expect("a number"))
}

fn texts(names: &[&str]) -> Value {
    let mut list = List::new();
    for name in names {
        list.push(Value::from(*name));
    }
    list.into()
}

/// The key, keyword and limit of a refused store.
fn refused(entries: &[(&str, &str)]) -> (String, Option<&'static str>, Option<Value>) {
    let schema = schema();
    match validate_texts(SchemaRef::new(&schema).unwrap(), &store(entries)) {
        Err(ValidationError::BadValue { key, refusal, .. }) => (
            key,
            refusal.as_ref().map(|r| r.keyword()),
            refusal.as_ref().and_then(|r| r.limit().cloned()),
        ),
        other => panic!("{entries:?}: {other:?}"),
    }
}

#[test]
fn a_store_passes_on_the_keyword_of_each_refusal() {
    assert_eq!(
        refused(&[("port", "5")]),
        ("port".to_string(), Some("minimum"), Some(number("10")))
    );
    assert_eq!(
        refused(&[("port", "25")]),
        ("port".to_string(), Some("maximum"), Some(number("20")))
    );
    assert_eq!(
        refused(&[("port", "x")]),
        (
            "port".to_string(),
            Some("type"),
            Some(Value::from("integer"))
        )
    );
    assert_eq!(
        refused(&[("port", "15"), ("agent[1].name", "ab")]),
        (
            "agent[1].name".to_string(),
            Some("minLength"),
            Some(number("3"))
        )
    );
    assert_eq!(
        refused(&[]),
        (
            "port".to_string(),
            Some("required"),
            Some(Value::from("port"))
        )
    );
}

#[test]
fn a_store_names_the_tag_and_the_arm_that_refused() {
    // A payload while no arm is chosen.
    assert_eq!(
        refused(&[("port", "15"), ("auth.username", "ana")]),
        (
            "auth".to_string(),
            Some("x-variant-tag"),
            Some(texts(&["ambient", "userpass"]))
        )
    );
    // A tag naming no arm.
    assert_eq!(
        refused(&[("port", "15"), ("auth", "kerberos")]),
        (
            "auth".to_string(),
            Some("x-variant-tag"),
            Some(texts(&["ambient", "userpass"]))
        )
    );
    // A member the chosen arm does not declare.
    assert_eq!(
        refused(&[
            ("port", "15"),
            ("auth", "ambient"),
            ("auth.username", "ana")
        ]),
        (
            "auth.username".to_string(),
            Some("additionalProperties"),
            Some(Value::from(false))
        )
    );
    // A path through a scalar: nothing in the schema stands behind it.
    assert_eq!(refused(&[("port.x", "1")]).1, None);
}

#[test]
fn the_c_map_of_a_store_holds_keyword_and_limit() {
    let schema = schema();
    let mut flat = Map::new();
    flat.set("port", Value::from(Text::new("5")));
    let flat = Value::from(flat);
    let mut out = Value::absent();
    // SAFETY: well-formed values and a writable out-parameter.
    let status =
        unsafe { guatiao_intake_validate_texts(&schema, &flat, Alloc::rust().as_raw(), &mut out) };
    assert_eq!(status, Status::GUATIAO_ERR_BAD_VALUE);
    let map = TryAsRef::<Map>::try_as_ref(&out).expect("a map");
    let keys: Vec<&str> = map.into_iter().map(|e| e.key()).collect();
    assert_eq!(keys, ["key", "expected", "keyword", "limit", "message"]);
    assert_eq!(
        map.get("keyword").and_then(TryAsRef::<str>::try_as_ref),
        Some("minimum")
    );
    assert_eq!(map.get("limit"), Some(&number("10")), "{:?}", Dump(&out));
}

#[test]
fn a_condition_names_what_the_field_refuses() {
    let schema = schema();
    let cases = [
        (
            "port",
            Value::from(70000i64),
            Some("maximum"),
            Some(number("20")),
        ),
        (
            "port",
            Value::from(Text::new("hunter2")),
            Some("type"),
            Some(Value::from("integer")),
        ),
        (
            "auth",
            Value::from(Text::new("kerberos")),
            Some("x-variant-tag"),
            Some(texts(&["ambient", "userpass"])),
        ),
        (
            "auth",
            Value::from(true),
            Some("x-variant-tag"),
            Some(texts(&["ambient", "userpass"])),
        ),
    ];
    for (field, equals, keyword, limit) in cases {
        let form = Form::new()
            .field("agent", Hints::new().visible_when(field, equals))
            .finish()
            .unwrap();
        let s = SchemaRef::new(&schema).unwrap();
        let f = FormRef::new(&form).unwrap();
        match check(s, f) {
            Err(FormError::ConditionRefused { refusal, .. }) => {
                assert_eq!(refusal.as_ref().map(|r| r.keyword()), keyword, "{field}");
                assert_eq!(
                    refusal.as_ref().and_then(|r| r.limit().cloned()),
                    limit,
                    "{field}"
                );
            }
            other => panic!("{field}: {other:?}"),
        }

        let mut out = Value::absent();
        // SAFETY: well-formed values and a writable out-parameter.
        let status =
            unsafe { guatiao_intake_check(&schema, &form, Alloc::rust().as_raw(), &mut out) };
        assert_eq!(status, Status::GUATIAO_ERR_BAD_VALUE);
        let map = TryAsRef::<Map>::try_as_ref(&out).expect("a map");
        assert_eq!(
            map.get("keyword").and_then(TryAsRef::<str>::try_as_ref),
            keyword,
            "{field}"
        );
        assert_eq!(map.get("limit"), limit.as_ref(), "{field}");
        let printed = format!("{:?}", Dump(&out));
        for secret in ["hunter2", "70000", "kerberos"] {
            assert!(!printed.contains(secret), "{printed}");
        }
    }
}

#[test]
fn no_store_refusal_carries_its_text() {
    let schema = schema();
    let schema = SchemaRef::new(&schema).unwrap();
    const MARK: &str = "hunter2MARK";
    for entries in [
        vec![("port", MARK)],
        vec![("port", "15"), ("agent[0].name", "hu")],
        vec![("port", "15"), ("auth", MARK)],
        vec![("port", "15"), ("auth", "ambient"), ("auth.username", MARK)],
    ] {
        let error = validate_texts(schema, &store(&entries)).expect_err("refused");
        let printed = format!("{error:?}");
        assert!(
            !printed.contains(MARK) && !printed.contains("\"hu\""),
            "{printed}"
        );
    }
}
