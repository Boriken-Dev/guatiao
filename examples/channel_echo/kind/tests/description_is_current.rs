// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The committed description, `include/channel_echo.kinds.json`, is what
//! this build describes: the echo kind with the two channel kinds it
//! reaches, one document the other languages' generators read.
//!
//! ```text
//! GUATIAO_WRITE_HEADER=1 cargo test -p channel_echo_kind --test description_is_current
//! ```

use std::path::PathBuf;

use channel_echo_kind::{ChannelEcho, ChannelEchoVtable};
use guatiao::Alloc;
use guatiao::library::Kind;
use guatiao::library::kind::kind_document;
use guatiao_serde::Presentation;
use guatiao_serde::text::json;

fn rendered() -> String {
    let document = kind_document(&[<dyn ChannelEcho as Kind>::describe]);
    let value = json::from_str(&document, Alloc::rust(), Presentation::new())
        .expect("a kind's description is JSON");
    let mut text = json::to_string_pretty(&value, Presentation::new()).expect("written");
    text.push('\n');
    text
}

#[test]
fn the_committed_description_is_what_this_build_describes() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("include/channel_echo.kinds.json");
    let fresh = rendered();
    if std::env::var_os("GUATIAO_WRITE_HEADER").is_some() {
        std::fs::write(&path, &fresh).expect("the description is written beside the header");
    }
    let committed = std::fs::read_to_string(&path).expect("the description is committed");
    assert!(
        committed == fresh,
        "the committed description is not what this build describes. Regenerate it:\n  \
         GUATIAO_WRITE_HEADER=1 cargo test -p channel_echo_kind --test description_is_current"
    );
}

#[test]
fn start_takes_a_sink_and_answers_a_channel() {
    let echo = ChannelEchoVtable::description();
    assert!(
        echo.contains(
            "{\"name\":\"sink\",\"type\":\"object\",\"kind\":\"channel_sink\",\"pass\":\"taken\"}"
        ),
        "{echo}"
    );
    assert!(
        echo.contains("\"answer\":{\"type\":\"object\",\"kind\":\"channel\"}"),
        "{echo}"
    );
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
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("include/channel_echo.h"),
    )
    .expect("the header is committed");
    assert_eq!(header_floor_hashes(&header).len(), 1);
    assert_eq!(missing_from(&rendered(), &header), Vec::<u64>::new());
    // With no starting kind the echo's hash is reported.
    assert_eq!(
        missing_from(&kind_document(&[]), &header),
        vec![u64::from(ChannelEchoVtable::FLOOR_HASH)]
    );
}
