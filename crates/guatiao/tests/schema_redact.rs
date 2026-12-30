// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A value is shown without its secrets: everything its schema marks
//! `x-sensitive` or `writeOnly`, at any depth, and anything the schema
//! does not describe; and put back from the stored value where a form
//! returns the placeholder.

use guatiao::schema::build::{ArmBuilder, FieldBuilder, KindBuilder, SchemaBuilder};
use guatiao::schema::read::SchemaRef;
use guatiao::schema::{Bound, UnredactError, inline_refs, redact, unredact};
use guatiao::value::convert::TryAsRef;
use guatiao::{List, Map, Value};

const HIDDEN: &str = "***";

fn schema() -> Value {
    SchemaBuilder::new()
        .field(FieldBuilder::new("name", KindBuilder::string()))
        .field(FieldBuilder::new("password", KindBuilder::string()).sensitive())
        // `writeOnly` alone, as a generator writes it.
        .field(FieldBuilder::new("api_token", KindBuilder::string()).option("writeOnly", true))
        .field(FieldBuilder::new(
            "tls",
            KindBuilder::map(vec![
                FieldBuilder::new("ca", KindBuilder::string()),
                FieldBuilder::new("key", KindBuilder::bytes()).sensitive(),
                FieldBuilder::new(
                    "inner",
                    KindBuilder::map(vec![
                        FieldBuilder::new("pin", KindBuilder::string()).sensitive(),
                        FieldBuilder::new("label", KindBuilder::string()),
                    ]),
                ),
            ]),
        ))
        .field(FieldBuilder::new(
            "peers",
            KindBuilder::list(KindBuilder::map(vec![
                FieldBuilder::new("host", KindBuilder::string()),
                FieldBuilder::new("secret", KindBuilder::string()).sensitive(),
            ])),
        ))
        .field(FieldBuilder::new(
            "env",
            KindBuilder::map_of(KindBuilder::string()),
        ))
        .field(FieldBuilder::new("tokens", KindBuilder::map_of(KindBuilder::string())).sensitive())
        .field(FieldBuilder::new(
            "auth",
            KindBuilder::variant(
                "kind",
                vec![
                    ArmBuilder::new("pw", "Password")
                        .field(FieldBuilder::new("user", KindBuilder::string()))
                        .field(FieldBuilder::new("pass", KindBuilder::string()).sensitive()),
                    ArmBuilder::new("key", "Key")
                        .field(FieldBuilder::new("token", KindBuilder::string()).sensitive()),
                ],
            ),
        ))
        .field(FieldBuilder::new(
            "either",
            KindBuilder::union(vec![
                KindBuilder::int(),
                KindBuilder::list(KindBuilder::map(vec![
                    FieldBuilder::new("p", KindBuilder::string()).sensitive(),
                ])),
            ]),
        ))
        .finish()
        .expect("the schema builds")
}

fn map(pairs: Vec<(&str, Value)>) -> Value {
    let mut m = Map::new();
    for (k, v) in pairs {
        m.set(k, v);
    }
    m.into()
}

fn list(items: Vec<Value>) -> Value {
    let mut l = List::new();
    for i in items {
        l.push(i);
    }
    l.into()
}

fn text(v: &str) -> Value {
    Value::from(v)
}

fn secret_value() -> Value {
    map(vec![
        ("name", text("srv")),
        ("password", text("hunter2")),
        ("api_token", text("t0k3n")),
        (
            "tls",
            map(vec![
                ("ca", text("/ca.pem")),
                ("key", Value::from(&b"\x01\x02"[..])),
                (
                    "inner",
                    map(vec![("pin", text("1234")), ("label", text("front"))]),
                ),
            ]),
        ),
        (
            "peers",
            list(vec![
                map(vec![("host", text("a")), ("secret", text("s1"))]),
                map(vec![("host", text("b")), ("secret", text("s2"))]),
            ]),
        ),
        ("env", map(vec![("PATH", text("/bin"))])),
        ("tokens", map(vec![("ci", text("abc"))])),
        (
            "auth",
            map(vec![
                ("kind", text("pw")),
                ("user", text("root")),
                ("pass", text("toor")),
            ]),
        ),
        ("either", list(vec![map(vec![("p", text("hidden?"))])])),
    ])
}

