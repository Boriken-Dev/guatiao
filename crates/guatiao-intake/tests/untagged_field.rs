// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! What intake does with an enum told apart by kind (`#[map(untagged)]`):
//! the field is a union. A scalar arm is its text under the field's key; a
//! map arm is its members below the key and reads back as the same value.

#![cfg(feature = "derive")]
extern crate alloc;

use alloc::collections::BTreeMap;

use guatiao::schema::read::{Kind, SchemaRef};
use guatiao::{FromValue, Schema, ToValue};
use guatiao_intake::{Form, Screen, check, flatten, keys, resolve, unflatten, validate_texts};

#[derive(ToValue, FromValue, Schema, Debug, PartialEq)]
#[map(untagged, rename_all = "lowercase")]
enum Tls {
    Identity,
    Off,
    Files { certificate: String, key: String },
}

#[derive(ToValue, FromValue, Schema, Form, Debug, PartialEq)]
struct Server {
    host: String,
    tls: Tls,
}

#[test]
fn the_field_is_a_union_and_a_form_naming_it_fits() {
    let schema = Server::schema().unwrap();
    let s = SchemaRef::new(&schema).unwrap();
    assert!(matches!(s.find("tls").unwrap().kind(), Kind::Union(_)));
    let form = Server::form(guatiao::Alloc::rust()).unwrap();
    check(s, guatiao_intake::FormRef::new(&form).unwrap()).expect("the form fits");
}

#[test]
fn a_string_arm_is_its_text_and_reads_back() {
    let schema = Server::schema().unwrap();
    let s = SchemaRef::new(&schema).unwrap();
    let field = s.find("tls").unwrap();
    let mut store = BTreeMap::new();
    let value = Tls::Identity.to_value().unwrap();
    assert!(flatten(field, &value, &mut store));
    assert_eq!(store.get("tls").map(String::as_str), Some("identity"));
    let back = unflatten(guatiao::Alloc::rust(), field, &store).unwrap();
    assert_eq!(Tls::from_value(&back).unwrap(), Tls::Identity);
}

#[test]
fn a_map_arm_is_its_members_and_reads_back() {
    let schema = Server::schema().unwrap();
    let s = SchemaRef::new(&schema).unwrap();
    let field = s.find("tls").unwrap();
    let mut store = BTreeMap::from([("tls".to_string(), "off".to_string())]);
    let files = Tls::Files {
        certificate: "c.pem".into(),
        key: "k.pem".into(),
    };
    assert!(flatten(field, &files.to_value().unwrap(), &mut store));
    assert_eq!(
        store,
        BTreeMap::from([
            ("tls.certificate".to_string(), "c.pem".to_string()),
            ("tls.key".to_string(), "k.pem".to_string()),
        ]),
        "what the field held before is cleared, and the arm's members are written"
    );
    let back = unflatten(guatiao::Alloc::rust(), field, &store).unwrap();
    assert_eq!(Tls::from_value(&back).unwrap(), files);
}

#[test]
fn a_path_into_the_union_reaches_its_object_arms_member() {
    let schema = Server::schema().unwrap();
    let s = SchemaRef::new(&schema).unwrap();
    assert_eq!(
        resolve(s, "tls.certificate").map(|f| f.key()),
        Some("certificate")
    );
    assert!(resolve(s, "tls.nope").is_none());
    assert!(resolve(s, "tls[0]").is_none(), "no array alternative");
    let field = s.find("tls").unwrap();
    assert_eq!(keys(field), ["tls", "tls.certificate", "tls.key"]);
}

#[test]
fn the_store_a_map_arm_wrote_is_accepted_and_a_stray_member_is_not() {
    let schema = Server::schema().unwrap();
    let s = SchemaRef::new(&schema).unwrap();
    let store = |pairs: &[(&str, &str)]| -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    };
    let ok = store(&[("host", "h"), ("tls.certificate", "c"), ("tls.key", "k")]);
    assert_eq!(validate_texts(s, &ok), Ok(()));
    let stray = store(&[("host", "h"), ("tls.nope", "x")]);
    assert!(validate_texts(s, &stray).is_err());
    let missing = store(&[("tls", "identity")]);
    assert!(validate_texts(s, &missing).is_err(), "host is required");
}
