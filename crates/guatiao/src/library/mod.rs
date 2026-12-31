// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! How one library offers any number of providers to a host that has
//! never heard of it.
//!
//! # One symbol, and an envelope that defines no vtable
//!
//! A library exports exactly `guatiao_library_entry`. The host calls it
//! with a description of itself and gets back a description of the
//! library: an id, a version, and a list of providers. Each provider says
//! what **kind** of thing it is, what its id is, what configuration it
//! takes (as an ordinary schema value), and carries an opaque pointer to
//! its function table plus the size that table was compiled at.
//!
//! The envelope never says what a table looks like. Whoever defines a
//! kind defines that, which is what lets one mechanism carry a codec, a
//! credential store and a greeter without knowing anything about any of
//! them.
//!
//! # Registering linked libraries
//!
//! The `registry` feature lets a host register linked libraries, rank and
//! look up their providers, and retire them. It works on WebAssembly and
//! adds no dependencies. The `loader` feature adds native file loading,
//! scans, verified loading, sources and refresh, and the C registry exports.
//!
//! # Nothing here is a registry a library writes into
//!
//! The library is **asked** and answers. [`Registry`] is a value the host
//! owns, so two artifacts in one process that each link this crate hold
//! two of them and neither can be surprised by the other. It is also why
//! the failure mode of a callback-registration design cannot arise here:
//! a library registering into a table the host never reads, where the
//! symptom is a lookup answering "not found" for something that was
//! definitely registered.
//!
//! # A library lives while anything uses it
//!
//! The registry copies out every string, value and table a descriptor
//! names, and every handle into a library holds a lease on it: the code
//! and `ctx` its tables name stay mapped while one is held. So
//! [`Registry::retire`] — which takes a library's providers out and
//! leaves the mapping in place — is safe and dangles nothing, and so is
//! [`Registry::unload`], which refuses while a lease is held and asks the
//! library before it unmaps; a retired library is closed by
//! [`Registry::collect`] once nothing holds it. What returns from a call
//! is moved into the host's allocator, the rule [`crate::value::Alloc`]
//! states — an allocator outlives everything built through it.
//!
//! # Writing a library
//!
//! ```ignore
//! use guatiao::library::{Host, LibraryInfo};
//!
//! fn describe(host: Host) -> Option<&'static LibraryInfo> {
//!     // build the descriptor once, keep it and `host` in a `OnceLock` of your own
//! }
//! guatiao::guatiao_library!(describe);
//! ```
//!
//! A `OnceLock` inside a library is fine. The rule against process-global
//! state binds *this crate*, so that a host and a library can each link
//! their own copy of it with nothing to disagree about; a library holding
//! its own descriptor is not that.
//!
//! # A library can reach its host
//!
//! The [`Host`] a library is handed is valid for the life of the process:
//! a block the host leaks, carrying its name, its allocator and a
//! [`HostServices`] table. Through it a library asks `get(key)` and
//! `list(kind)` and gets **descriptors the registry built** for other
//! libraries' providers, read under the size each declares, in the host's
//! order, unavailable ones included — the caller asks each and chooses.
//! Each answer is pinned, so the provider's library stays loaded while
//! the view lives. Nothing borrowed from the registry escapes, so the
//! registry may change or be dropped while a library holds an answer;
//! after a drop every lookup answers `GUATIAO_ERR_GONE`. A lookup from an
//! entry point sees the libraries registered before it.

pub mod desc;
// What a host files a provider under. A `//` comment, never a `///`.
pub mod key;
// A kind as a Rust trait: the runtime the kind and provider macros call.
// Carries `unsafe`, listed in `tests/forbid_unsafe_per_module.rs`. A `//`
// comment, never a `///`.
pub mod kind;
// The notices convention on `meta`. Safe code over ordinary values. A
// `//` comment, never a `///`.
pub mod notices;
// The loader's `unsafe`, one directory: raw descriptor reads, the entry
// macros, the host block. Listed in `tests/forbid_unsafe_per_module.rs`
// with `kind/`'s files. A `//` comment, never a `///`.
pub mod raw;
// The registry of linked providers is independent of the file loader.
#[cfg(feature = "registry")]
pub mod registry;
// Native libraries in a statically linked Linux host: the system's own
// `ld.so` and C library, started inside the process (`static-dlopen`).
// Carries `unsafe`, listed in `tests/forbid_unsafe_per_module.rs`. A `//`
// comment, never a `///`.
#[cfg(guatiao_foreign)]
pub mod foreign;
// Finding libraries without running them. Behind `load` with the loader
// it feeds. A `//` comment, never a `///`.
#[cfg(feature = "loader")]
pub mod scan;
// What a source is: the trait and what it lists. Not behind `load`: a
// source file exports one and maps nothing. A `//` comment, never a `///`.
mod serving;
// Libraries that come and go while the host runs: a source the registry
// keeps, and `refresh`. Behind `load` with the registry. A `//` comment,
// never a `///`.
#[cfg(feature = "loader")]
pub mod source;
// Verified loading: the host's check over exactly the bytes a registry
// maps. Behind `load` with the registry. A `//` comment, never a `///`.
#[cfg(feature = "loader")]
pub mod verify;
// The copies verified loading keeps by digest, listed and removed on the
// host's word. Behind `load` with the registry. A `//` comment, never a
// `///`.
#[cfg(feature = "loader")]
pub mod verified;

pub use desc::{
    ABI_VERSION, HostInfo, HostServices, KindTable, KindTables, Kinds, LibraryInfo, ProviderInfo,
    Providers, SourceInfo,
};
pub use key::{KeyError, KeyFields, KeyTemplate, Subject};
pub use kind::{
    Borrowed, BorrowedMut, BytesMut, Instance, InstantiateError, Kind, KindHeader, KindMismatch,
    Object, ObjectRaw, Offer, ProviderError, Record, RecordLayout, RecordsMut, Remote,
};
pub use notices::{Notice, declare_notice, notices};
pub use raw::{
    DECLARES_SYMBOL, ENTRY_SYMBOL, EntryFn, Host, LibraryView, LocalLibrary, ProviderView,
    SOURCE_SETTINGS_MAX, SOURCE_SETTINGS_SYMBOL, SOURCE_SYMBOL, SourceFn, answer, read_host,
};
#[doc(hidden)]
pub use raw::{
    declaration, declaration_len, settings_bytes, settings_current, source_entry,
    typed_source_entry,
};
#[cfg(feature = "loader")]
pub use registry::{Dlopen, ImportSearch};
#[cfg(feature = "registry")]
pub use registry::{
    LoadError, Loaded, Loading, Provider, Registry, Retired, Skipped, UnloadError, WhyNot,
};
#[cfg(feature = "loader")]
pub use scan::{
    Declared, LoadReport, Order, Probe, RuleError, ScanRules, SearchPath, bundle_binary,
    declares_entry_symbol, probe, scan_dir, scan_dir_ordered, scan_dir_rules, scan_dir_with,
    scan_path, scan_path_with,
};
pub use serving::{Candidate, Note, Source};
#[cfg(feature = "loader")]
pub use source::{Refreshed, Refused, Served, SourceError};
#[cfg(feature = "loader")]
pub use verify::{Allowance, Checked, Placement, Role, Unsupported, Verified, Verify};
