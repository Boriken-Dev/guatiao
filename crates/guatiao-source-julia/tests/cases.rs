// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The source from a Rust host, a C host and a Julia host, a process per
//! case: Julia runs once per process and never stops, and a case that
//! hangs is killed at its time limit and fails rather than being waited for.
//!
//! Its own `main` (`harness = false`): `cases [name ...]` runs the cases
//! whose names contain one of the names given, each as a child
//! `cases child <case>`. The source is this crate's cdylib, which `cargo
//! test` does not build: `cargo build` first, or this states a skip.
//! `GUATIAO_JULIA` names the Julia installation, else `JULIA_BINDIR` or the
//! `julia` on `PATH` is used; with none the cases that need Julia state a
//! skip, which `GUATIAO_REQUIRE_ALL=1` makes a failure. Julia's packages
//! compile into a depot of the test's own (`JULIA_DEPOT_PATH`, when unset).

extern crate alloc;

use alloc::sync::Arc;
use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::Mutex;
use std::time::Instant;

use greeter_kind::{Counter, Greeter, Listener};
use guatiao::library::Registry;
use guatiao::value::convert::TryAsRef;
use guatiao::{List, Map, Value};

#[path = "../../../testing/artifacts.rs"]
mod artifacts;

/// A case: its name, whether it needs Julia, its time limit, its body.
struct Case {
    name: &'static str,
    julia: bool,
    limit: Duration,
    run: fn(&Context),
}

const CASES: &[Case] = &[
    Case {
        name: "no_julia_is_refused_in_words",
        julia: false,
        limit: Duration::from_secs(120),
        run: no_julia_is_refused_in_words,
    },
    Case {
        name: "listing_starts_no_julia",
        julia: true,
        limit: Duration::from_secs(120),
        run: listing_starts_no_julia,
    },
    Case {
        name: "every_slot_from_every_thread",
        julia: true,
        limit: Duration::from_secs(900),
        run: every_slot_from_every_thread,
    },
    Case {
        name: "collections_while_the_main_thread_sleeps",
        julia: true,
        limit: Duration::from_secs(900),
        run: collections_while_the_main_thread_sleeps,
    },
    Case {
        name: "a_closed_library_opens_again",
        julia: true,
        limit: Duration::from_secs(900),
        run: a_closed_library_opens_again,
    },
];

/// What a child case is given by its parent.
struct Context {
    source: PathBuf,
    /// The Julia installation the configuration names, when the tests were
    /// given one; else the source finds Julia itself.
    julia: Option<PathBuf>,
}

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn tests_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests")
}

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("julia-cases")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

fn text_list(items: &[PathBuf]) -> List {
    let mut list = List::new();
    for item in items {
        list.push(item.to_string_lossy().as_ref());
    }
    list
}

/// A configuration serving the manifests in `dirs`, with the binding and
/// the example kinds on the load path.
fn config(context: &Context, dirs: &[PathBuf]) -> Map {
    let mut config = Map::new();
    config.set("dirs", text_list(dirs));
    config.set(
        "load_path",
        text_list(&[
            repo().join("bindings/julia"),
            repo().join("examples/greeter_kind/julia"),
        ]),
    );
    if let Some(julia) = &context.julia {
        config.set("julia", julia.to_string_lossy().as_ref());
    }
    config
}

fn greeting(answer: &Map) -> String {
    answer
        .get("greeting")
        .and_then(TryAsRef::<str>::try_as_ref)
        .unwrap_or_default()
        .to_string()
}

/// Whether libjulia is mapped into this process.
fn julia_mapped() -> bool {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetModuleHandleW(name: *const u16) -> *mut core::ffi::c_void;
        }
        let name: Vec<u16> = "libjulia.dll\0".encode_utf16().collect();
        // SAFETY: a NUL-terminated name; no reference is taken.
        !unsafe { GetModuleHandleW(name.as_ptr()) }.is_null()
    }
    #[cfg(not(windows))]
    {
        std::fs::read_to_string("/proc/self/maps").is_ok_and(|maps| maps.contains("libjulia"))
    }
}

