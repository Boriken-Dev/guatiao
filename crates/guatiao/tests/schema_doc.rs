// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The derive's `write_only` and `annotate`, the public keyword door on a
//! kind, and the owned schema document, against the schemas a consumer
//! wrote by hand.

#![cfg(feature = "derive")]

use guatiao::schema::{
    Destination, DocError, Extras, FieldBuilder, KindBuilder, SchemaBuilder, SchemaDoc, SchemaRef,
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

#[derive(Schema)]
#[allow(dead_code)]
struct Relay {
    #[schema(identity)]
    name: String,
    #[schema(destination)]
    host: Option<String>,
    #[schema(destination = "origin", format = "uri")]
    url: String,
    #[schema(secret_name)]
    account: String,
}

/// The derive's words, the builder's methods and the keywords written by
/// name are the same schema, and the readers answer them.
#[test]
fn the_destination_words_write_their_keywords() {
    let written = SchemaBuilder::new()
        .field(
            FieldBuilder::new("name", KindBuilder::string())
                .option("x-identity", true)
                .required(),
        )
        .field(
            FieldBuilder::new("host", KindBuilder::string().nullable())
                .option("x-destination", true),
        )
        .field(
            FieldBuilder::new("url", KindBuilder::string().format("uri"))
                .option("x-destination", Text::new("origin"))
                .required(),
        )
        .field(
            FieldBuilder::new("account", KindBuilder::string())
                .option("x-secret-name", true)
                .required(),
        )
        .finish()
        .unwrap();
    let derived = Relay::schema().unwrap();
    let (derived, by_hand) = (
        SchemaDoc::from_value(&derived).unwrap(),
        SchemaDoc::from_value(&written).unwrap(),
    );
    for (key, doc) in by_hand.properties() {
        assert_eq!(
            derived.property(key).unwrap().to_value().unwrap(),
            doc.to_value().unwrap(),
            "property {key}"
        );
    }
    let read = SchemaRef::new(&written).unwrap();
    let field = |key| read.find(key).unwrap();
    assert!(field("name").is_identity() && !field("url").is_identity());
    assert_eq!(field("host").destination(), Some(Destination::Any));
    assert_eq!(field("url").destination(), Some(Destination::Origin));
    assert_eq!(field("name").destination(), None);
    assert!(field("account").is_secret_name() && !field("account").is_secret());
    assert!(field("account").extra("x-secret-name").is_none(), "ours");
}

/// A mark is found through an optional and on an `allOf` member; one
/// written wrongly is none, as `x-sensitive` is; `"origin"` beside another
/// format counts any change.
#[test]
fn the_destination_marks_are_read_as_x_sensitive_is() {
    let marked = |mark: KindBuilder| KindBuilder::union(vec![mark, KindBuilder::null()]);
    let field = |kind: KindBuilder| {
        SchemaBuilder::new()
            .field(FieldBuilder::new("f", kind))
            .finish()
            .unwrap()
    };
    let read = |schema: &Value| {
        let f = SchemaRef::new(schema).unwrap().find("f").unwrap();
        (f.destination(), f.is_identity(), f.is_secret_name())
    };
    let all = KindBuilder::string()
        .option("x-destination", true)
        .option("x-identity", true)
        .option("x-secret-name", true);
    let inner = field(marked(all));
    assert_eq!(read(&inner), (Some(Destination::Any), true, true));
    let mut members = guatiao::List::new();
    members.push(inner_of(&inner));
    let wrapped = field(KindBuilder::any().option("allOf", members));
    assert_eq!(read(&wrapped), (Some(Destination::Any), true, true));

    for wrong in [Value::from("path"), Value::from(false), Value::from(1i64)] {
        let schema = field(
            KindBuilder::string()
                .option("x-destination", wrong.clone())
                .option("x-identity", "yes")
                .option("x-secret-name", "yes"),
        );
        assert_eq!(read(&schema), (None, false, false));
    }
    let hostname = KindBuilder::string()
        .format("hostname")
        .option("x-destination", "origin");
    assert_eq!(read(&field(hostname)).0, Some(Destination::Any));
}

fn inner_of(schema: &Value) -> Value {
    let field = SchemaRef::new(schema).unwrap().find("f").unwrap();
    field.as_value().clone()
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

#[derive(Schema)]
#[map(untagged)]
#[allow(dead_code)]
enum Port {
    Number(u16),
    Service(String),
}

#[derive(Schema)]
#[allow(dead_code)]
struct Listener {
    port: Port,
}

#[test]
fn a_derived_unions_arms_are_edited_as_schemas() {
    let derived = Listener::schema().unwrap();
    let mut doc = SchemaDoc::from_value(&derived).unwrap();
    let port = doc.property_mut("port").unwrap();
    assert!(port.extra("anyOf").is_none());
    assert_eq!(port.any_of().unwrap().len(), 2);
    for (i, arm) in port.any_of_mut().unwrap().iter_mut().enumerate() {
        arm.set_title(Some(["number", "service"][i]));
    }
    let out = doc.to_value().unwrap();
    let s = SchemaRef::new(&out).unwrap();
    let arms: Vec<_> = s.find("port").unwrap().kind().alternatives().collect();
    assert_eq!(arms.len(), 2);
    let back = SchemaDoc::from_value(&out).unwrap();
    let titles: Vec<_> = back
        .property("port")
        .unwrap()
        .any_of()
        .unwrap()
        .iter()
        .map(|a| a.title().unwrap().to_string())
        .collect();
    assert_eq!(titles, ["number", "service"]);
}

#[test]
fn an_unedited_document_with_any_of_writes_back_equal() {
    let derived = Listener::schema().unwrap();
    assert_eq!(
        SchemaDoc::from_value(&derived).unwrap().to_value().unwrap(),
        derived
    );
}

fn raw_doc(any_of: Value) -> Value {
    let mut m = guatiao::Map::new();
    m.set("anyOf", any_of);
    m.set("type", "string");
    m.into()
}

#[test]
fn an_any_of_holding_a_non_schema_is_carried_as_it_was() {
    let mut list = guatiao::List::new();
    list.push(Value::from(true));
    list.push(Value::from(5));
    let v = raw_doc(list.into());
    let doc = SchemaDoc::from_value(&v).unwrap();
    assert!(doc.any_of().is_none());
    assert_eq!(doc.to_value().unwrap(), v);
    // Not a list at all.
    let v = raw_doc(Value::from("x"));
    let doc = SchemaDoc::from_value(&v).unwrap();
    assert!(doc.any_of().is_none());
    assert_eq!(doc.to_value().unwrap(), v);
}

#[test]
fn any_of_is_set_replaced_and_removed_in_its_place() {
    let mut doc = SchemaDoc::new();
    doc.set_extra("type", "string").unwrap();
    assert!(doc.any_of().is_none() && doc.remove_any_of().is_none());
    doc.set_any_of(vec![SchemaDoc::boolean(true)]);
    doc.set_extra("x-after", 1).unwrap();
    doc.set_any_of(vec![SchemaDoc::boolean(true), SchemaDoc::new()]);
    let keys: Vec<&str> = doc
        .extras()
        .map(|(k, _)| k)
        .chain(core::iter::once("|"))
        .collect();
    assert_eq!(keys, ["type", "x-after", "|"]);
    let v = doc.to_value().unwrap();
    let map: &guatiao::Map = (&v).try_into().unwrap();
    let order: Vec<&str> = map.entries().iter().map(|e| e.key()).collect();
    assert_eq!(order, ["type", "anyOf", "x-after"]);
    assert_eq!(doc.remove_any_of().unwrap().len(), 2);
    assert!(doc.any_of().is_none());
}

#[test]
fn any_of_is_reserved_as_an_extra() {
    let mut doc = SchemaDoc::new();
    assert_eq!(
        doc.set_extra("anyOf", 1),
        Err(DocError::Reserved {
            key: "anyOf".into()
        })
    );
    assert!(doc.extra("anyOf").is_none());
}

#[test]
fn an_empty_properties_is_told_from_an_absent_one() {
    let mut empty = guatiao::Map::new();
    empty.set("type", "object");
    empty.set("properties", guatiao::Map::new());
    let declared = SchemaDoc::from_value(&empty.into()).unwrap();
    assert!(declared.declares_properties());
    assert_eq!(declared.properties().count(), 0);

    let mut bare = guatiao::Map::new();
    bare.set("type", "object");
    let absent = SchemaDoc::from_value(&bare.into()).unwrap();
    assert!(!absent.declares_properties());
    assert_eq!(absent.properties().count(), 0);

    // Removing the last property leaves the table declared.
    let mut doc = SchemaDoc::new();
    doc.insert_property("a", SchemaDoc::new(), false);
    assert!(doc.declares_properties());
    doc.remove_property("a");
    assert!(doc.declares_properties());
    assert!(!SchemaDoc::boolean(true).declares_properties());
}
