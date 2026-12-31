// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A host scoped to some kinds: a library it is handed to sees the
//! providers serving those kinds, and an answer about any other is the
//! answer about a provider that does not exist.

#![cfg(feature = "registry")]

#[cfg(feature = "loader")]
use guatiao::exports::library::{
    guatiao_registry_free, guatiao_registry_host, guatiao_registry_host_scoped,
    guatiao_registry_new, guatiao_registry_scope_source,
};
use guatiao::library::kind::{LibraryParts, ProviderParts};
use guatiao::library::{Host, ProviderInfo, Registry};
use guatiao::{Status, Str};

fn library(
    id: &'static str,
    key: &'static str,
    kinds: &'static [&'static str],
) -> impl Fn(Host) -> Option<LibraryParts> {
    move |_| {
        let provider = ProviderParts::builder(key).name(key).kinds(kinds).build();
        Some(LibraryParts::new(id, "1.0.0", vec![provider]))
    }
}

/// `plain_p` serves `plain`, `secret_p` serves `secret`, `both_p` serves
/// both.
fn registry() -> Registry {
    let mut registry = Registry::new("scoped", "1.0");
    for (id, key, kinds) in [
        ("plain_lib", "plain_p", &["plain"][..]),
        ("secret_lib", "secret_p", &["secret"][..]),
        ("both_lib", "both_p", &["plain", "secret"][..]),
    ] {
        registry
            .register_local(id, library(id, key, kinds))
            .expect("registers")
            .loaded()
            .expect("accepts this host");
    }
    registry
}

fn keys(views: Vec<guatiao::library::ProviderView>) -> Vec<String> {
    views.iter().map(|v| v.id().to_string()).collect()
}

/// What the raw `get`, `get_pinned`, `list` and `list_pinned` slots answer,
/// as the status and what they wrote.
struct Raw {
    host: Host,
}

impl Raw {
    fn services(&self) -> guatiao::library::HostServices {
        // SAFETY: a live block's descriptor, whose `services` is the table.
        unsafe { *(*self.host.as_raw()).services }
    }

    fn get(&self, key: &str, pinned: bool) -> (Status, *const ProviderInfo<'static>) {
        let services = self.services();
        let slot = if pinned {
            services.get_pinned
        } else {
            services.get
        }
        .expect("slot");
        let mut out: *const ProviderInfo = core::ptr::null();
        // SAFETY: the host's own slot, a readable key, a writable local.
        let status = unsafe { slot(services.ctx, Str::new(key), &mut out) };
        (status, out)
    }

    fn list(&self, kind: &str, pinned: bool) -> (Status, usize) {
        let services = self.services();
        let slot = if pinned {
            services.list_pinned
        } else {
            services.list
        }
        .expect("slot");
        let mut total = usize::MAX;
        // SAFETY: capacity zero writes nothing through `out`.
        let status = unsafe {
            slot(
                services.ctx,
                Str::new(kind),
                core::ptr::null_mut(),
                0,
                &mut total,
            )
        };
        (status, total)
    }
}

#[test]
fn the_default_host_sees_every_provider() {
    let mut registry = registry();
    let host = registry.host();
    assert_eq!(
        keys(host.list("").unwrap()),
        ["both_p", "plain_p", "secret_p"]
    );
    assert!(host.get("secret_p").unwrap().is_some());
}

#[test]
fn a_scoped_host_lists_only_what_serves_its_kinds() {
    let mut registry = registry();
    let host = registry.host_scoped(&["plain"]);
    assert_eq!(keys(host.list("plain").unwrap()), ["plain_p"]);
    assert_eq!(keys(host.list("").unwrap()), ["plain_p"]);
    assert!(host.list("secret").unwrap().is_empty());
    // A provider is bound as any kind it serves, so one serving a kind
    // outside the scope is hidden whole, though it also serves one inside.
    assert!(matches!(host.get("both_p"), Ok(None)));
    assert!(host.get("plain_p").unwrap().is_some());
    assert!(matches!(host.get("secret_p"), Ok(None)));
    assert!(matches!(host.get("nobody"), Ok(None)));
}

#[test]
fn a_key_outside_the_scope_answers_exactly_as_an_unknown_key_does() {
    let mut registry = registry();
    let raw = Raw {
        host: registry.host_scoped(&["plain"]),
    };
    for pinned in [false, true] {
        let hidden = raw.get("secret_p", pinned);
        let unknown = raw.get("nobody_p", pinned);
        assert_eq!(hidden.0, Status::GUATIAO_ERR_NOT_FOUND);
        assert_eq!(hidden, unknown, "pinned: {pinned}");
        assert!(hidden.1.is_null(), "nothing is written");
        // What is in scope is answered, so the comparison is not vacuous.
        assert_eq!(raw.get("plain_p", pinned).0, Status::GUATIAO_OK);
    }
}

