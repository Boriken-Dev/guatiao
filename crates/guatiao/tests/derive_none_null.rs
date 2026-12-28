// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `#[map(none = null)]` on an `Option<T>`: the member is always there,
//! `None` as null. Its schema is required and nullable, and its reader
//! agrees: a null is `None` and an absent member is refused. Beside
//! `default` the member is written the same and may be missing: the schema
//! does not require it, and an absent one reads as `None`.

#![cfg(feature = "derive")]

extern crate alloc;

use alloc::vec::Vec;
use core::fmt;
use core::net::Ipv4Addr;

use guatiao::schema::read::{FieldRef, SchemaRef};
use guatiao::schema::validate::validate_map;
use guatiao::value::wire::{WireError, decode_as, to_bytes, to_bytes_of};
use guatiao::{
    Alloc, FromValue, FromWalk, Map, MapError, Number, Schema, Text, ToValue, Value, ValueError,
    Walk,
};

#[derive(ToValue, FromValue, Schema, Debug, PartialEq, Clone, Default)]
struct Record {
    #[map(none = null)]
    count: Option<u8>,
    #[map(none = null, rename = "at-port")]
    port: Option<u16>,
    #[map(none = null, as_text)]
    host: Option<Ipv4Addr>,
    #[map(none = null, as_text)]
    peers: Option<Vec<Ipv4Addr>>,
    /// Left out when `None`, as any other `Option`.
    note: Option<String>,
}

const KEYS: [&str; 4] = ["count", "at-port", "host", "peers"];

fn map(entries: &[(&str, Value)]) -> Value {
    let mut map = Map::new();
    for (key, value) in entries {
        map.set(key, value.clone());
    }
    map.into()
}

fn number(text: &str) -> Value {
    Number::new(text).expect("a number").into()
}

fn text(text: &str) -> Value {
    Text::new(text).into()
}

/// The walk writes the tree's bytes, and the value reads back from them and
/// from the tree.
fn round_trips<T>(value: &T)
where
    T: ToValue + FromValue + Walk + FromWalk + PartialEq + fmt::Debug,
{
    let tree = value.to_value().expect("the tree is built");
    let bytes = to_bytes(&tree).expect("the tree encodes");
    assert_eq!(to_bytes_of(value).unwrap(), bytes, "walked: {value:?}");
    assert_eq!(&decode_as::<T>(&bytes).unwrap(), value, "read from bytes");
    assert_eq!(&T::from_value(&tree).unwrap(), value, "read from a tree");
    assert_eq!(&T::from_walk(&tree).unwrap(), value, "walked from a tree");
}

/// The tree, a walk and the bytes all refuse `value` with `error`.
fn refused<T: FromValue + FromWalk + fmt::Debug>(value: &Value, error: &MapError) {
    assert_eq!(&T::from_value(value).unwrap_err(), error, "from a tree");
    assert_eq!(&T::from_walk(value).unwrap_err(), error, "through a walk");
    assert_eq!(
        decode_as::<T>(&to_bytes(value).unwrap()).unwrap_err(),
        WireError::Refused {
            error: error.clone()
        },
        "from bytes"
    );
}

fn full() -> Record {
    Record {
        count: Some(3),
        port: Some(80),
        host: Some(Ipv4Addr::LOCALHOST),
        peers: Some(vec![Ipv4Addr::LOCALHOST, Ipv4Addr::BROADCAST]),
        note: Some("n".into()),
    }
}

#[test]
fn none_is_written_as_a_null_member() {
    let written = Record::default().to_value().unwrap();
    let written = <&Map>::try_from(&written).unwrap();
    let keys: Vec<&str> = written.keys().collect();
    assert_eq!(keys, KEYS, "`note` alone is left out");
    for key in KEYS {
        assert!(written.get(key) == Some(&Value::null()), "{key}");
    }
}

#[test]
fn some_and_none_round_trip() {
    round_trips(&Record::default());
    round_trips(&full());
    let written = full().to_value().unwrap();
    let written = <&Map>::try_from(&written).unwrap();
    assert!(written.get("count") == Some(&number("3")));
    assert!(written.get("at-port") == Some(&number("80")));
    assert!(written.get("host") == Some(&text("127.0.0.1")));
}

