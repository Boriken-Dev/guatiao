// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The options of a connection string by a guatiao schema: the answers a program that hand-wrote
//! these checks gave, and what a schema adds to them.

mod support;

use guamo::connection::Pair;
use guamo::dialect::{Dialect, OptionKind, Undeclared};
use guamo::{ConnectionString, Error, Problem};
use guatiao::schema::read::SchemaRef;
use guatiao::schema::{ArmBuilder, FieldBuilder, KindBuilder, SchemaBuilder, ValidationError};
use guatiao::value::Dump;
use guatiao::{Alloc, Value};
use guatiao_guamo::{OptionError, SchemaDialect, read, read_in};
use support::Desktop;

fn dump(value: &Value) -> String {
    format!("{:?}", Dump(value))
}

fn text() -> KindBuilder {
    KindBuilder::string()
}

fn desktop() -> Value {
    SchemaBuilder::new()
        .field(FieldBuilder::new("host", text()).required())
        .field(FieldBuilder::new("view-only", KindBuilder::bool()).default(false))
        .field(FieldBuilder::new("quality", KindBuilder::int_range(0, 9)).default(8))
        .field(FieldBuilder::new("test", text()))
        .field(FieldBuilder::new("api-key", text()).sensitive())
        .field(FieldBuilder::new(
            "monitors",
            KindBuilder::list(KindBuilder::int_range(0, 7)),
        ))
        .field(FieldBuilder::new(
            "tls",
            KindBuilder::map(vec![
                FieldBuilder::new("ca", text()),
                FieldBuilder::new("key", text()).sensitive(),
            ]),
        ))
        .field(FieldBuilder::new("env", KindBuilder::map_of(text())))
        .field(
            FieldBuilder::new(
                "login",
                KindBuilder::map(vec![FieldBuilder::new("pin", text())]),
            )
            .sensitive(),
        )
        .field(FieldBuilder::new(
            "auth",
            KindBuilder::variant(
                "kind",
                vec![
                    ArmBuilder::new("sso", "Single sign-on"),
                    ArmBuilder::new("userpass", "Name and password")
                        .field(FieldBuilder::new("username", text())),
                ],
            ),
        ))
        .field(FieldBuilder::new("dynamic.resolution", KindBuilder::bool()))
        .finish()
        .expect("a small schema")
}

/// The program's own options beside the schema's: a pin it keeps in the address.
struct Program;

impl Dialect for Program {
    fn option(&self, key: &str) -> OptionKind {
        match key {
            "id-hash" => OptionKind::Plain,
            // Never asked: the schema declares it a secret.
            "api-key" => OptionKind::Plain,
            _ => OptionKind::Undeclared,
        }
    }
}

fn parsed(text: &str, schema: &Value) -> ConnectionString {
    let schema = SchemaRef::new(schema).expect("a schema");
    ConnectionString::parse(text, &SchemaDialect::over(schema, Program)).expect(text)
}

fn own(pair: &Pair<'_>) -> bool {
    pair.key() == "id-hash"
}

/// The value the options after `vnc://h?` say, as text.
fn said(query: &str) -> Result<String, OptionError> {
    let schema = desktop();
    let whole = parsed(&format!("vnc://h?{query}"), &schema);
    let options = whole.options().filter(|pair| !own(pair));
    read(options, SchemaRef::new(&schema).unwrap()).map(|value| dump(&value))
}

fn refused(query: &str) -> String {
    let why = said(query).expect_err(query);
    format!("{why}")
}

#[test]
fn an_option_is_typed_by_its_field_and_an_absent_one_is_left_out() {
    let schema = desktop();
    let whole = parsed("vnc://h?view-only&quality=3&test=3", &schema);
    let value = read(whole.options(), SchemaRef::new(&schema).unwrap()).unwrap();
    let expected = {
        let mut map = guatiao::Map::new();
        map.set("view-only", true);
        map.set("quality", 3i64);
        map.set("test", "3");
        Value::from(map)
    };
    assert_eq!(
        value, expected,
        "a flag is true, a number a number, a text a text"
    );
    let none = read(
        parsed("vnc://h", &schema).options(),
        SchemaRef::new(&schema).unwrap(),
    );
    assert_eq!(
        none.unwrap(),
        Value::from(guatiao::Map::new()),
        "`host` is not asked for"
    );
}

#[test]
fn a_misspelled_option_is_refused_by_name_with_the_ones_there_are() {
    let Err(OptionError::Refused(ValidationError::UnknownOption { key, known })) =
        said("qualtiy=3")
    else {
        panic!("a misspelled option passed");
    };
    assert_eq!(key, "qualtiy");
    assert!(known.contains(&"quality".to_string()));
}

#[test]
fn a_value_out_of_its_limits_is_refused_with_the_keyword_and_the_limit() {
    for (query, keyword) in [
        ("quality=10", "maximum"),
        ("quality=-1", "minimum"),
        ("quality=many", "type"),
        ("view-only=perhaps", "type"),
        ("monitors=1&monitors=9", "maximum"),
        ("auth=nobody", "x-variant-tag"),
    ] {
        let Err(OptionError::Refused(ValidationError::BadValue { refusal, .. })) = said(query)
        else {
            panic!("{query} passed");
        };
        assert_eq!(refusal.expect(query).keyword(), keyword, "{query}");
    }
}

