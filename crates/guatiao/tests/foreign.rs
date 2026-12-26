// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The foreign loader from a host's side: what it refuses, what runs on its
//! workers, that the host's own thread state is what it was, and that the
//! registry loads a guatiao library through it with nothing in the host
//! naming it.
//!
//! The point is a statically linked host: run these with a musl target
//! (`cargo test -p guatiao --features load,provider --target
//! x86_64-unknown-linux-musl --test foreign`, or aarch64). They pass in a
//! glibc host as well, the registry told to load through the foreign
//! loader. `c_consumer/thread_state.c` is built with `CC` (default `cc`).
//! `GUATIAO_LIBRARY_DIR` names a directory of guatiao libraries built for
//! the system C library (`cargo build -p derived_greeter` on the host's
//! architecture); without it the registry test says it skipped, and fails
//! under `GUATIAO_REQUIRE_ALL=1`.

#![cfg(all(guatiao_foreign, feature = "provider"))]

extern crate alloc;

use alloc::sync::Arc;
use core::cell::Cell;
use core::ffi::{c_int, c_long, c_void};
use core::sync::atomic::{AtomicUsize, Ordering};
use core::time::Duration;
use std::collections::HashSet;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Mutex, OnceLock};

use guatiao::library::foreign::{
    Error, Foreign, ImageError, Library, OpenFlags, Settings, SignalSet,
};
use guatiao::library::kind::ProviderParts;
use guatiao::library::{
    Borrowed, Declared, Dlopen, Kind, KindMismatch, KindTable, LoadError, Object, ObjectRaw,
    Registry,
};
use guatiao::value::convert::TryAsRef;
use guatiao::{Map, Status};

use greeter_kind::{Conversation, Counter, Greeter, Listener, Wide};

unsafe extern "C" {
    fn syscall(number: c_long, ...) -> c_long;
    fn close(fd: c_int) -> c_int;
    fn fork() -> c_int;
    fn waitpid(pid: c_int, status: *mut c_int, options: c_int) -> c_int;
    fn _exit(code: c_int) -> !;
}

#[cfg(target_arch = "x86_64")]
const SYS_BRK: c_long = 12;
#[cfg(target_arch = "aarch64")]
const SYS_BRK: c_long = 214;

const WORKERS: usize = 3;

fn program_break() -> usize {
    // SAFETY: brk(0) only answers.
    unsafe { syscall(SYS_BRK, 0usize) as usize }
}

fn thread_pointer() -> usize {
    let tp: usize;
    // SAFETY: reads this thread's pointer register (x86_64: the C library's
    // self pointer at fs:0).
    unsafe {
        #[cfg(target_arch = "x86_64")]
        core::arch::asm!("mov {}, fs:0", out(reg) tp, options(nostack, readonly, preserves_flags));
        #[cfg(target_arch = "aarch64")]
        core::arch::asm!("mrs {}, tpidr_el0", out(reg) tp, options(nomem, nostack, preserves_flags));
    }
    tp
}

/// A field of `/proc/thread-self/status` or of another thread's, as hex.
fn status_hex(path: &str, field: &str) -> u64 {
    let text = std::fs::read_to_string(path).expect("procfs is mounted");
    let line = text
        .lines()
        .find_map(|l| l.strip_prefix(field))
        .unwrap_or_else(|| panic!("{field} in {path}"));
    u64::from_str_radix(line.trim(), 16).expect("a hex mask")
}

fn compiler() -> std::ffi::OsString {
    std::env::var_os("CC").unwrap_or_else(|| "cc".into())
}

fn scratch() -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("guatiao-foreign");
    std::fs::create_dir_all(&dir).expect("a temporary directory");
    dir
}

/// A directory that is absent for certain: one made and removed here, under
/// the target folder, where a fixed path such as `/nonexistent` may exist
/// but be unreadable to the user running the tests (permission denied, not
/// "not found").
fn absent() -> PathBuf {
    let dir = scratch().join("absent");
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// `c_consumer/<name>.c` built as a shared library for this process.
fn build_fixture(name: &str) -> PathBuf {
    let out = scratch().join(format!("lib{name}-{}.so", std::process::id()));
    let source =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("tests/c_consumer/{name}.c"));
    let output = Command::new(compiler())
        .args(["-shared", "-fPIC", "-O2", "-pthread", "-o"])
        .arg(&out)
        .arg(&source)
        .output()
        .expect("the C compiler runs");
    assert!(
        output.status.success(),
        "{name} builds: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    out
}

/// `c_consumer/thread_state.c`, built once per test binary.
fn fixture() -> &'static PathBuf {
    static BUILT: OnceLock<PathBuf> = OnceLock::new();
    BUILT.get_or_init(|| build_fixture("thread_state"))
}

/// `c_consumer/callback_storm.c`, built once per test binary.
fn storm_fixture() -> &'static PathBuf {
    static BUILT: OnceLock<PathBuf> = OnceLock::new();
    BUILT.get_or_init(|| build_fixture("callback_storm"))
}