// ---- the cases ------------------------------------------------------------------------------

/// No Julia, a Julia built for another architecture and a path holding
/// none are each refused in words; nothing ends the process.
fn no_julia_is_refused_in_words(context: &Context) {
    let dir = scratch("no_julia");
    let mut registry = Registry::new("no-julia", "1.0");
    let mut named = Map::new();
    named.set("julia", dir.join("nowhere").to_string_lossy().as_ref());
    let refused = registry
        .add_source_file(&context.source, &named)
        .expect_err("a Julia that is not there");
    let words = refused.to_string();
    println!("a missing installation: {words}");
    assert!(
        words.contains("`julia`") && words.contains("names no file or directory"),
        "{words}"
    );

    // A libjulia built for another architecture than this process.
    let foreign = dir.join("foreign");
    std::fs::create_dir_all(foreign.join("bin")).unwrap();
    let (file, header) = if cfg!(windows) {
        let mut head = b"MZ".to_vec();
        head.resize(0x3c, 0);
        head.extend_from_slice(&0x80u32.to_le_bytes());
        head.resize(0x80, 0);
        head.extend_from_slice(b"PE\0\0");
        let machine: u16 = if cfg!(target_arch = "x86_64") {
            0xaa64
        } else {
            0x8664
        };
        head.extend_from_slice(&machine.to_le_bytes());
        ("libjulia.dll", head)
    } else {
        let mut head = b"\x7fELF\x02\x01\x01".to_vec();
        head.resize(18, 0);
        let machine: u16 = if cfg!(target_arch = "x86_64") {
            0xb7
        } else {
            0x3e
        };
        head.extend_from_slice(&machine.to_le_bytes());
        ("libjulia.so.1", head)
    };
    let lib = if cfg!(windows) {
        foreign.join("bin")
    } else {
        foreign.join("lib")
    };
    std::fs::create_dir_all(&lib).unwrap();
    std::fs::write(lib.join(file), header).unwrap();
    named.set("julia", foreign.to_string_lossy().as_ref());
    let words = registry
        .add_source_file(&context.source, &named)
        .expect_err("a Julia for another architecture")
        .to_string();
    println!("another architecture: {words}");
    assert!(
        words.contains("is built for") && words.contains(std::env::consts::ARCH),
        "{words}"
    );

    // Nothing named and nothing found: the source is added, and the first
    // library it opens is refused in words.
    let mut config = Map::new();
    config.set("dirs", text_list(&[repo().join("examples/julia_provider")]));
    let name = registry
        .add_source_file(&context.source, &config)
        .unwrap_or_else(|e| panic!("nothing is started when the source is added: {e}"));
    let changed = registry.refresh();
    let refused = changed
        .refused
        .iter()
        .find(|r| r.source == name && r.id.as_deref() == Some("JlGreeter"))
        .unwrap_or_else(|| panic!("the open refused: {changed:?}"));
    println!("no Julia found: {}", refused.reason);
    assert!(refused.reason.contains("no Julia found"), "{refused:?}");
    assert!(!julia_mapped());
}

/// Adding the source and a refresh that opens nothing start no Julia, nor
/// does a library whose version cannot be read.
fn listing_starts_no_julia(context: &Context) {
    let empty = scratch("listing");
    let mut registry = Registry::new("lister", "1.0");
    let mut config = config(context, &[empty]);
    config.set(
        "manifests",
        text_list(&[tests_dir().join("julia/unlisted.guatiao")]),
    );
    registry
        .add_source_file(&context.source, &config)
        .unwrap_or_else(|e| panic!("the source was refused: {e}"));
    assert!(!julia_mapped(), "adding the source started Julia");
    let changed = registry.refresh();
    println!("{changed:?}");
    assert!(changed.loaded.is_empty(), "{changed:?}");
    let refused = changed
        .refused
        .iter()
        .find(|r| r.id.as_deref() == Some("NotAnywhere"))
        .unwrap_or_else(|| panic!("NotAnywhere refused: {changed:?}"));
    assert!(
        refused.reason.contains("no package `NotAnywhere`"),
        "{refused:?}"
    );
    assert!(!julia_mapped(), "listing started Julia");
}

