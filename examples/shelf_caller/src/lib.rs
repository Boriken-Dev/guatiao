// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A Rust caller of any shelf, whatever language wrote it, built against
//! the kind after it grew and as it was born.
//!
//! Given the host block of a registry (`guatiao_registry_host`) and a
//! provider's key, each function finds the shelf through the host's
//! services and calls it through the kind's Rust proxy, as a Rust host
//! does: `count`, `pack` with a basket this caller hands over, and
//! `capacity` when the shelf offers it. A host written in another language
//! registers a shelf written in that language and calls these to have Rust
//! read it, and its shelf read a Rust basket.
//!
//! ```c
//! guatiao_status shelf_caller_run(const guatiao_host_info *host,
//!                                 guatiao_str key, guatiao_value *out);
//! guatiao_status shelf_caller_run_born(const guatiao_host_info *host,
//!                                      guatiao_str key, guatiao_value *out);
//! ```
//!
//! The answer, in the caller's to free:
//!
//! | key | what |
//! | --- | --- |
//! | `generations` | how many of the kind's generations the shelf declares, as far as this caller knows |
//! | `count` | `count()` |
//! | `packed` | what `pack` answered, or `{status, message}` |
//! | `told` | what the basket was told, in order: `apple` for `put`, `apple*2` for `put_many` |
//! | `capacity` | `capacity()` when the shelf offers it, else null; always null from `shelf_caller_run_born` |

extern crate alloc;

use alloc::sync::Arc;
use std::sync::Mutex;

use guatiao::library::{Host, HostInfo, ProviderError};
use guatiao::{List, Map, Status, Str, Value};

type Told = Arc<Mutex<Vec<String>>>;

fn told_list(told: &Told) -> List {
    let mut list = List::new();
    for item in told.lock().map(|t| t.clone()).unwrap_or_default() {
        list.push(item);
    }
    list
}

fn packed(answer: Result<u64, ProviderError>) -> Value {
    match answer {
        Ok(n) => Value::from(n),
        Err(e) => {
            let mut map = Map::new();
            map.set("status", i64::from(u32::from(e.status)));
            map.set("message", e.message());
            Value::from(map)
        }
    }
}

/// The host block and the key, read; the status to answer otherwise.
///
/// # Safety
///
/// As for [`shelf_caller_run`].
unsafe fn host_and_key<'a>(
    host: *const HostInfo<'static>,
    key: Str<'a>,
) -> Result<(Host, &'a str), Status> {
    // SAFETY: null or a registry's host block, which outlives the process's
    // use of it, by the caller's contract.
    let host = unsafe { Host::from_raw(host) }.ok_or(Status::GUATIAO_ERR_NULL)?;
    let key = core::str::from_utf8(key.into()).map_err(|_| Status::GUATIAO_ERR_BAD_VALUE)?;
    Ok((host, key))
}

/// Writes `report` to `out`, which holds nothing the caller owns.
///
/// # Safety
///
/// `out` is writable storage for one value.
unsafe fn answer(report: Map, out: *mut Value) -> Status {
    // SAFETY: `out` is writable and holds nothing the caller owns; a null
    // allocator writes the tree as it was built.
    unsafe { Value::from(report).write_to(out, core::ptr::null()) }
}

mod grown {
    use super::*;
    use shelf_kind::{Basket, BasketOffers, Shelf, ShelfSlot};

    /// The basket handed over: it offers `put_many`.
    pub(super) struct Recording(pub(super) Told);

    impl BasketOffers for Recording {}

    impl Basket for Recording {
        fn put(&mut self, item: &str) -> Result<(), ProviderError> {
            self.0
                .lock()
                .map_err(|_| ProviderError::new(Status::GUATIAO_ERR_INTERNAL, "poisoned"))?
                .push(item.into());
            Ok(())
        }

        fn put_many(&mut self, item: &str, times: u64) -> Result<(), ProviderError> {
            self.0
                .lock()
                .map_err(|_| ProviderError::new(Status::GUATIAO_ERR_INTERNAL, "poisoned"))?
                .push(format!("{item}*{times}"));
            Ok(())
        }
    }