fn settings() -> Settings {
    let mut s = Settings::default();
    s.workers = WORKERS;
    // A glibc host's own C library already handles signal 33.
    s.allow_reserved_signal_handlers = cfg!(target_env = "gnu");
    s
}

/// The process's one loader.
fn shared() -> Foreign {
    Foreign::start(&settings()).expect("the loader starts")
}

#[repr(C)]
#[derive(Default, Debug)]
struct Probe {
    tid: i64,
    errno_seen: i64,
    calls: i64,
    allocated: i64,
    size: u64,
    rounds: u64,
}

fn probe(library: &Library, size: u64, rounds: u64) -> Probe {
    let job = library
        .symbol("fixture_probe")
        .expect("looked up")
        .expect("the fixture exports it");
    let mut probe = Probe {
        size,
        rounds,
        ..Probe::default()
    };
    // SAFETY: `fixture_probe` takes a `struct probe *`, which `Probe`
    // mirrors, alive across the call.
    unsafe {
        library
            .foreign()
            .call(job.as_job(), (&mut probe as *mut Probe).cast::<c_void>())
    }
    .expect("the job runs");
    probe
}

/// The directory of guatiao libraries built for the system C library, or
/// `None` when the run did not name one.
fn library_dir() -> Option<PathBuf> {
    match std::env::var_os("GUATIAO_LIBRARY_DIR") {
        Some(dir) => Some(PathBuf::from(dir)),
        None if std::env::var_os("GUATIAO_REQUIRE_ALL").is_some() => {
            panic!("GUATIAO_LIBRARY_DIR names no directory of libraries built for glibc")
        }
        None => {
            eprintln!(
                "skipped: GUATIAO_LIBRARY_DIR names no directory of libraries built for glibc"
            );
            None
        }
    }
}

/// Whether to run `name`'s body here: in a child process of this binary
/// running that test alone, so the loader is not started yet. In the
/// parent, runs the child and checks it passed.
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

#[test]
fn a_missing_dynamic_linker_is_a_clear_error() {
    if !in_a_fresh_process("a_missing_dynamic_linker_is_a_clear_error") {
        return;
    }
    let missing = absent().join("ld-linux.so");
    let mut s = settings();
    s.ld_so = Some(missing.clone());
    let e = Foreign::start(&s).expect_err("there is no such file");
    assert!(
        matches!(&e, Error::LdSo { path, reason: ImageError::Io(io) }
            if *path == missing && io.kind() == std::io::ErrorKind::NotFound),
        "{e:?}"
    );
    assert!(e.to_string().contains(&*missing.to_string_lossy()), "{e}");
}

#[test]
fn files_that_are_not_a_dynamic_linker_are_refused_before_anything_runs() {
    if !in_a_fresh_process("files_that_are_not_a_dynamic_linker_are_refused_before_anything_runs") {
        return;
    }
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/c_consumer/thread_state.c");
    let mut s = settings();
    s.ld_so = Some(source);
    assert!(matches!(
        Foreign::start(&s),
        Err(Error::LdSo {
            reason: ImageError::NotElf,
            ..
        })
    ));
    // A program where the dynamic linker should be: the program the loader
    // writes names an interpreter.
    let program = scratch().join(format!("not-a-linker-{}", std::process::id()));
    std::fs::write(&program, Settings::default().program()).unwrap();
    let mut s = settings();
    s.ld_so = Some(program.clone());
    let refused = Foreign::start(&s).expect_err("not a dynamic linker");
    let _ = std::fs::remove_file(&program);
    assert!(
        matches!(
            refused,
            Error::LdSo {
                reason: ImageError::HasInterpreter,
                ..
            }
        ),
        "{refused:?}"
    );
}

#[test]
fn settings_that_cannot_be_meant_are_refused_before_anything_runs() {
    if !in_a_fresh_process("settings_that_cannot_be_meant_are_refused_before_anything_runs") {
        return;
    }
    // A stack no address space holds: a start that got past every check of
    // the dynamic linker stops there, before anything is entered.
    let unmappable = |mut s: Settings| {
        s.bootstrap_stack = 1 << 62;
        s
    };

    // A shared library named as the dynamic linker: it gives itself no
    // linker's name, or none at all.
    let mut libraries = vec![fixture().clone()];
    libraries.extend(library_dir().map(|d| d.join("libderived_greeter.so")));
    for library in libraries {
        let mut s = unmappable(settings());
        s.ld_so = Some(library.clone());
        let refused = Foreign::start(&s).expect_err("not a dynamic linker");
        assert!(
            matches!(&refused, Error::NotALinker { path, .. } if *path == library),
            "{refused:?}"
        );
        // Taken anyway when the host says so: the next refusal is the stack.
        s.accept_any_ld_so = true;
        let past = Foreign::start(&s).expect_err("the stack cannot be mapped");
        assert!(matches!(past, Error::Memory(_)), "{past:?}");
    }
    // The real one names itself as one, and is checked the same way.
    let real = Foreign::start(&unmappable(settings())).expect_err("the stack cannot be mapped");
    assert!(matches!(real, Error::Memory(_)), "{real:?}");

    // A relative path, which would be read against the working directory.
    let mut s = settings();
    s.ld_so = Some("ld-linux.so".into());
    assert!(matches!(
        Foreign::start(&s),
        Err(Error::Setting { name: "ld_so", .. })
    ));

    // An exact environment entry holding a NUL is refused, not dropped.
    let mut s = settings();
    s.environment =
        guatiao::library::foreign::Environment::Exact(vec!["A=b".into(), "A=\0b".into()]);
    assert!(matches!(
        Foreign::start(&s),
        Err(Error::Setting {
            name: "environment",
            ..
        })
    ));
    assert!(Foreign::get().is_none(), "nothing started");
}

