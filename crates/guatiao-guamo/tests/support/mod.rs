// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A dialect as a caller would write it.

use guamo::Dialect;
use guamo::dialect::{HostRule, KeyCase, OptionKind};

/// A remote desktop with a schema: keys lower-cased, `+` a space, a host unless a path follows.
pub struct Desktop;

impl Dialect for Desktop {
    fn host(&self) -> HostRule {
        HostRule::UnlessPath
    }
    fn key_case(&self) -> KeyCase {
        KeyCase::Lower
    }
    fn plus_is_space(&self) -> bool {
        true
    }
    fn option(&self, key: &str) -> OptionKind {
        match key {
            "view-only" | "quality" | "test" => OptionKind::Plain,
            "api-key" => OptionKind::Secret,
            _ => OptionKind::Undeclared,
        }
    }
}
