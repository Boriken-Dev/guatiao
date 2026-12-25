// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The kinds of `shelf_kind` as they were born, before either grew: what
//! a host or a library built then compiles against. Their tables, hashes,
//! header and description are those of generation 0 of `shelf_kind`'s.

use guatiao::library::{Object, ProviderError};

/// Where a shelf puts what it packs: implemented by the HOST and handed
/// over, the library owning it from the call on.
#[guatiao::kind(object)]
pub trait Basket: Send {
    /// One item, put in.
    fn put(&mut self, item: &str) -> Result<(), ProviderError>;
}

/// A shelf of items.
#[guatiao::kind]
pub trait Shelf: Send + Sync {
    /// How many kinds of item it holds.
    fn count(&self) -> u64;
    /// Packs two of each item into the basket the caller hands over,
    /// answering how many went in.
    fn pack(&self, basket: Object<dyn Basket>) -> Result<u64, ProviderError>;
}

/// The kinds a host starts from: the shelf, and the basket it takes.
pub const KINDS: &[guatiao::library::kind::Describe] =
    &[<dyn Shelf as guatiao::library::Kind>::describe];