/// The value reached by keys and list positions from `root`.
fn at<'a>(root: &'a Value, path: &[&str]) -> &'a Value {
    let mut v = root;
    for step in path {
        v = match step.parse::<usize>() {
            Ok(i) if TryAsRef::<List>::try_as_ref(v).is_some() => {
                &TryAsRef::<List>::try_as_ref(v).unwrap()[i]
            }
            _ => TryAsRef::<Map>::try_as_ref(v)
                .and_then(|m| m.get(step))
                .unwrap_or_else(|| panic!("no {step} on the way to {path:?}")),
        };
    }
    v
}

fn is_text(v: &Value, expected: &str) -> bool {
    TryAsRef::<str>::try_as_ref(v) == Some(expected)
}

#[test]
fn every_marked_value_is_replaced_at_any_depth() {
    let schema = schema();
    let out = redact(SchemaRef::new(&schema).unwrap(), &secret_value(), HIDDEN).unwrap();

    for hidden in [
        &["password"][..],
        &["api_token"],
        &["tls", "key"],
        &["tls", "inner", "pin"],
        &["peers", "0", "secret"],
        &["peers", "1", "secret"],
        &["tokens"],
        &["auth", "pass"],
        &["either", "0", "p"],
    ] {
        assert!(is_text(at(&out, hidden), HIDDEN), "{hidden:?} is a secret");
    }
}

#[test]
fn everything_unmarked_is_kept_as_it_was() {
    let schema = schema();
    let out = redact(SchemaRef::new(&schema).unwrap(), &secret_value(), HIDDEN).unwrap();

    for (path, kept) in [
        (&["name"][..], "srv"),
        (&["tls", "ca"], "/ca.pem"),
        (&["tls", "inner", "label"], "front"),
        (&["peers", "0", "host"], "a"),
        (&["peers", "1", "host"], "b"),
        (&["env", "PATH"], "/bin"),
        (&["auth", "kind"], "pw"),
        (&["auth", "user"], "root"),
    ] {
        assert!(is_text(at(&out, path), kept), "{path:?}");
    }
}

#[test]
fn a_variant_hides_only_the_selected_arms_secrets() {
    let schema = schema();
    let read = SchemaRef::new(&schema).unwrap();
    let key_arm = map(vec![(
        "auth",
        map(vec![("kind", text("key")), ("token", text("tok"))]),
    )]);
    let out = redact(read, &key_arm, HIDDEN).unwrap();
    assert!(is_text(at(&out, &["auth", "kind"]), "key"));
    assert!(is_text(at(&out, &["auth", "token"]), HIDDEN));

    // The password arm's secret is not the key arm's: a payload key the
    // selected arm does not declare is hidden, whatever its name.
    let mixed = map(vec![(
        "auth",
        map(vec![
            ("kind", text("key")),
            ("pass", text("leak")),
            ("extra", text("also")),
        ]),
    )]);
    let out = redact(read, &mixed, HIDDEN).unwrap();
    assert!(is_text(at(&out, &["auth", "pass"]), HIDDEN));
    assert!(is_text(at(&out, &["auth", "extra"]), HIDDEN));

    // A discriminant naming no arm: nothing says what the payload is.
    let unknown = map(vec![(
        "auth",
        map(vec![("kind", text("future")), ("anything", text("x"))]),
    )]);
    let out = redact(read, &unknown, HIDDEN).unwrap();
    assert!(is_text(at(&out, &["auth", "kind"]), "future"));
    assert!(is_text(at(&out, &["auth", "anything"]), HIDDEN));
}

