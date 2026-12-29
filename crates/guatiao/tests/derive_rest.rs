// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `#[map(rest)]`: one field takes the keys no other field declares.

#![cfg(feature = "derive")]
#![allow(dead_code)]

extern crate alloc;

use alloc::collections::BTreeMap;

use guatiao::schema::KindBuilder;
use guatiao::schema::read::{FieldRef, SchemaRef};
use guatiao::schema::validate::{validate_map, validate_value};
use guatiao::schema::{differences, redact, unredact};
use guatiao::value::convert::TryAsMut;
use guatiao::value::secret::Secret;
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
    assert_eq!(&T::from_value(&tree).unwrap(), value, "read as a value");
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

// --- beside an enum's tag, and below a flattened member ------------------

#[derive(Debug, PartialEq, ToValue, FromValue, Schema)]
struct Done {
    ticket: String,
    #[map(rest)]
    more: BTreeMap<String, Value>,
}

#[derive(Debug, PartialEq, ToValue, FromValue, Schema)]
struct Tail {
    #[map(rest)]
    more: BTreeMap<String, u32>,
}

#[derive(Debug, PartialEq, ToValue, FromValue, Schema)]
struct Wrapped {
    ticket: String,
    #[map(flatten)]
    tail: Tail,
}

#[derive(Debug, PartialEq, ToValue, FromValue, Schema)]
#[map(tag = "kind")]
enum Event {
    #[map(rename = "done")]
    Done(Done),
    #[map(rename = "wrapped")]
    Wrapped(Wrapped),
}

fn done() -> Event {
    Event::Done(Done {
        ticket: "t".into(),
        more: BTreeMap::from([("extra".into(), Value::from("x"))]),
    })
}

fn wrapped() -> Event {
    Event::Wrapped(Wrapped {
        ticket: "t".into(),
        tail: Tail {
            more: BTreeMap::from([("extra".into(), 3)]),
        },
    })
}

#[test]
fn a_variants_tag_is_never_given_to_a_rest_field() {
    for event in [done(), wrapped()] {
        round_trips(&event);
    }
}

#[test]
fn a_variants_schema_is_as_open_as_its_structs() {
    let schema = Event::schema().unwrap();
    let s = SchemaRef::new(&schema).unwrap();
    for event in [done(), wrapped()] {
        validate_map(s, &event.to_value().unwrap()).unwrap();
    }
}

#[test]
fn an_arms_schema_and_reader_refuse_a_key_of_another_kind() {
    let mut value = wrapped().to_value().unwrap();
    let map: &mut Map = value.try_as_mut().unwrap();
    map.set("extra", "two");

    let schema = Event::schema().unwrap();
    let refused = validate_map(SchemaRef::new(&schema).unwrap(), &value);
    assert!(refused.is_err(), "{refused:?}");
    let refused = Event::from_value(&value).unwrap_err();
    assert_eq!(refused.key(), "extra");
}

// --- wherever else a value is read beside keys that are not its own -----

/// Holds its rest field and its flattened one in the arm itself.
#[derive(Debug, PartialEq, ToValue, FromValue, Schema)]
#[map(tag = "kind")]
enum Direct {
    Open {
        id: String,
        #[map(rest)]
        more: BTreeMap<String, u32>,
    },
    Nested {
        id: String,
        #[map(flatten)]
        tail: Tail,
    },
}

fn tail() -> Tail {
    Tail {
        more: BTreeMap::from([("extra".into(), 7)]),
    }
}

#[test]
fn a_struct_variants_own_rest_field_and_flattened_one_leave_the_tag() {
    let open = Direct::Open {
        id: "i".into(),
        more: tail().more,
    };
    let nested = Direct::Nested {
        id: "i".into(),
        tail: tail(),
    };
    let schema = Direct::schema().unwrap();
    let schema = SchemaRef::new(&schema).unwrap();
    for value in [open, nested] {
        round_trips(&value);
        validate_map(schema, &value.to_value().unwrap()).unwrap();
    }
}

#[derive(Debug, PartialEq, ToValue, FromValue, Schema)]
struct Holder {
    name: String,
    #[map(flatten)]
    tail: Tail,
}

#[test]
fn a_flattened_members_rest_leaves_its_siblings_keys() {
    let holder = Holder {
        name: "n".into(),
        tail: tail(),
    };
    round_trips(&holder);
    let schema = Holder::schema().unwrap();
    validate_map(
        SchemaRef::new(&schema).unwrap(),
        &holder.to_value().unwrap(),
    )
    .unwrap();
}

#[derive(Debug, PartialEq, ToValue, FromValue)]
struct Two {
    #[map(flatten)]
    open: BTreeMap<String, Value>,
    #[map(flatten)]
    common: Common,
}

#[test]
fn a_flattened_map_leaves_the_other_members_keys() {
    round_trips(&Two {
        open: BTreeMap::from([("extra".into(), Value::from(true))]),
        common: Common { id: 7 },
    });
}

#[derive(Debug, PartialEq, ToValue, FromValue)]
struct Strict {
    #[map(rename = "id")]
    ident: String,
}

#[derive(Debug, PartialEq, ToValue, FromValue)]
#[map(deny_unknown_fields)]
struct Stricter {
    id: String,
}

#[derive(Debug, PartialEq, ToValue, FromValue)]
struct Newtype(Done);

/// Every payload that takes keys it did not name, or hands the map on.
#[derive(Debug, PartialEq, ToValue, FromValue)]
#[map(tag = "kind")]
enum Payload {
    Sorted(BTreeMap<String, u32>),
    Ordered(Map),
    Any(Value),
    Boxed(Box<Done>),
    Wrapper(Newtype),
    Stricter(Stricter),
    Strict(Strict),
}

