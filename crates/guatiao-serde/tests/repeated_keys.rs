// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A key repeated in one map is refused by every reader, and a repeat that
//! is only a coincidence of names across maps is not.

use std::collections::HashMap;

use guatiao::{Alloc, FromValue, ToValue, Value};
use guatiao_serde::{Presentation, ValueSeed};
use serde::de::DeserializeSeed;

const REPEATED: &str = r#"{"a":1,"b":{"x":1},"a":2}"#;

#[derive(ToValue, FromValue, Debug, PartialEq)]
struct Pair {
    a: u8,
    b: u8,
}

fn how() -> Presentation {
    Presentation::new()
}

/// A document of `n` distinct keys followed by the first one again.
fn wide(n: usize) -> String {
    let mut text = String::from("{");
    for i in 0..n {
        text.push_str(&format!("\"k{i}\":{i},"));
    }
    text.push_str("\"k0\":0}");
    text
}

#[cfg(feature = "json")]
mod json {
    use super::*;
    use guatiao_serde::text::{Error, json};

    /// The refusal is the format's, says what happened, and quotes no key.
    fn assert_refused(r: Result<impl core::fmt::Debug, Error>) {
        match r {
            Err(Error::Syntax {
                position, detail, ..
            }) => {
                assert!(detail.contains("a key repeated in its map"), "{detail}");
                assert!(!detail.contains("\"a\""), "{detail}");
                assert!(position.is_some(), "a position: {detail}");
            }
            other => panic!("expected a syntax refusal: {other:?}"),
        }
    }

    #[test]
    fn a_tree_refuses_a_repeat() {
        assert_refused(json::from_str(REPEATED, Alloc::rust(), how()));
        assert_refused(json::from_str(&wide(40), Alloc::rust(), how()));
    }

    #[test]
    fn the_key_is_not_quoted() {
        let secret = r#"{"hunter2-SECRET":1,"hunter2-SECRET":2}"#;
        match json::from_str(secret, Alloc::rust(), how()) {
            Err(e) => assert!(!e.to_string().contains("hunter2"), "{e}"),
            Ok(v) => panic!("read {v:?}"),
        }
        match json::from_str_as::<Value>(secret, how()) {
            Err(e) => assert!(!e.to_string().contains("hunter2"), "{e}"),
            Ok(v) => panic!("read {v:?}"),
        }
    }

    #[test]
    fn a_walk_into_any_type_refuses_a_repeat() {
        assert_refused(json::from_str_as::<Value>(REPEATED, how()));
        assert_refused(json::from_str_as::<Value>(&wide(40), how()));
        assert_refused(json::from_str_as::<HashMap<String, u8>>(
            r#"{"a":1,"a":2}"#,
            how(),
        ));
        assert_refused(json::from_str_as::<Pair>(r#"{"a":1,"b":2,"a":3}"#, how()));
        assert_refused(json::from_str_as::<Pair>(r#"{"a":1,"a":3,"b":2}"#, how()));
    }

    #[test]
    fn a_visitor_refuses_a_repeat() {
        let mut sink = guatiao::value::visit::TreeSink::new();
        match json::visit_str(REPEATED, &mut sink, how()) {
            Err(guatiao_serde::BridgeError::Format(Error::Syntax { detail, .. })) => {
                assert!(detail.contains("a key repeated"), "{detail}");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_nested_map_may_repeat_its_parents_key_and_siblings_share_keys() {
        for doc in [
            r#"{"a":{"a":{"a":1}}}"#,
            r#"[{"a":1},{"a":2}]"#,
            r#"{"x":{"a":1},"y":{"a":2}}"#,
        ] {
            json::from_str(doc, Alloc::rust(), how()).expect(doc);
            json::from_str_as::<Value>(doc, how()).expect(doc);
        }
        assert_eq!(
            json::from_str_as::<Pair>(r#"{"a":1,"b":2}"#, how()).unwrap(),
            Pair { a: 1, b: 2 }
        );
    }

    /// The map's first key counts as a key already seen.
    #[test]
    fn the_first_key_counts() {
        assert_refused(json::from_str(r#"{"a":1,"a":2}"#, Alloc::rust(), how()));
    }
}

/// Any serde format reaches the same loops: MessagePack through the seed.
#[test]
fn messagepack_refuses_a_repeat() {
    // A map of two entries, both keyed "a": 0x82 0xa1 'a' 0x01 0xa1 'a' 0x02.
    let packed = [0x82u8, 0xa1, b'a', 0x01, 0xa1, b'a', 0x02];
    let mut de = rmp_serde::Deserializer::new(&packed[..]);
    let err = ValueSeed::new(Alloc::rust())
        .deserialize(&mut de)
        .expect_err("a repeated key");
    assert!(err.to_string().contains("a key repeated"), "{err}");

    let distinct = [0x82u8, 0xa1, b'a', 0x01, 0xa1, b'b', 0x02];
    let mut de = rmp_serde::Deserializer::new(&distinct[..]);
    ValueSeed::new(Alloc::rust())
        .deserialize(&mut de)
        .expect("distinct keys");
}
