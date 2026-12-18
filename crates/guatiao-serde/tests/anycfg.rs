// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The formats registered into a caller's `anycfg::Formats`: chosen by the
//! caller's own rules, refusing without quoting, writing what they read.

#![cfg(feature = "anycfg")]

use anycfg::{Formats, Options};
use guatiao::{Map, Value};
use guatiao_serde::Presentation;

/// A value a person could keep in a document, and what no refusal may repeat.
const PLANTED: &str = "pl4nted-s3cret-value";

/// The caller's rules: `.cfg` chooses by its first line, else TOML.
fn formats() -> Formats<Value> {
    let mut formats = Formats::new();
    guatiao_serde::anycfg::register(&mut formats, Presentation::new()).unwrap();
    #[cfg(feature = "toml")]
    {
        formats.register_auto(["cfg"], "toml").unwrap();
        formats.set_default("toml").unwrap();
    }
    formats
}

fn read(name: &str, text: &str) -> Result<Value, String> {
    formats()
        .from_str(text, Options::new().name(name))
        .map_err(|error| error.to_string())
}

fn name_of(value: &Value) -> &str {
    let map = <&Map>::try_from(value).expect("a map");
    map.get("name")
        .and_then(guatiao::value::convert::TryAsRef::<str>::try_as_ref)
        .expect("a name")
}

#[cfg(feature = "toml")]
#[test]
fn toml_is_read_by_extension_and_by_first_line() {
    let toml = "name = \"x\"\nport = 7\n";
    assert_eq!(name_of(&read("a.toml", toml).unwrap()), "x");
    assert_eq!(name_of(&read("a.cfg", toml).unwrap()), "x");
    assert_eq!(
        name_of(&read("a.cfg", &format!("#!toml\n{toml}")).unwrap()),
        "x"
    );
}

#[cfg(feature = "json")]
#[test]
fn json_is_read_by_extension_and_by_first_line() {
    let json = "{\"name\": \"x\", \"port\": 7}";
    assert_eq!(name_of(&read("a.json", json).unwrap()), "x");
    assert_eq!(
        name_of(&read("a.cfg", &format!("#!json\n{json}")).unwrap()),
        "x"
    );
}

#[cfg(feature = "yaml")]
#[test]
fn yaml_is_read_by_both_extensions_and_by_first_line() {
    let yaml = "name: x\nport: 7\n";
    assert_eq!(name_of(&read("a.yaml", yaml).unwrap()), "x");
    assert_eq!(name_of(&read("a.yml", yaml).unwrap()), "x");
    assert_eq!(
        name_of(&read("a.cfg", &format!("#!yaml\n{yaml}")).unwrap()),
        "x"
    );
}

#[cfg(all(feature = "toml", feature = "yaml"))]
#[test]
fn a_marker_is_the_callers_rule() {
    let mut formats = formats();
    formats.register_marker("yaml", b"%YAML").unwrap();
    let value = formats
        .from_str("%YAML 1.2\n---\nname: x\n", Options::new().name("a.cfg"))
        .unwrap();
    assert_eq!(name_of(&value), "x");
}

/// A syntax error at a known place, with `PLANTED` in the line it is on.
fn syntax_errors() -> Vec<(&'static str, String, &'static str)> {
    let mut all = Vec::new();
    #[cfg(feature = "toml")]
    all.push(("a.toml", format!("ok = 1\nkey = {PLANTED}\n"), "line 2"));
    #[cfg(feature = "json")]
    all.push((
        "a.json",
        format!("{{\n  \"key\": {PLANTED}\n}}\n"),
        "line 2",
    ));
    #[cfg(feature = "yaml")]
    all.push(("a.yaml", format!("ok: 1\nkey: [{PLANTED}\n"), "line "));
    all
}

#[test]
fn a_syntax_error_says_where_and_quotes_nothing() {
    for (name, text, place) in syntax_errors() {
        let refusal = read(name, &text).unwrap_err();
        assert!(!refusal.contains(PLANTED), "{name}: {refusal}");
        assert!(refusal.contains(place), "{name}: {refusal}");
        assert_eq!(refusal.matches("line ").count(), 1, "{name}: {refusal}");
    }
}

#[cfg(feature = "toml")]
#[test]
fn a_position_counts_the_removed_first_line_and_a_column_is_given() {
    let refusal = read("a.cfg", "#!toml\nkey = 'a'\nkey2 5\n").unwrap_err();
    assert!(refusal.contains("line 3"), "{refusal}");
    assert!(refusal.contains("column"), "{refusal}");
}

