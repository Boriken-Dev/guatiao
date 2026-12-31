// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A registry that has peers answers for them: a library it loaded finds
//! their providers through its host, under the host's scope, and a registry
//! that is gone answers nothing.

#![cfg(feature = "registry")]

use guatiao::Status;
use guatiao::library::kind::{LibraryParts, ProviderParts};
use guatiao::library::{Host, ProviderView, Registry};

fn library(
    id: &'static str,
    key: &'static str,
    kinds: &'static [&'static str],
) -> impl Fn(Host) -> Option<LibraryParts> {
    move |_| {
        let provider = ProviderParts::builder(key).name(id).kinds(kinds).build();
        Some(LibraryParts::new(id, "1.0.0", vec![provider]))
    }
}

fn registry_of(
    name: &str,
    libraries: &[(&'static str, &'static str, &'static [&'static str])],
) -> Registry {
    let mut registry = Registry::new(name, "1.0");
    for (id, key, kinds) in libraries {
        registry
            .register_local(id, library(id, key, kinds))
            .expect("registers")
            .loaded()
            .expect("accepts this host");
    }
    registry
}

fn keys(views: Vec<ProviderView>) -> Vec<String> {
    views.iter().map(|v| v.id().to_string()).collect()
}

#[test]
fn a_host_answers_for_its_registrys_peers_after_its_own() {
    let mut script = registry_of("script", &[("mine_lib", "mine", &["mail"])]);
    let bundled = registry_of("bundled", &[("ews_lib", "ews", &["mail"])]);
    let other = registry_of("other", &[("route_lib", "route_a", &["route"])]);
    script.add_peer(&bundled);
    script.add_peer(&other);
    let host = script.host();
    assert_eq!(keys(host.list("mail").unwrap()), ["mine", "ews"]);
    assert_eq!(keys(host.list("route").unwrap()), ["route_a"]);
    assert_eq!(keys(host.list("").unwrap()), ["mine", "ews", "route_a"]);
    assert!(host.get("ews").unwrap().is_some());
    assert!(host.get("route_a").unwrap().is_some());
    assert!(matches!(host.get("nobody"), Ok(None)));
    // Only the registry given the peers answers for them.
    let mut bundled = bundled;
    assert_eq!(keys(bundled.host().list("").unwrap()), ["ews"]);
}

#[test]
fn a_peer_is_not_reached_through_a_peer() {
    let mut a = registry_of("a", &[("a_lib", "a_p", &["k"])]);
    let mut b = registry_of("b", &[("b_lib", "b_p", &["k"])]);
    let c = registry_of("c", &[("c_lib", "c_p", &["k"])]);
    b.add_peer(&c);
    a.add_peer(&b);
    assert_eq!(keys(a.host().list("k").unwrap()), ["a_p", "b_p"]);
    assert!(matches!(a.host().get("c_p"), Ok(None)));
    // Peers of each other answer once each, and a registry is not its own.
    b.add_peer(&a);
    a.add_peer(&a);
    a.add_peer(&b);
    assert_eq!(keys(a.host().list("k").unwrap()), ["a_p", "b_p"]);
    assert_eq!(keys(b.host().list("k").unwrap()), ["b_p", "c_p", "a_p"]);
}

#[test]
fn a_key_a_registry_holds_shadows_a_peers() {
    let mut script = registry_of("script", &[("one_lib", "same", &["k"])]);
    let bundled = registry_of(
        "bundled",
        &[("two_lib", "same", &["k"]), ("t_lib", "t", &["k"])],
    );
    script.add_peer(&bundled);
    let host = script.host();
    assert_eq!(keys(host.list("k").unwrap()), ["same", "t"]);
    let view = host.get("same").unwrap().expect("found");
    assert_eq!(view.display_name(), "one_lib", "its own, not the peer's");
}

#[test]
fn a_scoped_host_sees_only_its_kinds_among_the_peers_too() {
    let mut script = registry_of("script", &[("mine_lib", "mine", &["mail"])]);
    let bundled = registry_of(
        "bundled",
        &[
            ("ews_lib", "ews", &["mail"]),
            ("route_lib", "route_a", &["route"]),
            ("both_lib", "both", &["mail", "route"]),
        ],
    );
    script.add_peer(&bundled);
    let scoped = script.host_scoped(&["mail"]);
    assert_eq!(keys(scoped.list("").unwrap()), ["mine", "ews"]);
    assert!(scoped.get("ews").unwrap().is_some());
    assert!(matches!(scoped.get("route_a"), Ok(None)));
    assert!(
        matches!(scoped.get("both"), Ok(None)),
        "one outside the scope hides it whole"
    );
    let none = script.host_scoped(&[]);
    assert!(none.list("").unwrap().is_empty());
    assert!(matches!(none.get("ews"), Ok(None)));
}