#[test]
fn the_program_needs_no_newer_c_library_than_the_oldest_of_its_architecture() {
    let needs = Settings::default().program_needs().expect("reads back");
    eprintln!("the program needs: {needs:?}");
    assert!(!needs.is_empty());
    let floor: &[&str] = if cfg!(target_arch = "x86_64") {
        &["GLIBC_2.2.5", "GLIBC_2.3.3"]
    } else {
        &["GLIBC_2.17"]
    };
    for need in &needs {
        assert_eq!(need.file, "libc.so.6", "{need:?}");
        assert!(floor.contains(&need.version.as_str()), "{need:?}");
    }
}

#[test]
fn a_library_runs_on_foreign_workers_and_the_host_keeps_its_thread_state() {
    thread_local!(static MINE: Cell<u64> = const { Cell::new(7) });
    let tp = thread_pointer();
    let mask = status_hex("/proc/thread-self/status", "SigBlk:");
    MINE.with(|m| m.set(41));

    let foreign = shared();
    assert!(!foreign.on_foreign_thread(), "a host thread is the host's");
    let library = foreign.open(fixture()).expect("the fixture opens");

    // The library ran on the workers: its errno, allocator and thread-local
    // are the foreign C library's.
    for _ in 0..20 {
        let p = probe(&library, 4096, 100);
        // Read after the call: other tests may have started workers since.
        let ids = foreign.thread_ids();
        assert!(ids.iter().all(|&id| id > 0), "{ids:?}");
        assert!(ids.contains(&(p.tid as i32)), "ran on a worker: {p:?}");
        assert_eq!(p.errno_seen, 33, "EDOM, written and read on the worker");
        assert_eq!(p.allocated, 1);
        assert!(p.calls >= 1, "a thread-local per worker");
    }

    // Its declaration is read the way a scan reads one.
    let bytes = library.declaration().expect("read").expect("declared");
    let declared = Declared::parse(&bytes).expect("well formed");
    assert!(declared.has("kind", "fixture"));
    assert!(declared.has("name", "thread_state"));
    assert!(library.entry().expect("looked up").is_some());
    assert!(library.symbol("not_there").expect("looked up").is_none());

    // The host thread is as it was.
    assert_eq!(thread_pointer(), tp, "the thread pointer");
    assert_eq!(
        status_hex("/proc/thread-self/status", "SigBlk:"),
        mask,
        "the signal mask"
    );
    MINE.with(|m| assert_eq!(m.get(), 41, "a thread-local"));
    let e = std::fs::File::open(absent().join("guatiao-foreign")).expect_err("absent");
    assert_eq!(e.raw_os_error(), Some(2), "errno through std");
    // SAFETY: closing -1 only sets errno.
    assert_eq!(unsafe { close(-1) }, -1);
    assert_eq!(
        std::io::Error::last_os_error().raw_os_error(),
        Some(9),
        "EBADF"
    );
    let boxes: Vec<Box<[u8; 64]>> = (0..10_000).map(|i| Box::new([i as u8; 64])).collect();
    assert!(boxes.iter().enumerate().all(|(i, b)| b[63] == i as u8));
    let big = vec![0xa5u8; 64 << 20];
    assert_eq!(big[(64 << 20) - 1], 0xa5);
    drop((boxes, big));
    let joined: Vec<u64> = (0..8u64)
        .map(|i| {
            std::thread::spawn(move || {
                MINE.with(|m| {
                    for _ in 0..1000 {
                        m.set(m.get() + i);
                    }
                    m.get()
                })
            })
        })
        .map(|t| t.join().expect("joins"))
        .collect();
    assert_eq!(joined, (0..8u64).map(|i| 7 + 1000 * i).collect::<Vec<_>>());
}

#[test]
fn many_host_threads_call_the_workers_at_once_and_more_workers_start() {
    let foreign = shared();
    let library = foreign.open(fixture()).expect("the fixture opens");
    std::thread::scope(|scope| {
        for _ in 0..6 {
            scope.spawn(|| {
                for _ in 0..500 {
                    let p = probe(&library, 256, 4);
                    assert_eq!(p.errno_seen, 33);
                    assert_eq!(p.allocated, 1);
                }
            });
        }
    });
    assert!(foreign.workers() >= WORKERS);
}