/// A listener that keeps what it heard.
struct Ear {
    heard: Arc<Mutex<Vec<String>>>,
    dropped: Arc<AtomicBool>,
}

impl Listener for Ear {
    fn heard(&mut self, what: &str) {
        self.heard.lock().unwrap().push(what.to_string());
    }
}

impl Drop for Ear {
    fn drop(&mut self) {
        self.dropped.store(true, Ordering::SeqCst);
    }
}

/// Every slot of the greeter and the counter on `Hello`, and the conversation
/// it starts; `who` names the thread in the output, or is empty to say
/// nothing.
fn every_slot(registry: &Registry, who: &str) {
    let hello = registry
        .offer::<dyn Greeter>("JlGreeter_hello")
        .expect("served")
        .expect("as the greeter");
    let greeter = hello.default_instance().expect("its own instance");
    assert_eq!(
        greeting(&greeter.greet("ana").expect("greeted")),
        "hello, ana"
    );
    let refused = greeter.greet("").expect_err("nobody to greet");
    assert!(refused.message().contains("nobody to greet"), "{refused:?}");
    assert_eq!(refused.status, guatiao::Status::GUATIAO_ERR_BAD_VALUE);
    assert_eq!(greeter.shout("bo"), "HELLO, BO");
    let mut config = Map::new();
    assert!(greeter.check(&mut config).expect("checked"));
    assert_eq!(
        config.get("greeting").and_then(TryAsRef::<str>::try_as_ref),
        Some("hello, world")
    );
    let mut handed = Map::new();
    handed.set("name", "cy");
    assert_eq!(
        greeting(&greeter.greet_from(handed).expect("greeted")),
        "hello, cy"
    );
    let heard = Arc::new(Mutex::new(Vec::new()));
    let dropped = Arc::new(AtomicBool::new(false));
    let mut lent = Ear {
        heard: Arc::clone(&heard),
        dropped: Arc::new(AtomicBool::new(false)),
    };
    greeter.greet_into("di", &mut lent).expect("told");
    assert_eq!(heard.lock().unwrap().as_slice(), ["hello, di"]);
    heard.lock().unwrap().clear();
    let listener = Ear {
        heard: Arc::clone(&heard),
        dropped: Arc::clone(&dropped),
    }
    .into_object();
    let mut chat = greeter.start(listener).expect("a conversation");
    chat.say("good morning").expect("said");
    chat.say("how are you").expect("said");
    let refused = chat.say("").expect_err("nothing to say");
    assert!(refused.message().contains("nothing to say"), "{refused:?}");
    let mut buffer = [0u8; 64];
    let n = chat.read(&mut buffer);
    assert_eq!(&buffer[..n as usize], b"good morning\nhow are you");
    assert_eq!(chat.turns(), 2);
    drop(chat);
    assert_eq!(
        heard.lock().unwrap().as_slice(),
        ["good morning", "how are you"]
    );
    let counter = registry
        .offer::<dyn Counter>("JlGreeter_hello")
        .expect("served")
        .expect("as the counter");
    let counter = counter.default_instance().expect("its own instance");
    let first = counter.count();
    assert!(counter.count() > first);
    // A provider that throws: Julia's words cross as the slot's error.
    let thrown = greeter.greet("panic").expect_err("a provider bug");
    assert!(thrown.message().contains("a provider bug"), "{thrown:?}");
    // A provider built from a configuration its schema checks.
    let shouter = registry
        .offer::<dyn Greeter>("JlGreeter_shouter")
        .expect("served")
        .expect("as the greeter");
    assert!(shouter.default_instance().is_none());
    let mut settings = Map::new();
    settings.set("prefix", "hey");
    let instance = shouter.instantiate(&Value::from(settings)).expect("built");
    assert_eq!(
        greeting(&instance.greet("ana").expect("greeted")),
        "hey ANA"
    );
    let mut empty = Map::new();
    empty.set("prefix", "");
    assert!(shouter.instantiate(&Value::from(empty)).is_err());
    drop(instance);
    if !who.is_empty() {
        println!("{who}: every slot answered");
    }
}

