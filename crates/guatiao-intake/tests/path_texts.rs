// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The walk over a value's string leaves: each reported with a path that
//! parses and reaches the same leaf again, whatever the keys are called.

use guatiao::{Buffer, List, Map, Value};
use guatiao_intake::path;

fn texts(value: &Value) -> Vec<(String, String)> {
    let mut out = Vec::new();
    path::visit_texts(value, |at, text| {
        out.push((at.to_string(), text.to_string()))
    });
    out
}

fn sample() -> Value {
    let mut odd = Map::new();
    odd.set("a.b", "dotted");
    odd.set("0", "digits");
    odd.set("", "empty key");
    odd.set("q\"uote", "quote");
    odd.set("[x]", "bracket");
    odd.set("n", 5);
    odd.set("bytes", Buffer::new(&[1, 2]));
    odd.set("null", Value::null());
    let mut inner = List::new();
    inner.push("first");
    let mut deep = List::new();
    deep.push("deep");
    inner.push(deep);
    let mut root = Map::new();
    root.set("odd", odd);
    root.set("list", inner);
    root.set("top", "top");
    Value::from(root)
}

#[test]
fn every_leaf_is_reported_with_a_path_that_reaches_it_again() {
    let value = sample();
    let seen = texts(&value);
    assert_eq!(seen.len(), 8);
    for (at, text) in &seen {
        let found = path::get(
            &value,
            path::parse(at).unwrap_or_else(|e| panic!("{at}: {e}")),
        );
        assert_eq!(
            found.and_then(|v| <&str>::try_from(v).ok()),
            Some(text.as_str()),
            "{at}"
        );
    }
    let paths: Vec<&str> = seen.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(
        paths,
        [
            "odd[a.b]",
            "odd.0",
            "odd[\"\"]",
            "odd.q\"uote",
            "odd[\"[x]\"]",
            "list[0]",
            "list[1][0]",
            "top",
        ]
    );
}

#[test]
fn a_root_string_has_the_empty_path() {
    assert_eq!(texts(&Value::from("x")), [(String::new(), "x".to_string())]);
    assert!(texts(&Value::from(5)).is_empty());
}

#[test]
fn texts_are_replaced_in_place_by_path() {
    let mut value = sample();
    path::map_texts(&mut value, |at, text| {
        (at.starts_with("odd")).then(|| format!("<{}>", text.len()))
    })
    .unwrap();
    let seen = texts(&value);
    assert_eq!(seen[0].1, "<6>");
    assert_eq!(seen[5].1, "first");
    assert_eq!(seen.last().unwrap().1, "top");
    // Everything that is not text is as it was.
    let n = path::get(&value, path::parse("odd.n").unwrap()).unwrap();
    assert_eq!(i64::try_from(n).unwrap(), 5);
}

#[test]
fn a_tree_of_any_depth_is_walked_without_recursion() {
    let mut value = Value::from("bottom");
    for _ in 0..100_000 {
        let mut l = List::new();
        l.push(value);
        value = Value::from(l);
    }
    let mut n = 0;
    path::visit_texts(&value, |at, _| n += at.len());
    assert!(n > 0);
    // Dropping a tree this deep is the value model's own concern; leak
    // nothing that would hide a failure here, and keep the test small.
    core::mem::forget(value);
}
