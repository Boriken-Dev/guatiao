// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Taking a library back out: retiring it, and unloading it on the host's
//! word.
//!
//! `hello_library` is a real `cdylib`, so these run against a real
//! mapping rather than a descriptor built in this process.
//!
//! Whether the mapping is genuinely gone after an unload is measured in
//! `library_unmaps.rs`, which needs a process of its own.

// The tests that map a file also need `loader` and the example libraries, which are
// dev-dependencies a musl build of the tests does not have.
#![cfg(feature = "registry")]

#[cfg(all(feature = "loader", not(target_env = "musl")))]
use std::path::PathBuf;

#[cfg(all(feature = "loader", not(target_env = "musl")))]
use guatiao::library::Skipped;
use guatiao::library::{LibraryInfo, Registry, UnloadError};
#[cfg(all(feature = "loader", not(target_env = "musl")))]
use guatiao::value::status::Status;

/// One load at a time across this binary's tests.
///
/// These map and unmap the same file. A test unloading it while another
/// is calling through a table it took from the same mapping would be
/// reading freed code.
#[cfg(all(feature = "loader", not(target_env = "musl")))]
fn one_at_a_time() -> std::sync::MutexGuard<'static, ()> {
    static LOADS: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOADS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(all(feature = "loader", not(target_env = "musl")))]
#[path = "../../../testing/artifacts.rs"]
mod artifacts;

/// Where cargo put the example library. As `library_load.rs` finds it:
/// from this binary's own path, because an integration test gets no
/// `OUT_DIR` and the example is a dev-dependency already built beside us.
#[cfg(all(feature = "loader", not(target_env = "musl")))]
fn library_path() -> PathBuf {
    artifacts::library("hello_library").expect("hello_library is built")
}

/// Retiring takes the library's providers with it, and the key is free
/// again.
#[cfg(all(feature = "loader", not(target_env = "musl")))]
#[test]
fn retiring_takes_the_providers_and_frees_the_key() {
    let _one = one_at_a_time();
    let path = library_path();
    let mut registry = Registry::new("retire-tests", "1.0");
    registry
        .load_file(&path)
        .expect("the example library loads")
        .loaded()
        .expect("it accepts this host");
    assert!(registry.providers("greeter").next().is_some());

    let retired = registry.retire("hello_library").expect("it is loaded");
    assert_eq!(retired.id, "hello_library");
    assert_eq!(retired.providers, 4);
    assert!(registry.providers("greeter").next().is_none());
    assert!(registry.loaded().is_empty());
    assert!(registry.provider("hello_library_greeter").is_none());
    assert!(registry.all().is_empty());

    // What a library asks the host for is the same snapshot, republished.
    // `Host::get` reports `GUATIAO_ERR_NOT_FOUND` as `Ok(None)`.
    let host = registry.host();
    assert!(
        host.get("hello_library_greeter")
            .expect("the services answer")
            .is_none()
    );
    assert!(
        host.list("greeter")
            .expect("the services answer")
            .is_empty()
    );

    // And the key is free: a retired library is not `AlreadyLoaded`.
    let again = registry.load_file(&path).expect("it loads a second time");
    assert!(
        again.loaded().is_some(),
        "a retired library may be loaded again"
    );
}

/// Only the retired library's providers leave; a second library keeps
/// its own, and the key map still answers for them.
#[cfg(all(feature = "loader", not(target_env = "musl")))]
#[test]
fn retiring_one_library_leaves_the_others() {
    let _one = one_at_a_time();
    let mut registry = Registry::new("retire-tests", "1.0");
    registry
        .register_entry("cli", entry)
        .expect("a linked library registers")
        .loaded()
        .expect("it accepts this host");
    registry
        .load_file(&library_path())
        .expect("the example library loads")
        .loaded()
        .expect("it accepts this host");

    registry.retire("hello_library").expect("it is loaded");
    assert_eq!(registry.loaded().len(), 1);
    assert_eq!(registry.loaded()[0].id, "linked_library");
    assert!(registry.provider("linked_greeter").is_some());
    assert!(registry.provider("hello_library_greeter").is_none());
}

/// An unknown key is `NotFound`, and nothing moves.
#[cfg(all(feature = "loader", not(target_env = "musl")))]
#[test]
fn retiring_an_unknown_key_changes_nothing() {
    let _one = one_at_a_time();
    let mut registry = Registry::new("retire-tests", "1.0");
    registry
        .load_file(&library_path())
        .expect("the example library loads")
        .loaded()
        .expect("it accepts this host");
    let before = registry.all().len();

    let why = registry.retire("nonesuch").expect_err("nothing answers");
    assert!(matches!(why, UnloadError::NotFound { key } if key == "nonesuch"));
    assert_eq!(registry.all().len(), before);
}

