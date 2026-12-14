// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Three provider kinds and two object kinds, declared as traits. This is
//! the whole crate: the host and every library that offers or consumes a
//! greeter compile against it. The tables, the shims and the proxies are
//! `#[guatiao::kind]`'s.
//!
//! A **provider** kind (`Greeter`, `Counter`, `Wide`) is shared and
//! offered by a registry. An **object** kind (`Conversation`, `Listener`)
//! is a handle one caller owns: a provider hands a `Conversation` back,
//! the host hands a `Listener` in, and each is destroyed by whoever holds
//! it last.
extern crate alloc;

use guatiao::Map;
use guatiao::library::{Object, ProviderError};
use guatiao::value::convert::TryAsRef;

/// Greets by name.
#[guatiao::kind]
pub trait Greeter: Send + Sync {
    /// `{"greeting": "..."}`, or why not.
    fn greet(&self, name: &str) -> Result<Map, ProviderError>;
    /// Optional: a provider that leaves it out has the proxy run this
    /// body instead.
    fn shout(&self, name: &str) -> String {
        self.greet(name)
            .ok()
            .and_then(|m| {
                m.get("greeting")
                    .and_then(|v| TryAsRef::<str>::try_as_ref(v).map(str::to_uppercase))
            })
            .unwrap_or_default()
    }
    /// Optional: a conversation the caller then drives, told to the
    /// listener the caller handed in. A greeter that leaves it out, or
    /// one that holds no conversations, answers the default.
    fn start(
        &self,
        listener: Object<dyn Listener>,
    ) -> Result<Object<dyn Conversation>, ProviderError> {
        drop(listener);
        Err(ProviderError::new(
            guatiao::Status::GUATIAO_ERR_NULL,
            "this greeter holds no conversations",
        ))
    }
    /// Optional: the greeting, told to a listener the caller LENDS for
    /// this call alone. It stays on the caller's side: nothing is
    /// allocated to pass it and nothing is destroyed after. A greeter
    /// leaving it out greets through `greet`.
    fn greet_into(&self, name: &str, listener: &mut dyn Listener) -> Result<(), ProviderError> {
        let greeting = self.greet(name)?;
        listener.heard(
            greeting
                .get("greeting")
                .and_then(TryAsRef::<str>::try_as_ref)
                .unwrap_or_default(),
        );
        Ok(())
    }
    /// Optional: the greeting for a configuration the caller HANDS OVER
    /// (`{"name": ".."}`). The greeter owns the map from the call on,
    /// whatever it answers, and may keep it; nothing is copied to pass
    /// it. A greeter leaving it out greets the name
    /// through `greet`.
    fn greet_from(&self, config: Map) -> Result<Map, ProviderError> {
        self.greet(
            config
                .get("name")
                .and_then(TryAsRef::<str>::try_as_ref)
                .unwrap_or_default(),
        )
    }
    /// Optional: completes a configuration for `greet_from` that the
    /// caller LENDS for this call, in the caller's own map: fills in what
    /// it leaves out and adds what follows from it. Answers whether it can
    /// be greeted. A greeter leaving it out changes
    /// nothing.
    fn check(&self, config: &mut Map) -> Result<bool, ProviderError> {
        Ok(config
            .get("name")
            .and_then(TryAsRef::<str>::try_as_ref)
            .is_some_and(|name| !name.is_empty()))
    }
}

/// What a conversation tells whoever is listening. Implemented by the
/// HOST and handed to the library, which owns it from then on.
#[guatiao::kind(object)]
pub trait Listener: Send {
    /// Something was said.
    fn heard(&mut self, what: &str);
}

/// One conversation a greeter started: state the caller drives.
#[guatiao::kind(object)]
pub trait Conversation: Send {
    /// Say something; the listener hears it.
    fn say(&mut self, what: &str) -> Result<(), ProviderError>;
    /// Copies the transcript so far into `dst` and answers how many bytes
    /// it wrote — an out-buffer, the caller's own memory.
    fn read(&mut self, dst: &mut [u8]) -> i64;
    /// How many things were said.
    fn turns(&self) -> i64;
}

/// Counts how often it was asked.
#[guatiao::kind]
pub trait Counter: Send + Sync {
    /// The count so far, after this call.
    fn count(&self) -> i64;
}

/// Answers the 64-bit integer it is given, unchanged: what a host in any
/// language crosses its 64-bit numbers with, both ways and at their
/// limits.
#[guatiao::kind]
pub trait Wide: Send + Sync {
    /// `x`, as it arrived.
    fn echo_i64(&self, x: i64) -> Result<i64, ProviderError>;
    /// `x`, as it arrived.
    fn echo_u64(&self, x: u64) -> Result<u64, ProviderError>;
}

/// The kinds that start this crate: a document written from them holds
/// each, and every object kind they reach, once.
pub const KINDS: &[guatiao::library::kind::Describe] = &[
    <dyn Greeter as guatiao::library::Kind>::describe,
    <dyn Counter as guatiao::library::Kind>::describe,
    <dyn Wide as guatiao::library::Kind>::describe,
];
