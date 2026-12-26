// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A shelf built after its kind grew: it offers `capacity`, and packs
//! through `put_many`, which a basket built before the kind grew lacks:
//! there the slot's default body puts the items in one at a time.

use guatiao::Provider;
use guatiao::library::{Object, ProviderError};
use shelf_kind::{Basket, Shelf, ShelfOffers};

/// What the shelf holds.
const ITEMS: [&str; 3] = ["apple", "pear", "fig"];

/// A shelf of fruit.
#[derive(Default, Provider)]
#[provider(Shelf)]
pub struct Pantry;

impl ShelfOffers for Pantry {}

impl Shelf for Pantry {
    fn count(&self) -> u64 {
        ITEMS.len() as u64
    }

    fn pack(&self, mut basket: Object<dyn Basket>) -> Result<u64, ProviderError> {
        for item in ITEMS {
            basket.put_many(item, 2)?;
        }
        Ok(2 * ITEMS.len() as u64)
    }

    fn capacity(&self) -> u64 {
        12
    }
}

guatiao::providers!(Pantry);
