// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A `ProviderError` is built with one constructor per status, and read
//! back with the matching predicate.

use guatiao::Status;
use guatiao::library::ProviderError;

#[test]
fn each_constructor_carries_its_status_and_message() {
    let cases: [(fn(&str) -> ProviderError, Status); 7] = [
        (ProviderError::unsupported, Status::GUATIAO_ERR_UNSUPPORTED),
        (ProviderError::not_found, Status::GUATIAO_ERR_NOT_FOUND),
        (ProviderError::bad_value, Status::GUATIAO_ERR_BAD_VALUE),
        (ProviderError::busy, Status::GUATIAO_ERR_BUSY),
        (ProviderError::gone, Status::GUATIAO_ERR_GONE),
        (ProviderError::refused, Status::GUATIAO_ERR_REFUSED),
        (ProviderError::internal, Status::GUATIAO_ERR_INTERNAL),
    ];
    for (make, status) in cases {
        let e = make("words");
        assert_eq!(e.status, status);
        assert_eq!(e.message(), "words");
    }
}

#[test]
fn each_predicate_is_true_for_its_own_status_only() {
    let predicates: [fn(&ProviderError) -> bool; 7] = [
        ProviderError::is_unsupported,
        ProviderError::is_not_found,
        ProviderError::is_bad_value,
        ProviderError::is_busy,
        ProviderError::is_gone,
        ProviderError::is_refused,
        ProviderError::is_internal,
    ];
    let makers: [fn(&str) -> ProviderError; 7] = [
        ProviderError::unsupported,
        ProviderError::not_found,
        ProviderError::bad_value,
        ProviderError::busy,
        ProviderError::gone,
        ProviderError::refused,
        ProviderError::internal,
    ];
    for (i, make) in makers.iter().enumerate() {
        let e = make("");
        for (j, is) in predicates.iter().enumerate() {
            assert_eq!(is(&e), i == j, "constructor {i}, predicate {j}");
        }
    }
    assert!(!ProviderError::none().is_unsupported());
    assert!(!ProviderError::from(Status::GUATIAO_ERR_ALLOC).is_internal());
}
