// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A provider's form travels in its descriptor: `#[provider(.., form =
//! Ty)]` writes `Ty`'s screen into `meta["form"]`, and a host reads it
//! back from the offer, beside the configuration schema it presents.

#![cfg(feature = "derive")]

use guatiao::library::Registry;
use guatiao::schema::read::SchemaRef;
use guatiao::schema::{FieldBuilder, KindBuilder, SchemaBuilder};
use guatiao::value::read::str_or;
use guatiao::{Alloc, Map, TryAsRef, Value};
use guatiao_intake::{
    Form, FormBuilder, FormError, FormRef, Hints, PROVIDER_FORM_KEY, Screen, Section, check,
    for_schema, form_for, provider_form,
};

#[guatiao::kind]
pub trait Dial: Send + Sync {
    /// How many rings.
    fn rings(&self) -> i64;
}

/// What the dialer is configured with, and how a person is shown it.
#[derive(guatiao::Schema, guatiao::FromValue, Form)]
#[form(section(id = "net", label = "Network"))]
pub struct Settings {
    /// Where to dial.
    #[schema(section = "net")]
    #[form(widget = "hostname", placeholder = "pbx.example")]
    host: String,
}

/// A provider built from `Settings`, presented by `Settings`' screen.
#[derive(guatiao::Provider)]
#[provider(Dial, config = Settings, form = Settings)]
pub struct Dialer {
    #[allow(dead_code)]
    host: String,
}

impl From<Settings> for Dialer {
    fn from(settings: Settings) -> Dialer {
        Dialer {
            host: settings.host,
        }
    }
}

impl Dial for Dialer {
    fn rings(&self) -> i64 {
        3
    }
}

/// No form: no `meta` at all.
#[derive(Default, guatiao::Provider)]
#[provider(Dial)]
pub struct Plain;

impl Dial for Plain {
    fn rings(&self) -> i64 {
        1
    }
}

guatiao::local_providers!(id = "forms", version = "1.0.0", providers = [Dialer, Plain]);

fn registry() -> Registry {
    let mut registry = Registry::new("form-tests", "1.0");
    registry
        .register_local("forms", library)
        .expect("the linked library registers")
        .loaded()
        .expect("it accepts this host");
    registry
}

#[test]
fn a_provider_s_form_is_read_back_from_its_meta() {
    let registry = registry();
    let offer = registry
        .offer::<dyn Dial>("guatiao_intake_dialer")
        .expect("filed under its id")
        .expect("a valid table");
    let form = offer
        .meta()
        .and_then(|meta| meta.get(PROVIDER_FORM_KEY))
        .expect("the descriptor carries a form under `form`");
    assert_eq!(
        *form,
        <Settings as Screen>::form(Alloc::rust()).unwrap(),
        "the screen `Settings` declares, as built"
    );
    let form = FormRef::new(form).expect("a form value");
    let sections: Vec<(String, String)> = form
        .sections()
        .map(|s| (s.id().to_string(), s.label().to_string()))
        .collect();
    assert_eq!(sections, [("net".to_string(), "Network".to_string())]);
    let hints = form.hints("host");
    assert_eq!(hints.widget(), "hostname");
    assert_eq!(hints.placeholder(), "pbx.example");

    let plain = registry
        .offer::<dyn Dial>("guatiao_intake_plain")
        .expect("filed")
        .expect("valid");
    assert!(plain.meta().is_none(), "no form, no meta");
}

#[test]
fn a_provider_is_shown_with_its_own_form_else_the_one_its_schema_implies() {
    let registry = registry();
    let dialer = registry.provider("guatiao_intake_dialer").expect("filed");
    let shown = provider_form(dialer.config_schema(), dialer.meta(), Alloc::rust())
        .expect("a form")
        .expect("it declares one");
    assert_eq!(shown, <Settings as Screen>::form(Alloc::rust()).unwrap());

    // The same schema with no `meta`: the form it implies, sections by id.
    let implied = provider_form(dialer.config_schema(), None, Alloc::rust())
        .expect("a form")
        .expect("a schema implies one");
    let implied = FormRef::new(&implied).expect("a form value");
    let ids: Vec<&str> = implied.sections().map(|s| s.id()).collect();
    assert_eq!(ids, ["net"]);
    assert_eq!(
        implied.hints("host").widget(),
        "",
        "a schema says nothing of widgets"
    );

    // Nothing to configure.
    let plain = registry.provider("guatiao_intake_plain").expect("filed");
    assert_eq!(
        provider_form(plain.config_schema(), plain.meta(), Alloc::rust()),
        Ok(None)
    );
}

