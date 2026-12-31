// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `#[derive(Form)]` beside `#[derive(Schema)]`: the derived form fits the
//! derived schema, and says what the attributes said.

#![cfg(feature = "derive")]
#![allow(dead_code)] // the types exist to be described, not built

use guatiao::schema::read::SchemaRef;
use guatiao::value::convert::TryAsRef;
use guatiao::{Alloc, Map, Schema, Value};
use guatiao_intake::{Form, FormField, FormRef, Screen, check, is_visible, layout, vocab};

/// How a session authenticates. An arm field carries a hint of its own.
#[derive(Schema, Form)]
#[map(tag = "method")]
enum Auth {
    /// Whatever the environment provides.
    Ambient,
    /// A name and a secret.
    UserPass {
        username: String,
        #[form(widget = "password")]
        password: String,
    },
}

/// A connection: two named sections, a guarded field, a nested member.
#[derive(Schema, Form)]
#[form(
    section(id = "net", label = "Network", help = "Where to connect"),
    section(id = "login", label = "Login")
)]
struct Connection {
    #[schema(section = "net")]
    host: String,
    #[schema(section = "net", order = 1)]
    #[form(widget = "number")]
    port: i64,
    #[schema(advanced)]
    retries: i64,
    verify: bool,
    #[form(
        placeholder = "/etc/ssl/ca.pem",
        visible_when(field = "verify", equals = true)
    )]
    #[map(rename = "ca-file")]
    ca: Option<String>,
    #[schema(section = "login")]
    #[form(nested)]
    auth: Auth,
}

/// Every shape keyword, every annotation, a unit and a condition with
/// several values -- each written as an attribute, none by hand.
#[derive(Schema, Form)]
struct Tunnel {
    #[schema(
        min_length = 2,
        max_length = 8,
        pattern = "^[a-z]+$",
        examples("edge", "core")
    )]
    name: String,
    #[schema(format = "hostname", read_only)]
    endpoint: String,
    mode: String,
    #[form(visible_when(field = "mode", in("tls", "mtls")))]
    ca: Option<String>,
    #[schema(multiple_of = 5, deprecated)]
    #[form(unit = "s")]
    keepalive: i64,
    #[schema(multiple_of = 0.5)]
    ratio: f64,
    #[schema(min_items = 1, max_items = 4)]
    peers: Vec<String>,
}

/// A field named with a raw identifier.
#[derive(Schema, Form)]
struct Typed {
    #[form(widget = "select")]
    r#type: String,
}

/// Its hint is keyed `type`, as the value and the schema key it.
#[test]
fn a_raw_identifier_is_keyed_without_its_prefix() {
    let schema = Typed::schema().expect("the schema builds");
    let form = Typed::form(Alloc::rust()).expect("the form builds");
    let (s, f) = (
        SchemaRef::new(&schema).expect("a schema"),
        FormRef::new(&form).expect("a form"),
    );
    check(s, f).expect("the derived pair agrees");
    assert_eq!(f.hints("type").widget(), "select");
    assert_eq!(f.hints("r#type").widget(), "");
}

/// A configuration carrying raw trees: the containers are field types like
/// any other, so the form derives over them.
#[derive(Schema, Form)]
struct Passthrough {
    #[form(widget = "json")]
    settings: Map,
    extra: Option<Map>,
    items: guatiao::List,
    raw: Value,
    maybe: Option<Value>,
}

#[test]
fn a_form_derives_over_maps_lists_and_values() {
    let schema = Passthrough::schema().expect("the schema builds");
    let form = Passthrough::form(Alloc::rust()).expect("the form builds");
    let (s, f) = (
        SchemaRef::new(&schema).expect("a schema"),
        FormRef::new(&form).expect("a form"),
    );
    check(s, f).expect("the derived pair agrees");
    assert_eq!(f.hints("settings").widget(), "json");
    let keys: Vec<&str> = s.fields().map(|f| f.key()).collect();
    assert_eq!(keys, ["settings", "extra", "items", "raw", "maybe"]);
}

#[derive(Schema, Form)]
struct Member {
    #[form(widget = "slider")]
    level: i64,
}

