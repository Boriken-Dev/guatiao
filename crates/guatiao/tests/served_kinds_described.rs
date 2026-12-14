// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `undescribed_kinds`: the kinds a provider serves that a kind
//! description document leaves out.

#![cfg(feature = "provider")]

use greeter_kind::{Counter, Wide};
use guatiao::Provider;
use guatiao::library::Kind;
use guatiao::library::ProviderError;
use guatiao::library::kind::{ProviderDecl, kind_document, undescribed_kinds};

#[derive(Default, Provider)]
#[provider(Counter, Wide)]
struct Both;

impl Counter for Both {
    fn count(&self) -> i64 {
        1
    }
}

impl Wide for Both {
    fn echo_i64(&self, x: i64) -> Result<i64, ProviderError> {
        Ok(x)
    }
    fn echo_u64(&self, x: u64) -> Result<u64, ProviderError> {
        Ok(x)
    }
}

#[test]
fn a_document_of_the_crates_kinds_describes_every_kind_served() {
    let document = kind_document(greeter_kind::KINDS);
    let missing = undescribed_kinds(&document, Both::KINDS).unwrap();
    assert!(missing.is_empty(), "undescribed: {missing:?}");
}

#[test]
fn a_document_missing_a_served_kind_names_it() {
    let document = kind_document(&[<dyn Counter as Kind>::describe]);
    assert_eq!(undescribed_kinds(&document, Both::KINDS).unwrap(), ["wide"]);
}

#[test]
fn what_is_not_a_document_is_refused() {
    assert!(undescribed_kinds("not json", Both::KINDS).is_err());
}