#[test]
fn an_absent_member_is_refused() {
    let written = Record::default().to_value().unwrap();
    for key in KEYS {
        let mut without = <&Map>::try_from(&written).unwrap().clone();
        without.remove(key);
        refused::<Record>(&without.into(), &MapError::missing(key));
    }
}

#[test]
fn a_value_of_another_kind_is_refused_under_the_key() {
    let mut wrong = <&Map>::try_from(&full().to_value().unwrap())
        .unwrap()
        .clone();
    wrong.set("count", text("three"));
    let error = u8::from_value(&text("three")).unwrap_err();
    refused::<Record>(&wrong.into(), &MapError::under(error, "count"));
}

fn field<'a>(schema: &'a Value, key: &str) -> FieldRef<'a> {
    SchemaRef::new(schema)
        .unwrap()
        .find(key)
        .unwrap_or_else(|| panic!("no field {key}"))
}

#[test]
fn the_schema_is_required_and_nullable() {
    let schema = Record::schema().unwrap();
    for key in KEYS {
        assert!(field(&schema, key).is_required(), "{key}");
        assert!(field(&schema, key).is_nullable(), "{key}");
    }
    assert!(!field(&schema, "note").is_required());
}

/// What the schema accepts is what the reader accepts.
#[test]
fn the_schema_and_the_reader_agree() {
    let schema = Record::schema().unwrap();
    let schema = SchemaRef::new(&schema).unwrap();
    for record in [Record::default(), full()] {
        let written = record.to_value().unwrap();
        validate_map(schema, &written).unwrap_or_else(|e| panic!("{record:?}: {e:?}"));
    }
    let written = Record::default().to_value().unwrap();
    for key in KEYS {
        let mut without = <&Map>::try_from(&written).unwrap().clone();
        without.remove(key);
        let without = Value::from(without);
        assert!(validate_map(schema, &without).is_err(), "{key}");
        assert!(Record::from_value(&without).is_err(), "{key}");
    }
}

// --- nested, in an enum's arm, generic, under a struct's default -------------

#[derive(ToValue, FromValue, Schema, Debug, PartialEq, Clone)]
struct Outer {
    #[map(none = null)]
    inner: Option<Record>,
}

#[test]
fn a_nested_record_is_written_and_read_the_same_way() {
    round_trips(&Outer { inner: None });
    round_trips(&Outer {
        inner: Some(full()),
    });
    round_trips(&Outer {
        inner: Some(Record::default()),
    });
    refused::<Outer>(&map(&[]), &MapError::missing("inner"));
    refused::<Outer>(
        &map(&[("inner", map(&[]))]),
        &MapError::under(MapError::missing("count"), "inner"),
    );
}

#[derive(ToValue, FromValue, Schema, Debug, PartialEq, Clone)]
#[map(tag = "kind")]
enum Link {
    Quick {
        #[map(none = null)]
        retries: Option<u8>,
    },
    Slow,
}

#[test]
fn a_tagged_arm_carries_the_same_member() {
    round_trips(&Link::Quick { retries: None });
    round_trips(&Link::Quick { retries: Some(2) });
    let written = Link::Quick { retries: None }.to_value().unwrap();
    assert!(<&Map>::try_from(&written).unwrap().get("retries") == Some(&Value::null()));
    refused::<Link>(
        &map(&[("kind", text("Quick"))]),
        &MapError::missing("retries"),
    );

    let kind = Link::kind(Alloc::rust()).finish().unwrap();
    let link = FieldRef::new("link", &kind).unwrap();
    let arm = link.kind().arms().next().expect("an arm");
    let retries = arm.fields().find(|f| f.key() == "retries").unwrap();
    assert!(retries.is_required());
    assert!(retries.is_nullable());
}

#[derive(ToValue, FromValue, Schema, Debug, PartialEq, Clone)]
struct Holder<T> {
    #[map(none = null)]
    held: Option<T>,
}

/// A type with the tree impls alone, so the streaming impls go through its
/// tree.
#[derive(Debug, PartialEq, Clone)]
struct Flag(bool);

impl ToValue for Flag {
    fn to_value_in(&self, alloc: Alloc) -> Result<Value, ValueError> {
        self.0.to_value_in(alloc)
    }
}