#[test]
fn what_the_schema_does_not_describe_is_hidden() {
    let schema = schema();
    let read = SchemaRef::new(&schema).unwrap();
    let value = map(vec![
        ("undeclared", text("maybe a secret")),
        ("tls", map(vec![("surprise", text("x")), ("ca", text("c"))])),
        // A container where the schema names a scalar.
        ("name", map(vec![("deep", text("secret"))])),
        // A union no arm accepts.
        ("either", list(vec![text("neither arm")])),
    ]);
    let out = redact(read, &value, HIDDEN).unwrap();
    assert!(is_text(at(&out, &["undeclared"]), HIDDEN));
    assert!(is_text(at(&out, &["tls", "surprise"]), HIDDEN));
    assert!(is_text(at(&out, &["tls", "ca"]), "c"));
    assert!(is_text(at(&out, &["name"]), HIDDEN));
    assert!(is_text(at(&out, &["either"]), HIDDEN));
}

#[test]
fn a_secret_that_is_null_is_hidden_too() {
    let schema = schema();
    let value = map(vec![("password", Value::null()), ("name", Value::null())]);
    let out = redact(SchemaRef::new(&schema).unwrap(), &value, HIDDEN).unwrap();
    assert!(
        is_text(at(&out, &["password"]), HIDDEN),
        "the copy does not say whether a secret was set"
    );
    assert!(at(&out, &["name"]).tag() == Ok(guatiao::Tag::GUATIAO_NULL));
}

#[test]
fn the_input_is_left_alone() {
    let schema = schema();
    let value = secret_value();
    let before = value.clone();
    let _ = redact(SchemaRef::new(&schema).unwrap(), &value, HIDDEN).unwrap();
    assert_eq!(value, before);
}

/// `{"type": ..}`.
fn typed(name: &str) -> Value {
    map(vec![("type", text(name))])
}

/// A root document declaring each `(key, schema)`, with `$defs` beside
/// them, written as another tool writes one.
fn document(fields: Vec<(&str, Value)>, defs: Vec<(&str, Value)>) -> Value {
    map(vec![
        ("type", text("object")),
        ("properties", map(fields)),
        ("$defs", map(defs)),
    ])
}

fn redacted(schema: &Value, value: &Value) -> Value {
    redact(SchemaRef::new(schema).unwrap(), value, HIDDEN).unwrap()
}

/// The marks a generator writes on an optional value, on a definition an
/// optional names, and on one arm of a union a value two arms accept.
#[test]
fn a_mark_inside_an_optional_or_a_union_arm_hides_the_value() {
    let marked = || {
        map(vec![
            ("type", text("string")),
            ("writeOnly", Value::from(true)),
        ])
    };
    let schema = document(
        vec![
            (
                "nullable",
                map(vec![("anyOf", list(vec![marked(), typed("null")]))]),
            ),
            (
                "by_ref",
                map(vec![(
                    "anyOf",
                    list(vec![
                        map(vec![("$ref", text("#/$defs/Secret"))]),
                        typed("null"),
                    ]),
                )]),
            ),
            (
                "documented",
                map(vec![
                    ("description", text("d")),
                    (
                        "allOf",
                        list(vec![map(vec![("$ref", text("#/$defs/Secret"))])]),
                    ),
                ]),
            ),
            (
                "either",
                map(vec![("anyOf", list(vec![typed("string"), marked()]))]),
            ),
        ],
        vec![("Secret", marked())],
    );
    let value = map(vec![
        ("nullable", text("hunter2")),
        ("by_ref", text("hunter2")),
        ("documented", text("hunter2")),
        ("either", text("hunter2")),
    ]);
    let out = redacted(&inline_refs(&schema).unwrap(), &value);
    for key in ["nullable", "by_ref", "documented", "either"] {
        assert!(is_text(at(&out, &[key]), HIDDEN), "{key}");
    }
}

/// Two arms accepting one value but declaring different secrets: the copy
/// hides what either would.
#[test]
fn arms_that_disagree_about_a_value_hide_it() {
    let object = |secret: bool| {
        let mut p = typed("string");
        if secret {
            p = map(vec![
                ("type", text("string")),
                ("x-sensitive", Value::from(true)),
            ]);
        }
        map(vec![
            ("type", text("object")),
            ("properties", map(vec![("p", p)])),
        ])
    };
    let schema = document(
        vec![(
            "u",
            map(vec![("anyOf", list(vec![object(false), object(true)]))]),
        )],
        vec![],
    );
    let value = map(vec![("u", map(vec![("p", text("hunter2"))]))]);
    let out = redacted(&schema, &value);
    assert!(is_text(at(&out, &["u"]), HIDDEN));
}

