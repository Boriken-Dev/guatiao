// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A worker past the starting count ends its thread after
//! `Settings::worker_idle` without a job, and the pool starts one again when
//! a burst needs it.
//!
//! The test runs in a child process of its own: the loader keeps the first
//! start's settings for the life of the process, and the thread count it
//! reads is the process's.

#![cfg(guatiao_foreign)]

use core::ffi::c_void;
use core::sync::atomic::{AtomicI32, Ordering};
use core::time::Duration;
use std::path::PathBuf;
use std::process::Command;
use std::thread;
use std::time::Instant;

use guatiao::library::foreign::{Foreign, Library, Settings};

#[repr(C)]
struct Gate {
    started: AtomicI32,
    release: AtomicI32,
    tid: i64,
}

const BURST: usize = 4;

fn settings() -> Settings {
    let mut s = Settings::default();
    s.workers = 1;
    s.max_workers = BURST;
    s.worker_idle = Some(Duration::from_secs(1));
    // A glibc host's own C library already handles signal 33.
    s.allow_reserved_signal_handlers = cfg!(target_env = "gnu");
    s
}

/// `c_consumer/blocker.c`, built for this process.
fn fixture() -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("guatiao-foreign");
    std::fs::create_dir_all(&dir).expect("a temporary directory");
    let out = dir.join(format!("libleave-{}.so", std::process::id()));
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

fn threads() -> usize {
    std::fs::read_dir("/proc/self/task")
        .expect("procfs is mounted")
        .count()
}

/// Calls `BURST` jobs at once, each holding its worker until all have
/// started; answers the thread count while they all hold one, then lets
/// them go.
fn burst(foreign: Foreign, library: &Library) -> usize {
    let block = library
        .symbol("fixture_block")
        .expect("looked up")
        .expect("exported");
    // SAFETY: `fixture_block` takes a `struct gate *`, which `Gate` mirrors.
    let job = unsafe { block.as_job() };
    let gates: Vec<&'static Gate> = (0..BURST)
        .map(|_| {
            &*Box::leak(Box::new(Gate {
                started: AtomicI32::new(0),
                release: AtomicI32::new(0),
                tid: 0,
            }))
        })
        .collect();
    let callers: Vec<_> = gates
        .iter()
        .map(|&gate| {
            let at = core::ptr::from_ref(gate) as usize;
            thread::spawn(move || {
                // SAFETY: the gate lives for the process.
                unsafe { foreign.call(job, at as *mut c_void) }.expect("the job runs");
            })
        })
        .collect();
    let until = Instant::now() + Duration::from_secs(20);
    for gate in &gates {
        while gate.started.load(Ordering::Acquire) == 0 {
            assert!(Instant::now() < until, "a job never started");
            thread::sleep(Duration::from_millis(1));
        }
    }
    let at_most = threads();
    for gate in &gates {
        gate.release.store(1, Ordering::Release);
    }
    for caller in callers {
        caller.join().expect("the job ended");
    }
    at_most
}

#[test]
fn workers_past_the_starting_count_end_when_idle_and_start_again() {
    if !in_a_fresh_process("workers_past_the_starting_count_end_when_idle_and_start_again") {
        return;
    }
    let foreign = Foreign::start(&settings()).expect("the loader starts");
    let library = foreign.open(fixture()).expect("the fixture opens");
    let before = threads();
    assert_eq!(foreign.workers(), 1);

    for round in 1..=2 {
        let during = burst(foreign, &library);
        assert_eq!(
            during,
            before + (BURST - 1) + BURST,
            "round {round}: the burst started the workers past the first, beside its BURST caller threads"
        );
        assert_eq!(foreign.workers(), BURST);

        thread::sleep(Duration::from_secs(3));
        assert_eq!(
            threads(),
            before,
            "round {round}: the workers past the first ended their threads"
        );
        assert_eq!(foreign.workers(), 1);
        assert!(
            foreign.thread_ids().iter().all(|&id| id > 0),
            "{:?}",
            foreign.thread_ids()
        );

        // The pool still serves a call, on the worker that stayed.
        let quick = library
            .symbol("fixture_quick")
            .expect("looked up")
            .expect("exported");
        let mut gate = Gate {
            started: AtomicI32::new(0),
            release: AtomicI32::new(0),
            tid: 0,
        };
        // SAFETY: `fixture_quick` takes a `struct gate *`, alive across the call.
        unsafe { foreign.call(quick.as_job(), (&mut gate as *mut Gate).cast()) }
            .expect("a call after the workers ended");
        assert!(foreign.thread_ids().contains(&(gate.tid as i32)));
    }
}