/// The signals this process catches and ignores (Linux: `SigCgt`, `SigIgn`).
fn signals() -> Option<(u64, u64)> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let mask = |key: &str| {
        status
            .lines()
            .find_map(|l| l.strip_prefix(key))
            .and_then(|v| u64::from_str_radix(v.trim(), 16).ok())
    };
    Some((mask("SigCgt:")?, mask("SigIgn:")?))
}

fn numbers(mask: u64) -> Vec<u32> {
    (0..64)
        .filter(|bit| mask & (1 << bit) != 0)
        .map(|bit| bit + 1)
        .collect()
}

/// Every slot of both of JlGreeter's providers, from the main thread, a
/// thread Julia never started and several at once; then the library is
/// retired, and a second refresh opens nothing again.
fn every_slot_from_every_thread(context: &Context) {
    let handled = signals();
    let mut registry = Registry::new("every-slot", "1.0");
    let name = registry
        .add_source_file(
            &context.source,
            &config(context, &[repo().join("examples/julia_provider")]),
        )
        .unwrap_or_else(|e| panic!("the source was refused: {e}"));
    let started = Instant::now();
    let changed = registry.refresh();
    println!(
        "first refresh, Julia started and JlGreeter opened: {:?}",
        started.elapsed()
    );
    if let (Some(before), Some(after)) = (handled, signals()) {
        println!(
            "signals Julia took a handler for: {:?}",
            numbers(after.0 & !before.0)
        );
        println!("signals Julia ignores: {:?}", numbers(after.1 & !before.1));
    }
    assert!(changed.refused.is_empty(), "{changed:?}");
    let ids: Vec<&str> = changed.loaded.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, ["JlGreeter"]);
    let keys: Vec<&str> = registry.all().iter().map(|p| p.key()).collect();
    println!("providers: {keys:?}");
    assert!(changed.loaded.iter().all(|s| s.source == name));
    let provider = registry.provider("JlGreeter_hello").expect("served");
    assert_eq!(provider.kinds(), ["greeter", "counter"]);

    let greeter = registry
        .offer::<dyn Greeter>("JlGreeter_hello")
        .expect("served")
        .expect("as the greeter");
    let greeter = greeter.default_instance().expect("its own instance");
    let first = Instant::now();
    greeter.greet("ana").expect("greeted");
    println!("first call: {:?}", first.elapsed());
    let calls = 1000;
    let timed = Instant::now();
    for _ in 0..calls {
        greeter.greet("ana").expect("greeted");
    }
    println!("later calls: {:?} each", timed.elapsed() / calls);

    every_slot(&registry, "the main thread");
    std::thread::scope(|scope| {
        scope.spawn(|| every_slot(&registry, "a thread Julia never started"));
    });
    let together = Instant::now();
    std::thread::scope(|scope| {
        for at in 0..4 {
            let registry = &registry;
            scope.spawn(move || {
                let who = format!("thread {at} of 4, 25 rounds");
                for round in 0..25 {
                    every_slot(registry, if round == 24 { &who } else { "" });
                }
            });
        }
    });
    println!(
        "4 threads x 25 rounds of every slot: {:?}",
        together.elapsed()
    );

    // A refresh with nothing changed changes nothing.
    assert!(registry.refresh().is_empty());
    let key = changed.loaded[0].key.clone();
    registry.retire(&key).expect("retired");
    assert!(registry.provider("JlGreeter_hello").is_none());
    let again = registry.refresh();
    println!("a refresh after retiring: {again:?}");
    assert!(
        again.loaded.is_empty() && again.refused.is_empty(),
        "{again:?}"
    );
}