impl FromValue for Flag {
    fn from_value(value: &Value) -> Result<Flag, MapError> {
        bool::from_value(value).map(Flag)
    }
}

impl Schema for Flag {
    fn kind(alloc: Alloc) -> guatiao::schema::KindBuilder {
        bool::kind(alloc)
    }
}

#[derive(ToValue, FromValue, Schema, Debug, PartialEq, Clone)]
struct Flagged {
    #[map(none = null)]
    flag: Option<Flag>,
}

#[test]
fn a_generic_and_a_tree_only_member_round_trip() {
    round_trips(&Holder::<u16> { held: None });
    round_trips(&Holder { held: Some(7u16) });
    refused::<Holder<u16>>(&map(&[]), &MapError::missing("held"));
    round_trips(&Flagged { flag: None });
    round_trips(&Flagged {
        flag: Some(Flag(true)),
    });
    refused::<Flagged>(&map(&[]), &MapError::missing("flag"));
}

#[derive(ToValue, FromValue, Schema, Debug, PartialEq, Clone, Default)]
#[map(default)]
struct Defaulted {
    #[map(none = null)]
    first: Option<u8>,
    second: u8,
}

#[test]
fn a_structs_default_does_not_stand_in_for_it() {
    assert_eq!(
        Defaulted::from_value(&map(&[("first", Value::null())])).unwrap(),
        Defaulted::default()
    );
    refused::<Defaulted>(&map(&[]), &MapError::missing("first"));
    assert!(field(&Defaulted::schema().unwrap(), "first").is_required());
}

// --- beside `default`: always written, and may be missing --------------------

#[derive(ToValue, FromValue, Schema, Debug, PartialEq, Clone, Default)]
#[map(rename_all = "kebab-case")]
struct Lenient {
    #[map(none = null, default)]
    read_timeout: Option<u32>,
    #[map(default, none = null, rename = "at-port")]
    port: Option<u16>,
    #[map(none = null, default, as_text)]
    host: Option<Ipv4Addr>,
    #[map(as_text, none = null, default)]
    peers: Option<Vec<Ipv4Addr>>,
}

const LENIENT_KEYS: [&str; 4] = ["read-timeout", "at-port", "host", "peers"];

fn lenient() -> Lenient {
    Lenient {
        read_timeout: Some(3),
        port: Some(80),
        host: Some(Ipv4Addr::LOCALHOST),
        peers: Some(vec![Ipv4Addr::BROADCAST]),
    }
}

/// The tree, a walk and the bytes all read `value` as `expected`.
fn reads<T>(value: &Value, expected: &T)
where
    T: FromValue + FromWalk + PartialEq + fmt::Debug,
{
    assert_eq!(&T::from_value(value).unwrap(), expected, "from a tree");
    assert_eq!(&T::from_walk(value).unwrap(), expected, "through a walk");
    let bytes = to_bytes(value).expect("the tree encodes");
    assert_eq!(&decode_as::<T>(&bytes).unwrap(), expected, "from bytes");
}

#[test]
fn a_null_a_missing_member_and_a_value_read_beside_a_default() {
    let full = lenient().to_value().unwrap();
    reads(&full, &lenient());
    for key in LENIENT_KEYS {
        let mut expected = lenient();
        match key {
            "read-timeout" => expected.read_timeout = None,
            "at-port" => expected.port = None,
            "host" => expected.host = None,
            _ => expected.peers = None,
        }
        let mut changed = <&Map>::try_from(&full).unwrap().clone();
        changed.set(key, Value::null());
        reads(&Value::from(changed.clone()), &expected);
        changed.remove(key);
        reads(&Value::from(changed), &expected);
    }
    reads(&map(&[]), &Lenient::default());
}

#[test]
fn none_is_written_as_a_null_member_beside_a_default() {
    round_trips(&Lenient::default());
    round_trips(&lenient());
    let written = Lenient::default().to_value().unwrap();
    let written = <&Map>::try_from(&written).unwrap();
    let keys: Vec<&str> = written.keys().collect();
    assert_eq!(keys, LENIENT_KEYS);
    for key in LENIENT_KEYS {
        assert!(written.get(key) == Some(&Value::null()), "{key}");
    }
}

