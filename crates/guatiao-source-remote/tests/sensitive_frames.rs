// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A sensitive slot's answer crosses a link without a copy left in the
//! link's frames: this binary's global allocator looks at every block as it
//! is freed and counts those still holding the planted secret. The same
//! slot unmarked is the control, which shows the watcher sees the frames.
//!
//! A frame is read through the link's buffers on both peers, so the
//! secret is also taken from a frame large enough to be kept (64 KiB and
//! over) and from one small enough to be copied out of the reader's own.

extern crate alloc;

mod common;

use core::alloc::{GlobalAlloc, Layout};
use core::sync::atomic::{AtomicUsize, Ordering};
use core::time::Duration;
use std::alloc::System;
use std::sync::{Mutex, MutexGuard, OnceLock};

use common::{Memory, host};
use guatiao::library::{ProviderError, Registry};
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

/// What the provider answers: the secret, or many of it, as text the
/// provider holds for the life of the process.
fn answer(large: bool) -> &'static str {
    static SMALL: OnceLock<String> = OnceLock::new();
    static LARGE: OnceLock<String> = OnceLock::new();
    if large {
        LARGE.get_or_init(|| SECRET.repeat(5000))
    } else {
        SMALL.get_or_init(|| SECRET.to_string())
    }
}

#[guatiao::kind(name = "vault_wire")]
pub trait Vault: Send + Sync {
    /// The secret.
    #[sensitive]
    fn read(&self, large: bool) -> Result<Value, ProviderError>;
}

/// [`Vault`] with no slot marked.
#[guatiao::kind(name = "vault_wire_open")]
pub trait VaultOpen: Send + Sync {
    /// The secret.
    fn read(&self, large: bool) -> Result<Value, ProviderError>;
}

#[derive(Default, guatiao::Provider)]
#[provider(Vault, VaultOpen)]
struct Safe;

impl Vault for Safe {
    fn read(&self, large: bool) -> Result<Value, ProviderError> {
        <Safe as Vault>::read_in(self, large, Alloc::wiping())
    }

    fn read_in(&self, large: bool, alloc: Alloc) -> Result<Value, ProviderError> {
        Ok(Text::new_in(alloc, answer(large))?.into())
    }
}

impl VaultOpen for Safe {
    fn read(&self, large: bool) -> Result<Value, ProviderError> {
        <Safe as VaultOpen>::read_in(self, large, Alloc::rust())
    }

    fn read_in(&self, large: bool, alloc: Alloc) -> Result<Value, ProviderError> {
        Ok(Text::new_in(alloc, answer(large))?.into())
    }
}

guatiao::local_providers!(id = "vault_wire", version = "1.0.0", providers = [Safe]);

fn linked() -> (Server, RemoteSource, Registry) {
    let mut registry = Registry::new("server", "1.0");
    registry
        .register_local("vault_wire", library)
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

/// Calls `read` once and answers how many freed blocks held the secret,
/// counted once both peers' threads have let go of the frames.
fn seen_after(call: impl FnOnce()) -> usize {
    SEEN.store(0, Ordering::SeqCst);
    call();
    std::thread::sleep(Duration::from_millis(500));
    SEEN.load(Ordering::SeqCst)
}

#[test]
fn a_sensitive_answer_leaves_no_copy_in_the_links_frames() {
    let _g = alone();
    let (_server, _source, registry) = linked();
    let vault = registry
        .offers::<dyn Vault>()
        .next()
        .expect("the remote vault is offered")
        .shared()
        .expect("a default instance");
    let open = registry
        .offers::<dyn VaultOpen>()
        .next()
        .expect("the remote open vault is offered")
        .shared()
        .expect("a default instance");

    for large in [false, true] {
        // Once to warm the link: its first call sets up what it keeps.
        drop(vault.read(large).unwrap());
        drop(open.read(large).unwrap());

        let n = seen_after(|| {
            let read = vault.read(large).unwrap();
            assert!(read.is_sensitive());
            drop(read);
        });
        assert_eq!(n, 0, "large: {large}");

        let control = seen_after(|| drop(open.read(large).unwrap()));
        assert!(
            control >= 1,
            "large: {large}: the watcher sees an ordinary slot's frames: {control}"
        );
    }
}