#[test]
fn workers_block_asynchronous_signals_and_glibc_takes_only_its_own() {
    let foreign = shared();
    // glibc never lets its own two (32 and 33) be blocked, nor the kernel
    // SIGKILL and SIGSTOP.
    let expected = settings()
        .blocked_signals
        .without(9)
        .without(19)
        .without(32)
        .without(33)
        .bits();
    for id in foreign.thread_ids() {
        // While a thread creates another, glibc blocks every signal in it:
        // another test may be making the pool grow, so the mask is the one
        // it settles on.
        let patience = std::time::Instant::now() + core::time::Duration::from_secs(5);
        let mut blocked = 0;
        while std::time::Instant::now() < patience {
            blocked = status_hex(&format!("/proc/self/task/{id}/status"), "SigBlk:");
            if blocked == expected {
                break;
            }
            std::thread::sleep(core::time::Duration::from_millis(1));
        }
        assert_eq!(blocked, expected, "thread {id}: {blocked:x}");
    }
    let taken = foreign.signals_taken();
    eprintln!(
        "handlers changed by the start: {:?}",
        taken.iter().collect::<Vec<_>>()
    );
    assert!(
        taken.iter().all(|s| s == 32 || s == 33),
        "{:?}",
        taken.iter().collect::<Vec<_>>()
    );
    assert_ne!(SignalSet::asynchronous(), SignalSet::all());
}

#[test]
fn the_program_break_stays_where_it_was() {
    let library = shared().open(fixture()).expect("the fixture opens");
    let before = program_break();
    // The thread ld.so started on is glibc's main thread, whose arena grows
    // by the break when it can; workers allocate from their own arenas or
    // fall back to it.
    let p = probe(&library, 100 << 10, 2000);
    assert_eq!(p.allocated, 1);
    let boxes: Vec<Box<[u8; 1024]>> = (0..20_000).map(|_| Box::new([1u8; 1024])).collect();
    drop(boxes);
    assert_eq!(program_break(), before);
}

#[test]
fn opening_what_is_not_there_answers_the_linker_message() {
    let foreign = shared();
    match foreign.open("/nonexistent/libnothing.so") {
        Err(Error::Open { name, message }) => {
            assert_eq!(name, "/nonexistent/libnothing.so");
            assert!(message.contains("libnothing.so"), "{message}");
        }
        other => panic!("{other:?}"),
    }
    let library = foreign
        .open_with("libm.so.6", OpenFlags::NOW | OpenFlags::LOCAL)
        .expect("the C library's own libm opens");
    let cos = library.symbol("cos").expect("looked up").expect("there");
    assert!(!cos.address().is_null());
    assert!(
        library.declaration().expect("looked up").is_none(),
        "libm declares nothing"
    );
    // A foreign function made callable from host code: `cos` through its
    // stub, on a worker, answering in the vector register.
    let stub = foreign.callable(cos.address().expose_provenance());
    // `callable` answers an integer, a stub's address, exposed where it was written.
    let stub = core::ptr::with_exposed_provenance::<()>(stub);
    // SAFETY: `cos` has that signature; the stub makes the call.
    let cos = unsafe { core::mem::transmute::<*const (), extern "C" fn(f64) -> f64>(stub) };
    assert_eq!(cos(0.0), 1.0);
    assert!((cos(core::f64::consts::PI) + 1.0).abs() < 1e-12);
    library.close().expect("closes");
}

#[test]
fn a_call_after_fork_is_refused_in_the_child() {
    let foreign = shared();
    let library = foreign.open(fixture()).expect("the fixture opens");
    let job = library.symbol("fixture_probe").unwrap().unwrap();
    // SAFETY: the child only calls what returns before any lock, then exits.
    let pid = unsafe { fork() };
    if pid == 0 {
        let mut probe = Probe::default();
        // SAFETY: as in `probe`; it is refused before it runs.
        let r = unsafe { foreign.call(job.as_job(), (&mut probe as *mut Probe).cast()) };
        // SAFETY: ends the child without running the parent's destructors.
        unsafe {
            _exit(if matches!(r, Err(Error::Forked)) {
                0
            } else {
                1
            })
        };
    }
    assert!(pid > 0, "fork");
    let mut status = 0;
    // SAFETY: waits for the child just made.
    assert_eq!(unsafe { waitpid(pid, &mut status, 0) }, pid);
    assert_eq!(status, 0, "the child saw Forked");
    assert_eq!(
        probe(&library, 16, 1).allocated,
        1,
        "the parent still calls"
    );
}

/// What the host hands a conversation to tell: written on a host thread.
struct Heard(alloc::sync::Arc<std::sync::Mutex<Vec<String>>>);

impl Listener for Heard {
    fn heard(&mut self, what: &str) {
        // A thread-local of the host's, which a foreign thread would read
        // from the wrong memory.
        thread_local!(static ON_HOST: Cell<u32> = const { Cell::new(0) });
        ON_HOST.with(|c| c.set(c.get() + 1));
        self.0.lock().unwrap().push(what.to_string());
    }
}

/// The done-when: a static host's registry loads `derived_greeter`, built
/// for glibc, with no host code naming the foreign loader, and calls every
/// shape a slot takes.
/// A registry told to load through the foreign loader, with `settings`.
fn foreign_registry(settings: Settings) -> Registry {
    let mut registry = Registry::new("foreign-tests", env!("CARGO_PKG_VERSION"));
    registry.set_dlopen(Dlopen::Foreign);
    registry.set_foreign_settings(settings);
    registry
}