fn inner() -> Done {
    Done {
        ticket: "t".into(),
        more: BTreeMap::from([("extra".into(), Value::from(true))]),
    }
}

#[test]
fn no_payload_is_given_the_tag() {
    let mut ordered = Map::new();
    ordered.set("extra", 1i64);
    let mut any = Map::new();
    any.set("extra", 1i64);
    for payload in [
        Payload::Sorted(tail().more),
        Payload::Ordered(ordered),
        Payload::Any(any.into()),
        Payload::Boxed(Box::new(inner())),
        Payload::Wrapper(Newtype(inner())),
        Payload::Stricter(Stricter { id: "i".into() }),
        Payload::Strict(Strict { ident: "i".into() }),
    ] {
        round_trips(&payload);
    }

    let mut value = Payload::Stricter(Stricter { id: "i".into() })
        .to_value()
        .unwrap();
    let map: &mut Map = value.try_as_mut().unwrap();
    map.set("unknown", 1i64);
    assert_eq!(Payload::from_value(&value).unwrap_err().key(), "unknown");
}

#[derive(Debug, PartialEq, ToValue, FromValue)]
#[map(tag = "shell")]
enum Shell {
    Wrapping(Event),
}

#[test]
fn a_tagged_enum_inside_another_is_given_neither_tag() {
    round_trips(&Shell::Wrapping(done()));
}

#[derive(Debug, PartialEq, ToValue, FromValue)]
struct Beside {
    at: u32,
    #[map(flatten)]
    event: Event,
}

#[derive(Debug, PartialEq, ToValue, FromValue)]
#[map(tag = "kind")]
enum Plain {
    A { x: u32 },
    B(Common),
}

// The rest field asks each flattened member for its kind, so this enum
// describes itself.
impl Schema for Plain {
    fn kind(alloc: Alloc) -> KindBuilder {
        KindBuilder::variant_in(alloc, "kind", Vec::new())
    }
}

#[derive(Debug, PartialEq, ToValue, FromValue)]
struct Envelope {
    #[map(flatten)]
    event: Plain,
    #[map(rest)]
    more: BTreeMap<String, u32>,
}

#[test]
fn a_flattened_enum_and_the_keys_beside_it_stay_apart() {
    round_trips(&Beside {
        at: 1,
        event: done(),
    });
    for event in [Plain::A { x: 1 }, Plain::B(Common { id: 2 })] {
        round_trips(&Envelope {
            event,
            more: tail().more,
        });
    }
}

#[derive(Debug, PartialEq, ToValue, FromValue, Schema)]
#[map(untagged)]
enum Loose {
    Name(String),
    Record {
        id: String,
        #[map(flatten)]
        tail: Tail,
    },
}

#[derive(Debug, PartialEq, ToValue, FromValue, Schema)]
#[map(untagged)]
enum Held {
    Name(String),
    Done(Done),
}

#[test]
fn an_untagged_enums_record_keeps_its_members_keys_apart() {
    let record = Loose::Record {
        id: "i".into(),
        tail: tail(),
    };
    round_trips(&record);
    let schema = Loose::schema().unwrap();
    let field = FieldRef::new("loose", &schema).unwrap();
    validate_value(field, &record.to_value().unwrap()).unwrap();
    round_trips(&Held::Done(inner()));
}

// --- what else reads an arm's schema ------------------------------------

#[derive(ToValue, FromValue, Schema)]
struct Login {
    password: Secret<String>,
    #[map(rest)]
    more: BTreeMap<String, String>,
}

#[derive(ToValue, FromValue, Schema)]
#[map(tag = "kind")]
enum Account {
    Login(Login),
}

#[derive(ToValue, FromValue, Schema)]
struct Accounts {
    list: Vec<Account>,
}

fn accounts(entries: &[(&str, &str)]) -> Value {
    let account = |&(host, password): &(&str, &str)| {
        Account::Login(Login {
            password: Secret::new(password.to_string()),
            more: BTreeMap::from([("host".to_string(), host.to_string())]),
        })
    };
    Accounts {
        list: entries.iter().map(account).collect(),
    }
    .to_value()
    .unwrap()
}

#[test]
fn an_open_arms_other_keys_are_shown_and_name_their_element() {
    let schema = Accounts::schema().unwrap();
    let s = SchemaRef::new(&schema).unwrap();
    let stored = accounts(&[("a", "1"), ("b", "2")]);
    assert_eq!(
        redact(s, &stored, "*").unwrap(),
        accounts(&[("a", "*"), ("b", "*")])
    );
    // Told apart by an open key alone, each secret follows its element.
    let reordered = accounts(&[("b", "*"), ("a", "*")]);
    assert_eq!(
        unredact(s, &reordered, &stored, "*").unwrap(),
        accounts(&[("b", "2"), ("a", "1")])
    );
}

#[test]
fn an_open_arms_other_keys_differ_as_described_values() {
    let schema = Event::schema().unwrap();
    let s = SchemaRef::new(&schema).unwrap();
    let before = wrapped().to_value().unwrap();
    let mut after = before.clone();
    let map: &mut Map = after.try_as_mut().unwrap();
    map.set("extra", 4);
    let found = differences(s, &after, Some(&before), "*").unwrap();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].path, ["extra"]);
    assert_eq!(found[0].value, Some(Value::from(4)));
    assert_eq!(found[0].baseline, Some(Value::from(3)));
}