/// A generic type, with a flattened member whose hints land at the root.
#[derive(Schema, Form)]
struct Flattened<T> {
    #[map(flatten)]
    #[form(nested)]
    member: Member,
    #[form(widget = "json")]
    value: T,
}

/// A newtype arm: its fields are its type's.
#[derive(Schema, Form)]
#[map(tag = "kind")]
enum WithArm {
    Levelled(Member),
    Plain {
        #[form(widget = "text")]
        note: String,
    },
}

#[derive(Schema, Form)]
struct HoldsArm {
    #[form(nested)]
    arm: WithArm,
}

#[test]
fn a_form_derives_over_generics_flatten_and_newtype_arms() {
    let schema = Flattened::<Map>::schema().expect("the schema builds");
    let form = Flattened::<Map>::form(Alloc::rust()).expect("the form builds");
    let (s, f) = (
        SchemaRef::new(&schema).unwrap(),
        FormRef::new(&form).unwrap(),
    );
    check(s, f).expect("the derived pair agrees");
    assert_eq!(f.hints("level").widget(), "slider");
    assert_eq!(f.hints("value").widget(), "json");

    let schema = HoldsArm::schema().expect("the schema builds");
    let form = HoldsArm::form(Alloc::rust()).expect("the form builds");
    let (s, f) = (
        SchemaRef::new(&schema).unwrap(),
        FormRef::new(&form).unwrap(),
    );
    check(s, f).expect("the derived pair agrees");
    assert_eq!(f.hints("arm.note").widget(), "text");
}

fn pair() -> (Value, Value) {
    let schema = Connection::schema().expect("the schema builds");
    let form = Connection::form(Alloc::rust()).expect("the form builds");
    (schema, form)
}

/// The derived form names only paths the derived schema declares, and
/// every condition can be met: `check` is the test that the two agree.
#[test]
fn a_derived_form_fits_its_derived_schema() {
    let (schema, form) = pair();
    let (s, f) = (
        SchemaRef::new(&schema).expect("a schema"),
        FormRef::new(&form).expect("a form"),
    );
    check(s, f).expect("the derived pair agrees");

    // The sections, in declaration order, with what they are called.
    let ids: Vec<(&str, &str, &str)> = f
        .sections()
        .map(|s| (s.id(), s.label(), s.help()))
        .collect();
    assert_eq!(
        ids,
        [
            ("net", "Network", "Where to connect"),
            ("login", "Login", "")
        ]
    );

    // The hints, under the keys the value uses: `#[map(rename)]` and the
    // nested member's `owner.member`.
    assert_eq!(f.hints("port").widget(), "number");
    assert_eq!(f.hints("ca-file").placeholder(), "/etc/ssl/ca.pem");
    let when = f.hints("ca-file").visible_when().expect("guarded");
    assert_eq!(when.field(), "verify");
    let equals = when.equals().expect("written with `equals`");
    assert_eq!(equals.try_into().ok(), Some(true));
    assert_eq!(when.values().len(), 1, "one value, in either reading");
    assert_eq!(f.hints("auth.password").widget(), "password");
    assert!(f.hints("auth.username").is_empty(), "nothing was said");
    assert!(f.hints("host").is_empty());
    assert_eq!(f.fields().count(), 3, "only fields with hints are named");

    // The layout groups as the schema places and the form titles.
    let groups = layout(s, f);
    let titled: Vec<(Option<&str>, Vec<&str>)> = groups
        .iter()
        .map(|g| {
            (
                g.section.map(|s| s.label()),
                g.fields.iter().map(|p| p.field.key()).collect(),
            )
        })
        .collect();
    assert_eq!(
        titled,
        [
            (None, vec!["retries", "verify", "ca-file"]),
            (Some("Network"), vec!["port", "host"]),
            (Some("Login"), vec!["auth"]),
        ]
    );

    // And the guard holds.
    let mut values = Map::new();
    values.set("verify", false);
    assert!(!is_visible(s, f, "ca-file", &values.into()).unwrap());
    let mut values = Map::new();
    values.set("verify", true);
    assert!(is_visible(s, f, "ca-file", &values.into()).unwrap());
}

