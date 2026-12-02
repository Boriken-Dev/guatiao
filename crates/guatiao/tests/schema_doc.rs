// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The derive's `write_only` and `annotate`, the public keyword door on a
//! kind, and the owned schema document, against the schemas a consumer
//! wrote by hand.

#![cfg(feature = "derive")]

use guatiao::schema::{
    DocError, Extras, FieldBuilder, KindBuilder, SchemaBuilder, SchemaDoc, SchemaRef,
};
use guatiao::value::convert::TryAsRef;
use guatiao::{Alloc, Schema, Text, Value};

#[derive(Schema)]
#[allow(dead_code)]
struct Gateway {
    /// Where requests go.
    #[schema(annotate("x-provides", "openai-api"))]
    url: String,
    #[schema(write_only)]
    key: String,
    #[schema(sensitive, annotate("x-rank", 3i64), annotate("x-tags", vec!["a", "b"]))]
    secret: Option<String>,
}

/// What a consumer wrote by hand before the derive could say it: the
/// builder's own door, `option`, on each field.
fn by_hand() -> Value {
    SchemaBuilder::new()
        .field(
            FieldBuilder::new("url", KindBuilder::string())
                .description("Where requests go.")
                .option("x-provides", Text::new("openai-api"))
                .required(),
        )
        .field(
            FieldBuilder::new("key", KindBuilder::string())
                .write_only()
                .required(),
        )
        .field(
            FieldBuilder::new("secret", KindBuilder::string().nullable())
                .sensitive()
                .option("x-rank", 3i64)
                .option(
                    "x-tags",
                    Value::from({
                        let mut l = guatiao::List::new();
                        l.push("a");
                        l.push("b");
                        l
                    }),
                ),
        )
        .finish()
        .unwrap()
}

#[test]
fn the_derive_writes_what_a_consumer_wrote_by_hand() {
    let derived = Gateway::schema().unwrap();
    // The derive adds the dialect and the object type the builder's root
    // leaves to its caller: compare the properties and what is required.
    let (derived, by_hand) = (
        SchemaDoc::from_value(&derived).unwrap(),
        SchemaDoc::from_value(&by_hand()).unwrap(),
    );
    for (key, doc) in by_hand.properties() {
        assert_eq!(
            derived.property(key).unwrap().to_value().unwrap(),
            doc.to_value().unwrap(),
            "property {key}"
        );
    }
    assert_eq!(derived.required(), by_hand.required());
}

#[test]
fn write_only_is_not_sensitive_and_the_annotations_read_back() {
    let schema = Gateway::schema().unwrap();
    let s = SchemaRef::new(&schema).unwrap();
    let key = s.find("key").unwrap();
    assert!(!key.is_sensitive());
    assert!(
        SchemaDoc::from_ref(s)
            .unwrap()
            .property("key")
            .unwrap()
            .write_only()
    );
    assert_eq!(
        s.find("url")
            .unwrap()
            .extra("x-provides")
            .and_then(TryAsRef::<str>::try_as_ref),
        Some("openai-api")
    );
    assert!(s.find("secret").unwrap().is_sensitive());
}

#[test]
fn a_kind_takes_a_keyword_through_extras_and_option() {
    let alloc = Alloc::rust();
    let kind = KindBuilder::string()
        .option("x-a", 1i64)
        .write_only()
        .extra("x-b", Text::new_in(alloc, "b").map(Value::from))
        .finish()
        .unwrap();
    let doc = SchemaDoc::from_value(&kind).unwrap();
    assert!(doc.write_only());
    assert!(doc.extra("x-a").is_some() && doc.extra("x-b").is_some());
}

/// An MCP tool's `input_schema`, adjusted without a bare value in hand.
#[test]
fn a_tools_input_schema_is_adjusted() {
    let mut properties = guatiao::Map::new();
    let mut path = guatiao::Map::new();
    path.set("type", "string");
    let mut mode = guatiao::Map::new();
    mode.set("type", "string");
    let mut choices = guatiao::List::new();
    choices.push("r");
    choices.push("w");
    mode.set("enum", choices);
    properties.set("path", path);
    properties.set("mode", mode);
    let mut required = guatiao::List::new();
    required.push("path");
    required.push("mode");
    let mut input = guatiao::Map::new();
    input.set("type", "object");
    input.set("properties", properties);
    input.set("required", required);
    input.set("additionalProperties", false);
    let input = Value::from(input);

    let mut doc = SchemaDoc::from_value(&input).unwrap();
    assert_eq!(doc.to_value().unwrap(), input);
    doc.remove_property("mode");
    doc.property_mut("path").unwrap().set_sensitive(true);
    doc.set_required("path", false);
    let out = doc.to_value().unwrap();
    let s = SchemaRef::new(&out).unwrap();
    assert!(s.find("mode").is_none());
    assert!(!s.find("path").unwrap().is_required());
    assert!(s.find("path").unwrap().is_sensitive());
    // The keywords the type does not edit are still there, in order.
    let keys: Vec<&str> = doc.extras().map(|(k, _)| k).collect();
    assert_eq!(keys, ["type", "additionalProperties"]);
}

#[test]
fn an_edited_derived_schema_validates_what_it_accepts() {
    let mut doc = SchemaDoc::of::<Gateway>().unwrap();
    doc.remove_property("secret");
    doc.property_mut("url").unwrap().set_write_only(true);
    let out = doc.to_value().unwrap();
    let mut value = guatiao::Map::new();
    value.set("url", "u");
    value.set("key", "k");
    assert!(
        guatiao::schema::validate_map(SchemaRef::new(&out).unwrap(), &Value::from(value)).is_ok()
    );
    assert_eq!(
        doc.annotate("provides", 1),
        Err(DocError::NotAnAnnotation {
            key: "provides".into()
        })
    );
}
