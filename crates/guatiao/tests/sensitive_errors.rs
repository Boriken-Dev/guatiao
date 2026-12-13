// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A `#[sensitive]` slot's refusal: the message the provider wrote is
//! moved into the wiping allocator by the side that receives it, the
//! provider's own copy is overwritten, and `Debug` and `Display` print
//! `[sensitive]` in its place. This binary's global allocator looks at
//! every block as it is freed and counts those still holding the planted
//! secret; the same slot unmarked is the control.

// Not under Miri: its global allocator wraps the platform one, which Miri does not
// model the way `wiping_alloc.rs` does with its own backing.
#![cfg(all(feature = "provider", not(miri)))]

extern crate alloc;

use core::alloc::{GlobalAlloc, Layout};
use core::ffi::c_void;
use core::sync::atomic::{AtomicUsize, Ordering};
use std::alloc::System;
use std::sync::{Mutex, MutexGuard};

use guatiao::library::{ProviderError, Remote};
use guatiao::{Alloc, Status, Text, Value};

const SECRET: &[u8] = b"hunter2-SECRET";
const MESSAGE: &str = "refused the token hunter2-SECRET";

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
            if block.windows(SECRET.len()).any(|w| w == SECRET) {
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

/// Holds the counter for one test: every test takes it, since each one
/// frees blocks that may hold the secret.
fn alone() -> MutexGuard<'static, ()> {
    ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner())
}

/// Runs `f` and answers how many freed blocks held the secret; the caller
/// holds [`alone`].
fn seen(f: impl FnOnce()) -> usize {
    SEEN.store(0, Ordering::SeqCst);
    f();
    SEEN.load(Ordering::SeqCst)
}

#[guatiao::kind(name = "vault_errors")]
pub trait Vault: Send + Sync {
    /// A secret, which the provider refuses and quotes.
    #[sensitive]
    fn read(&self) -> Result<Value, ProviderError>;
}

/// [`Vault`] with no slot marked.
#[guatiao::kind(name = "vault_errors_unmarked")]
pub trait VaultUnmarked: Send + Sync {
    /// A secret, which the provider refuses and quotes.
    fn read(&self) -> Result<Value, ProviderError>;
}

struct Refuser;

impl Vault for Refuser {
    fn read(&self) -> Result<Value, ProviderError> {
        Err(ProviderError::new(Status::GUATIAO_ERR_BAD_VALUE, MESSAGE))
    }
}

impl VaultUnmarked for Refuser {
    fn read(&self) -> Result<Value, ProviderError> {
        Err(ProviderError::new(Status::GUATIAO_ERR_BAD_VALUE, MESSAGE))
    }
}

static REFUSER: Refuser = Refuser;
static TABLE: VaultVtable = VaultVtable::of::<Refuser>();
static TABLE_UNMARKED: VaultUnmarkedVtable = VaultUnmarkedVtable::of::<Refuser>();

fn vault() -> Remote<dyn Vault> {
    // SAFETY: a table `of::<Refuser>()` with the `&Refuser` it was built
    // for, both `'static`.
    unsafe {
        Remote::<dyn Vault>::from_raw(
            &TABLE as *const VaultVtable as *const c_void,
            size_of::<VaultVtable>(),
            &REFUSER as *const Refuser as *mut c_void,
        )
    }
    .expect("a full table validates")
}

fn unmarked() -> Remote<dyn VaultUnmarked> {
    // SAFETY: as `vault`.
    unsafe {
        Remote::<dyn VaultUnmarked>::from_raw(
            &TABLE_UNMARKED as *const VaultUnmarkedVtable as *const c_void,
            size_of::<VaultUnmarkedVtable>(),
            &REFUSER as *const Refuser as *mut c_void,
        )
    }
    .expect("a full table validates")
}

#[test]
fn a_sensitive_slots_error_prints_no_message() {
    let _g = alone();
    let e = vault().read().expect_err("refused");
    assert_eq!(e.status, Status::GUATIAO_ERR_BAD_VALUE);
    for text in [format!("{e:?}"), e.to_string()] {
        assert!(text.contains("[sensitive]"), "{text}");
        assert!(!text.contains("hunter2"), "{text}");
    }
    assert!(format!("{e:?}").contains("BAD_VALUE"));
    assert!(e.to_string().contains("BAD_VALUE"));
}

#[test]
fn the_message_reads_back_and_lives_in_the_wiping_allocator() {
    let _g = alone();
    let e = vault().read().expect_err("refused");
    assert_eq!(e.message(), MESSAGE);
    assert!(e.message.alloc().unwrap().is_wiping());
}

#[test]
fn an_unmarked_slots_error_is_plain() {
    let _g = alone();
    let e = unmarked().read().expect_err("refused");
    assert!(!e.message.alloc().unwrap().is_wiping());
    for text in [format!("{e:?}"), e.to_string()] {
        assert!(text.contains(MESSAGE), "{text}");
        assert!(!text.contains("[sensitive]"), "{text}");
    }
}

#[test]
fn the_providers_copy_of_a_sensitive_message_is_zeroed() {
    let _g = alone();
    let marked = vault();
    let n = seen(|| {
        let e = marked.read().expect_err("refused");
        assert_eq!(e.message(), MESSAGE);
        let _ = format!("{e:?} {e}");
        drop(e);
    });
    assert_eq!(n, 0, "no freed block held the message");

    let plain = unmarked();
    let control = seen(|| drop(plain.read().expect_err("refused")));
    assert!(
        control >= 1,
        "the watcher sees an unmarked message: {control}"
    );
}

#[test]
fn a_message_taken_with_an_ok_status_is_not_left_behind() {
    use guatiao::library::kind::take_err_in;
    let _g = alone();
    let n = seen(|| {
        let written = ProviderError {
            status: Status::GUATIAO_OK,
            message: Text::new(MESSAGE),
        };
        let e = take_err_in(written, Status::GUATIAO_ERR_BAD_VALUE, Alloc::wiping());
        assert_eq!(e.status, Status::GUATIAO_ERR_BAD_VALUE);
        assert_eq!(e.message(), "");
    });
    assert_eq!(n, 0);
}
