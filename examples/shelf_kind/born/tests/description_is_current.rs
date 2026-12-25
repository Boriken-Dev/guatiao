// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The committed kind description, `include/shelf_kind.kinds.json`, is
//! what this build describes:
//!
//! ```text
//! GUATIAO_WRITE_HEADER=1 cargo test -p shelf_kind_born --test description_is_current
//! ```

use std::path::PathBuf;

use guatiao::Alloc;
use guatiao::library::kind::kind_document;
use guatiao_serde::Presentation;
use guatiao_serde::text::json;

fn rendered() -> String {
    let document = kind_document(shelf_kind_born::KINDS);
    let value = json::from_str(&document, Alloc::rust(), Presentation::new())
        .expect("a kind's description is JSON");
    let mut text = json::to_string_pretty(&value, Presentation::new()).expect("written");
    text.push('\n');
    text
}

#[test]
fn the_committed_description_is_what_this_build_describes() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("include/shelf_kind.kinds.json");
    let fresh = rendered();
    if std::env::var_os("GUATIAO_WRITE_HEADER").is_some() {
        std::fs::write(&path, &fresh).expect("the description is written beside the header");
    }
    let committed = std::fs::read_to_string(&path).expect("the kind description is committed");
    assert!(
        committed == fresh,
        "the committed kind description is not what this build describes. Regenerate it:\n           GUATIAO_WRITE_HEADER=1 cargo test -p shelf_kind_born --test description_is_current"
    );
}
