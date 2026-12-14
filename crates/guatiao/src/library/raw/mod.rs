// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The loader's `unsafe`, in one directory.
//!
//! Everything that reads a descriptor through a raw pointer, everything
//! that opens a library, and the macro that writes a library's entry
//! point, in one place — so the module around it stays provably safe and
//! an auditor's scope is this directory: `entry.rs` is what a library
//! writes, `host.rs` the block a host hands over, `image.rs` reading what a
//! library's descriptors say, `mapped.rs` where the platform's loader put
//! a library's image, `lease.rs` the copies every handle holds.
//!
//! # The mapping is the registry's, and stays until the host says
//!
//! `open` hands the handle back and the registry holds it, so a
//! library stays mapped until the host retires or unloads it. A tree a
//! library built through its own allocator, and every vtable, `ctx` and
//! descriptor pointer taken from it, address that mapping — which is why
//! retiring keeps it and only `unload` closes it, on the host's word.
//!
//! # Loading is an irreversible probe
//!
//! There is no way to ask whether a file exports a symbol without mapping
//! it, and mapping it runs its static initialisers, which may do anything
//! including abort the process. A loader therefore never opens a file the
//! caller did not name or a directory the caller did not curate.

#![allow(non_camel_case_types)]
// The descriptor readers are used by the loader, which is behind a
// feature. A library AUTHOR compiles this file for the macro and the entry
// type alone, so without that feature they are genuinely unused — and
// four `#[cfg]`s on items that are correct either way would be four more
// things to keep in step than saying it once.
#![cfg_attr(not(feature = "loader"), allow(dead_code))]

use core::ffi::c_void;
use core::panic::AssertUnwindSafe;
use std::panic::catch_unwind;

use super::desc::{HostInfo, HostServices, KindTable, LibraryInfo, ProviderInfo};
use crate::value::alloc::Alloc;
use crate::value::status::Status;
use crate::value::types::{Map, MaybeNull, Str, Value};

pub(crate) mod check;
mod entry;
mod export;
mod host;
mod image;
#[cfg(all(feature = "loader", windows))]
mod imports;
mod lease;
#[cfg(feature = "loader")]
mod mapped;
#[cfg(feature = "loader")]
mod source;
#[cfg(feature = "loader")]
mod verify;

pub use self::entry::*;
pub use self::export::{settings_bytes, settings_current, source_entry, typed_source_entry};
pub use self::host::*;
pub use self::image::*;
pub(crate) use self::lease::{Hold, Lease, Pin};
#[cfg(feature = "loader")]
pub(crate) use self::source::{
    Opening, SourceCell, SourceFileError, open_source_file, open_source_read,
};
#[cfg(all(feature = "loader", unix))]
pub(crate) use self::verify::effective_uid;
#[cfg(feature = "loader")]
pub(crate) use self::verify::{
    MapError, ReadError, ReadFile, open_read, open_regular, read as read_file,
};
#[cfg(all(feature = "loader", windows))]
pub(crate) use self::verify::{holds_alone, owned_alone, private_dir};

/// Runs `f` on a host thread: here, unless this is one of a foreign C
/// library's threads (`static-dlopen`), which hands it to the host thread
/// paired with it. Every way a library reaches this crate's code goes
/// through it first; it reads no thread-local, so it may be the first thing
/// such a function does.
#[inline]
pub(crate) fn at_home<R>(f: impl FnOnce() -> R) -> R {
    #[cfg(guatiao_foreign)]
    if let Some(world) = crate::library::foreign::world::away() {
        return world.home(f);
    }
    f()
}

/// `function`, callable from this side: a foreign library's function
/// (`static-dlopen`) through its stub, anything else as it is, provenance
/// and all; a caller transmutes the answer back to the type it passed.
#[inline]
pub(crate) fn host_callable(function: *const ()) -> *const () {
    #[cfg(guatiao_foreign)]
    if let Some(world) = crate::library::foreign::world::world()
        && !function.is_null()
        && world.is_foreign_code(function.addr())
    {
        // A stub's address is an integer; `write_stubs` exposed its mapping.
        return core::ptr::with_exposed_provenance(world.stubs(&[function.addr()])[0]);
    }
    function
}

/// A kind's or an object's table, with every slot that is a foreign
/// library's function made callable from this side (`static-dlopen`): a
/// copy kept for the life of the process when there is one; the table
/// itself otherwise. `Err` with the foreign loader's `max_table_copies` when
/// a new copy is needed and that many were made already.
///
/// The caller vouches that `table` addresses `size` readable bytes.
#[inline]
pub(crate) fn host_table(table: *const c_void, size: usize) -> Result<*const c_void, usize> {
    #[cfg(guatiao_foreign)]
    if let Some(world) = crate::library::foreign::world::world() {
        return world.table(table, size, true);
    }
    let _ = size;
    Ok(table)
}

/// [`host_table`] for a table of a library the registry loads, which the
/// host chose to load: copied whatever the count.
///
/// The caller vouches that `table` addresses `size` readable bytes.
#[inline]
pub(crate) fn loaded_table(table: *const c_void, size: usize) -> *const c_void {
    #[cfg(guatiao_foreign)]
    if let Some(world) = crate::library::foreign::world::world() {
        return world.table(table, size, false).unwrap_or(table);
    }
    let _ = size;
    table
}

/// Finds the libraries cargo built for the tests, wherever this cargo puts them.
#[cfg(test)]
#[path = "../../../../../testing/artifacts.rs"]
mod artifacts;

/// What the tests of every file here build descriptors with.
#[cfg(test)]
mod test_support {
    use super::*;

    /// The byte every descriptor's tail is filled with.
    ///
    /// Non-zero on purpose. A tail of zeroes reads back as a null pointer
    /// and a zero size, which is exactly what a correct guard answers — so
    /// a reader with NO guard would pass every assertion below. `0xAA`
    /// makes the two outcomes different.
    pub(super) const TAIL: u8 = 0xAA;

    /// A descriptor of `T`, `declared` bytes of it real and the rest
    /// filled with [`TAIL`].
    ///
    /// Returns the backing store as well: the pointer is into it, so it
    /// has to outlive the read.
    pub(super) fn short_of<T>(value: &T, declared: usize) -> (Vec<u64>, *const T) {
        assert!(declared <= size_of::<T>());
        // `u64` for its alignment, which is at least what any of these
        // descriptors needs: every field is a pointer, a usize or a u32.
        let words = size_of::<T>().div_ceil(size_of::<u64>());
        let mut buf = vec![0u64; words];
        let base = buf.as_mut_ptr().cast::<u8>();
        // SAFETY: `words * 8` bytes are owned by `buf`.
        unsafe {
            core::ptr::write_bytes(base, TAIL, words * size_of::<u64>());
            core::ptr::copy_nonoverlapping((value as *const T).cast::<u8>(), base, declared);
        }
        let ptr = buf.as_ptr().cast::<T>();
        (buf, ptr)
    }

    /// Where the test binary finds `hello_library`'s artifact: beside it in
    /// `deps/`, where a dev-dependency's cdylib lands.
    #[cfg(feature = "loader")]
    pub(super) fn hello_library() -> std::path::PathBuf {
        super::artifacts::library("hello_library")
            .expect("hello_library is built as a dev-dependency")
    }

    pub(super) fn a_host(size: usize) -> HostInfo<'static> {
        HostInfo {
            struct_size: size as u32,
            abi_version: crate::library::ABI_VERSION,
            host_id: Str::new("test-host"),
            host_version: Str::new("1.0"),
            alloc: core::ptr::null(),
            meta: MaybeNull::null(),
            services: core::ptr::null(),
        }
    }
}