/// A reference not inlined may name a marked definition, so whatever sits
/// under one is hidden, a scalar included.
#[test]
fn a_value_under_a_reference_not_inlined_is_hidden() {
    let schema = document(
        vec![("pw", map(vec![("$ref", text("#/$defs/Secret"))]))],
        vec![(
            "Secret",
            map(vec![
                ("type", text("string")),
                ("writeOnly", Value::from(true)),
            ]),
        )],
    );
    let value = map(vec![("pw", text("hunter2"))]);
    assert!(is_text(at(&redacted(&schema, &value), &["pw"]), HIDDEN));
}

/// Only text names an arm. A container under the discriminant's key is
/// data nothing describes, and is hidden rather than kept.
#[test]
fn a_discriminant_that_is_not_text_is_hidden() {
    let schema = schema();
    let value = map(vec![(
        "auth",
        map(vec![("kind", map(vec![("pass", text("hunter2"))]))]),
    )]);
    let out = redacted(&schema, &value);
    assert!(is_text(at(&out, &["auth", "kind"]), HIDDEN));
}

fn unredacted(schema: &Value, submitted: &Value, stored: &Value) -> Result<Value, UnredactError> {
    unredact(SchemaRef::new(schema).unwrap(), submitted, stored, HIDDEN)
}

/// Every value the redact tests above show, as a form shows it and gives
/// it back untouched.
fn forms() -> Vec<Value> {
    vec![
        secret_value(),
        map(vec![(
            "auth",
            map(vec![("kind", text("key")), ("token", text("tok"))]),
        )]),
        map(vec![(
            "auth",
            map(vec![
                ("kind", text("key")),
                ("pass", text("leak")),
                ("extra", text("also")),
            ]),
        )]),
        map(vec![(
            "auth",
            map(vec![("kind", text("future")), ("anything", text("x"))]),
        )]),
        map(vec![
            ("undeclared", text("maybe a secret")),
            ("tls", map(vec![("surprise", text("x")), ("ca", text("c"))])),
            ("name", map(vec![("deep", text("secret"))])),
            ("either", list(vec![text("neither arm")])),
        ]),
        map(vec![("password", Value::null()), ("name", Value::null())]),
        map(vec![(
            "auth",
            map(vec![("kind", map(vec![("pass", text("hunter2"))]))]),
        )]),
    ]
}

#[test]
fn a_form_given_back_untouched_restores_the_stored_value_exactly() {
    let schema = schema();
    for (i, stored) in forms().into_iter().enumerate() {
        let form = redacted(&schema, &stored);
        let back = unredacted(&schema, &form, &stored).unwrap();
        assert_eq!(back, stored, "form {i}");
    }
}

#[test]
fn a_secret_the_person_retyped_is_kept() {
    let schema = schema();
    let stored = secret_value();
    // Edit the form: a new password and a new name, the rest as shown.
    let mut edited = Map::new();
    for entry in TryAsRef::<Map>::try_as_ref(&redacted(&schema, &stored)).unwrap() {
        edited.set(entry.key(), entry.value().clone());
    }
    edited.set("password", text("new password"));
    edited.set("name", text("renamed"));
    let form = Value::from(edited);
    let out = unredacted(&schema, &form, &stored).unwrap();
    assert!(is_text(at(&out, &["password"]), "new password"));
    assert!(is_text(at(&out, &["name"]), "renamed"));
    // The untouched secrets come from the stored value.
    for (path, back) in [
        (&["api_token"][..], "t0k3n"),
        (&["tls", "inner", "pin"], "1234"),
        (&["peers", "0", "secret"], "s1"),
        (&["peers", "1", "secret"], "s2"),
        (&["auth", "pass"], "toor"),
    ] {
        assert!(is_text(at(&out, path), back), "{path:?}");
    }
    assert_eq!(at(&out, &["tokens"]), at(&stored, &["tokens"]));
    assert_eq!(at(&out, &["either"]), at(&stored, &["either"]));
}