#[test]
fn a_registry_load_keeps_the_loaders_refusal_of_settings_a_start_has_not_got() {
    if !in_a_fresh_process(
        "a_registry_load_keeps_the_loaders_refusal_of_settings_a_start_has_not_got",
    ) {
        return;
    }
    let _running = shared();
    let mut other = settings();
    other.workers = WORKERS + 1;
    let path = absent().join("libnothing.so");
    let mut registry = foreign_registry(other);
    let refused = registry
        .load_file(&path)
        .expect_err("the loader runs with others");
    assert!(
        matches!(
            &refused,
            LoadError::Foreign {
                path: p,
                error: Error::AlreadyStarted { setting },
            } if *p == path && *setting == "workers"
        ),
        "{refused:?}"
    );
    let cause = core::error::Error::source(&refused).expect("the loader's error");
    assert!(cause.downcast_ref::<Error>().is_some(), "{cause}");
    assert!(
        refused.to_string().contains("the foreign loader: "),
        "{refused}"
    );
}

#[test]
fn a_registry_load_keeps_the_loaders_refusal_of_a_file_that_is_no_linker() {
    if !in_a_fresh_process("a_registry_load_keeps_the_loaders_refusal_of_a_file_that_is_no_linker")
    {
        return;
    }
    let mut s = settings();
    s.ld_so = Some(fixture().clone());
    let path = absent().join("libnothing.so");
    let mut registry = foreign_registry(s);
    let refused = registry.load_file(&path).expect_err("not a dynamic linker");
    assert!(
        matches!(
            &refused,
            LoadError::Foreign {
                path: p,
                error: Error::NotALinker { path: linker, .. },
            } if *p == path && linker == fixture()
        ),
        "{refused:?}"
    );
}

#[test]
fn the_registry_loads_a_guatiao_library_built_for_glibc() {
    let Some(dir) = library_dir() else { return };
    let path = dir.join("libderived_greeter.so");
    let mut registry = Registry::new("foreign-tests", env!("CARGO_PKG_VERSION"));
    if cfg!(not(target_feature = "crt-static")) {
        // A dynamic host keeps its own loader unless told.
        assert_eq!(Dlopen::Auto.resolved(), Dlopen::System);
        registry.set_dlopen(Dlopen::Foreign);
    } else {
        assert_eq!(Dlopen::Auto.resolved(), Dlopen::Foreign);
    }
    registry.set_foreign_settings(settings());
    registry
        .load_file(&path)
        .expect("loads")
        .loaded()
        .expect("is a library for this host");

    let greeter = registry
        .offer::<dyn Greeter>("derived_greeter_hello")
        .expect("offered")
        .expect("as the trait")
        .shared()
        .expect("its own instance");
    let answer = greeter.greet("ana").expect("answers");
    assert_eq!(
        answer.get("greeting").and_then(TryAsRef::<str>::try_as_ref),
        Some("hello, ana")
    );
    let e = greeter.greet("").expect_err("an empty name is refused");
    assert_ne!(e.status, Status::GUATIAO_OK);
    assert!(!greeter.shout("bo").is_empty());

    // An object the host lends for the call, called back on this thread.
    let log = alloc::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut lent = Heard(log.clone());
    greeter.greet_into("cy", &mut lent).expect("told");
    assert_eq!(log.lock().unwrap().as_slice(), ["hello, cy"]);

    // A map handed over, and one lent to be filled in.
    let mut config = Map::new();
    config.set("name", "di");
    let from = greeter.greet_from(config.clone()).expect("greets");
    assert_eq!(
        from.get("greeting").and_then(TryAsRef::<str>::try_as_ref),
        Some("hello, di")
    );
    assert!(greeter.check(&mut config).expect("checks"));

    // An object the host owns, handed over; an object the library owns,
    // handed back and driven from here.
    let told = alloc::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    match greeter.start(Heard(told.clone()).into_object()) {
        Ok(mut conversation) => {
            let conversation: &mut dyn Conversation = &mut *conversation;
            conversation.say("hi").expect("said");
            conversation.say("bye").expect("said");
            assert_eq!(conversation.turns(), 2);
            let mut buffer = [0u8; 64];
            let n = conversation.read(&mut buffer);
            assert!(n > 0, "a transcript");
        }
        Err(e) => eprintln!("this greeter holds no conversations: {e}"),
    }

    let counter = registry
        .offer::<dyn Counter>("derived_greeter_hello")
        .expect("offered")
        .expect("as the trait")
        .shared()
        .expect("its own instance");
    let first = counter.count();
    assert_eq!(counter.count(), first + 1);
    // What a call costs here: a pure slot, and one whose answer is built
    // through the host's allocator (each allocation a call back).
    let rounds = 20_000u32;
    let started = std::time::Instant::now();
    for _ in 0..rounds {
        counter.count();
    }
    let pure = started.elapsed() / rounds;
    let started = std::time::Instant::now();
    for _ in 0..rounds / 10 {
        greeter.greet("ana").expect("answers");
    }
    let building = started.elapsed() / (rounds / 10);
    eprintln!("per call through the foreign loader: count {pure:?}, greet {building:?}");
    if let Some(Ok(wide)) = registry.offer::<dyn Wide>("derived_greeter_hello") {
        let wide = wide.shared().expect("its own instance");
        for x in [i64::MIN, -1, 0, 1, i64::MAX] {
            assert_eq!(wide.echo_i64(x).expect("echoes"), x);
        }
        assert_eq!(wide.echo_u64(u64::MAX).expect("echoes"), u64::MAX);
    }

    // Many host threads through one provider.
    std::thread::scope(|scope| {
        for t in 0..4 {
            let greeter = &greeter;
            scope.spawn(move || {
                for i in 0..200 {
                    let name = format!("t{t}-{i}");
                    let answer = greeter.greet(&name).expect("answers");
                    assert_eq!(
                        answer.get("greeting").and_then(TryAsRef::<str>::try_as_ref),
                        Some(format!("hello, {name}").as_str())
                    );
                }
            });
        }
    });
    drop((greeter, counter));
    let key = registry.loaded()[0].key.to_string();
    match registry.unload(&key) {
        Ok(_) => {}
        Err(e) => eprintln!("unload: {e}"),
    }
}