#[test]
fn a_hosts_scope_is_not_widened_by_a_peer_that_holds_the_same_key() {
    let mut script = registry_of("script", &[("secret_lib", "same", &["secret"])]);
    let bundled = registry_of("bundled", &[("plain_lib", "same", &["plain"])]);
    script.add_peer(&bundled);
    let scoped = script.host_scoped(&["plain"]);
    assert!(
        matches!(scoped.get("same"), Ok(None)),
        "its own key hides, as unknown"
    );
    assert!(scoped.list("plain").unwrap().is_empty());
}

#[test]
fn a_peer_follows_its_registry_and_is_gone_with_it() {
    let mut script = registry_of("script", &[]);
    let mut bundled = registry_of("bundled", &[]);
    script.add_peer(&bundled);
    let host = script.host();
    assert!(host.get("late").unwrap().is_none());
    bundled
        .register_local("late_lib", library("late_lib", "late", &["k"]))
        .expect("registers")
        .loaded()
        .expect("accepts");
    let view = host.get("late").unwrap().expect("a later load shows");
    drop(bundled);
    // The pin keeps the provider's library; the registry's answers stop.
    assert_eq!(view.id(), "late");
    assert!(host.get("late").unwrap().is_none());
    assert_eq!(host.list("k").unwrap().len(), 0);
    drop(script);
    assert_eq!(host.list("").err(), Some(Status::GUATIAO_ERR_GONE));
}

#[test]
fn a_removed_peer_stops_answering_and_a_shadowed_key_falls_through() {
    let mut script = registry_of("script", &[("mine_lib", "mine", &["k"])]);
    let first = registry_of("first", &[("one_lib", "same", &["k"])]);
    let second = registry_of(
        "second",
        &[("two_lib", "same", &["k"]), ("t_lib", "t", &["k"])],
    );
    script.add_peer(&first);
    script.add_peer(&second);
    let host = script.host();
    assert_eq!(keys(host.list("k").unwrap()), ["mine", "same", "t"]);
    let view = host.get("same").unwrap().expect("found");
    assert_eq!(view.display_name(), "one_lib");

    assert!(script.remove_peer(&first));
    assert_eq!(keys(host.list("k").unwrap()), ["mine", "same", "t"]);
    let view_after = host.get("same").unwrap().expect("the next peer's");
    assert_eq!(view_after.display_name(), "two_lib");
    // What was answered before keeps working.
    assert_eq!(view.id(), "same");
    assert_eq!(view.display_name(), "one_lib");

    assert!(script.remove_peer(&second));
    assert_eq!(keys(host.list("").unwrap()), ["mine"]);
    assert!(matches!(host.get("same"), Ok(None)));
    assert!(matches!(host.get("t"), Ok(None)));
    assert_eq!(view_after.id(), "same");
}

#[test]
fn a_scoped_host_stops_seeing_a_removed_peer() {
    let mut script = registry_of("script", &[("mine_lib", "mine", &["mail"])]);
    let bundled = registry_of("bundled", &[("ews_lib", "ews", &["mail"])]);
    script.add_peer(&bundled);
    let scoped = script.host_scoped(&["mail"]);
    assert!(scoped.get("ews").unwrap().is_some());
    assert!(script.remove_peer(&bundled));
    assert!(matches!(scoped.get("ews"), Ok(None)));
    assert_eq!(keys(scoped.list("").unwrap()), ["mine"]);
}

#[test]
fn removing_a_peer_answers_whether_it_was_one() {
    let mut script = registry_of("script", &[("mine_lib", "mine", &["k"])]);
    let bundled = registry_of("bundled", &[("ews_lib", "ews", &["k"])]);
    assert!(!script.remove_peer(&bundled), "never added");
    script.add_peer(&bundled);
    assert!(script.remove_peer(&bundled));
    assert!(!script.remove_peer(&bundled), "already removed");
    assert!(!script.remove_peer(&script), "never its own peer");
    assert_eq!(keys(script.host().list("").unwrap()), ["mine"]);
    // Added again, it answers again.
    script.add_peer(&bundled);
    assert_eq!(keys(script.host().list("").unwrap()), ["mine", "ews"]);
}

#[test]
fn a_removed_peer_still_answers_for_another_registry() {
    let mut a = registry_of("a", &[("a_lib", "a_p", &["k"])]);
    let mut b = registry_of("b", &[("b_lib", "b_p", &["k"])]);
    let shared = registry_of("shared", &[("s_lib", "s", &["k"])]);
    a.add_peer(&shared);
    b.add_peer(&shared);
    assert!(a.remove_peer(&shared));
    assert!(matches!(a.host().get("s"), Ok(None)));
    assert_eq!(keys(b.host().list("k").unwrap()), ["b_p", "s"]);
    assert!(b.host().get("s").unwrap().is_some());
}