#[test]
fn a_refusal_names_the_option_and_never_its_text() {
    for query in [
        "quality=hunter2",
        "view-only=hunter2",
        "monitors=hunter2",
        "test=hunter2&test=hunter2",
    ] {
        let why = said(query).expect_err(query);
        let (shown, debug) = (why.to_string(), format!("{why:?}"));
        assert!(
            !shown.contains("hunter2") && !debug.contains("hunter2"),
            "{debug}"
        );
        let option = query.split('=').next().unwrap();
        assert!(shown.contains(option), "{shown}");
    }
}

#[test]
fn a_list_is_an_option_written_once_for_each_item() {
    for (query, expected) in [
        ("monitors=2&monitors=0", vec![2i64, 0]),
        ("monitors=1", vec![1]),
        ("monitors[1]=5&monitors[0]=4", vec![4, 5]),
        ("monitors=[]", vec![]),
    ] {
        let mut list = guatiao::List::new();
        for item in expected {
            list.push(item);
        }
        let mut map = guatiao::Map::new();
        map.set("monitors", list);
        assert_eq!(said(query).unwrap(), dump(&Value::from(map)), "{query}");
    }
}

#[test]
fn what_is_no_list_is_written_once() {
    for query in [
        "view-only=1&view-only=0",
        "quality=1&quality=1",
        "tls.ca=a&tls.ca=b",
        "monitors=1&monitors[0]=2",
    ] {
        assert!(
            matches!(said(query), Err(OptionError::Repeated { .. })),
            "{query}"
        );
        assert!(refused(query).contains("written twice"), "{query}");
    }
}

#[test]
fn a_nested_field_is_written_by_its_path() {
    let shown = said("tls.ca=/ca.pem&env.PATH=/bin&auth=userpass&auth.username=ana").unwrap();
    for part in ["/ca.pem", "PATH", "/bin", "userpass", "ana"] {
        assert!(shown.contains(part), "{part} in {shown}");
    }
    let why = refused("auth=sso&auth.username=ana");
    assert!(
        why.contains("auth.username"),
        "an arm's own members only: {why}"
    );
    let shown = said("dynamic.resolution").unwrap();
    assert!(shown.contains("dynamic.resolution"), "{shown}");
}

#[test]
fn what_the_schema_marks_secret_is_hidden_and_what_it_declares_is_shown() {
    let schema = desktop();
    let whole = parsed(
        "vnc://ana:hunter2@h?quality=3&api-key=k1&tls.key=k2&login.pin=k3&tls.ca=/ca&id-hash=ab&odd=k4",
        &schema,
    );
    assert_eq!(
        whole.to_string(),
        "vnc://ana:***@h?quality=3&api-key=***&tls.key=***&login.pin=***&tls.ca=/ca&id-hash=ab&odd=***"
    );
    let saved = whole.saved(|_| true);
    assert_eq!(
        saved.text(),
        "vnc://ana@h?quality=3&tls.ca=/ca&id-hash=ab&odd=k4",
        "vouching for every key gives up no declared secret"
    );
    assert_eq!(saved.taken().len(), 4);
}

#[test]
fn the_program_keeps_its_own_options_and_may_refuse_the_rest() {
    assert!(said("id-hash=ab&quality=3").unwrap().contains("quality"));

    #[derive(Debug)]
    struct Strict;
    impl Dialect for Strict {
        fn undeclared(&self) -> Undeclared {
            Undeclared::Refuse
        }
    }
    let schema = desktop();
    let dialect = SchemaDialect::over(SchemaRef::new(&schema).unwrap(), Strict);
    assert!(ConnectionString::parse("vnc://h?quality=3&tls.ca=a", &dialect).is_ok());
    let why = ConnectionString::parse("vnc://h?qualtiy=3", &dialect).unwrap_err();
    assert!(matches!(
        why,
        Error::At {
            problem: Problem::Undeclared,
            ..
        }
    ));
    assert_eq!(format!("{dialect:?}"), "SchemaDialect { base: Strict, .. }");
}

#[test]
fn every_other_answer_is_the_base_dialects() {
    let schema = desktop();
    let dialect = SchemaDialect::over(SchemaRef::new(&schema).unwrap(), Desktop);
    let whole = ConnectionString::parse("vnc:///dev/x?Test=a+b", &dialect).unwrap();
    assert_eq!(
        whole.option("test").as_deref(),
        Some("a b"),
        "keys lowered, `+` a space"
    );
    let value = read(whole.options(), SchemaRef::new(&schema).unwrap()).unwrap();
    assert!(dump(&value).contains("a b"));
}

#[test]
fn a_secret_goes_into_memory_that_is_wiped() {
    let schema = desktop();
    let whole = parsed("vnc://h?api-key=hunter2", &schema);
    let schema = SchemaRef::new(&schema).unwrap();
    let value = read_in(whole.options(), schema, Alloc::wiping()).unwrap();
    assert!(value.is_sensitive());
    let plain = read(whole.options(), schema).unwrap();
    assert!(dump(&plain).contains("hunter2"), "the dump shows contents");
    assert!(!dump(&value).contains("hunter2"));
}
