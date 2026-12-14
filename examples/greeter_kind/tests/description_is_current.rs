// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The committed kind description, `include/greeter_kind.kinds.json`, is
//! what this build describes: every kind of the crate as data, which a
//! binding loads, or a generator reads, instead of declaring the kinds
//! again. Written beside the header, with the same switch:
//!
//! ```text
//! GUATIAO_WRITE_HEADER=1 cargo test -p greeter_kind --test description_is_current
//! ```

use std::path::PathBuf;

use greeter_kind::{
    Counter, CounterVtable, Greeter, GreeterVtable, ListenerVtable, Wide, WideVtable,
};
use guatiao::Alloc;
use guatiao::library::Kind;
use guatiao::library::kind::kind_document;
use guatiao_serde::Presentation;
use guatiao_serde::text::json;

/// The crate's kinds as one document: the three that start it, and every
/// object kind they reach.
fn rendered() -> String {
    let document = kind_document(&[
        <dyn Greeter as Kind>::describe,
        <dyn Counter as Kind>::describe,
        <dyn Wide as Kind>::describe,
    ]);
    let value = json::from_str(&document, Alloc::rust(), Presentation::new())
        .expect("a kind's description is JSON");
    let mut text = json::to_string_pretty(&value, Presentation::new()).expect("written");
    text.push('\n');
    text
}

#[test]
fn the_committed_description_is_what_this_build_describes() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("include/greeter_kind.kinds.json");
    let fresh = rendered();
    if std::env::var_os("GUATIAO_WRITE_HEADER").is_some() {
        std::fs::write(&path, &fresh).expect("the description is written beside the header");
    }
    let committed = std::fs::read_to_string(&path).expect("the kind description is committed");
    assert!(
        committed == fresh,
        "the committed kind description is not what this build describes. Regenerate it:\n  \
         GUATIAO_WRITE_HEADER=1 cargo test -p greeter_kind --test description_is_current"
    );
}

#[test]
fn a_description_carries_the_hash_the_header_defines() {
    for (description, hash) in [
        (GreeterVtable::description(), GreeterVtable::FLOOR_HASH),
        (ListenerVtable::description(), ListenerVtable::FLOOR_HASH),
        (CounterVtable::description(), CounterVtable::FLOOR_HASH),
    ] {
        assert!(
            description.contains(&format!("\"floor_hash\":{hash},")),
            "{description}"
        );
    }
    // An object kind named by another is named as its own kind says.
    let greeter = GreeterVtable::description();
    assert!(
        greeter.contains(
            "{\"name\":\"listener\",\"type\":\"object\",\"kind\":\"listener\",\"pass\":\"taken\"}"
        ),
        "{greeter}"
    );
    assert!(greeter.contains("\"answer\":{\"type\":\"object\",\"kind\":\"conversation\"}"));
    assert!(greeter.contains("{\"name\":\"config\",\"type\":\"map\",\"pass\":\"lent\"}"));
}

/// The number of every `*_FLOOR_HASH` the header defines.
fn header_floor_hashes(header: &str) -> Vec<u64> {
    header
        .lines()
        .filter_map(|line| line.strip_prefix("#define "))
        .filter_map(|rest| {
            let (name, number) = rest.split_once(' ')?;
            name.ends_with("_FLOOR_HASH")
                .then(|| number.trim().parse().expect("a floor hash is a number"))
        })
        .collect()
}

/// The header's floor hashes that `document`, compact or pretty-printed, does not carry.
fn missing_from(document: &str, header: &str) -> Vec<u64> {
    let document: String = document.chars().filter(|c| !c.is_whitespace()).collect();
    header_floor_hashes(header)
        .into_iter()
        .filter(|hash| !document.contains(&format!("\"floor_hash\":{hash},")))
        .collect()
}

#[test]
fn every_kind_the_header_declares_is_described() {
    let header = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("include/greeter_kind.h"),
    )
    .expect("the header is committed");
    assert!(!header_floor_hashes(&header).is_empty());
    assert_eq!(missing_from(&rendered(), &header), Vec::<u64>::new());
    // Starting kinds that leave one out are reported by its hash.
    assert_eq!(
        missing_from(
            &kind_document(&[
                <dyn Greeter as Kind>::describe,
                <dyn Counter as Kind>::describe
            ]),
            &header
        ),
        vec![u64::from(WideVtable::FLOOR_HASH)]
    );
}