/// An object kind with one `&self` slot, called from a library's own
/// threads.
#[guatiao::kind(object)]
pub trait Nap: Send + Sync {
    /// Sleeps a while on the host and answers 1.
    fn nap(&self) -> i64;
}

/// How many calls were in a host slot at once, at most, and on how many
/// host threads they ran.
#[derive(Default)]
struct Napping {
    now: AtomicUsize,
    most: AtomicUsize,
    threads: Mutex<HashSet<std::thread::ThreadId>>,
}

struct Sleepy(Arc<Napping>);

impl Nap for Sleepy {
    fn nap(&self) -> i64 {
        let now = self.0.now.fetch_add(1, Ordering::SeqCst) + 1;
        self.0.most.fetch_max(now, Ordering::SeqCst);
        self.0
            .threads
            .lock()
            .unwrap()
            .insert(std::thread::current().id());
        std::thread::sleep(Duration::from_millis(40));
        self.0.now.fetch_sub(1, Ordering::SeqCst);
        1
    }
}

/// `struct storm` of `c_consumer/callback_storm.c`.
#[repr(C)]
struct Storm {
    table: *const c_void,
    ctx: *mut c_void,
    threads: i64,
    answered: i64,
    failed: i64,
}

#[test]
fn calls_from_a_librarys_own_threads_share_a_bounded_set_of_host_threads() {
    let foreign = shared();
    let bound = settings().callback_threads.expect("bounded by default");
    let library = foreign.open(storm_fixture()).expect("the fixture opens");
    let job = library.symbol("fixture_storm").unwrap().expect("exported");
    let napping = Arc::new(Napping::default());
    let raw = Sleepy(napping.clone()).into_object().into_raw();
    let mut storm = Storm {
        table: raw.table,
        ctx: raw.ctx,
        threads: 200,
        answered: 0,
        failed: 0,
    };
    // SAFETY: `fixture_storm` takes a `struct storm *`, which `Storm`
    // mirrors, alive across the call; the object outlives it.
    unsafe {
        foreign
            .call(job.as_job(), (&mut storm as *mut Storm).cast::<c_void>())
            .expect("the job runs");
    }
    // SAFETY: the raw form `into_raw` gave, handed back once.
    drop(unsafe { Object::<dyn Nap>::from_raw(raw) }.expect("the same object"));
    assert_eq!(
        (storm.answered, storm.failed),
        (200, 0),
        "every call answered"
    );
    let most = napping.most.load(Ordering::SeqCst);
    let threads = napping.threads.lock().unwrap().len();
    eprintln!("200 library threads: at most {most} at once, on {threads} host threads");
    assert!(most <= bound, "{most} calls at once, past {bound}");
    assert!(threads <= bound, "{threads} host threads, past {bound}");
}

/// An object kind whose slot takes the depth of the call.
#[guatiao::kind(object)]
pub trait Hop: Send + Sync {
    /// At level 1 calls back into the library, which calls level 2.
    fn hop(&self, level: i64) -> i64;
}

/// `fixture_bounce` of `c_consumer/callback_storm.c`, through its stub.
type Bounce = extern "C" fn(*mut Storm) -> i64;

/// Answers `hop(2)`, and `hop(1)` by calling back into the library once
/// `hold` level-1 calls have arrived: until then each holds its host thread.
struct Climber {
    bounce: Bounce,
    storm: usize,
    hold: usize,
    arrived: Mutex<usize>,
    gate: std::sync::Condvar,
    /// How many `hop(2)` calls ran on the host thread of their `hop(1)`.
    nested_here: Arc<AtomicUsize>,
}

thread_local!(static HOPPED: Cell<bool> = const { Cell::new(false) });