#[test]
fn a_document_that_is_not_utf8_is_refused_at_its_offset() {
    let mut formats = formats();
    let mut bytes = b"name = \"x\"\n".to_vec();
    bytes.extend_from_slice(&[0xff, 0xfe]);
    #[cfg(feature = "toml")]
    {
        let refusal = formats
            .from_slice(&bytes, Options::new().name("a.toml"))
            .unwrap_err()
            .to_string();
        assert!(refusal.contains("not valid UTF-8"), "{refusal}");
        assert!(refusal.contains("line 2"), "{refusal}");
    }
    #[cfg(feature = "json")]
    {
        let refusal = formats
            .from_slice(b"{\"a\": \"\xff\"}", Options::new().name("a.json"))
            .unwrap_err()
            .to_string();
        assert!(refusal.contains("not valid UTF-8"), "{refusal}");
    }
    let _ = &mut formats;
}

/// A document of each format holding one key twice, with `PLANTED` as a value.
fn repeats() -> Vec<(&'static str, String)> {
    let mut all = Vec::new();
    #[cfg(feature = "toml")]
    all.push(("a.toml", format!("key = \"{PLANTED}\"\nkey = \"other\"\n")));
    #[cfg(feature = "json")]
    all.push((
        "a.json",
        format!(r#"{{"key": "{PLANTED}", "key": "other"}}"#),
    ));
    #[cfg(feature = "yaml")]
    all.push(("a.yaml", format!("key: {PLANTED}\nkey: other\n")));
    all
}

#[test]
fn a_repeated_key_is_refused_in_every_format_in_one_word() {
    for (name, text) in repeats() {
        let refusal = read(name, &text).unwrap_err();
        assert!(refusal.contains("duplicate key"), "{name}: {refusal}");
        assert!(!refusal.contains(PLANTED), "{name}: {refusal}");
    }
}

/// A map holding every kind of member a table can.
fn sample() -> Value {
    let mut inner = Map::new();
    inner.set("flag", true);
    let mut map = Map::new();
    map.set("name", "x");
    map.set("port", 7);
    map.set("zebra", 1);
    map.set("apple", 2);
    map.set("inner", inner);
    map.into()
}

fn keys(value: &Value) -> Vec<String> {
    let map = <&Map>::try_from(value).expect("a map");
    map.into_iter()
        .map(|entry| entry.key().to_owned())
        .collect()
}

#[test]
fn what_is_written_reads_back_in_each_format() {
    let formats = formats();
    let mut names = Vec::new();
    #[cfg(feature = "toml")]
    names.push(("toml", "a.toml"));
    #[cfg(feature = "json")]
    names.push(("json", "a.json"));
    #[cfg(feature = "yaml")]
    names.push(("yaml", "a.yaml"));
    for (format, file) in names {
        let written = formats.to_string(&sample(), format).unwrap();
        let again = formats
            .from_str(&written, Options::new().name(file))
            .unwrap_or_else(|e| panic!("{format}: {e}\n{written}"));
        assert_eq!(again, sample(), "{format}");
        assert_eq!(keys(&again), keys(&sample()), "{format} keeps the order");
    }
}

#[cfg(feature = "json")]
#[test]
fn json_is_written_pretty_with_a_final_newline() {
    let written = formats().to_string(&sample(), "json").unwrap();
    assert!(written.ends_with("}\n"), "{written:?}");
    assert!(written.contains("\n  \"name\""), "{written:?}");
}

#[cfg(feature = "toml")]
#[test]
fn a_value_with_no_form_is_refused_without_quoting_it() {
    let scalar: Value = PLANTED.into();
    let refusal = formats()
        .to_string(&scalar, "toml")
        .unwrap_err()
        .to_string();
    assert!(refusal.contains("no toml form"), "{refusal}");
    assert!(!refusal.contains(PLANTED), "{refusal}");
}

#[cfg(not(feature = "yaml"))]
#[test]
fn a_format_this_build_lacks_is_not_registered() {
    let refusal = read("a.yaml", "name: x\n").unwrap_err();
    assert!(refusal.contains("yaml"), "{refusal}");
    assert!(formats().to_string(&sample(), "yaml").is_err());
}

#[test]
fn registering_twice_is_anycfgs_refusal() {
    let mut formats = formats();
    assert!(guatiao_serde::anycfg::register(&mut formats, Presentation::new()).is_err());
}