/// A library the host LINKS retires like any other: there is nothing to
/// unmap, and retiring never unmaps anything.
#[test]
fn a_linked_library_retires() {
    let mut registry = Registry::new("retire-tests", "1.0");
    registry
        .register_entry("cli", entry)
        .expect("a linked library registers")
        .loaded()
        .expect("it accepts this host");
    assert!(registry.provider("linked_greeter").is_some());

    let retired = registry.retire("linked_library").expect("it is loaded");
    assert_eq!(retired.providers, 1);
    assert!(registry.provider("linked_greeter").is_none());
    assert!(registry.collect().is_empty());

    // And the name is free again, as a file's path would be.
    assert!(
        registry
            .register_entry("cli", entry)
            .expect("it registers")
            .loaded()
            .is_some()
    );
}

/// Retiring through the C surface answers the same, and an unknown key is
/// `GUATIAO_ERR_NOT_FOUND`.
#[cfg(all(feature = "loader", not(target_env = "musl")))]
#[test]
fn the_c_surface_retires() {
    use guatiao::value::types::Str;

    let _one = one_at_a_time();
    let path = library_path();
    let path = path.to_string_lossy().into_owned();

    // SAFETY: the two names are readable for the call and the allocator
    // is this crate's own.
    let reg = unsafe {
        guatiao::exports::library::guatiao_registry_new(
            Str::new("c-retire"),
            Str::new("1.0"),
            guatiao::Alloc::rust().as_raw(),
        )
    };
    assert!(!reg.is_null());
    let mut answer = guatiao::value::types::Value::absent();
    // SAFETY: `reg` is live, the path is readable, `answer` is writable.
    let status = unsafe {
        guatiao::exports::library::guatiao_registry_load_file(
            reg,
            Str::new(&path),
            guatiao::Alloc::rust().as_raw(),
            &mut answer,
        )
    };
    assert_eq!(status, Status::GUATIAO_OK);
    drop(answer);

    // SAFETY: `reg` is live and the key is readable.
    assert_eq!(
        unsafe {
            guatiao::exports::library::guatiao_registry_retire(reg, Str::new("hello_library"))
        },
        Status::GUATIAO_OK
    );
    // SAFETY: as above.
    assert_eq!(
        unsafe {
            guatiao::exports::library::guatiao_registry_retire(reg, Str::new("hello_library"))
        },
        Status::GUATIAO_ERR_NOT_FOUND,
        "it left with the first call"
    );
    // SAFETY: the handle is live and used nowhere else.
    unsafe { guatiao::exports::library::guatiao_registry_free(reg) };
}

/// A library the host loaded twice under two keys, and retiring one.
#[cfg(all(feature = "loader", not(target_env = "musl")))]
#[test]
fn a_second_registration_of_the_same_file_is_still_skipped_until_it_retires() {
    let _one = one_at_a_time();
    let path = library_path();
    let mut registry = Registry::new("retire-tests", "1.0");
    registry
        .load_file(&path)
        .expect("the example library loads")
        .loaded()
        .expect("it accepts this host");
    assert!(matches!(
        registry
            .load_file(&path)
            .expect("a repeat is an answer")
            .skipped(),
        Some(Skipped::AlreadyLoaded { .. })
    ));

    registry.retire("hello_library").expect("it is loaded");
    assert!(
        registry
            .load_file(&path)
            .expect("it loads")
            .loaded()
            .is_some()
    );
}

/// The library says no while anything it allocated is still out, and yes
/// once it is gone. Its `unload` slot is the only side that can know.
#[cfg(all(feature = "loader", not(target_env = "musl")))]
#[test]
fn a_library_with_values_outstanding_refuses_and_then_agrees() {
    let _one = one_at_a_time();
    let path = library_path();
    let mut registry = Registry::new("unload-tests", "1.0");
    registry
        .load_file(&path)
        .expect("the example library loads")
        .loaded()
        .expect("it accepts this host");

    // A tree the library built through its own counted allocator. While
    // it is alive the library refuses to be unmapped -- freeing it would
    // call an allocator that is no longer there.
    let answer = greet(&registry, "ada");
    // No handle holds the library, so only its own slot can see the tree.
    let why = registry
        .unload("hello_library")
        .expect_err("a value is still out");
    assert!(
        matches!(
            why,
            UnloadError::Refused { ref key, status }
                if key == "hello_library" && status == Status::GUATIAO_ERR_BUSY
        ),
        "{why:?}"
    );
    assert!(
        registry.provider("hello_library_greeter").is_some(),
        "a refusal leaves the registry exactly as it was"
    );

    drop(answer);
    // The tree is gone, and nothing else was taken from the library.
    registry
        .unload("hello_library")
        .expect("nothing is outstanding now");
    assert!(registry.loaded().is_empty());
}