#[test]
fn what_is_malformed_is_skipped_as_a_host_reading_it_by_hand_skips_it() {
    let registry = registry();
    let dialer = registry.provider("guatiao_intake_dialer").expect("filed");
    let mut meta = Map::new();
    meta.set(PROVIDER_FORM_KEY, "a form");

    // No form under the key: the schema's own, as with no meta at all.
    let shown = provider_form(dialer.config_schema(), Some(&meta), Alloc::rust())
        .expect("a form")
        .expect("the schema implies one");
    let implied = provider_form(dialer.config_schema(), None, Alloc::rust())
        .expect("a form")
        .expect("the schema implies one");
    assert_eq!(shown, implied);

    // Nothing usable at all is nothing to show.
    assert_eq!(provider_form(None, Some(&meta), Alloc::rust()), Ok(None));
    assert_eq!(
        provider_form(Some(&Value::from("a schema")), None, Alloc::rust()),
        Ok(None)
    );
}

/// A secret, two paths and a member with a secret of its own, in two
/// sections.
fn login() -> Value {
    let tls = KindBuilder::map(vec![
        FieldBuilder::new("ca", KindBuilder::string()).option("format", "file-path"),
        FieldBuilder::new("passphrase", KindBuilder::string()).sensitive(),
    ]);
    SchemaBuilder::new()
        .field(FieldBuilder::new("user", KindBuilder::string()).section("account"))
        .field(FieldBuilder::new("password", KindBuilder::string()).sensitive())
        .field(
            FieldBuilder::new("key", KindBuilder::string())
                .option("format", "file-path")
                .section("files"),
        )
        .field(FieldBuilder::new("tls", tls))
        .finish()
        .expect("it builds")
}

fn shown(schema: &Value, form: Value) -> Value {
    let mut meta = Map::new();
    meta.set(PROVIDER_FORM_KEY, form);
    provider_form(Some(schema), Some(&meta), Alloc::rust())
        .expect("a form")
        .expect("there is one")
}

fn sections(form: FormRef<'_>) -> Vec<(&str, &str)> {
    form.sections().map(|s| (s.id(), s.label())).collect()
}

#[test]
fn a_written_hint_leaves_the_implied_ones_in_place() {
    let schema = login();
    let written = Form::new()
        .field("password", Hints::new().placeholder("yours"))
        .field(
            "key",
            Hints::new().widget("text").option("rowTitle", "name"),
        )
        .option("x-own", 7i64)
        .finish()
        .expect("it builds");
    let shown = shown(&schema, written);
    let form = FormRef::new(&shown).expect("a form");

    assert_eq!(form.hints("password").widget(), "password");
    assert_eq!(form.hints("password").placeholder(), "yours");
    assert_eq!(form.hints("key").widget(), "text", "the written one");
    assert_eq!(
        form.hints("key")
            .extra("rowTitle")
            .and_then(TryAsRef::<str>::try_as_ref),
        Some("name")
    );
    assert!(form.extra("x-own").is_some());
    let tls = form.hints("tls").form().expect("the implied sub-form");
    assert_eq!(tls.hints("ca").widget(), "file");
    assert_eq!(tls.hints("passphrase").widget(), "password");
    check(SchemaRef::new(&schema).expect("a schema"), form).expect("it fits");
}

#[test]
fn a_written_sub_form_lies_over_the_implied_one_and_form_for_answers_the_same() {
    let schema = login();
    let written = Form::new()
        .field(
            "tls",
            Hints::new()
                .widget("dialog")
                .form(Form::new().field("ca", Hints::new().placeholder("ca.pem"))),
        )
        .finish()
        .expect("it builds");
    let shown = shown(&schema, written.clone());
    let form = FormRef::new(&shown).expect("a form");
    assert_eq!(form.hints("tls").widget(), "dialog");
    let tls = form.hints("tls").form().expect("a sub-form");
    assert_eq!(tls.hints("ca").widget(), "file");
    assert_eq!(tls.hints("ca").placeholder(), "ca.pem");
    assert_eq!(tls.hints("passphrase").widget(), "password");

    let asked = form_for(
        FormRef::new(&written).expect("a form"),
        SchemaRef::new(&schema).expect("a schema"),
        "tls",
        Alloc::rust(),
    )
    .expect("assigned")
    .expect("it builds");
    assert_eq!(asked, *tls.as_value());
}

