// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `RemoteSettings`: the one schema a host reads before running the
//! source file, whatever features this build has, and where it marks a
//! setting that gives something up.

use guatiao::schema::read::SchemaRef;
use guatiao::schema::validate::validate_map;
use guatiao::schema::{
    PATTERNS_ENFORCED, Schema, UnredactError, destinations_changed, differences, inline_refs,
    unredact,
};
use guatiao::value::convert::{FromValue, TryAsRef};
use guatiao::{List, Map, Status, Value};
use guatiao_source_remote::{RemoteSettings, RemoteSource};

fn schema() -> Value {
    inline_refs(&RemoteSettings::schema().unwrap()).unwrap()
}

fn config(entries: &[(&str, Value)]) -> Map {
    let mut map = Map::new();
    for (key, value) in entries {
        map.set(key, value.clone());
    }
    map
}

fn texts(items: &[&str]) -> Value {
    let mut list = List::new();
    for item in items {
        list.push(*item);
    }
    list.into()
}

fn fits(schema: &Value, config: &Map) -> bool {
    validate_map(
        SchemaRef::new(schema).unwrap(),
        &Value::from(config.clone()),
    )
    .is_ok()
}

fn differing(config: &Map) -> Vec<String> {
    differences(
        SchemaRef::new(&schema()).unwrap(),
        &Value::from(config.clone()),
        None,
        "[secret]",
    )
    .unwrap()
    .into_iter()
    .map(|d| d.key())
    .collect()
}

#[test]
fn a_configuration_giving_the_defaults_differs_nowhere() {
    assert!(differing(&Map::new()).is_empty());
    // Defaults, restated, are no difference.
    let same = config(&[
        ("timeout_ms", 30_000.into()),
        ("max_frame", (64u64 << 20).into()),
        ("max_calls", 64.into()),
        ("plain_beyond_loopback", false.into()),
    ]);
    assert!(differing(&same).is_empty(), "{:?}", differing(&same));
}

#[test]
fn each_setting_given_at_other_than_its_default_is_listed() {
    for (key, value) in [
        ("plain_beyond_loopback", Value::from(true)),
        ("security", "none".into()),
        ("roots", "platform".into()),
        ("timeout_ms", 0.into()),
        ("max_frame", ((64u64 << 20) + 1).into()),
        ("max_calls", 65.into()),
        ("dirs", texts(&["peers"])),
        ("manifests", texts(&["peer.guatiao"])),
    ] {
        assert_eq!(differing(&config(&[(key, value)])), [key]);
    }
}

#[test]
fn the_secrets_are_sensitive_and_pins_have_a_shape() {
    let schema = schema();
    let schema = SchemaRef::new(&schema).unwrap();
    for key in ["key", "token"] {
        assert!(schema.find(key).unwrap().is_sensitive(), "{key}");
    }
    for key in ["key_file", "token_file", "pins", "connect"] {
        assert!(!schema.find(key).unwrap().is_sensitive(), "{key}");
    }
    let fit = |pins: &[&str]| fits(schema.as_value(), &config(&[("pins", texts(pins))]));
    assert!(fit(&[
        "sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
    ]));
    assert!(fit(&["AA:BB:CC"]));
    assert_eq!(fit(&["not a fingerprint"]), !PATTERNS_ENFORCED);
}

#[test]
fn a_key_the_source_does_not_read_is_refused_and_a_known_one_fits() {
    let schema = schema();
    let peer = config(&[
        ("connect", "tcp://127.0.0.1:1".into()),
        ("security", "none".into()),
        ("key", "k".into()),
        ("timeout_ms", 10.into()),
    ]);
    assert!(fits(&schema, &peer));
    let loud = config(&[
        ("connect", "tcp://127.0.0.1:1".into()),
        ("loud", true.into()),
    ]);
    assert!(!fits(&schema, &loud));
    let wrong = config(&[("security", "sometimes".into())]);
    assert!(!fits(&schema, &wrong));
    assert!(RemoteSettings::from_value(&Value::from(wrong)).is_err());
}

