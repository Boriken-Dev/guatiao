// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A kind that grew by a slot taking and answering a type of its own and
//! lent an object. A description says `value` and `lent` there, so the
//! hashes it carries cannot be computed again from it: a reader takes them
//! as the kind's author wrote them. The committed description,
//! `vectors/typed_generations.kinds.json`, is what other languages' readers
//! are tested on:
//!
//! ```text
//! GUATIAO_WRITE_HEADER=1 cargo test -p guatiao --features provider --test typed_generations
//! ```

#![cfg(feature = "provider")]

use std::path::PathBuf;

use guatiao::library::kind::{Describe, kind_document};
use guatiao::library::{Kind, ProviderError};
use guatiao::{FromValue, Status, ToValue};

/// What is read.
#[derive(Debug, Clone, PartialEq, ToValue, FromValue)]
pub struct Reading {
    pub shelf: String,
}

/// Answers a desk's questions.
#[guatiao::kind(object)]
pub trait Clerk: Send + Sync {
    /// Who it is.
    fn name(&self) -> String;
}

/// Reads for a caller. Born with nothing a description loses.
#[guatiao::kind]
pub trait Desk: Send + Sync {
    /// Which desk it is.
    fn label(&self) -> String;
    /// Reads with a clerk to ask.
    #[guatiao(since = 1)]
    fn read(&self, what: Reading, clerk: &dyn Clerk) -> Result<Reading, ProviderError> {
        let _ = (what, clerk);
        Err(ProviderError::new(
            Status::GUATIAO_ERR_UNSUPPORTED,
            "this desk does not read",
        ))
    }
}

const KINDS: &[Describe] = &[<dyn Desk as Kind>::describe];

#[test]
fn the_committed_description_is_what_this_build_describes() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/vectors/typed_generations.kinds.json");
    let mut fresh = kind_document(KINDS);
    fresh.push('\n');
    if std::env::var_os("GUATIAO_WRITE_HEADER").is_some() {
        std::fs::write(&path, &fresh).expect("the description is written");
    }
    let committed = std::fs::read_to_string(&path).expect("the description is committed");
    assert!(
        committed == fresh,
        "the committed description is not what this build describes. Regenerate it:\n  \
         GUATIAO_WRITE_HEADER=1 cargo test -p guatiao --features provider --test typed_generations"
    );
}
