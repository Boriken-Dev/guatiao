// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A kind that grew, served from WebAssembly: the source builds the table
//! from the description it is given, filling every generation's word and
//! leaving null the slots a guest's declaration does not name; Rust hosts
//! built at either generation read it.

mod common;

use common::*;
use guatiao::List;
use guatiao::Map;
use guatiao::Value;
use guatiao::value::wire;

fn escaped(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("\\{b:02x}")).collect()
}

/// A guest of two shelves answering 12 to every call: `full` names
/// `capacity`, `plain` does not.
fn guest() -> String {
    let mut providers = List::new();
    for (id, slots) in [
        ("full", &["count", "pack", "capacity"][..]),
        ("plain", &["count", "pack"][..]),
    ] {
        let mut named = List::new();
        for slot in slots {
            named.push(*slot);
        }
        let mut serves = Map::new();
        serves.set("shelf", named);
        let mut p = Map::new();
        p.set("id", id);
        p.set("serves", serves);
        providers.push(p);
    }
    let mut d = Map::new();
    d.set("providers", providers);
    let declared = wire::to_bytes(&Value::from(d)).expect("encoded");
    let answer = wire::to_bytes(&Value::from(12u64)).expect("encoded");
    format!(
        r#"(module
  (import "guatiao" "answer" (func $answer (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 1024) "{decl}")
  (data (i32.const 4096) "{answer}")
  (func (export "guatiao_guest_abi") (result i32) (i32.const 1))
  (func (export "guatiao_guest_alloc") (param i32) (result i32) (i32.const 8192))
  (func (export "guatiao_guest_declare") (result i32)
    (call $answer (i32.const 1024) (i32.const {decl_len}))
    (i32.const 0))
  (func (export "guatiao_guest_call") (param i32 i64 i32 i32) (result i32)
    (call $answer (i32.const 4096) (i32.const {answer_len}))
    (i32.const 0))
)"#,
        decl = escaped(&declared),
        decl_len = declared.len(),
        answer = escaped(&answer),
        answer_len = answer.len(),
    )
}

/// A registry over the guest, the source given the shelf kinds of
/// `document` (the kinds as they are now, or as they were born).
fn registry(name: &str, document: &str) -> (guatiao::library::Registry, std::path::PathBuf) {
    let dir = scratch(name);
    std::fs::write(
        dir.join("shelves.guatiao"),
        "type = \"wasm\"\nmodule = \"shelves\"\nkinds = [\"shelf\"]\nversion = \"1.0.0\"\n",
    )
    .expect("written");
    let bytes = wat::parse_str(guest()).expect("the guest is text the format reads");
    std::fs::write(dir.join("shelves.wasm"), bytes).expect("written");
    let kinds = repo().join(document).display().to_string();
    let mut config = config(&[&dir], None);
    config.set("kinds", texts(&[&kinds]));
    let mut registry = serving(&config);
    let changed = registry.refresh();
    assert!(changed.refused.is_empty(), "{changed:?}");
    (registry, dir)
}

const GROWN: &str = "examples/shelf_kind/include/shelf_kind.kinds.json";
const BORN: &str = "examples/shelf_kind/born/include/shelf_kind.kinds.json";

/// What a host after the kind grew reads of `key`: the generations its
/// table declares, `count`, and `capacity` when offered.
fn grown(registry: &guatiao::library::Registry, key: &str) -> (usize, u64, Option<u64>) {
    use shelf_kind::{Shelf, ShelfSlot};
    let offer = registry
        .offer::<dyn Shelf>(key)
        .expect("served")
        .expect("as the trait");
    let generations = offer.generations();
    let shelf = offer.shared().expect("an instance");
    let capacity = shelf
        .has_slot(ShelfSlot::Capacity)
        .then(|| shelf.capacity());
    (generations, shelf.count(), capacity)
}

/// What a host before the kind grew reads of `key`.
fn born(registry: &guatiao::library::Registry, key: &str) -> (usize, u64) {
    use shelf_kind_born::Shelf;
    let offer = registry
        .offer::<dyn Shelf>(key)
        .expect("served")
        .expect("as the trait");
    let generations = offer.generations();
    let shelf = offer.shared().expect("an instance");
    (generations, shelf.count())
}

#[test]
fn a_guest_serving_a_kind_that_grew_is_read_by_hosts_at_both_generations() {
    let (registry, dir) = registry("generations", GROWN);
    assert_eq!(grown(&registry, "shelves_full"), (2, 12, Some(12)));
    // A slot the declaration does not name is null; its generation's word
    // is filled all the same.
    assert_eq!(grown(&registry, "shelves_plain"), (2, 12, None));
    assert_eq!(born(&registry, "shelves_full"), (1, 12));
    drop(registry);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_source_given_the_kind_as_it_was_born_serves_that_generation() {
    let (registry, dir) = registry("generations-born", BORN);
    // `capacity` is no slot of the kind the source was given: the guest's
    // naming it is passed over, and the table ends at generation 0.
    assert_eq!(grown(&registry, "shelves_full"), (1, 12, None));
    let offered = registry.offer::<dyn shelf_kind::Shelf>("shelves_plain");
    let offer = offered.expect("served").expect("as the trait");
    assert_eq!(offer.generations(), 1);
    assert_eq!(grown(&registry, "shelves_plain"), (1, 12, None));
    drop(registry);
    let _ = std::fs::remove_dir_all(&dir);
}
