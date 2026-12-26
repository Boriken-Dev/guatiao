// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A kind that grew: [`Shelf`] and the [`Basket`] a host hands it, as they
//! are after each gained a slot in generation 1. `shelf_kind_born` is the
//! same kinds as they were born; a host or a library built against either
//! works with one built against the other.
//!
//! A slot of generation 1 has a default body, which a caller runs when the
//! other side was built before the slot existed. [`Basket::put_many`]'s
//! default puts the items in one at a time, which is the same answer;
//! [`Shelf::capacity`]'s default, 0, is no answer at all, so a caller asks
//! [`ShelfOffers::has_slot`] first.
//!
//! Both kinds are `wrapper` kinds: an implementation states the slots it
//! offers with `impl ShelfOffers for Mine {}`, or passes calls on to another
//! shelf through [`ShelfWrapper`].

use guatiao::library::{Object, ProviderError};

/// Where a shelf puts what it packs: implemented by the HOST and handed
/// over, the library owning it from the call on.
#[guatiao::kind(object, wrapper)]
pub trait Basket: Send {
    /// One item, put in.
    fn put(&mut self, item: &str) -> Result<(), ProviderError>;
    /// `times` of one item, put in at once. A basket built before the kind
    /// grew has no slot for it, and this body puts them in one at a time.
    #[guatiao(since = 1)]
    fn put_many(&mut self, item: &str, times: u64) -> Result<(), ProviderError> {
        for _ in 0..times {
            self.put(item)?;
        }
        Ok(())
    }
}

/// A shelf of items.
#[guatiao::kind(wrapper)]
pub trait Shelf: Send + Sync {
    /// How many kinds of item it holds.
    fn count(&self) -> u64;
    /// Packs two of each item into the basket the caller hands over,
    /// answering how many went in.
    fn pack(&self, basket: Object<dyn Basket>) -> Result<u64, ProviderError>;
    /// How many items it has room for. A shelf built before the kind grew
    /// has no slot for it, and this body answers 0, which is no answer:
    /// ask `has_slot(ShelfSlot::Capacity)` first.
    #[guatiao(since = 1)]
    fn capacity(&self) -> u64 {
        0
    }
}

/// The kinds a host starts from: the shelf, and the basket it takes.
pub const KINDS: &[guatiao::library::kind::Describe] =
    &[<dyn Shelf as guatiao::library::Kind>::describe];