/// A library the host LINKS cannot be unmapped, and says so rather than
/// pretending.
#[test]
fn a_linked_library_cannot_be_unloaded() {
    let mut registry = Registry::new("unload-tests", "1.0");
    registry
        .register_entry("cli", entry)
        .expect("a linked library registers")
        .loaded()
        .expect("it accepts this host");

    // There is nothing mapped to unmap, which is the answer.
    let why = registry.unload("linked_library").expect_err("it is linked");
    assert!(matches!(why, UnloadError::Linked { key } if key == "linked_library"));
    assert!(
        registry.provider("linked_greeter").is_some(),
        "a refusal leaves it registered"
    );

    // And retiring it, which never unmaps anything, works.
    registry.retire("linked_library").expect("it is loaded");
}

/// An unknown key is `NOT_FOUND` before anything is asked.
#[test]
fn unloading_an_unknown_key_is_not_found() {
    let mut registry = Registry::new("unload-tests", "1.0");
    // Nothing answers to the key, so nothing is asked.
    let why = registry.unload("nonesuch").expect_err("nothing answers");
    assert!(matches!(why, UnloadError::NotFound { key } if key == "nonesuch"));
}

/// Unloading through the C surface: the library's refusal is
/// `GUATIAO_ERR_WRONG_KIND`, an unknown key is `GUATIAO_ERR_NOT_FOUND`.
#[cfg(all(feature = "loader", not(target_env = "musl")))]
#[test]
fn the_c_surface_unloads() {
    use guatiao::value::types::Str;

    let _one = one_at_a_time();
    let path = library_path();
    let path = path.to_string_lossy().into_owned();

    // SAFETY: the names are readable for the call and the allocator is
    // this crate's own.
    let reg = unsafe {
        guatiao::exports::library::guatiao_registry_new(
            Str::new("c-unload"),
            Str::new("1.0"),
            guatiao::Alloc::rust().as_raw(),
        )
    };
    assert!(!reg.is_null());
    let mut answer = guatiao::value::types::Value::absent();
    // SAFETY: `reg` is live, the path is readable, `answer` is writable.
    let status = unsafe {
        guatiao::exports::library::guatiao_registry_load_file(
            reg,
            Str::new(&path),
            guatiao::Alloc::rust().as_raw(),
            &mut answer,
        )
    };
    assert_eq!(status, Status::GUATIAO_OK);
    drop(answer);

    // SAFETY: as above; the key is readable. Nothing this test built is
    // outstanding, so the library agrees.
    assert_eq!(
        unsafe {
            guatiao::exports::library::guatiao_registry_unload(reg, Str::new("hello_library"))
        },
        Status::GUATIAO_OK
    );
    // SAFETY: as above.
    assert_eq!(
        unsafe {
            guatiao::exports::library::guatiao_registry_unload(reg, Str::new("hello_library"))
        },
        Status::GUATIAO_ERR_NOT_FOUND
    );
    // SAFETY: the handle is live and used nowhere else.
    unsafe { guatiao::exports::library::guatiao_registry_free(reg) };
}

/// Collecting through the C surface: a retired library nothing uses is
/// closed and named in a list of keys; a second collect names nothing.
#[cfg(all(feature = "loader", not(target_env = "musl")))]
#[test]
fn the_c_surface_collects() {
    use guatiao::value::convert::TryAsRef;
    use guatiao::value::types::{List, Str, Value};

    let _one = one_at_a_time();
    let path = library_path();
    let path = path.to_string_lossy().into_owned();
    let alloc = guatiao::Alloc::rust().as_raw();
    // SAFETY: the names are readable for the call and the allocator is
    // this crate's own.
    let reg = unsafe {
        guatiao::exports::library::guatiao_registry_new(
            Str::new("c-collect"),
            Str::new("1.0"),
            alloc,
        )
    };
    assert!(!reg.is_null());
    let mut answer = Value::absent();
    // SAFETY: `reg` is live, the path is readable, `answer` is writable.
    let status = unsafe {
        guatiao::exports::library::guatiao_registry_load_file(
            reg,
            Str::new(&path),
            alloc,
            &mut answer,
        )
    };
    assert_eq!(status, Status::GUATIAO_OK);
    drop(answer);
    // SAFETY: `reg` is live and the key is readable.
    let status = unsafe {
        guatiao::exports::library::guatiao_registry_retire(reg, Str::new("hello_library"))
    };
    assert_eq!(status, Status::GUATIAO_OK);

    let collect = |out: &mut Value| {
        // SAFETY: `reg` is live, the allocator is ours, `out` is writable.
        unsafe { guatiao::exports::library::guatiao_registry_collect(reg, alloc, out) }
    };
    let mut keys = Value::absent();
    assert_eq!(collect(&mut keys), Status::GUATIAO_OK);
    let keys: &List = TryAsRef::try_as_ref(&keys).expect("a list");
    let keys: Vec<&str> = keys
        .iter()
        .filter_map(TryAsRef::<str>::try_as_ref)
        .collect();
    assert_eq!(keys, ["hello_library"]);
    let mut again = Value::absent();
    assert_eq!(collect(&mut again), Status::GUATIAO_OK);
    assert_eq!(
        TryAsRef::<List>::try_as_ref(&again).map(|l| l.len()),
        Some(0),
        "closed once"
    );
    // SAFETY: the handle is live and used nowhere else.
    unsafe { guatiao::exports::library::guatiao_registry_free(reg) };
}

