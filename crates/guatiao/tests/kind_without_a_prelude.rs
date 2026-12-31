// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! What the macros write names every item it uses by its path: a kind, its
//! values and its provider in a module with no prelude, which is stricter
//! than the one a `no_std` crate has.
#![cfg(all(feature = "registry", feature = "provider"))]

#[no_implicit_prelude]
mod bare {
    use ::core::default::Default;
    use ::core::marker::{Send, Sync};
    use ::core::option::Option;
    use ::core::result::Result::{self, Ok};
    use ::guatiao::library::{Object, ProviderError};
    extern crate alloc;
    use self::alloc::string::String;
    use self::alloc::vec::Vec;

    #[derive(Default, ::guatiao::ToValue, ::guatiao::FromValue, ::guatiao::Schema)]
    pub struct Asked {
        pub name: String,
        pub tags: Vec<String>,
        pub limit: Option<u32>,
    }

    #[derive(Default, ::guatiao::ToValue, ::guatiao::FromValue, ::guatiao::Schema)]
    pub enum State {
        #[default]
        Open,
        Closed,
    }

    #[derive(Default, ::guatiao::ToValue, ::guatiao::FromValue, ::guatiao::Schema)]
    pub struct Found {
        pub asked: Asked,
        pub state: State,
    }

    #[::guatiao::kind(object)]
    pub trait Cursor: Send {
        fn next(&mut self) -> Result<Found, ProviderError>;
    }

    #[::guatiao::kind]
    pub trait Finder: Send + Sync {
        fn find(&self, asked: Asked) -> Result<Found, ProviderError>;

        fn title(&self) -> Result<String, ProviderError>;

        fn walk(&self, over: Object<dyn Cursor>) -> Result<Object<dyn Cursor>, ProviderError>;

        #[guatiao(since = 1)]
        fn count(&self) -> u32 {
            0
        }
    }

    #[derive(Default, ::guatiao::Provider)]
    #[provider(Finder)]
    pub struct Shelf;

    impl Finder for Shelf {
        fn find(&self, asked: Asked) -> Result<Found, ProviderError> {
            Ok(Found {
                asked,
                state: State::Closed,
            })
        }

        fn title(&self) -> Result<String, ProviderError> {
            Ok(String::new())
        }

        fn walk(&self, over: Object<dyn Cursor>) -> Result<Object<dyn Cursor>, ProviderError> {
            Ok(over)
        }
    }

    ::guatiao::local_providers!(id = "bare", version = "1.0.0", providers = [Shelf]);
}

use bare::{Asked, Finder, State};
use guatiao::library::Registry;

#[test]
fn a_kind_declared_with_no_prelude_is_served_and_called() {
    let mut registry = Registry::new("host", "1.0");
    registry
        .register_local("bare", bare::library)
        .expect("registers")
        .loaded()
        .expect("loaded");
    let offer = registry.offers::<dyn Finder>().next().expect("an offer");
    let shelf = offer.shared().expect("a default instance");
    let found = shelf
        .find(Asked {
            name: "ana".into(),
            tags: vec!["a".into()],
            limit: Some(2),
        })
        .expect("found");
    assert_eq!(found.asked.name, "ana");
    assert_eq!(found.asked.limit, Some(2));
    assert!(matches!(found.state, State::Closed));
    assert_eq!(shelf.title().expect("a title"), "");
    assert_eq!(shelf.count(), 0);
}