/// **The derive writes the keys this crate names.** `#[derive(Schema)]`
/// lives in `guatiao-derive` and emits `"x-section"` and its siblings as
/// literals, because a crate deriving a schema must not have to depend on
/// this one. That literal and [`vocab::X_SECTION`] are the same key in two
/// places, and this is what notices when they stop being.
#[test]
fn the_schema_derive_writes_the_keys_this_crate_names() {
    let schema = Connection::schema().expect("the schema builds");
    let s = SchemaRef::new(&schema).expect("a schema");

    let host = s.find("host").expect("host is declared");
    assert_eq!(host.section(), "net");
    assert_eq!(host.order(), 0, "nothing said, so no ordering information");
    assert!(!host.is_advanced());

    let port = s.find("port").expect("port is declared");
    assert_eq!(port.section(), "net");
    assert_eq!(port.order(), 1);

    // `#[schema(advanced)]` writes this crate's key, so this crate is
    // where it is read back. `guatiao` never names it.
    let retries = s.find("retries").expect("retries is declared");
    assert!(retries.is_advanced());
    assert_eq!(retries.section(), "", "nothing said is the default section");

    // Read the raw keys too: the trait is a convenience over them, and a
    // renamed constant that both sides moved together would pass above.
    let raw = |key: &str| {
        TryAsRef::<Map>::try_as_ref(port.as_value())
            .and_then(|m| m.get(key))
            .is_some()
    };
    assert!(raw("x-section") && raw("x-order"));
    assert_eq!(vocab::X_SECTION, "x-section");
    assert_eq!(vocab::X_ORDER, "x-order");
    assert_eq!(vocab::X_ADVANCED, "x-advanced");
}

/// A member's hints compose under the owner's key, and a hand-written
/// owner can compose them the same way the derive does.
#[test]
fn a_member_s_hints_compose_under_its_key() {
    let form = Auth::hints("session.auth.", Form::new())
        .finish()
        .expect("builds");
    let f = FormRef::new(&form).expect("a form");
    assert_eq!(f.hints("session.auth.password").widget(), "password");
    assert!(
        TryAsRef::<Map>::try_as_ref(&form)
            .and_then(|m| m.get(vocab::SECTIONS))
            .is_none(),
        "a member adds no sections"
    );
}

// --- a member drawn by its own screen -----------------------------------

/// What a TLS setting looks like, as a record with a screen of its own.
#[derive(Schema, Form)]
#[form(section(id = "trust", label = "Trust"))]
struct Tls {
    #[schema(section = "trust")]
    verify: bool,
    #[schema(section = "trust")]
    #[form(placeholder = "/etc/ssl/ca.pem")]
    ca: Option<String>,
}

/// A record whose members are drawn two different ways: `auth` flattened
/// into this screen, `tls` given a window of its own, and `agents` given
/// one built from the element's type.
#[derive(Schema, Form)]
struct Server {
    name: String,
    #[form(nested)]
    auth: Auth,
    #[form(widget = "dialog", form)]
    tls: Tls,
    // A `Vec<T>` is not a screen; the element is, and `form = Ty` is how
    // a field says which.
    #[form(form = Tls)]
    agents: Vec<Tls>,
}

/// `#[form(form)]` carries the member's OWN form, with its own sections
/// and hints, and the pair still fits.
#[test]
fn a_member_may_be_drawn_by_its_own_screen() {
    let schema = Server::schema().expect("the schema builds");
    let form = Server::form(Alloc::rust()).expect("the form builds");
    let (s, f) = (
        SchemaRef::new(&schema).expect("a schema"),
        FormRef::new(&form).expect("a form"),
    );
    check(s, f).expect("a derived pair agrees, sub-forms and all");

    // The window: the member's own screen, under its `form` hint.
    assert_eq!(f.hints("tls").widget(), "dialog");
    let tls = f.hints("tls").form().expect("tls carries its own form");
    assert_eq!(
        tls.sections().map(|s| s.label()).collect::<Vec<_>>(),
        ["Trust"],
        "the member's sections, not the outer form's"
    );
    assert_eq!(
        tls.hints("ca").placeholder(),
        "/etc/ssl/ca.pem",
        "and its own field hints, at paths relative to the member"
    );

    // `form = Ty` names the element's type for a field that is a list.
    let agents = f.hints("agents").form().expect("agents carries one too");
    assert_eq!(agents.hints("ca").placeholder(), "/etc/ssl/ca.pem");

    // `nested` still flattens, which is the other presentation.
    assert_eq!(f.hints("auth.password").widget(), "password");
    assert!(
        f.hints("auth").form().is_none(),
        "a flattened member has no form of its own; that is the point"
    );
}

