// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `x-weakens`: a field names what it gives up, and `weakened` lists the
//! marked fields a configuration gives a matching value.

use guatiao::schema::build::{FieldBuilder, KindBuilder, SchemaBuilder};
use guatiao::schema::read::SchemaRef;
use guatiao::schema::validate::validate_map;
use guatiao::schema::{Weakens, inline_refs, weakened, weakened_value_in};
use guatiao::value::alloc::Alloc;
use guatiao::value::convert::TryAsRef;
use guatiao::{List, Map, Text, Value};

fn schema() -> Value {
    let nested = KindBuilder::map(vec![
        FieldBuilder::new("cap", KindBuilder::int())
            .weakens(Weakens::new("the cap is lifted").when_above(64)),
    ]);
    SchemaBuilder::new()
        .field(
            FieldBuilder::new(
                "isolation",
                KindBuilder::enumeration(&[("shipped", "Shipped"), ("inherit", "Inherit")]),
            )
            .weakens(Weakens::new("shares the host's interpreter").when_equals("inherit")),
        )
        .field(
            FieldBuilder::new("plain", KindBuilder::bool())
                .weakens(Weakens::new("plain text beyond loopback").when_equals(true)),
        )
        .field(FieldBuilder::new("always", KindBuilder::string()).weakens(Weakens::new("any use")))
        .field(FieldBuilder::new("limits", nested))
        .field(FieldBuilder::new("quiet", KindBuilder::string()))
        .finish()
        .expect("it builds")
}

fn map(entries: &[(&str, Value)]) -> Value {
    let mut m = Map::new();
    for (k, v) in entries {
        m.set(k, v.clone());
    }
    m.into()
}

fn listed(schema: &Value, config: &Value) -> Vec<(String, String)> {
    weakened(SchemaRef::new(schema).unwrap(), config)
        .unwrap()
        .into_iter()
        .map(|w| (w.key(), w.text))
        .collect()
}

#[test]
fn the_mark_round_trips_through_the_builder_and_the_reader() {
    let s = schema();
    let schema = SchemaRef::new(&s).unwrap();
    let w = schema.find("isolation").unwrap().weakens().unwrap();
    assert_eq!(w.text(), "shares the host's interpreter");
    assert!(w.when().is_some());
    assert!(
        schema
            .find("always")
            .unwrap()
            .weakens()
            .unwrap()
            .when()
            .is_none()
    );
    assert!(schema.find("quiet").unwrap().weakens().is_none());
    // An annotation: validation refuses nothing for it.
    let config = map(&[("isolation", Text::from("inherit").into())]);
    validate_map(schema, &config).unwrap();
}

#[test]
fn nothing_is_listed_for_a_configuration_that_gives_nothing() {
    assert!(listed(&schema(), &Map::new().into()).is_empty());
}

#[test]
fn a_matching_value_is_listed_and_a_non_matching_one_is_not() {
    let s = schema();
    let inherit = map(&[("isolation", Text::from("inherit").into())]);
    assert_eq!(
        listed(&s, &inherit),
        [("isolation".into(), "shares the host's interpreter".into())]
    );
    let shipped = map(&[("isolation", Text::from("shipped").into())]);
    assert!(listed(&s, &shipped).is_empty());

    let plain = map(&[("plain", true.into()), ("quiet", Text::from("x").into())]);
    assert_eq!(
        listed(&s, &plain),
        [("plain".into(), "plain text beyond loopback".into())]
    );
    assert!(listed(&s, &map(&[("plain", false.into())])).is_empty());
}

#[test]
fn a_mark_without_when_matches_any_given_value() {
    let got = listed(&schema(), &map(&[("always", Text::from("").into())]));
    assert_eq!(got, [("always".into(), "any use".into())]);
}

#[test]
fn a_nested_field_is_listed_under_its_path_and_in_path_order() {
    let s = schema();
    let config = map(&[
        ("plain", true.into()),
        ("limits", map(&[("cap", 65.into())])),
        ("always", Text::from("x").into()),
    ]);
    let keys: Vec<String> = listed(&s, &config).into_iter().map(|(k, _)| k).collect();
    assert_eq!(keys, ["always", "limits.cap", "plain"]);
    let at_cap = map(&[("limits", map(&[("cap", 64.into())]))]);
    assert!(listed(&s, &at_cap).is_empty());
}

#[test]
fn an_unknown_key_is_not_listed_and_a_value_is_never_quoted() {
    let s = schema();
    let config = map(&[("nowhere", Text::from("inherit").into())]);
    assert!(listed(&s, &config).is_empty());
    let found = weakened_value_in(
        SchemaRef::new(&s).unwrap(),
        &map(&[("isolation", Text::from("inherit").into())]),
        Alloc::rust(),
    )
    .unwrap();
    let list = TryAsRef::<List>::try_as_ref(&found).unwrap();
    assert_eq!(list.len(), 1);
    let entry = TryAsRef::<Map>::try_as_ref(&list[0]).unwrap();
    let mut keys: Vec<&str> = entry.iter().map(|e| e.key()).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["key", "path", "text"]);
}

#[test]
fn a_mark_under_a_ref_is_found_once_refs_are_inlined() {
    let s = schema();
    let inlined = inline_refs(&s).unwrap();
    let config = map(&[("plain", true.into())]);
    assert_eq!(listed(&inlined, &config).len(), 1);
}
