// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A call that finds every worker busy waits at most `Settings::worker_wait`
//! and then answers `Error::Busy`; with `None` it waits as long as it takes.
//!
//! Each test runs in a child process of its own, because the loader keeps
//! the first start's settings for the life of the process.

#![cfg(guatiao_foreign)]

extern crate alloc;

use alloc::sync::Arc;
use core::ffi::c_void;
use core::sync::atomic::{AtomicI32, Ordering};
use core::time::Duration;
use std::path::PathBuf;
use std::process::Command;
use std::thread;
use std::time::Instant;

use guatiao::library::foreign::{Error, Foreign, Library, Settings};

#[repr(C)]
struct Gate {
    started: AtomicI32,
    release: AtomicI32,
    tid: i64,
}

fn settings(wait: Option<Duration>) -> Settings {
    let mut s = Settings::default();
    s.workers = 1;
    s.max_workers = 1;
    s.worker_wait = wait;
    // A glibc host's own C library already handles signal 33.
    s.allow_reserved_signal_handlers = cfg!(target_env = "gnu");
    s
}

/// `c_consumer/blocker.c`, built for this process.
fn fixture() -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("guatiao-foreign");
    std::fs::create_dir_all(&dir).expect("a temporary directory");
    let out = dir.join(format!("libblocker-{}.so", std::process::id()));
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/c_consumer/blocker.c");
    let cc = std::env::var_os("CC").unwrap_or_else(|| "cc".into());
    let output = Command::new(cc)
        .args(["-shared", "-fPIC", "-O2", "-o"])
        .arg(&out)
        .arg(&source)
        .output()
        .expect("the C compiler runs");
    assert!(
        output.status.success(),
        "the fixture builds: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    out
}

/// Runs the test `name`'s body here when this is its child process; else
/// runs the child and checks it passed.
fn in_a_fresh_process(name: &str) -> bool {
    if std::env::var("GUATIAO_FOREIGN_FRESH").as_deref() == Ok(name) {
        assert!(Foreign::get().is_none(), "the child starts nothing first");
        return true;
    }
    let output = Command::new(std::env::current_exe().expect("the test binary"))
        .args(["--exact", name, "--test-threads=1", "--nocapture"])
        .env("GUATIAO_FOREIGN_FRESH", name)
        .output()
        .expect("the child runs");
    assert!(
        output.status.success() && String::from_utf8_lossy(&output.stdout).contains("1 passed"),
        "{name} in a fresh process: {}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    false
}

/// Starts a job on the only worker that holds it until released; answers
/// the gate, the thread running the call and the library.
fn hold_the_worker(foreign: Foreign) -> (&'static Gate, thread::JoinHandle<()>, Library) {
    let library = foreign.open(fixture()).expect("the fixture opens");
    let job = library
        .symbol("fixture_block")
        .expect("looked up")
        .expect("exported");
    let gate: &'static Gate = Box::leak(Box::new(Gate {
        started: AtomicI32::new(0),
        release: AtomicI32::new(0),
        tid: 0,
    }));
    let at = core::ptr::from_ref(gate) as usize;
    // SAFETY: `fixture_block` takes a `struct gate *`, which `Gate` mirrors,
    // alive for the process.
    let job = unsafe { job.as_job() };
    let holder = thread::spawn(move || {
        // SAFETY: as above.
        unsafe { foreign.call(job, at as *mut c_void) }.expect("the held job runs");
    });
    let until = Instant::now() + Duration::from_secs(10);
    while gate.started.load(Ordering::Acquire) == 0 {
        assert!(Instant::now() < until, "the job never started");
        thread::sleep(Duration::from_millis(1));
    }
    (gate, holder, library)
}

#[test]
fn a_call_that_finds_every_worker_busy_is_busy_after_the_wait() {
    if !in_a_fresh_process("a_call_that_finds_every_worker_busy_is_busy_after_the_wait") {
        return;
    }
    let wait = Duration::from_millis(500);
    let foreign = Foreign::start(&settings(Some(wait))).expect("the loader starts");
    let (gate, holder, library) = hold_the_worker(foreign);

    let begun = Instant::now();
    let refused = library
        .symbol("fixture_quick")
        .expect_err("no worker is free");
    let took = begun.elapsed();
    assert!(
        matches!(refused, Error::Busy { waited } if waited == wait),
        "{refused:?}"
    );
    assert!(took >= wait, "it waited the whole bound: {took:?}");
    assert!(
        took < wait + Duration::from_secs(1),
        "and no longer: {took:?}"
    );
    assert_eq!(foreign.workers(), 1, "no worker was added past the maximum");

    // Nothing was damaged: once the job ends the same call goes through.
    gate.release.store(1, Ordering::Release);
    holder.join().expect("the held job ended");
    assert!(library.symbol("fixture_quick").expect("runs").is_some());
}

#[test]
fn with_no_wait_a_call_waits_for_the_worker_as_long_as_it_takes() {
    if !in_a_fresh_process("with_no_wait_a_call_waits_for_the_worker_as_long_as_it_takes") {
        return;
    }
    let foreign = Foreign::start(&settings(None)).expect("the loader starts");
    let (gate, holder, library) = hold_the_worker(foreign);

    let library = Arc::new(library);
    let waiting = {
        let library = Arc::clone(&library);
        thread::spawn(move || library.symbol("fixture_quick").map(|s| s.is_some()))
    };
    thread::sleep(Duration::from_millis(2500));
    assert!(!waiting.is_finished(), "it is still waiting for the worker");

    gate.release.store(1, Ordering::Release);
    holder.join().expect("the held job ended");
    assert!(waiting.join().expect("no panic").expect("then it runs"));
}