#[test]
fn a_form_written_at_any_depth_is_found_by_the_path_of_its_field() {
    let place = |name: &str| {
        KindBuilder::map(vec![
            FieldBuilder::new(name, KindBuilder::string()),
            FieldBuilder::new("key", KindBuilder::string()).sensitive(),
        ])
    };
    let front = || KindBuilder::map(vec![FieldBuilder::new("listen", place("address"))]);
    let schema = SchemaBuilder::new()
        .field(FieldBuilder::new("fronts", KindBuilder::list(front())))
        .field(FieldBuilder::new("named", KindBuilder::map_of(front())))
        .field(FieldBuilder::new("group", front()))
        .field(FieldBuilder::new("flat", front()))
        .finish()
        .expect("it builds");
    let listen = |hint: &str| Form::new().field("address", Hints::new().placeholder(hint));
    let around = |hint: &str| {
        Hints::new().form(Form::new().field("listen", Hints::new().form(listen(hint))))
    };
    let written = Form::new()
        .field("fronts", around("in a list"))
        .field("named", around("in a map"))
        .field("group", around("in a group"))
        .field("flat.listen", Hints::new().form(listen("by its path")))
        .finish()
        .expect("it builds");
    let s = SchemaRef::new(&schema).expect("a schema");
    let laid = shown(&schema, written.clone());
    for form in [&written, &laid] {
        let form = FormRef::new(form).expect("a form");
        check(s, form).expect("it fits");
        for (path, hint) in [
            ("fronts[0].listen", "in a list"),
            ("fronts[12].listen", "in a list"),
            ("named[home].listen", "in a map"),
            ("named[\"a.b\"].listen", "in a map"),
            ("group.listen", "in a group"),
            ("flat.listen", "by its path"),
        ] {
            let found = form_for(form, s, path, Alloc::rust())
                .expect("members")
                .expect("it builds");
            let found = FormRef::new(&found).expect("a form");
            assert_eq!(found.hints("address").placeholder(), hint, "{path}");
            assert_eq!(found.hints("key").widget(), "password", "{path}");
        }
        assert!(form_for(form, s, "group.nonesuch", Alloc::rust()).is_none());
        assert!(form_for(form, s, "fronts[0].listen.address", Alloc::rust()).is_none());
    }
}

#[test]
fn written_sections_stand_alone_and_the_implied_ones_where_none_are_written() {
    let schema = login();
    let written = Form::new()
        .section(Section::new("files").label("Files"))
        .section(Section::new("extra").label("Extra"))
        .finish()
        .expect("it builds");
    let once = shown(&schema, written);
    let form = FormRef::new(&once).expect("a form");
    assert_eq!(sections(form), [("files", "Files"), ("extra", "Extra")]);

    let hinted = Form::new()
        .field("user", Hints::new().placeholder("ada"))
        .finish()
        .expect("it builds");
    let hinted = shown(&schema, hinted);
    let form = FormRef::new(&hinted).expect("a form");
    assert_eq!(sections(form), [("account", ""), ("files", "")]);

    // Laid over again, nothing changes.
    assert_eq!(shown(&schema, once.clone()), once);
    // And over nothing written, the implied form is what is answered.
    let implied =
        for_schema(SchemaRef::new(&schema).expect("a schema"), Alloc::rust()).expect("it builds");
    assert_eq!(
        shown(&schema, Form::new().finish().expect("empty")),
        implied
    );
}

#[test]
fn what_is_wrong_in_a_written_form_is_left_for_check() {
    let schema = login();
    let s = SchemaRef::new(&schema).expect("a schema");
    let unknown = Form::new()
        .field("nonesuch", Hints::new().widget("text"))
        .finish()
        .expect("it builds");
    let unknown = shown(&schema, unknown);
    assert!(matches!(
        check(s, FormRef::new(&unknown).expect("a form")),
        Err(FormError::UnknownField { .. })
    ));

    // The wrong shape stays as written, with nothing added under it.
    let wrong = Form::new()
        .option("sections", "none")
        .option("fields", Value::from("none"))
        .finish()
        .expect("it builds");
    assert_eq!(shown(&schema, wrong.clone()), wrong);
    let mut fields = Map::new();
    fields.set("password", "hidden");
    let odd = Form::new()
        .option("fields", fields)
        .finish()
        .expect("it builds");
    let odd = shown(&schema, odd);
    let held = TryAsRef::<Map>::try_as_ref(&odd)
        .and_then(|m| m.get("fields"))
        .and_then(TryAsRef::<Map>::try_as_ref)
        .expect("a map");
    assert_eq!(str_or(held.get("password"), ""), "hidden");
}

#[test]
fn with_no_schema_the_written_form_is_answered_alone() {
    let written = Form::new()
        .field("anything", Hints::new().widget("text"))
        .finish()
        .expect("it builds");
    let mut meta = Map::new();
    meta.set(PROVIDER_FORM_KEY, written.clone());
    assert_eq!(
        provider_form(None, Some(&meta), Alloc::rust()),
        Ok(Some(written))
    );
}
