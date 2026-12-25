// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A shelf built before its kind grew: it knows nothing of `capacity` or
//! `put_many`, and packs one item at a time.

use guatiao::Provider;
use guatiao::library::{Object, ProviderError};
use shelf_kind_born::{Basket, Shelf};

/// What the shelf holds.
const ITEMS: [&str; 3] = ["apple", "pear", "fig"];

/// A shelf of fruit.
#[derive(Default, Provider)]
#[provider(Shelf)]
pub struct Pantry;

impl Shelf for Pantry {
    fn count(&self) -> u64 {
        ITEMS.len() as u64
    }

    fn pack(&self, mut basket: Object<dyn Basket>) -> Result<u64, ProviderError> {
        for item in ITEMS {
            basket.put(item)?;
            basket.put(item)?;
        }
        Ok(2 * ITEMS.len() as u64)
    }
}

guatiao::providers!(Pantry);