/// `{"greeting": ...}` from the example library's greeter, built through
/// the library's own allocator.
///
/// Read the way the crate documents a table: check the size the library
/// compiled it at against a frozen floor, then project the slot through
/// the raw pointer.
#[cfg(all(feature = "loader", not(target_env = "musl")))]
fn greet(registry: &Registry, name: &str) -> guatiao::Value {
    use guatiao::value::types::{Map, Text};
    use hello_library::GreeterVtable;

    let provider = registry
        .provider("hello_library_greeter")
        .expect("the greeter is loaded");
    let (ptr, size) = provider.vtable();
    assert!(size >= GreeterVtable::floor());
    // SAFETY: the provider claims the `greeter` kind, whose table this
    // test's dev-dependency declares, and the size check established
    // `greet` is present.
    let greet = unsafe { core::ptr::addr_of!((*(ptr as *const GreeterVtable)).greet).read() }
        .expect("a greeter has a greet slot");

    let mut config = Map::new();
    config.set("name", Text::new(name));
    let config = guatiao::Value::from(config);
    let mut answer = guatiao::Value::absent();
    // SAFETY: the greeter's contract; `config` is well formed and
    // `answer` is a writable local.
    let status = unsafe { greet(provider.ctx(), &config, &mut answer) };
    assert_eq!(status, Status::GUATIAO_OK);
    answer
}

// --- a library this binary links, for the `Linked` cases ---------------

/// A `Str` array holds raw pointers, so it is not `Sync` without saying
/// why. These address string literals in this test binary.
struct Names<const N: usize>([guatiao::value::types::Str<'static>; N]);
// SAFETY: a constant never written, whose pointers address literals in
// this binary.
unsafe impl<const N: usize> Sync for Names<N> {}

static LINKED_KINDS: Names<1> = Names([guatiao::value::types::Str::new("greeter")]);

/// Built once and leaked, which is the contract an entry point makes: the
/// descriptor lives as long as the code that answered with it.
///
/// # Safety
///
/// Called by the registry with this host's descriptor.
unsafe extern "C" fn entry(_host: *const guatiao::library::HostInfo) -> *const LibraryInfo {
    use guatiao::library::{Kinds, ProviderInfo, Providers};
    use guatiao::value::types::{MaybeNull, Str};

    struct Described {
        #[allow(dead_code)]
        providers: Vec<ProviderInfo<'static>>,
        desc: LibraryInfo<'static>,
    }
    // SAFETY: built once, never written again, and every pointer in it
    // addresses something this struct owns and keeps.
    unsafe impl Sync for Described {}
    unsafe impl Send for Described {}

    static DESCRIBED: std::sync::OnceLock<Described> = std::sync::OnceLock::new();
    let described = DESCRIBED.get_or_init(|| {
        let providers = vec![ProviderInfo {
            struct_size: size_of::<ProviderInfo>() as u32,
            vtable_size: 0,
            kinds: Kinds::new(&LINKED_KINDS.0),
            id: Str::new("linked_greeter"),
            display_name: Str::new("Linked"),
            config: core::ptr::null(),
            vtable: core::ptr::null(),
            ctx: core::ptr::null_mut(),
            meta: MaybeNull::null(),
            version: Str::new(""),
            available: None,
            tables: guatiao::library::KindTables::empty(),
            create: None,
            destroy: None,
            kind_descriptions: Str::new(""),
        }];
        let desc = LibraryInfo {
            struct_size: size_of::<LibraryInfo>() as u32,
            abi_version: guatiao::library::ABI_VERSION,
            id: Str::new("linked_library"),
            version: Str::new("1.0.0"),
            providers: Providers {
                ptr: providers.as_ptr(),
                len: providers.len(),
                stride: size_of::<ProviderInfo>(),
            },
            meta: MaybeNull::null(),
            unload: None,
        };
        Described { providers, desc }
    });
    &described.desc
}