/// Collections Julia's code starts on several host threads at once while
/// the main thread sleeps outside Julia: each stops every thread Julia
/// knows, the one it started first among them. Fails, rather than hangs,
/// when they do not finish.
fn collections_while_the_main_thread_sleeps(context: &Context) {
    let mut registry = Registry::new("collector", "1.0");
    let mut config = config(context, &[]);
    config.set(
        "manifests",
        text_list(&[tests_dir().join("julia/gc_churn.guatiao")]),
    );
    registry
        .add_source_file(&context.source, &config)
        .expect("added");
    let changed = registry.refresh();
    assert!(changed.refused.is_empty(), "{changed:?}");
    let registry = Arc::new(registry);
    let threads = 4;
    let rounds = 20;
    let mut running: Vec<_> = (0..threads)
        .map(|_| {
            let registry = Arc::clone(&registry);
            std::thread::spawn(move || {
                let offer = registry
                    .offer::<dyn Greeter>("GcChurn_churn")
                    .expect("served")
                    .expect("as the greeter");
                let greeter = offer.default_instance().expect("its own instance");
                for _ in 0..rounds {
                    let answer = greeter.greet("gc").expect("greeted");
                    assert!(greeting(&answer).starts_with("collected"));
                }
            })
        })
        .collect();
    let started = Instant::now();
    let limit = Duration::from_secs(240);
    let mut finished = 0;
    while !running.is_empty() {
        if started.elapsed() > limit {
            println!(
                "HUNG: {finished} of {threads} threads finished {rounds} collecting calls in {limit:?}"
            );
            std::process::exit(3);
        }
        if let Some(at) = running
            .iter()
            .position(std::thread::JoinHandle::is_finished)
        {
            if running.swap_remove(at).join().is_err() {
                println!("a collecting thread failed");
                std::process::exit(4);
            }
            finished += 1;
            continue;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    println!(
        "{threads} threads x {rounds} collecting calls, the main thread asleep: {:?}",
        started.elapsed()
    );
}

/// A library retired and closed: a registry made later in the same process
/// opens it again, its providers' own instances new ones.
fn a_closed_library_opens_again(context: &Context) {
    let config = config(context, &[repo().join("examples/julia_provider")]);
    for round in 0..3 {
        let mut registry = Registry::new("again", "1.0");
        registry
            .add_source_file(&context.source, &config)
            .expect("added");
        let changed = registry.refresh();
        assert!(changed.refused.is_empty(), "round {round}: {changed:?}");
        let counter = registry
            .offer::<dyn Counter>("JlGreeter_hello")
            .expect("served")
            .expect("as the counter");
        let counts = {
            let counter = counter.default_instance().expect("its own instance");
            [counter.count(), counter.count()]
        };
        println!("round {round}: counted {counts:?}");
        assert_eq!(counts[1], counts[0] + 1);
        drop(counter);
        let key = registry.loaded()[0].key.to_string();
        registry.retire(&key).expect("retired");
        assert_eq!(registry.collect(), [key], "round {round}: closed");
    }
}

// ---- the parent ------------------------------------------------------------------------------

/// The Julia installation the tests were given, and whether any Julia can
/// be found at all.
fn find_julia() -> (Option<PathBuf>, bool) {
    if let Some(named) = std::env::var_os("GUATIAO_JULIA").filter(|v| !v.is_empty()) {
        return (Some(PathBuf::from(named)), true);
    }
    if std::env::var_os("JULIA_BINDIR").is_some_and(|v| !v.is_empty()) {
        return (None, true);
    }
    let on_path = Command::new("julia")
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    (None, on_path)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("child") {
        let source = PathBuf::from(std::env::var_os("GUATIAO_TEST_SOURCE").expect("the source"));
        let julia = std::env::var_os("GUATIAO_TEST_JULIA")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from);
        let case = CASES.iter().find(|c| c.name == args[2]).expect("a case");
        (case.run)(&Context { source, julia });
        return ExitCode::SUCCESS;
    }
    let require_all = std::env::var("GUATIAO_REQUIRE_ALL").as_deref() == Ok("1");
    let Some(source) = artifacts::library("guatiao_source_julia") else {
        println!("skipped: the source is not built beside this test; `cargo build` first");
        return if require_all {
            ExitCode::FAILURE
        } else {
            ExitCode::SUCCESS
        };
    };
    let (julia, found) = find_julia();
    let filters: Vec<&String> = args[1..].iter().filter(|a| !a.starts_with('-')).collect();
    let depot = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("julia-depot");
    let separator = if cfg!(windows) { ";" } else { ":" };
    let mut failed = Vec::new();
    let mut skipped = Vec::new();
    for case in CASES {
        if !filters.is_empty() && !filters.iter().any(|f| case.name.contains(f.as_str())) {
            continue;
        }
        if case.julia && !found {
            let why = "no Julia found: set GUATIAO_JULIA to an installation, or JULIA_BINDIR, or put julia on PATH";
            println!("{}: skipped: {why}", case.name);
            skipped.push(case.name);
            continue;
        }
        let log = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("julia-case-{}.log", case.name));
        let out = std::fs::File::create(&log).expect("a log file");
        let mut child = Command::new(std::env::current_exe().expect("this program"));
        child
            .args(["child", case.name])
            .env("GUATIAO_TEST_SOURCE", &source)
            .env(
                "GUATIAO_TEST_JULIA",
                julia.as_deref().unwrap_or(Path::new("")),
            )
            .stdout(out.try_clone().expect("the log"))
            .stderr(out);
        if std::env::var_os("JULIA_DEPOT_PATH").is_none() {
            // The trailing separator keeps Julia's own depots after it.
            child.env(
                "JULIA_DEPOT_PATH",
                format!("{}{separator}", depot.display()),
            );
        }
        if !matches!(case.name, "a_c_host" | "a_julia_host_is_refused") {
            // The binding calls the core this file exports.
            child.env_remove("GUATIAO_LIBRARY");
        }
        if case.name == "no_julia_is_refused_in_words" {
            child
                .env_remove("JULIA_BINDIR")
                .env("PATH", scratch("empty-path"));
        }
        let started = Instant::now();
        let mut running = child.spawn().expect("the case starts");
        let status = loop {
            if let Some(status) = running.try_wait().expect("the case is waited for") {
                break Some(status);
            }
            if started.elapsed() > case.limit {
                let _ = running.kill();
                let _ = running.wait();
                break None;
            }
            std::thread::sleep(Duration::from_millis(200));
        };
        let output = std::fs::read_to_string(&log).unwrap_or_default();
        println!("---- {} ({:?})\n{output}", case.name, started.elapsed());
        match status {
            Some(status) if status.success() => {
                if output.lines().any(|l| l.starts_with("SKIPPED: ")) {
                    skipped.push(case.name);
                }
                println!("{}: ok", case.name);
            }
            Some(status) => {
                println!("{}: FAILED ({status})", case.name);
                failed.push(case.name);
            }
            None => {
                println!(
                    "{}: FAILED: killed at its limit of {:?}",
                    case.name, case.limit
                );
                failed.push(case.name);
            }
        }
    }
    println!("\nfailed: {failed:?}\nskipped: {skipped:?}");
    if !failed.is_empty() || (require_all && !skipped.is_empty()) {
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
