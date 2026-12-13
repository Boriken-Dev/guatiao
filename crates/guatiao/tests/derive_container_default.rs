// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `#[map(default)]` on a struct: a field that names no default of its own
//! is read from the struct's `Default` when its key is absent, and the
//! schema's `default` for it is that same value.

#![cfg(feature = "derive")]
extern crate alloc;

use guatiao::schema::read::SchemaRef;
use guatiao::schema::validate::validate_map;
use guatiao::value::alloc::Alloc;
use guatiao::value::wire::{decode_as, to_bytes};
use guatiao::{FromValue, Map, Schema, ToValue, Value};

#[derive(Debug, PartialEq, Schema, ToValue, FromValue)]
#[map(default)]
struct Limits {
    name: String,
    channels: u32,
    tags: Vec<String>,
    /// A field's own default wins over the struct's.
    #[map(default = 99)]
    retries: u32,
    /// An `Option` stays absent when `None`, whatever the struct's is.
    note: Option<String>,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            name: "unnamed".into(),
            channels: 8,
            tags: vec!["base".into()],
            retries: 3,
            note: Some("never read".into()),
        }
    }
}

fn as_u32(value: &Value) -> u32 {
    value.try_into().unwrap()
}

#[test]
fn an_absent_field_reads_as_the_structs_default() {
    let empty = Value::from(Map::new());
    assert_eq!(
        Limits::from_value(&empty).unwrap(),
        Limits {
            name: "unnamed".into(),
            channels: 8,
            tags: vec!["base".into()],
            retries: 99,
            note: None,
        }
    );
    // Through the streaming reader too.
    assert_eq!(
        decode_as::<Limits>(&to_bytes(&empty).unwrap()).unwrap(),
        Limits::from_value(&empty).unwrap()
    );

    let mut some = Map::new();
    some.set("channels", 2u32);
    let read = Limits::from_value(&Value::from(some)).unwrap();
    assert_eq!((read.channels, read.name.as_str()), (2, "unnamed"));
}

#[test]
fn the_schema_default_of_each_field_is_the_structs_default() {
    let alloc = Alloc::rust();
    let declared = Limits::schema_in(alloc).unwrap();
    let s = SchemaRef::new(&declared).unwrap();
    for key in ["name", "channels", "tags", "retries"] {
        assert!(!s.find(key).unwrap().is_required(), "{key}");
    }
    assert_eq!(as_u32(s.find("channels").unwrap().default().unwrap()), 8);
    assert_eq!(as_u32(s.find("retries").unwrap().default().unwrap()), 99);
    let name: &str = s
        .find("name")
        .unwrap()
        .default()
        .unwrap()
        .try_into()
        .unwrap();
    assert_eq!(name, "unnamed");
    let tags: &guatiao::List = s
        .find("tags")
        .unwrap()
        .default()
        .unwrap()
        .try_into()
        .unwrap();
    assert_eq!(tags.iter().count(), 1);
    assert!(s.find("note").unwrap().default().is_none());

    // The empty document validates, and what the type writes does too.
    let empty = Value::from(Map::new());
    assert_eq!(validate_map(s, &empty), Ok(()));
    let written = Limits::default().to_value_in(alloc).unwrap();
    assert_eq!(validate_map(s, &written), Ok(()));
}

#[test]
fn a_struct_that_is_not_defaulted_still_requires_its_fields() {
    #[derive(Debug, Schema, ToValue, FromValue)]
    struct Plain {
        a: u32,
    }
    assert!(Plain::from_value(&Value::from(Map::new())).is_err());
}