#[test]
fn the_exclusive_groups_stay_the_sources_to_refuse() {
    let refused = RemoteSource::from_settings(RemoteSettings::default()).unwrap_err();
    assert_eq!(refused.status, Status::GUATIAO_ERR_BAD_VALUE);
    assert!(refused.message().contains("neither `connect` nor `child`"));

    let mut both = RemoteSettings::default();
    both.connect = Some("tcp://127.0.0.1:1".into());
    both.dirs = Some(vec!["peers".into()]);
    let refused = RemoteSource::from_settings(both).unwrap_err();
    assert!(refused.message().contains("one or the other"));

    let mut child = RemoteSettings::default();
    child.child = Some(vec!["server".into()]);
    child.security = Some(guatiao_source_remote::config::Security::MutualTls);
    let refused = RemoteSource::from_settings(child).unwrap_err();
    assert!(refused.message().contains("leave `security` out"));
}

#[test]
fn settings_survive_the_trip_through_a_value() {
    let mut settings = RemoteSettings::default();
    settings.connect = Some("tcp://127.0.0.1:9".into());
    settings.security = Some(guatiao_source_remote::config::Security::None);
    settings.max_calls = Some(8);
    let value = guatiao::value::convert::ToValue::to_value(&settings).unwrap();
    let map: &Map = TryAsRef::try_as_ref(&value).unwrap();
    assert_eq!(map.len(), 3);
    assert_eq!(RemoteSettings::from_value(&value).unwrap(), settings);
}

/// The settings come back from a form with the key and the token left as
/// placeholders and one other setting changed.
#[test]
fn a_key_and_a_token_follow_no_setting_that_says_who_receives_them() {
    let schema = schema();
    let schema = SchemaRef::new(&schema).unwrap();
    let stored = Value::from(config(&[
        ("connect", "wss://lab.example:7000/up".into()),
        ("key", "a pre-shared key".into()),
        ("token", "a token".into()),
        ("timeout_ms", 1000u64.into()),
    ]));
    let sent = |key: &str, value: Value| {
        let mut form = TryAsRef::<Map>::try_as_ref(&stored).unwrap().clone();
        form.set("key", "***");
        form.set("token", "***");
        form.set(key, value);
        Value::from(form)
    };

    let mut policy = Map::new();
    policy.set("profile", "legacy");
    let deciding: [(&str, Value); 11] = [
        ("connect", "wss://other.example:7000/up".into()),
        ("child", texts(&["server"])),
        ("security", "none".into()),
        ("state_dir", "elsewhere".into()),
        ("pins", texts(&["sha256:00"])),
        ("roots", "platform".into()),
        ("policy", policy.into()),
        ("rdma_device", "rxe0".into()),
        ("plain_beyond_loopback", true.into()),
        ("dirs", texts(&["peers"])),
        ("manifests", texts(&["peer.guatiao"])),
    ];
    for (key, value) in deciding {
        let Err(UnredactError::Refused(refused)) =
            unredact(schema, &sent(key, value), &stored, "***")
        else {
            panic!("`{key}` changed, and the secrets followed it");
        };
        let refused: Vec<_> = refused
            .iter()
            .map(|b| (b.key.as_str(), b.by.as_deref()))
            .collect();
        assert_eq!(refused, [("key", Some(key)), ("token", Some(key))]);
    }

    let same = unredact(schema, &sent("timeout_ms", 5u64.into()), &stored, "***").unwrap();
    let same = TryAsRef::<Map>::try_as_ref(&same).unwrap();
    assert_eq!(same.get("token"), Some(&"a token".into()));

    // A file's name is no secret, but what the file holds is sent.
    let stored = Value::from(config(&[
        ("connect", "tls://lab.example:7000".into()),
        ("token_file", "lab.token".into()),
    ]));
    let moved = Value::from(config(&[
        ("connect", "tls://other.example:7000".into()),
        ("token_file", "lab.token".into()),
    ]));
    let bound = destinations_changed(schema, &moved, &stored, "***").unwrap();
    assert_eq!(bound.len(), 1);
    assert_eq!(bound[0].key, "token_file");
    assert_eq!(bound[0].by.as_deref(), Some("connect"));
}