impl Hop for Climber {
    fn hop(&self, level: i64) -> i64 {
        if level == 2 {
            HOPPED.with(|h| h.set(true));
            return 1;
        }
        HOPPED.with(|h| h.set(false));
        let mut arrived = self.arrived.lock().unwrap();
        *arrived += 1;
        self.gate.notify_all();
        let (arrived, _) = self
            .gate
            .wait_timeout_while(arrived, Duration::from_secs(10), |n| *n < self.hold)
            .unwrap();
        drop(arrived);
        let below = (self.bounce)(self.storm as *mut Storm);
        if HOPPED.with(Cell::get) {
            self.nested_here.fetch_add(1, Ordering::SeqCst);
        }
        if below == 1 { 2 } else { -1 }
    }
}

#[test]
fn a_call_back_from_a_librarys_own_thread_stays_on_its_host_thread() {
    if !in_a_fresh_process("a_call_back_from_a_librarys_own_thread_stays_on_its_host_thread") {
        return;
    }
    let foreign = shared();
    let bound = settings().callback_threads.expect("bounded by default");
    let threads: i64 = 100;
    assert!(
        threads as usize > bound,
        "more library threads than host threads"
    );
    let library = foreign.open(storm_fixture()).expect("the fixture opens");
    let climb = library.symbol("fixture_climb").unwrap().expect("exported");
    let bounce = library.symbol("fixture_bounce").unwrap().expect("exported");
    // `callable` answers an integer, a stub's address, exposed where it was written.
    let bounce = core::ptr::with_exposed_provenance::<()>(
        foreign.callable(bounce.address().expose_provenance()),
    );
    // SAFETY: `fixture_bounce` has this signature; the stub makes the call.
    let bounce = unsafe { core::mem::transmute::<*const (), Bounce>(bounce) };
    // Through a raw pointer from here on: the library and the host's slot
    // both reach it while the job runs.
    let at = Box::into_raw(Box::new(Storm {
        table: core::ptr::null(),
        ctx: core::ptr::null_mut(),
        threads,
        answered: 0,
        failed: 0,
    }));
    // Every host thread the bound allows holds a level-1 call before any
    // calls back, so a nested call needing another host thread finds none.
    let nested_here = Arc::new(AtomicUsize::new(0));
    let raw = Climber {
        bounce,
        storm: at.expose_provenance(),
        hold: bound,
        arrived: Mutex::new(0),
        gate: std::sync::Condvar::new(),
        nested_here: nested_here.clone(),
    }
    .into_object()
    .into_raw();
    // SAFETY: the block just made, which nothing reads yet.
    unsafe {
        (*at).table = raw.table;
        (*at).ctx = raw.ctx;
    }
    // A deadlock is reported, not waited out.
    let (done, finished) = std::sync::mpsc::channel();
    let job = climb.address().expose_provenance();
    let storm_at = at.expose_provenance();
    std::thread::spawn(move || {
        let job = core::ptr::with_exposed_provenance::<()>(job);
        // SAFETY: `fixture_climb` takes a `struct storm *`, which `Storm`
        // mirrors, alive until this thread reports.
        let job = unsafe { core::mem::transmute::<*const (), guatiao::library::foreign::Job>(job) };
        // SAFETY: as above.
        let ran = unsafe {
            foreign.call(
                job,
                core::ptr::with_exposed_provenance_mut::<c_void>(storm_at),
            )
        };
        let _ = done.send(ran.is_ok());
    });
    let ran = finished
        .recv_timeout(Duration::from_secs(30))
        .expect("every call back answered within 30 s, not deadlocked");
    assert!(ran, "the job ran");
    // SAFETY: the job ended, and with it every thread that wrote the block.
    let storm = unsafe { Box::from_raw(at) };
    assert_eq!(
        (storm.answered, storm.failed),
        (threads, 0),
        "every call answered"
    );
    assert_eq!(
        nested_here.load(Ordering::SeqCst),
        threads as usize,
        "each nested call ran on the host thread of the call it nests in"
    );
    // SAFETY: the raw form `into_raw` gave, handed back once.
    drop(unsafe { Object::<dyn Hop>::from_raw(raw) }.expect("the same object"));
}

