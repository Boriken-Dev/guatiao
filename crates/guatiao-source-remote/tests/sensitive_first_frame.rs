// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The first call of a sensitive slot over a link nothing sensitive has
//! crossed yet: the reader's own buffer holds its frame until the link
//! ends, so the link must know before that frame arrives. This binary's
//! global allocator counts freed blocks still holding the secret, and each
//! test ends its link inside the count.
//!
//! Neither provider here has a sensitive slot of its own: the secret
//! reaches the slot of an object, which the server answers, or which the
//! caller passes over.

extern crate alloc;

mod common;

use core::alloc::{GlobalAlloc, Layout};
use core::sync::atomic::{AtomicUsize, Ordering};
use core::time::Duration;
use std::alloc::System;
use std::sync::{Mutex, MutexGuard};

use common::{Memory, host};
use guatiao::library::{Object, ProviderError, Registry};
use guatiao::{Alloc, Text, Value};
use guatiao_source_remote::{Kinds, LinkOptions, RemoteSource, Server, Trust};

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

/// Runs `call` and answers how many freed blocks held the secret, counted
/// once the threads have let go: read until it has held still a while.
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

/// A handle somebody holds: its one slot takes a secret.
#[guatiao::kind(object, name = "first_frame_taker")]
pub trait Taker: Send {
    /// Takes a secret and answers a plain word.
    #[sensitive]
    fn take(&mut self, token: &str) -> Result<Value, ProviderError>;
}

/// A provider no slot of which is sensitive.
#[guatiao::kind(name = "first_frame_plain")]
pub trait Plain: Send + Sync {
    /// A taker of the server's.
    fn taker(&self) -> Result<Object<dyn Taker>, ProviderError>;
    /// Hands a secret it holds to the taker it is lent.
    fn offer(&self, to: &mut dyn Taker) -> Result<Value, ProviderError>;
}

struct Mine;

impl Taker for Mine {
    fn take(&mut self, _: &str) -> Result<Value, ProviderError> {
        Ok(Text::new_in(Alloc::wiping(), "ok")?.into())
    }
}

#[derive(Default, guatiao::Provider)]
#[provider(Plain)]
struct Calm;

impl Plain for Calm {
    fn taker(&self) -> Result<Object<dyn Taker>, ProviderError> {
        Ok(Mine.into_object())
    }

    fn offer(&self, to: &mut dyn Taker) -> Result<Value, ProviderError> {
        // Longer than any frame that follows, so the reader's buffer keeps it.
        static LONG: std::sync::OnceLock<String> = std::sync::OnceLock::new();
        to.take(LONG.get_or_init(|| SECRET.repeat(10)))
    }
}

guatiao::local_providers!(id = "first_frame", version = "1.0.0", providers = [Calm]);

fn linked() -> (Server, RemoteSource, Registry) {
    let mut registry = Registry::new("server", "1.0");
    registry
        .register_local("first_frame", library)
        .expect("registers")
        .loaded()
        .expect("loaded");
    let server = Server::new(registry, Kinds::new(), LinkOptions::new(Trust::Local));
    let source = RemoteSource::new(
        Box::new(Memory(server.clone())),
        LinkOptions::new(Trust::Local).timeout(Some(Duration::from_secs(20))),
    );
    let registry = host(&source);
    (server, source, registry)
}

/// An object the server answered, whose kind alone has a sensitive slot:
/// the link knows by the time the caller's first call of it arrives.
#[test]
fn an_object_the_server_answered_is_known_before_its_first_call() {
    let _g = alone();
    let (server, source, registry) = linked();
    let plain = registry
        .offers::<dyn Plain>()
        .next()
        .expect("the remote provider is offered")
        .shared()
        .expect("a default instance");
    let taker = plain.taker().unwrap();
    let token = SECRET.repeat(3); // kept by the test, outside the count
    let mut taker = taker;
    let n = seen_after(|| {
        drop(taker.take(&token).unwrap());
        drop(taker);
        drop(plain);
        drop(registry);
        drop(source);
        server.end_links();
    });
    assert_eq!(n, 0);
}

/// A callback object the caller passed over, whose kind has a sensitive
/// slot: the server's first call of it arrives at a link nothing sensitive
/// has crossed.
#[test]
fn a_callback_object_is_known_before_the_servers_first_call_of_it() {
    let _g = alone();
    let (server, source, registry) = linked();
    let plain = registry
        .offers::<dyn Plain>()
        .next()
        .expect("the remote provider is offered")
        .shared()
        .expect("a default instance");
    let n = seen_after(|| {
        let mut mine = Mine;
        drop(plain.offer(&mut mine).unwrap());
        drop(plain);
        drop(registry);
        drop(source);
        server.end_links();
    });
    assert_eq!(n, 0);
}
