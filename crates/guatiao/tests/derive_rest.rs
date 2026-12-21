// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `#[map(rest)]`: one field takes the keys no other field declares.

#![cfg(feature = "derive")]
#![allow(dead_code)]

extern crate alloc;

use alloc::collections::BTreeMap;

use guatiao::schema::KindBuilder;
use guatiao::schema::read::SchemaRef;
use guatiao::schema::validate::validate_map;
use guatiao::value::wire::{decode_as, to_bytes, to_bytes_of};
use guatiao::{
    Alloc, FromValue, FromWalk, Map, MapError, Schema, ToValue, Value, ValueError, Walk,
};

#[derive(Debug, PartialEq, ToValue, FromValue, Schema)]
struct Common {
    id: u32,
}

/// An open map that keeps the document's order, which a `BTreeMap` does not.
#[derive(Debug, PartialEq, Default)]
struct Pairs(Vec<(String, u32)>);

impl ToValue for Pairs {
    fn to_value_in(&self, alloc: Alloc) -> Result<Value, ValueError> {
        let mut map = Map::new_in(alloc);
        for (key, n) in &self.0 {
            map.set_in(key, n.to_value_in(alloc)?, alloc)?;
        }
        Ok(map.into())
    }
}

impl FromValue for Pairs {
    const KINDS: guatiao::Kinds = guatiao::Kinds::MAP;
    fn from_value(value: &Value) -> Result<Pairs, MapError> {
        let mut out = Vec::new();
        for entry in <&Map>::try_from(value)? {
            let n = u32::from_value(entry.value()).map_err(|e| e.at_key(entry.key()))?;
            out.push((entry.key().to_string(), n));
        }
        Ok(Pairs(out))
    }
}

impl Schema for Pairs {
    fn kind(alloc: Alloc) -> KindBuilder {
        KindBuilder::map_of_in(alloc, u32::kind(alloc))
    }
}

#[derive(Debug, PartialEq, ToValue, FromValue, Schema)]
struct Settings {
    name: String,
    #[map(rest)]
    extra: Pairs,
    #[map(rename = "max-conns")]
    max: u32,
    #[map(flatten)]
    common: Common,
}

fn input(entries: &[(&str, Value)]) -> Value {
    let mut map = Map::new();
    for (key, value) in entries {
        map.set(key, value.clone());
    }
    map.into()
}

fn keys(value: &Value) -> Vec<&str> {
    <&Map>::try_from(value).unwrap().keys().collect()
}

#[test]
fn a_rest_field_takes_the_keys_no_field_declares() {
    let value = input(&[
        ("zeta", Value::from(1)),
        ("name", Value::from("n")),
        ("max-conns", Value::from(8)),
        ("alpha", Value::from(2)),
        ("id", Value::from(7)),
        ("mid", Value::from(3)),
    ]);
    let read = Settings::from_value(&value).unwrap();
    assert_eq!(read.name, "n");
    assert_eq!(read.max, 8);
    assert_eq!(read.common, Common { id: 7 });
    // The renamed field's key and the flattened member's key stay out;
    // what is left keeps the document's order.
    assert_eq!(
        read.extra,
        Pairs(vec![
            ("zeta".into(), 1),
            ("alpha".into(), 2),
            ("mid".into(), 3)
        ])
    );
}

#[test]
fn a_rest_field_writes_beside_the_others_and_a_clash_is_refused() {
    let settings = Settings {
        name: "n".into(),
        extra: Pairs(vec![("b".into(), 1), ("a".into(), 2)]),
        max: 8,
        common: Common { id: 7 },
    };
    let value = settings.to_value().unwrap();
    assert_eq!(keys(&value), ["name", "max-conns", "id", "b", "a"]);
    assert_eq!(Settings::from_value(&value).unwrap(), settings);

    for clash in ["name", "max-conns", "id"] {
        let clashing = Settings {
            extra: Pairs(vec![(clash.into(), 1)]),
            ..settings_with_nothing_extra()
        };
        assert_eq!(
            clashing.to_value(),
            Err(ValueError::DuplicateKey),
            "{clash}"
        );
    }
}

fn settings_with_nothing_extra() -> Settings {
    Settings {
        name: "n".into(),
        extra: Pairs::default(),
        max: 8,
        common: Common { id: 7 },
    }
}