/// What the attributes said is what the schema and the form say, and it
/// behaves: `check` accepts the pair, the constraints refuse what they
/// should, and the condition shows `ca` for either listed mode.
#[test]
fn every_new_attribute_lands_and_behaves() {
    use guatiao::schema::read::Kind;
    use guatiao::schema::validate::{validate_text, validate_value};

    let schema = Tunnel::schema().expect("the schema builds");
    let form = Tunnel::form(Alloc::rust()).expect("the form builds");
    let (s, f) = (
        SchemaRef::new(&schema).unwrap(),
        FormRef::new(&form).unwrap(),
    );
    check(s, f).expect("the derived pair agrees");

    let name = s.find("name").unwrap();
    assert!(matches!(
        name.kind(),
        Kind::Str {
            min_length: Some(2),
            max_length: Some(8),
            pattern: Some("^[a-z]+$"),
            ..
        }
    ));
    let examples: Vec<&str> = name
        .examples()
        .iter()
        .filter_map(TryAsRef::<str>::try_as_ref)
        .collect();
    assert_eq!(examples, ["edge", "core"]);
    assert!(validate_text(name, "x").is_err(), "one short");

    let endpoint = s.find("endpoint").unwrap();
    assert!(matches!(
        endpoint.kind(),
        Kind::Str {
            format: Some("hostname"),
            ..
        }
    ));
    assert!(endpoint.is_read_only());

    let keepalive = s.find("keepalive").unwrap();
    assert!(keepalive.is_deprecated());
    assert!(matches!(
        keepalive.kind(),
        Kind::Int {
            multiple_of: Some(5.0),
            ..
        }
    ));
    assert!(validate_text(keepalive, "15").is_ok());
    assert!(validate_text(keepalive, "16").is_err());
    assert_eq!(f.hints("keepalive").unit(), "s");

    let ratio = s.find("ratio").unwrap();
    assert!(validate_text(ratio, "1.5").is_ok());
    assert!(validate_text(ratio, "1.25").is_err());

    let peers = s.find("peers").unwrap();
    assert!(matches!(
        peers.kind(),
        Kind::List {
            min: Some(1),
            max: Some(4),
            ..
        }
    ));
    assert!(
        validate_value(peers, &guatiao::List::new().into()).is_err(),
        "at least one"
    );

    let when = f.hints("ca").visible_when().expect("guarded");
    assert!(when.equals().is_none());
    assert_eq!(when.values().len(), 2);
    for (mode, expected) in [("tls", true), ("mtls", true), ("plain", false)] {
        let mut values = Map::new();
        values.set("mode", mode);
        assert_eq!(
            is_visible(s, f, "ca", &values.into()).unwrap(),
            expected,
            "mode {mode}"
        );
    }
}

#[derive(Form)]
struct Listed {
    #[form(option("rowTitle", "name"), option("rowsOpen", true))]
    agents: Vec<String>,
}

#[test]
fn a_hint_by_name_is_written_as_given() {
    let form = Listed::form(Alloc::rust()).expect("it builds");
    let hints = FormRef::new(&form).expect("a form").hints("agents");
    assert_eq!(
        hints
            .extra("rowTitle")
            .and_then(TryAsRef::<str>::try_as_ref),
        Some("name")
    );
    assert_eq!(hints.extra("rowsOpen"), Some(&Value::from(true)));
}
