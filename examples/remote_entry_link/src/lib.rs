// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A provider library that depends on `guatiao-source-remote` and writes
//! its own entry. It links only while that crate's rlib exports no C
//! symbol, which `crates/guatiao-source-remote/tests/entry_link.rs`
//! checks by building it alone.

use greeter_kind::Counter;
use guatiao_source_remote::LinkOptions;

/// Uses the dependency so it is linked.
#[derive(Default, guatiao::Provider)]
#[provider(Counter)]
pub struct C;

impl Counter for C {
    fn count(&self) -> i64 {
        core::mem::size_of::<LinkOptions>() as i64
    }
}

guatiao::providers!(C);