#[test]
fn table_copies_stop_at_their_bound() {
    if !in_a_fresh_process("table_copies_stop_at_their_bound") {
        return;
    }
    let foreign = shared();
    let bound = settings().max_table_copies;
    let library = foreign.open(fixture()).expect("the fixture opens");
    // Foreign code, which a table's slots must not be called at from here:
    // each table below is copied with its slots made stubs.
    let code = library
        .symbol("fixture_probe")
        .unwrap()
        .expect("exported")
        .address() as u64;
    let floor = <dyn Nap as Kind>::FLOOR;
    assert_eq!(floor, 24, "a header, destroy and nap");
    let header = floor as u64 | (u64::from(<dyn Nap as Kind>::FLOOR_HASH) << 32);
    // Each at its own address, so none is a copy already made.
    let tables: Vec<Box<[u64; 3]>> = (0..10_000)
        .map(|_| Box::new([header, code, code]))
        .collect();
    // A descriptor read here holding such a table: copied under the bound,
    // refused past it.
    let described = |table: &[u64; 3]| {
        let name = <dyn Nap as Kind>::NAME;
        ProviderParts::builder("over-the-bound")
            .kinds(&[name])
            .table(KindTable::new(name, table.as_ptr().cast(), floor))
            .build()
    };
    let spare: Vec<Box<[u64; 3]>> = (0..2).map(|_| Box::new([header, code, code])).collect();
    assert!(described(&spare[0]).info().view().is_some(), "one copy");
    let mut accepted = 1;
    let mut refused = None;
    for table in &tables {
        let raw = ObjectRaw {
            table: table.as_ptr().cast(),
            size: floor,
            ctx: core::ptr::null_mut(),
        };
        // SAFETY: a table of the kind's layout; its slots are never called.
        match unsafe { Borrowed::<dyn Nap>::from_raw(&raw) } {
            Ok(_) if refused.is_none() => accepted += 1,
            Ok(_) => panic!("a table accepted after the bound refused one"),
            Err(e) => {
                let e = refused.get_or_insert(e);
                assert_eq!(*e, KindMismatch::TableCopies { limit: bound });
            }
        }
    }
    assert_eq!(accepted, bound, "copies up to the bound, then refused");
    assert!(
        described(&spare[1]).info().view().is_none(),
        "a descriptor's table past the bound"
    );
    // A table already copied is answered from its copy past the bound.
    let raw = ObjectRaw {
        table: tables[0].as_ptr().cast(),
        size: floor,
        ctx: core::ptr::null_mut(),
    };
    // SAFETY: as above.
    assert!(unsafe { Borrowed::<dyn Nap>::from_raw(&raw) }.is_ok());
}

#[test]
fn a_declaration_sized_past_its_image_is_refused_not_read() {
    if !in_a_fresh_process("a_declaration_sized_past_its_image_is_refused_not_read") {
        return;
    }
    let mut s = settings();
    // A window the declaration's 256 MiB fits, so only the image bounds it.
    s.declaration_window = 1 << 30;
    let foreign = Foreign::start(&s).expect("the loader starts");
    let library = foreign
        .open(build_fixture("declaration_past_image"))
        .expect("the fixture opens");
    match library.declaration() {
        Err(Error::DeclarationPastImage { size, room }) => {
            assert_eq!(size, 0x1000_0000);
            assert!(room < 0x1000_0000, "{room}");
        }
        other => panic!("{other:?}"),
    }
    // A declaration inside its image reads as before.
    let library = foreign.open(fixture()).expect("the fixture opens");
    assert!(library.declaration().expect("read").is_some());
}

/// The fence's control: a child process with glibc held to one arena (so
/// every worker allocates from the arena that grows by the program break)
/// allocates and frees blocks glibc trims, between rounds of host
/// allocations kept alive and checked. Fenced it must come through; the
/// unfenced child's end is reported, not judged.
#[test]
#[ignore = "a control: starts children that may crash"]
fn the_program_break_fence_control() {
    let exe = std::env::current_exe().expect("the test binary");
    let mut fenced_ok = false;
    for mode in ["fenced", "unfenced"] {
        let status = Command::new(&exe)
            .args([
                "--exact",
                "control_child",
                "--nocapture",
                "--test-threads=1",
            ])
            .env("GUATIAO_FOREIGN_CONTROL", mode)
            .status()
            .expect("the child runs");
        eprintln!("control {mode}: {status:?}");
        if mode == "fenced" {
            fenced_ok = status.success();
        }
    }
    assert!(fenced_ok, "the fenced child came through");
}

/// The control's child; a no-op unless `GUATIAO_FOREIGN_CONTROL` names a
/// mode.
#[test]
fn control_child() {
    let Some(mode) = std::env::var_os("GUATIAO_FOREIGN_CONTROL") else {
        return;
    };
    let mut s = settings();
    s.fence_program_break = mode == "fenced";
    s.environment = guatiao::library::foreign::Environment::Exact(vec![
        "GLIBC_TUNABLES=glibc.malloc.arena_max=1".into(),
    ]);
    let foreign = Foreign::start(&s).expect("starts");
    let library = foreign.open(fixture()).expect("the fixture opens");
    let start = program_break();
    let mut kept: Vec<Box<[u8; 1024]>> = Vec::new();
    let mut moved = false;
    for round in 0..50u8 {
        let p = probe(&library, 120 << 10, 50);
        assert_eq!(p.allocated, 1);
        for _ in 0..2000 {
            kept.push(Box::new([round; 1024]));
        }
        if program_break() != start {
            moved = true;
        }
        let mut at = 0;
        for r in 0..=round {
            for _ in 0..2000 {
                assert_eq!(kept[at][1023], r, "a host block survived");
                at += 1;
            }
        }
    }
    eprintln!(
        "control {}: the break {} ({:#x} -> {:#x}), {} host blocks intact",
        mode.to_string_lossy(),
        if moved { "moved" } else { "stayed" },
        start,
        program_break(),
        kept.len()
    );
}