#[test]
fn text_equal_to_the_placeholder_where_nothing_is_secret_is_kept() {
    let schema = schema();
    let stored = secret_value();
    let form = map(vec![
        ("name", text(HIDDEN)),
        ("tls", map(vec![("ca", text(HIDDEN))])),
    ]);
    let out = unredacted(&schema, &form, &stored).unwrap();
    assert!(is_text(at(&out, &["name"]), HIDDEN));
    assert!(is_text(at(&out, &["tls", "ca"]), HIDDEN));
}

/// The refusal of placeholders nothing is stored for.
fn unpaired(keys: &[&str]) -> Result<Value, UnredactError> {
    let bound = |key: &&str| Bound {
        key: key.to_string(),
        by: None,
    };
    Err(UnredactError::Refused(keys.iter().map(bound).collect()))
}

#[test]
fn a_placeholder_with_nothing_stored_is_refused() {
    let schema = schema();
    let stored = secret_value();
    // A key the stored value lacks.
    let bare = map(vec![("name", text("srv"))]);
    let form = map(vec![("password", text(HIDDEN))]);
    assert_eq!(unredacted(&schema, &form, &bare), unpaired(&["password"]));

    // A list longer than the stored one: a peer added in the form.
    let peer = |host| map(vec![("host", text(host)), ("secret", text(HIDDEN))]);
    let form = map(vec![("peers", list(vec![peer("a"), peer("b"), peer("c")]))]);
    assert_eq!(
        unredacted(&schema, &form, &stored),
        unpaired(&["peers[2].secret"])
    );

    // Another arm: the person switched the variant but kept the mask.
    let form = map(vec![(
        "auth",
        map(vec![("kind", text("key")), ("token", text(HIDDEN))]),
    )]);
    assert_eq!(
        unredacted(&schema, &form, &stored),
        unpaired(&["auth.token"])
    );

    // A new typed secret in a position nothing is stored for is fine.
    let form = map(vec![(
        "auth",
        map(vec![("kind", text("key")), ("token", text("typed"))]),
    )]);
    let out = unredacted(&schema, &form, &stored).unwrap();
    assert!(is_text(at(&out, &["auth", "token"]), "typed"));
}

#[test]
fn a_map_or_list_where_none_is_stored_pairs_with_nothing_inside() {
    let schema = schema();
    let peer = map(vec![("host", text("a")), ("secret", text(HIDDEN))]);
    let form = map(vec![
        ("name", text("srv")),
        ("password", text(HIDDEN)),
        ("peers", list(vec![peer])),
        (
            "auth",
            map(vec![("kind", text("key")), ("token", text(HIDDEN))]),
        ),
    ]);
    let refused = || unpaired(&["password", "peers[0].secret", "auth.token"]);
    // Nothing stored at all, said either way, and something else stored.
    for stored in [Value::null(), map(vec![]), text("a"), list(vec![])] {
        assert_eq!(unredacted(&schema, &form, &stored), refused(), "{stored:?}");
    }
    // The same below the root.
    let stored = map(vec![
        ("password", text("hunter2")),
        ("peers", Value::null()),
        ("auth", text("a")),
    ]);
    assert_eq!(
        unredacted(&schema, &form, &stored),
        unpaired(&["peers[0].secret", "auth.token"])
    );
}