#[test]
fn a_value_of_another_kind_is_still_refused_beside_a_default() {
    let error = u32::from_value(&text("three")).unwrap_err();
    refused::<Lenient>(
        &map(&[("read-timeout", text("three"))]),
        &MapError::under(error, "read-timeout"),
    );
}

#[test]
fn the_schema_beside_a_default_takes_null_and_does_not_require() {
    let schema = Lenient::schema().unwrap();
    for key in LENIENT_KEYS {
        assert!(!field(&schema, key).is_required(), "{key}");
        assert!(field(&schema, key).is_nullable(), "{key}");
        assert!(
            field(&schema, key).default() == Some(&Value::null()),
            "{key}"
        );
    }
    let schema = SchemaRef::new(&schema).unwrap();
    validate_map(schema, &lenient().to_value().unwrap()).expect("values");
    validate_map(schema, &Lenient::default().to_value().unwrap()).expect("nulls");
    validate_map(schema, &map(&[])).expect("nothing at all");
}

/// A struct's `default` supplies no value for a field with its own.
#[derive(ToValue, FromValue, Schema, Debug, PartialEq, Clone)]
#[map(default)]
struct Preset {
    #[map(none = null, default)]
    first: Option<u8>,
    second: u8,
}

impl Default for Preset {
    fn default() -> Preset {
        Preset {
            first: Some(5),
            second: 7,
        }
    }
}

#[test]
fn a_fields_own_default_wins_over_the_structs() {
    reads(
        &map(&[]),
        &Preset {
            first: None,
            second: 7,
        },
    );
    let schema = Preset::schema().unwrap();
    assert!(field(&schema, "first").default() == Some(&Value::null()));
    assert!(field(&schema, "second").default() == Some(&number("7")));
}

#[derive(ToValue, FromValue, Schema, Debug, PartialEq, Clone)]
#[map(tag = "kind")]
enum Retry {
    Quick {
        #[map(none = null, default)]
        retries: Option<u8>,
        #[map(none = null, default, as_text)]
        via: Option<Ipv4Addr>,
    },
    Slow,
}

#[test]
fn a_tagged_arm_takes_a_default_too() {
    let nothing = Retry::Quick {
        retries: None,
        via: None,
    };
    round_trips(&nothing);
    round_trips(&Retry::Quick {
        retries: Some(2),
        via: Some(Ipv4Addr::LOCALHOST),
    });
    let written = nothing.to_value().unwrap();
    let written = <&Map>::try_from(&written).unwrap();
    assert!(written.get("retries") == Some(&Value::null()));
    assert!(written.get("via") == Some(&Value::null()));
    reads(&map(&[("kind", text("Quick"))]), &nothing);
    reads(
        &map(&[
            ("kind", text("Quick")),
            ("retries", Value::null()),
            ("via", Value::null()),
        ]),
        &nothing,
    );

    let kind = Retry::kind(Alloc::rust()).finish().unwrap();
    let retry = FieldRef::new("retry", &kind).unwrap();
    let arm = retry.kind().arms().next().expect("an arm");
    for key in ["retries", "via"] {
        let member = arm.fields().find(|f| f.key() == key).unwrap();
        assert!(!member.is_required(), "{key}");
        assert!(member.is_nullable(), "{key}");
    }
}

#[derive(ToValue, FromValue, Schema, Debug, PartialEq, Clone)]
struct Kept<T> {
    #[map(none = null, default)]
    held: Option<T>,
}

#[derive(ToValue, FromValue, Schema, Debug, PartialEq, Clone)]
struct KeptFlag {
    #[map(none = null, default)]
    flag: Option<Flag>,
}

#[test]
fn a_generic_and_a_tree_only_member_take_a_default() {
    round_trips(&Kept::<u16> { held: None });
    round_trips(&Kept { held: Some(7u16) });
    reads(&map(&[]), &Kept::<u16> { held: None });
    round_trips(&KeptFlag { flag: None });
    round_trips(&KeptFlag {
        flag: Some(Flag(true)),
    });
    reads(&map(&[]), &KeptFlag { flag: None });
    reads(&map(&[("flag", Value::null())]), &KeptFlag { flag: None });
}