#[test]
fn a_list_of_a_kind_outside_the_scope_counts_nothing() {
    let mut registry = registry();
    let raw = Raw {
        host: registry.host_scoped(&["plain"]),
    };
    for pinned in [false, true] {
        assert_eq!(
            raw.list("secret", pinned),
            (Status::GUATIAO_OK, 0),
            "pinned: {pinned}"
        );
        assert_eq!(raw.list("unheard-of", pinned), raw.list("secret", pinned));
        // Sizing every provider counts only the ones in scope.
        assert_eq!(raw.list("", pinned), (Status::GUATIAO_OK, 1));
        assert_eq!(raw.list("plain", pinned), (Status::GUATIAO_OK, 1));
    }
}

#[test]
fn an_empty_scope_sees_nothing() {
    let mut registry = registry();
    let host = registry.host_scoped(&[]);
    assert!(host.list("").unwrap().is_empty());
    assert!(matches!(host.get("plain_p"), Ok(None)));
}

#[test]
fn a_scope_is_one_host_whatever_the_order_and_never_the_unscoped_one() {
    let mut registry = registry();
    let a = registry.host_scoped(&["secret", "plain", "plain"]).as_raw();
    let b = registry.host_scoped(&["plain", "secret"]).as_raw();
    assert_eq!(a, b);
    assert_ne!(a, registry.host().as_raw());
    assert_ne!(a, registry.host_scoped(&["plain"]).as_raw());
    // The whole set of kinds the providers serve sees them all.
    let wide = registry.host_scoped(&["plain", "secret"]);
    assert_eq!(wide.list("").unwrap().len(), 3);
    assert_eq!(keys(wide.list("secret").unwrap()), ["both_p", "secret_p"]);
}

#[test]
fn a_scoped_host_follows_the_registry_and_is_gone_with_it() {
    let mut registry = Registry::new("scoped", "1.0");
    let host = registry.host_scoped(&["plain"]);
    assert!(host.get("plain_p").unwrap().is_none());
    registry
        .register_local("plain_lib", library("plain_lib", "plain_p", &["plain"]))
        .expect("registers")
        .loaded()
        .expect("accepts");
    assert!(host.get("plain_p").unwrap().is_some(), "a later load shows");
    drop(registry);
    assert_eq!(host.list("").err(), Some(Status::GUATIAO_ERR_GONE));
    assert_eq!(host.get("plain_p").err(), Some(Status::GUATIAO_ERR_GONE));
}

#[cfg(feature = "loader")]
#[test]
fn the_c_surface_hands_out_the_same_scoped_hosts() {
    // SAFETY: literal text and the default allocator.
    let reg =
        unsafe { guatiao_registry_new(Str::new("c-scoped"), Str::new("1.0"), core::ptr::null()) };
    let kinds = [Str::new("plain"), Str::new("secret")];
    // SAFETY: a live registry and two readable texts.
    let (full, scoped, again, none, absent) = unsafe {
        (
            guatiao_registry_host(reg),
            guatiao_registry_host_scoped(reg, kinds.as_ptr(), 2),
            guatiao_registry_host_scoped(reg, kinds.as_ptr(), 2),
            guatiao_registry_host_scoped(reg, core::ptr::null(), 0),
            guatiao_registry_host_scoped(reg, core::ptr::null(), 2),
        )
    };
    assert!(!scoped.is_null() && scoped != full);
    assert_eq!(scoped, again);
    assert!(
        !none.is_null() && none != scoped,
        "an empty scope is a host"
    );
    assert!(absent.is_null(), "kinds missing for a count above zero");
    // SAFETY: null handle, then a live one with a source nobody added.
    let (null_reg, unknown) = unsafe {
        (
            guatiao_registry_host_scoped(core::ptr::null_mut(), kinds.as_ptr(), 2),
            guatiao_registry_scope_source(reg, Str::new("no such source"), kinds.as_ptr(), 2),
        )
    };
    assert!(null_reg.is_null());
    assert_eq!(unknown, Status::GUATIAO_ERR_NOT_FOUND);
    // SAFETY: null handle.
    let status = unsafe {
        guatiao_registry_scope_source(core::ptr::null_mut(), Str::new("x"), kinds.as_ptr(), 2)
    };
    assert_eq!(status, Status::GUATIAO_ERR_NULL);
    // SAFETY: the handle is live and nothing else uses it.
    unsafe { guatiao_registry_free(reg) };
}

#[cfg(feature = "loader")]
#[test]
fn an_unknown_source_cannot_be_scoped() {
    let mut registry = Registry::new("scoped", "1.0");
    let refused = registry
        .scope_source("nobody", &["plain"])
        .expect_err("no source");
    assert_eq!(refused.status(), Status::GUATIAO_ERR_NOT_FOUND);
}
