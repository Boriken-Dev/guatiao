// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A configuration carrying a secret crosses a link in an INSTANTIATE
//! without a copy left in the link's frames: this binary's global allocator
//! looks at every block as it is freed and counts those still holding the
//! planted secret. The provider here refuses every configuration (it keeps
//! no copy of its own, which would be counted too), so the frame the host
//! builds, the one the server reads and the refusal it answers are what the
//! count sees. The same configuration built in Rust's own allocator is the
//! control, which shows the watcher sees the host's tree.

extern crate alloc;

mod common;

use core::alloc::{GlobalAlloc, Layout};
use core::sync::atomic::{AtomicUsize, Ordering};
use core::time::Duration;
use std::alloc::System;
use std::sync::{Mutex, MutexGuard};

use common::{Memory, described, eventually};
use greeter_kind::Greeter;
use guatiao::library::{ProviderError, Registry};
use guatiao::value::convert::{FromValue, MapError};
use guatiao::{Alloc, Map, Text, Value};
use guatiao_source_remote::{LinkOptions, RemoteSource, Server, Trust};

const SECRET: &str = "hunter2-SECRET-token";

struct Watching;

/// Blocks freed while still holding [`SECRET`].
static SEEN: AtomicUsize = AtomicUsize::new(0);

// SAFETY: every block comes from `System` with the layout it is released
// with. A block aligned to 1 is zeroed when allocated, so it holds only
// initialised bytes, and is read once, as it is released.
unsafe impl GlobalAlloc for Watching {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's contract, passed on.
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() && layout.align() == 1 {
            // SAFETY: a fresh block of `layout.size()` bytes.
            unsafe { p.write_bytes(0, layout.size()) };
        }
        p
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if layout.align() == 1 {
            // SAFETY: a live block of `layout.size()` bytes, zeroed when
            // allocated and written only as bytes.
            let block = unsafe { core::slice::from_raw_parts(ptr, layout.size()) };
            if block.windows(SECRET.len()).any(|w| w == SECRET.as_bytes()) {
                SEEN.fetch_add(1, Ordering::SeqCst);
            }
        }
        // SAFETY: the caller's contract, passed on.
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL: Watching = Watching;

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn alone() -> MutexGuard<'static, ()> {
    ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner())
}

/// A provider built from a configuration that refuses every one.
#[derive(guatiao::Schema, guatiao::Provider)]
#[provider(Greeter, config)]
pub struct Keeper {
    /// The secret.
    #[allow(dead_code)]
    token: String,
}

impl FromValue for Keeper {
    fn from_value(_: &Value) -> Result<Keeper, MapError> {
        Err(MapError::MissingKey {
            key: "no token will do".to_string(),
        })
    }
}

impl Greeter for Keeper {
    fn greet(&self, _: &str) -> Result<Map, ProviderError> {
        Ok(Map::new())
    }
}

guatiao::local_providers!(id = "keepers", version = "1.0.0", providers = [Keeper]);

fn config(alloc: Alloc) -> Value {
    let mut map = Map::new_in(alloc);
    map.set_in("token", Text::new_in(alloc, SECRET).unwrap(), alloc)
        .unwrap();
    Value::from(map)
}

/// Runs `call` and answers how many freed blocks held the secret, counted
/// once both peers' threads have let go of the frames: the count is read
/// until it has held still for a while.
fn seen_after(call: impl FnOnce()) -> usize {
    SEEN.store(0, Ordering::SeqCst);
    call();
    let mut last = usize::MAX;
    let mut still = 0;
    let started = std::time::Instant::now();
    while still < 4 && started.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(50));
        let now = SEEN.load(Ordering::SeqCst);
        still = if now == last { still + 1 } else { 0 };
        last = now;
    }
    last
}

fn linked() -> (Server, RemoteSource, Registry) {
    let mut registry = Registry::new("server", "1.0");
    registry
        .register_local("keepers", library)
        .expect("registers")
        .loaded()
        .expect("loaded");
    let server = Server::new(registry, described(), LinkOptions::new(Trust::Local));
    let source = RemoteSource::new(
        Box::new(Memory(server.clone())),
        LinkOptions::new(Trust::Local).timeout(Some(Duration::from_secs(20))),
    );
    let registry = common::host(&source);
    (server, source, registry)
}

#[test]
fn a_configuration_carrying_a_secret_leaves_nothing_in_the_links_frames() {
    let _g = alone();
    let (_server, _source, registry) = linked();
    let offer = registry
        .offers::<dyn Greeter>()
        .next()
        .expect("the remote provider is offered");
    assert!(offer.builds_instances());

    let secret = config(Alloc::wiping());
    assert!(secret.is_sensitive());
    // Warmed: the first call builds what the link keeps.
    assert!(offer.instantiate(&secret).is_err());
    eventually("the refusal is answered", || true);
    let n = seen_after(|| {
        let refused = offer
            .instantiate(&secret)
            .expect_err("the provider refuses");
        assert!(!refused.to_string().is_empty());
    });
    assert_eq!(n, 0, "a sensitive configuration's frames");

    // The control: the same configuration built in Rust's own allocator
    // leaves the host's tree (and the frame built from it) for the count
    // to see.
    let plain = config(Alloc::rust());
    let control = seen_after(|| {
        assert!(offer.instantiate(&plain).is_err());
    });
    // The caller's own tree goes after the count: it is not what is seen.
    drop(plain);
    assert!(
        control >= 1,
        "the watcher sees an ordinary configuration's frames: {control}"
    );
}