    pub(super) fn run(host: &Host, key: &str) -> Result<Map, Status> {
        let offer = match host.offer::<dyn Shelf>(key) {
            Ok(Some(Ok(offer))) => offer,
            Ok(Some(Err(_))) => return Err(Status::GUATIAO_ERR_WRONG_KIND),
            Ok(None) => return Err(Status::GUATIAO_ERR_NOT_FOUND),
            Err(status) => return Err(status),
        };
        let shelf = offer
            .default_instance()
            .ok_or(Status::GUATIAO_ERR_UNSUPPORTED)?;
        let told = Told::default();
        let mut report = Map::new();
        report.set("generations", offer.generations() as u64);
        report.set("count", shelf.count());
        report.set(
            "packed",
            packed(shelf.pack(Recording(Arc::clone(&told)).into_object())),
        );
        report.set("told", told_list(&told));
        if shelf.has_slot(ShelfSlot::Capacity) {
            report.set("capacity", shelf.capacity());
        } else {
            report.set("capacity", Value::null());
        }
        Ok(report)
    }
}

mod born {
    use super::*;
    use shelf_kind_born::{Basket, Shelf};

    /// The basket handed over: it knows `put` alone.
    pub(super) struct Recording(pub(super) Told);

    impl Basket for Recording {
        fn put(&mut self, item: &str) -> Result<(), ProviderError> {
            self.0
                .lock()
                .map_err(|_| ProviderError::new(Status::GUATIAO_ERR_INTERNAL, "poisoned"))?
                .push(item.into());
            Ok(())
        }
    }

    pub(super) fn run(host: &Host, key: &str) -> Result<Map, Status> {
        let offer = match host.offer::<dyn Shelf>(key) {
            Ok(Some(Ok(offer))) => offer,
            Ok(Some(Err(_))) => return Err(Status::GUATIAO_ERR_WRONG_KIND),
            Ok(None) => return Err(Status::GUATIAO_ERR_NOT_FOUND),
            Err(status) => return Err(status),
        };
        let shelf = offer
            .default_instance()
            .ok_or(Status::GUATIAO_ERR_UNSUPPORTED)?;
        let told = Told::default();
        let mut report = Map::new();
        report.set("generations", offer.generations() as u64);
        report.set("count", shelf.count());
        report.set(
            "packed",
            packed(shelf.pack(Recording(Arc::clone(&told)).into_object())),
        );
        report.set("told", told_list(&told));
        report.set("capacity", Value::null());
        Ok(report)
    }
}

/// Calls the shelf filed under `key` through the host's services, as a
/// host built after the kind grew, and writes the report described in
/// this crate's documentation to `out`, which the caller frees.
///
/// `GUATIAO_ERR_NULL` for a null `host` or `out`, `GUATIAO_ERR_BAD_VALUE`
/// for a key that is not UTF-8, `GUATIAO_ERR_NOT_FOUND` when the host holds
/// no such provider, `GUATIAO_ERR_WRONG_KIND` when its shelf table is not
/// this kind's, `GUATIAO_ERR_UNSUPPORTED` when it has no instance of its
/// own to call.
///
/// # Safety
///
/// `host` is null or a registry's host block, which lives for the
/// process; `key` is readable for the call; `out` is null or writable
/// storage for one value that holds nothing the caller owns.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn shelf_caller_run(
    host: *const HostInfo<'static>,
    key: Str,
    out: *mut Value,
) -> Status {
    if out.is_null() {
        return Status::GUATIAO_ERR_NULL;
    }
    // SAFETY: as this function's contract says.
    let report = unsafe { host_and_key(host, key) }.and_then(|(host, key)| grown::run(&host, key));
    match report {
        // SAFETY: `out` is non-null and writable by this function's contract.
        Ok(report) => unsafe { answer(report, out) },
        Err(status) => status,
    }
}

/// [`shelf_caller_run`], as a host built before the kind grew.
///
/// # Safety
///
/// As for [`shelf_caller_run`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn shelf_caller_run_born(
    host: *const HostInfo<'static>,
    key: Str,
    out: *mut Value,
) -> Status {
    if out.is_null() {
        return Status::GUATIAO_ERR_NULL;
    }
    // SAFETY: as this function's contract says.
    let report = unsafe { host_and_key(host, key) }.and_then(|(host, key)| born::run(&host, key));
    match report {
        // SAFETY: `out` is non-null and writable by this function's contract.
        Ok(report) => unsafe { answer(report, out) },
        Err(status) => status,
    }
}