/// An optional record, a union with `null`.
#[test]
fn an_optional_record_stored_as_null_refuses_a_placeholder_inside_it() {
    let secret = map(vec![
        ("type", text("string")),
        ("x-sensitive", Value::from(true)),
    ]);
    let record = map(vec![
        ("type", text("object")),
        ("properties", map(vec![("pass", secret)])),
    ]);
    let schema = map(vec![
        ("type", text("object")),
        (
            "properties",
            map(vec![(
                "login",
                map(vec![(
                    "anyOf",
                    list(vec![record, map(vec![("type", text("null"))])]),
                )]),
            )]),
        ),
    ]);
    let stored = map(vec![("login", Value::null())]);
    let form = |pass| map(vec![("login", map(vec![("pass", text(pass))]))]);
    assert_eq!(
        unredacted(&schema, &form(HIDDEN), &stored),
        unpaired(&["login.pass"])
    );
    assert_eq!(
        unredacted(&schema, &form("typed"), &stored).unwrap(),
        form("typed")
    );
    assert_eq!(unredacted(&schema, &stored, &stored).unwrap(), stored);
}

#[test]
fn a_subtree_hidden_for_lack_of_a_description_comes_back_whole() {
    let schema = schema();
    let stored = map(vec![
        ("undeclared", map(vec![("a", text("b"))])),
        ("either", list(vec![text("neither arm")])),
    ]);
    let form = map(vec![("undeclared", text(HIDDEN)), ("either", text(HIDDEN))]);
    let out = unredacted(&schema, &form, &stored).unwrap();
    assert_eq!(out, stored);
    // Retyped as a new tree, it is kept.
    let form = map(vec![("undeclared", map(vec![("c", text("d"))]))]);
    let out = unredacted(&schema, &form, &stored).unwrap();
    assert_eq!(out, form);
}

/// Lists in lists, a variant in a list, an optional and an `allOf`.
#[test]
fn nested_lists_variants_optionals_and_all_of_are_paired() {
    let marked = || {
        map(vec![
            ("type", text("string")),
            ("writeOnly", Value::from(true)),
        ])
    };
    let object = |fields: Vec<(&str, Value)>| {
        map(vec![("type", text("object")), ("properties", map(fields))])
    };
    let schema = document(
        vec![
            (
                "grid",
                map(vec![
                    ("type", text("array")),
                    (
                        "items",
                        map(vec![("type", text("array")), ("items", marked())]),
                    ),
                ]),
            ),
            (
                "nullable",
                map(vec![("anyOf", list(vec![marked(), typed("null")]))]),
            ),
            (
                "documented",
                map(vec![
                    ("description", text("d")),
                    ("allOf", list(vec![marked()])),
                ]),
            ),
            (
                "rows",
                map(vec![
                    ("type", text("array")),
                    (
                        "items",
                        object(vec![
                            ("id", typed("string")),
                            ("inner", object(vec![("pw", marked())])),
                        ]),
                    ),
                ]),
            ),
        ],
        vec![],
    );
    let stored = map(vec![
        (
            "grid",
            list(vec![
                list(vec![text("a"), text("b")]),
                list(vec![text("c")]),
            ]),
        ),
        ("nullable", text("n")),
        ("documented", text("d")),
        (
            "rows",
            list(vec![
                map(vec![
                    ("id", text("1")),
                    ("inner", map(vec![("pw", text("p1"))])),
                ]),
                map(vec![
                    ("id", text("2")),
                    ("inner", map(vec![("pw", text("p2"))])),
                ]),
            ]),
        ),
    ]);
    let form = redacted(&schema, &stored);
    assert!(is_text(at(&form, &["grid", "1", "0"]), HIDDEN));
    assert!(is_text(at(&form, &["rows", "1", "inner", "pw"]), HIDDEN));
    assert_eq!(unredacted(&schema, &form, &stored).unwrap(), stored);

    // The person drops the first row: the second is still shown as it was, so
    // it takes its own secret.
    let shifted = map(vec![(
        "rows",
        list(vec![map(vec![
            ("id", text("2")),
            ("inner", map(vec![("pw", text(HIDDEN))])),
        ])]),
    )]);
    let out = unredacted(&schema, &shifted, &stored).unwrap();
    assert!(is_text(at(&out, &["rows", "0", "inner", "pw"]), "p2"));

    // An optional set in the form but stored null: nothing to put back.
    let unset = map(vec![("nullable", Value::null())]);
    let form = map(vec![("nullable", text(HIDDEN))]);
    assert_eq!(unredacted(&schema, &form, &unset), Ok(unset.clone()));
}