#[test]
fn a_rest_fields_schema_allows_other_keys_of_its_kind() {
    let schema = Settings::schema().unwrap();
    let s = SchemaRef::new(&schema).unwrap();
    assert!(s.find("name").unwrap().is_required());
    assert!(s.find("max-conns").unwrap().is_required());
    assert!(s.find("id").unwrap().is_required());
    assert!(s.find("extra").is_none(), "the rest field is no property");
    let required = <&Map>::try_from(&schema)
        .unwrap()
        .get("required")
        .unwrap()
        .to_string();
    assert!(!required.contains("extra"), "{required}");

    let good = settings_with_nothing_extra().to_value().unwrap();
    validate_map(s, &good).unwrap();
    let mut with_extra = <&Map>::try_from(&good).unwrap().clone();
    with_extra.set("anything", Value::from(5));
    validate_map(s, &Value::from(with_extra.clone())).unwrap();
    with_extra.set("anything", Value::from("not a number"));
    assert!(validate_map(s, &Value::from(with_extra)).is_err());
}

#[test]
fn a_struct_without_a_rest_field_stays_closed() {
    let schema = Common::schema().unwrap();
    let s = SchemaRef::new(&schema).unwrap();
    let value = input(&[("id", Value::from(1)), ("other", Value::from(2))]);
    assert!(validate_map(s, &value).is_err());
}

#[derive(Debug, PartialEq, ToValue, FromValue, Schema)]
struct Labels {
    name: String,
    #[map(rest)]
    labels: BTreeMap<String, u32>,
}

fn round_trips<T>(value: &T)
where
    T: ToValue + FromValue + Walk + FromWalk + PartialEq + core::fmt::Debug,
{
    let tree = value.to_value().expect("the tree is built");
    let bytes = to_bytes(&tree).expect("the tree encodes");
    assert_eq!(to_bytes_of(value).unwrap(), bytes, "walked: {value:?}");
    assert_eq!(&decode_as::<T>(&bytes).unwrap(), value, "read from bytes");
    assert_eq!(&T::from_walk(&tree).unwrap(), value, "read from a tree");
}

#[test]
fn a_rest_field_reads_the_same_streamed() {
    let labels = Labels {
        name: "n".into(),
        labels: BTreeMap::from([("a".into(), 1), ("b".into(), 2)]),
    };
    round_trips(&labels);
    let value = labels.to_value().unwrap();
    assert_eq!(Labels::from_walk(&value).unwrap(), labels);
    assert_eq!(
        decode_as::<Labels>(&to_bytes(&value).unwrap()).unwrap(),
        Labels::from_value(&value).unwrap()
    );
    // A refusal is the tree reader's, through a walk and from bytes.
    let bad = input(&[("name", Value::from("n")), ("x", Value::from("no"))]);
    let tree = Labels::from_value(&bad).unwrap_err();
    assert_eq!(Labels::from_walk(&bad).unwrap_err(), tree);
}

#[test]
fn an_error_under_a_rest_key_names_the_key_itself() {
    let bad = input(&[("name", Value::from("n")), ("x", Value::from("no"))]);
    let err = Labels::from_value(&bad).unwrap_err();
    assert_eq!(err.key(), "x", "{err}");

    // Deeper inside the entry the path continues from the key.
    let nested = input(&[
        ("name", Value::from("n")),
        ("y", input(&[("z", Value::from("no"))])),
    ]);
    #[derive(Debug, FromValue)]
    struct Deep {
        name: String,
        #[map(rest)]
        more: BTreeMap<String, Labels>,
    }
    let err = Deep::from_value(&nested).unwrap_err();
    assert!(err.key().starts_with('y'), "{err}");
}

#[derive(Debug, PartialEq, ToValue, FromValue, Schema)]
struct Open {
    name: String,
    #[map(rest)]
    other: Map,
}

#[test]
fn a_rest_map_of_this_crate_keeps_any_value_in_the_documents_order() {
    let value = input(&[
        ("zeta", Value::from(1)),
        ("name", Value::from("n")),
        ("alpha", Value::from("two")),
    ]);
    let read = Open::from_value(&value).unwrap();
    assert_eq!(read.name, "n");
    assert_eq!(read.other.keys().collect::<Vec<_>>(), ["zeta", "alpha"]);
    let written = read.to_value().unwrap();
    assert_eq!(keys(&written), ["name", "zeta", "alpha"]);
    assert_eq!(Open::from_value(&written).unwrap(), read);

    let schema = Open::schema().unwrap();
    validate_map(SchemaRef::new(&schema).unwrap(), &value).unwrap();
}

#[test]
fn a_map_type_with_no_kind_of_its_own_is_refused_by_the_schema() {
    // `Value` describes anything, not an open map's values.
    #[derive(Schema)]
    struct Any {
        #[map(rest)]
        rest: Value,
    }
    assert_eq!(Any::schema(), Err(ValueError::WrongKind));
}
