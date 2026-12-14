// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! What a call into a wasm guest costs from a thread of 1 MiB and from one
//! of 16 MiB: the entry needs a stack of its own on the small one.
//!
//! `cargo run --release --manifest-path crates/guatiao-source-wasm/Cargo.toml
//! --example greet_stack` (with `GUATIAO_LIBRARY` naming a build of the core
//! with `load`) prints a line a thread size: microseconds a `greet`, the
//! median of five rounds of 5 000 after 200 warm-up calls.

#[path = "../tests/common/mod.rs"]
mod common;

use std::time::Instant;

use common::*;
use guatiao::value::wire;
use guatiao::{List, Map, Value};

const CALLS: u32 = 5000;

fn guest() -> String {
    let mut serves = Map::new();
    serves.set("greeter", texts(&["greet"]));
    let mut provider = Map::new();
    provider.set("id", "hello");
    provider.set("serves", serves);
    let mut providers = List::new();
    providers.push(provider);
    let mut declared = Map::new();
    declared.set("providers", providers);
    let escape = |bytes: &[u8]| -> String { bytes.iter().map(|b| format!("\\{b:02x}")).collect() };
    let declared = wire::to_bytes(&Value::from(declared)).expect("encoded");
    let mut answer = Map::new();
    answer.set("greeting", "hi");
    let answer = wire::to_bytes(&Value::from(answer)).expect("encoded");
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
        decl = escape(&declared),
        decl_len = declared.len(),
        answer = escape(&answer),
        answer_len = answer.len(),
    )
}

fn microseconds(dir: &std::path::Path, stack: usize) -> f64 {
    let dir = dir.to_path_buf();
    std::thread::Builder::new()
        .stack_size(stack)
        .spawn(move || {
            let mut registry = serving(&config(&[&dir], None));
            let changed = registry.refresh();
            assert!(changed.refused.is_empty(), "{changed:?}");
            let greeter = greeter(&registry, "hello_hello");
            for _ in 0..200 {
                greeter.greet("ana").expect("greeted");
            }
            let mut rounds: Vec<f64> = (0..5)
                .map(|_| {
                    let started = Instant::now();
                    for _ in 0..CALLS {
                        greeter.greet("ana").expect("greeted");
                    }
                    started.elapsed().as_secs_f64() * 1e6 / f64::from(CALLS)
                })
                .collect();
            rounds.sort_by(f64::total_cmp);
            rounds[2]
        })
        .expect("spawned")
        .join()
        .expect("ran")
}

fn main() {
    let dir = scratch("greet-stack");
    std::fs::write(
        dir.join("hello.guatiao"),
        "type = \"wasm\"\nmodule = \"hello\"\nkinds = [\"greeter\"]\nversion = \"1.0.0\"\n",
    )
    .expect("written");
    std::fs::write(
        dir.join("hello.wasm"),
        wat::parse_str(guest()).expect("the guest parses"),
    )
    .expect("written");
    for (name, stack) in [("1 MiB", 1 << 20), ("16 MiB", 16 << 20)] {
        println!(
            "greet from a {name} thread: {:.1} us",
            microseconds(&dir, stack)
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
