// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A foreign start that failed after the dynamic linker was entered is
//! final: it is this process's only one, and a second linker entered beside
//! the first would corrupt the process. A start that failed before that
//! (nothing entered) may be tried again.
//!
//! This is a test target of its own so that its forced failure is the first
//! start in the process.

#![cfg(guatiao_foreign)]

use core::time::Duration;
use std::path::PathBuf;

use guatiao::library::foreign::{Error, Foreign, Settings};

fn settings() -> Settings {
    let mut s = Settings::default();
    // A glibc host's own C library already handles signal 33.
    s.allow_reserved_signal_handlers = cfg!(target_env = "gnu");
    s
}

/// How many threads this process has.
fn threads() -> usize {
    std::fs::read_dir("/proc/self/task")
        .expect("procfs is mounted")
        .count()
}

#[test]
fn a_start_that_entered_the_linker_and_failed_is_final() {
    // Nothing entered: an unreadable linker leaves the start open.
    let missing = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("no-such-ld-so");
    let mut s = settings();
    s.ld_so = Some(missing);
    assert!(matches!(Foreign::start(&s), Err(Error::LdSo { .. })));

    // The linker is entered, and the start gives up before it reports.
    let mut s = settings();
    s.start_timeout = Some(Duration::from_nanos(1));
    let first = Foreign::start(&s).expect_err("a start with no time to report fails");
    assert!(matches!(first, Error::StartTimedOut(_)), "{first:?}");
    assert!(Foreign::get().is_none());

    // The first linker's thread and workers settle.
    std::thread::sleep(Duration::from_millis(500));

    // Whatever the settings, even the opt-out of the signal check, a later
    // start answers the first one's failure and enters nothing.
    let mut again = settings();
    again.allow_reserved_signal_handlers = true;
    let second = Foreign::start(&again).expect_err("the loader cannot start again");
    let Error::StartFailed { first: why } = &second else {
        panic!("not a final failure: {second:?}");
    };
    assert!(why.contains("not ready"), "{why}");
    assert!(second.to_string().contains(why.as_str()));
    let after_second = threads();

    std::thread::sleep(Duration::from_millis(500));
    let third = Foreign::start(&again).expect_err("still final");
    assert!(matches!(third, Error::StartFailed { .. }), "{third:?}");
    assert_eq!(
        threads(),
        after_second,
        "a start that is refused enters no linker, so no thread appears"
    );
    assert!(Foreign::get().is_none());
}
