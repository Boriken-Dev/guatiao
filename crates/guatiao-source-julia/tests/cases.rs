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
use guatiao::library::{Registry, SourceError};
use guatiao::value::convert::TryAsRef;
use guatiao::{List, Map, Value};

#[path = "../../../testing/artifacts.rs"]
mod artifacts;

#[path = "../../guatiao/tests/support/c_compiler.rs"]
mod c_compiler;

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
        name: "one_julia_per_process",
        julia: true,
        limit: Duration::from_secs(900),
        run: one_julia_per_process,
    },
    Case {
        name: "collections_while_the_main_thread_sleeps",
        julia: true,
        limit: Duration::from_secs(900),
        run: collections_while_the_main_thread_sleeps,
    },
    Case {
        name: "packages_that_do_not_load",
        julia: true,
        limit: Duration::from_secs(900),
        run: packages_that_do_not_load,
    },
    Case {
        name: "a_changed_package_needs_a_new_process",
        julia: true,
        limit: Duration::from_secs(900),
        run: a_changed_package_needs_a_new_process,
    },
    Case {
        name: "a_package_from_elsewhere_is_refused_every_time",
        julia: true,
        limit: Duration::from_secs(900),
        run: a_package_from_elsewhere_is_refused_every_time,
    },
    Case {
        name: "a_closed_library_opens_again",
        julia: true,
        limit: Duration::from_secs(900),
        run: a_closed_library_opens_again,
    },
    Case {
        name: "a_julia_host_is_refused",
        julia: true,
        limit: Duration::from_secs(900),
        run: a_julia_host_is_refused,
    },
    Case {
        name: "a_c_host",
        julia: true,
        limit: Duration::from_secs(900),
        run: a_c_host,
    },
    Case {
        name: "a_kind_that_grew_at_both_generations",
        julia: true,
        limit: Duration::from_secs(900),
        run: a_kind_that_grew_at_both_generations,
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
    #[cfg(target_os = "macos")]
    {
        unsafe extern "C" {
            fn _dyld_image_count() -> u32;
            fn _dyld_get_image_name(index: u32) -> *const core::ffi::c_char;
        }
        // SAFETY: dyld's own list; a name is null past its end, else a
        // NUL-terminated path kept while its image is loaded.
        (0..unsafe { _dyld_image_count() }).any(|at| {
            let name = unsafe { _dyld_get_image_name(at) };
            !name.is_null()
                && unsafe { core::ffi::CStr::from_ptr(name) }
                    .to_string_lossy()
                    .contains("/libjulia.")
        })
    }
    #[cfg(not(any(windows, target_os = "macos")))]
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
    } else if cfg!(target_os = "macos") {
        let mut head = 0xfeed_facf_u32.to_le_bytes().to_vec();
        let machine: u32 = if cfg!(target_arch = "x86_64") {
            0x0100_000c
        } else {
            0x0100_0007
        };
        head.extend_from_slice(&machine.to_le_bytes());
        ("libjulia.dylib", head)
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

/// Two sources over the one Julia: the same file added twice serves in
/// both registries; a source asking for another project, guatiao library
/// or Julia is refused; a copy of the file is refused as a second Julia.
fn one_julia_per_process(context: &Context) {
    let dirs = [repo().join("examples/julia_provider")];
    let mut first = Registry::new("first", "1.0");
    first
        .add_source_file(&context.source, &config(context, &dirs))
        .expect("added");
    let changed = first.refresh();
    assert!(changed.refused.is_empty(), "{changed:?}");
    let mut second = Registry::new("second", "1.0");
    second
        .add_source_file(&context.source, &config(context, &dirs))
        .expect("added");
    let changed = second.refresh();
    assert!(changed.refused.is_empty(), "{changed:?}");
    for registry in [&first, &second] {
        let greeter = registry
            .offer::<dyn Greeter>("JlGreeter_hello")
            .expect("served")
            .expect("as the greeter");
        let greeter = greeter.default_instance().expect("its own instance");
        assert_eq!(
            greeting(&greeter.greet("ana").expect("greeted")),
            "hello, ana"
        );
    }
    // The first lets go; the second still serves the one library.
    let key = first.loaded()[0].key.to_string();
    first.retire(&key).expect("retired");
    first.collect();
    let greeter = second
        .offer::<dyn Greeter>("JlGreeter_hello")
        .expect("served")
        .expect("as the greeter");
    let greeter = greeter.default_instance().expect("its own instance");
    assert_eq!(
        greeting(&greeter.greet("bo").expect("greeted")),
        "hello, bo"
    );

    let scratch = scratch("one_julia");
    let mut other = Registry::new("other", "1.0");
    let mut asks = config(context, &dirs);
    asks.set("project", scratch.to_string_lossy().as_ref());
    let words = refused_words(&mut other, &context.source, &asks);
    println!("another project: {words}");
    assert!(
        words.contains("`project`") && words.contains("already runs"),
        "{words}"
    );
    let mut asks = config(context, &dirs);
    asks.set(
        "library",
        scratch.join("guatiao.dll").to_string_lossy().as_ref(),
    );
    let words = refused_words(&mut other, &context.source, &asks);
    println!("another guatiao library: {words}");
    assert!(words.contains("`library`"), "{words}");
    // Another installation: a libjulia of this architecture and a system
    // image are what the source checks before comparing.
    if context.julia.is_none() {
        println!("SKIPPED: another Julia, as the tests named none");
        return;
    }
    let running = libjulia(context);
    let (bin, lib) = if cfg!(windows) {
        (scratch.join("other/bin"), scratch.join("other/lib/julia"))
    } else {
        (scratch.join("other/lib"), scratch.join("other/lib/julia"))
    };
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::create_dir_all(&lib).unwrap();
    std::fs::copy(&running, bin.join(running.file_name().unwrap())).unwrap();
    std::fs::write(
        lib.join(format!("sys{}", std::env::consts::DLL_SUFFIX)),
        b"",
    )
    .unwrap();
    let mut asks = config(context, &dirs);
    asks.set("julia", scratch.join("other").to_string_lossy().as_ref());
    let words = refused_words(&mut other, &context.source, &asks);
    println!("another Julia: {words}");
    assert!(
        words.contains("`julia`") && words.contains("one Julia runs per process"),
        "{words}"
    );

    // A copy of this file has a state of its own, and finds Julia running.
    let copy = scratch.join(format!(
        "{}guatiao_source_julia_copy{}",
        std::env::consts::DLL_PREFIX,
        std::env::consts::DLL_SUFFIX
    ));
    std::fs::copy(&context.source, &copy).unwrap();
    let words = refused_words(&mut other, &copy, &config(context, &dirs));
    println!("a copy of the file: {words}");
    assert!(
        words.contains("already runs a Julia this file did not start"),
        "{words}"
    );
}

fn refused_words(registry: &mut Registry, source: &Path, config: &Map) -> String {
    match registry.add_source_file(source, config) {
        Ok(name) => {
            let changed = registry.refresh();
            panic!("{name} was added and refreshed: {changed:?}")
        }
        Err(SourceError::Refused { message, .. }) => message,
        Err(other) => other.to_string(),
    }
}

/// libjulia of the installation the tests run.
fn libjulia(context: &Context) -> PathBuf {
    let root = context.julia.clone().expect("the tests name a Julia");
    let names: &[&str] = if cfg!(windows) {
        &["bin/libjulia.dll", "libjulia.dll"]
    } else if cfg!(target_os = "macos") {
        &[
            "lib/libjulia.dylib",
            "../lib/libjulia.dylib",
            "libjulia.dylib",
        ]
    } else {
        &["lib/libjulia.so", "../lib/libjulia.so", "libjulia.so"]
    };
    names
        .iter()
        .map(|n| root.join(n))
        .find(|p| p.is_file())
        .expect("libjulia in the installation")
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

/// A manifest naming a package nothing holds, a package that raises as it
/// loads, and one whose version cannot be read: each refused in Julia's
/// words or the source's, and the process goes on to serve the next.
fn packages_that_do_not_load(context: &Context) {
    let mut registry = Registry::new("failing", "1.0");
    let mut config = config(context, &[repo().join("examples/julia_provider")]);
    config.set(
        "manifests",
        text_list(&[
            tests_dir().join("julia/missing.guatiao"),
            tests_dir().join("julia/broken.guatiao"),
            tests_dir().join("julia/unlisted.guatiao"),
        ]),
    );
    registry
        .add_source_file(&context.source, &config)
        .expect("added");
    let changed = registry.refresh();
    let reason = |id: &str| -> String {
        changed
            .refused
            .iter()
            .find(|r| r.id.as_deref() == Some(id))
            .unwrap_or_else(|| panic!("{id} refused: {changed:?}"))
            .reason
            .clone()
    };
    let missing = reason("NoSuchPackage");
    println!("a missing package: {missing}");
    assert!(
        missing.contains("NoSuchPackage") && missing.contains("not found"),
        "{missing}"
    );
    let broken = reason("Broken");
    println!("a package that raises: {broken}");
    assert!(
        broken.contains("Broken does not load, on purpose"),
        "{broken}"
    );
    let unlisted = reason("NotAnywhere");
    assert!(unlisted.contains("no package `NotAnywhere`"), "{unlisted}");
    let ids: Vec<&str> = changed.loaded.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, ["JlGreeter"], "{changed:?}");
    let greeter = registry
        .offer::<dyn Greeter>("JlGreeter_hello")
        .expect("served")
        .expect("as the greeter");
    let greeter = greeter.default_instance().expect("its own instance");
    assert_eq!(
        greeting(&greeter.greet("ana").expect("greeted")),
        "hello, ana"
    );
}

/// A package edited after it was opened: the refresh refuses the new
/// version, notes that it needs a new process, and the old build serves on.
fn a_changed_package_needs_a_new_process(context: &Context) {
    let dir = scratch("changed");
    let package = dir.join("JlGreeter");
    copy_dir(&repo().join("examples/julia_provider/JlGreeter"), &package);
    std::fs::copy(
        repo().join("examples/julia_provider/jl_greeter.guatiao"),
        dir.join("jl_greeter.guatiao"),
    )
    .unwrap();
    let mut registry = Registry::new("editor", "1.0");
    registry
        .add_source_file(
            &context.source,
            &config(context, core::slice::from_ref(&dir)),
        )
        .expect("added");
    let changed = registry.refresh();
    assert!(changed.refused.is_empty(), "{changed:?}");
    assert_eq!(changed.loaded.len(), 1);

    let project = package.join("Project.toml");
    let text = std::fs::read_to_string(&project).unwrap();
    std::fs::write(
        &project,
        text.replace("version = \"1.0.0\"", "version = \"1.1.0\""),
    )
    .unwrap();
    let again = registry.refresh();
    println!("after the edit: {again:?}");
    assert!(
        again.loaded.is_empty() && again.retired.is_empty(),
        "{again:?}"
    );
    let refused = again
        .refused
        .iter()
        .find(|r| r.id.as_deref() == Some("JlGreeter"))
        .unwrap_or_else(|| panic!("the new version refused: {again:?}"));
    assert!(
        refused.reason.contains("needs a new process"),
        "{refused:?}"
    );
    assert!(
        refused.reason.contains("1.0.0") && refused.reason.contains("1.1.0"),
        "{refused:?}"
    );
    // Notes are asked as a refresh lists, before it opens: the next one
    // tells what this one's open found.
    let third = registry.refresh();
    println!("the refresh after: {third:?}");
    assert!(
        third.loaded.is_empty() && third.refused.is_empty(),
        "{third:?}"
    );
    assert!(
        again
            .notes
            .iter()
            .chain(&third.notes)
            .any(|(_, note)| note.subject() == "JlGreeter"
                && note.text().contains("needs a new process")),
        "{again:?} {third:?}"
    );
    let greeter = registry
        .offer::<dyn Greeter>("JlGreeter_hello")
        .expect("the old build serves on")
        .expect("as the greeter");
    assert_eq!(greeter.version(), "1.0.0");
    let greeter = greeter.default_instance().expect("its own instance");
    assert_eq!(
        greeting(&greeter.greet("ana").expect("greeted")),
        "hello, ana"
    );
}

/// A package Julia finds first in another directory than the one its
/// manifest names: refused by the source that loaded it and by the next.
fn a_package_from_elsewhere_is_refused_every_time(context: &Context) {
    let dir = scratch("elsewhere");
    let provider = repo().join("examples/julia_provider");
    copy_dir(&provider.join("JlGreeter"), &dir.join("JlGreeter"));
    std::fs::copy(
        provider.join("jl_greeter.guatiao"),
        dir.join("jl_greeter.guatiao"),
    )
    .unwrap();
    let mut config = config(context, &[dir]);
    config.set(
        "load_path",
        text_list(&[
            repo().join("bindings/julia"),
            repo().join("examples/greeter_kind/julia"),
            provider,
        ]),
    );
    for name in ["first", "second"] {
        let mut registry = Registry::new(name, "1.0");
        registry
            .add_source_file(&context.source, &config)
            .expect("added");
        let changed = registry.refresh();
        println!("{name}: {changed:?}");
        assert!(changed.loaded.is_empty(), "{changed:?}");
        assert!(
            changed
                .refused
                .iter()
                .any(|r| r.reason.contains("outside the paths its manifest names")),
            "{changed:?}"
        );
    }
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

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// A Julia process adding the source: refused in words, Julia goes on.
fn a_julia_host_is_refused(context: &Context) {
    let Some(program) = julia_program(context) else {
        println!("SKIPPED: no `julia` program beside the installation named");
        return;
    };
    // The binding's registry is the core's, which this file does not carry.
    let Some(core) = std::env::var_os("GUATIAO_LIBRARY").filter(|v| !v.is_empty()) else {
        println!(
            "SKIPPED: GUATIAO_LIBRARY names no guatiao build (with `load`) for the Julia host"
        );
        return;
    };
    let script = format!(
        r#"
push!(LOAD_PATH, raw"{binding}")
using Guatiao
Guatiao.use_library(raw"{core}")
reg = Guatiao.Registry("julia-host", "1.0")
try
    Guatiao.add_source_file!(reg, raw"{source}", Dict("dirs" => [raw"{examples}"]))
    println("ADDED")
catch e
    println("REFUSED: ", sprint(showerror, e))
end
println("JULIA GOES ON: ", 1 + 1)
"#,
        binding = repo().join("bindings/julia").display(),
        source = context.source.display(),
        core = PathBuf::from(core).display(),
        examples = repo().join("examples/julia_provider").display(),
    );
    let ran = Command::new(&program)
        .args(["--startup-file=no", "--history-file=no", "-e", &script])
        .output()
        .expect("julia runs");
    let out = String::from_utf8_lossy(&ran.stdout);
    println!("{out}{}", String::from_utf8_lossy(&ran.stderr));
    assert!(ran.status.success(), "{:?}", ran.status);
    assert!(
        out.contains("REFUSED: ") && out.contains("already runs a Julia this file did not start"),
        "{out}"
    );
    assert!(out.contains("JULIA GOES ON: 2"), "{out}");
}

fn julia_program(context: &Context) -> Option<PathBuf> {
    let exe = format!("julia{}", std::env::consts::EXE_SUFFIX);
    match &context.julia {
        Some(root) => [
            root.join("bin").join(&exe),
            root.join(&exe),
            root.join("../bin").join(&exe),
        ]
        .into_iter()
        .find(|p| p.is_file()),
        None => std::env::var_os("JULIA_BINDIR")
            .map(|d| PathBuf::from(d).join(&exe))
            .filter(|p| p.is_file())
            .or_else(|| Some(PathBuf::from("julia"))),
    }
}

/// A host written in C adds the source and calls a greeter written in Julia.
fn a_c_host(context: &Context) {
    let Some(cc) = c_compiler::find() else {
        println!("SKIPPED: no C compiler");
        return;
    };
    let Some(named) = std::env::var_os("GUATIAO_LIBRARY").map(PathBuf::from) else {
        println!(
            "SKIPPED: GUATIAO_LIBRARY names no guatiao build (with `load`) for the C host to link"
        );
        return;
    };
    let (guatiao_dir, core_file) = if named.is_dir() {
        (named, None)
    } else {
        let dir = named.parent().map(Path::to_path_buf).unwrap_or_default();
        (dir, Some(named))
    };
    let out_dir = scratch("c_host");
    let exe = out_dir.join(format!("c_host{}", std::env::consts::EXE_SUFFIX));
    let mut compile = c_compiler::command(&cc);
    compile
        .args(["-std=c11", "-Wall", "-Wextra", "-Werror"])
        .arg("-I")
        .arg(repo().join("crates/guatiao/include"))
        .arg("-I")
        .arg(repo().join("examples/greeter_kind/include"))
        .arg("-o")
        .arg(&exe)
        .arg(tests_dir().join("c_host.c"));
    match (&core_file, cfg!(windows)) {
        (None, true) => {
            compile.arg(guatiao_dir.join("guatiao.dll.lib"));
        }
        (Some(file), true) => {
            let mut import = file.clone().into_os_string();
            import.push(".lib");
            compile.arg(import);
        }
        (None, false) => {
            compile
                .arg(format!("-L{}", guatiao_dir.display()))
                .arg("-lguatiao");
        }
        (Some(file), false) => {
            compile.arg(file);
        }
    }
    if !cfg!(windows) {
        compile.arg(format!("-Wl,-rpath,{}", guatiao_dir.display()));
    }
    let compiled = compile.output().expect("the compiler runs");
    assert!(
        compiled.status.success(),
        "the C host did not build:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let mut run = Command::new(&exe);
    run.arg(&context.source)
        .arg(repo().join("examples/julia_provider"))
        .arg(repo().join("bindings/julia"))
        .arg(repo().join("examples/greeter_kind/julia"))
        .arg(context.julia.as_deref().unwrap_or(Path::new("")));
    if cfg!(windows) {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let mut dirs = vec![guatiao_dir.clone()];
        dirs.extend(std::env::split_paths(&path));
        run.env("PATH", std::env::join_paths(dirs).expect("paths join"));
    }
    let ran = run.output().expect("the C host runs");
    let stdout = String::from_utf8_lossy(&ran.stdout);
    println!("{stdout}");
    assert!(
        ran.status.success() && stdout.contains("all checks passed"),
        "stdout:\n{stdout}\nstderr:\n{}",
        String::from_utf8_lossy(&ran.stderr)
    );
    assert!(
        stdout.contains("JlGreeter_hello greets: hello, ana"),
        "{stdout}"
    );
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

type Told = Arc<Mutex<Vec<String>>>;

/// A basket after the shelf kind grew, offering `put_many`.
struct GrownBasket(Told);

impl shelf_kind::BasketOffers for GrownBasket {}

impl shelf_kind::Basket for GrownBasket {
    fn put(&mut self, item: &str) -> Result<(), guatiao::library::ProviderError> {
        self.0.lock().unwrap().push(item.into());
        Ok(())
    }
    fn put_many(&mut self, item: &str, times: u64) -> Result<(), guatiao::library::ProviderError> {
        self.0.lock().unwrap().push(format!("{item}*{times}"));
        Ok(())
    }
}

/// A basket as the shelf kind was born: `put` alone.
struct BornBasket(Told);

impl shelf_kind_born::Basket for BornBasket {
    fn put(&mut self, item: &str) -> Result<(), guatiao::library::ProviderError> {
        self.0.lock().unwrap().push(item.into());
        Ok(())
    }
}

/// A Julia package declaring the shelf kinds after they grew serves them:
/// every generation's word is filled and a slot the package does not write
/// is null; a host built after the kind grew reads `capacity` and hands
/// over a basket with `put_many`, one built before reads generation 0 and
/// hands over a basket the package finds without it.
fn a_kind_that_grew_at_both_generations(context: &Context) {
    use shelf_kind::{Shelf, ShelfSlot};
    let mut registry = Registry::new("grown", "1.0");
    let mut config = config(context, &[]);
    config.set(
        "manifests",
        text_list(&[tests_dir().join("julia/jl_shelf.guatiao")]),
    );
    registry
        .add_source_file(&context.source, &config)
        .expect("added");
    let changed = registry.refresh();
    assert!(changed.refused.is_empty(), "{changed:?}");

    for (key, capacity) in [("JlShelf_pantry", Some(12)), ("JlShelf_bare", None)] {
        let offer = registry
            .offer::<dyn Shelf>(key)
            .expect("served")
            .expect("as the shelf after it grew");
        assert_eq!(offer.generations(), 2, "{key}: the word is filled");
        let shelf = offer.shared().expect("an instance");
        assert_eq!(shelf.count(), 3);
        assert_eq!(
            shelf
                .has_slot(ShelfSlot::Capacity)
                .then(|| shelf.capacity()),
            capacity,
            "{key}"
        );
        let told = Told::default();
        let basket = shelf_kind::Basket::into_object(GrownBasket(Arc::clone(&told)));
        assert_eq!(shelf.pack(basket).expect("packed"), 6);
        assert_eq!(
            *told.lock().unwrap(),
            ["seen 2 true", "apple*2", "pear*2", "fig*2"],
            "{key}: the basket offers put_many"
        );

        let offer = registry
            .offer::<dyn shelf_kind_born::Shelf>(key)
            .expect("served")
            .expect("as the shelf before it grew");
        assert_eq!(offer.generations(), 1, "{key}");
        let shelf = offer.shared().expect("an instance");
        assert_eq!(shelf.count(), 3);
        let told = Told::default();
        let basket = shelf_kind_born::Basket::into_object(BornBasket(Arc::clone(&told)));
        assert_eq!(shelf.pack(basket).expect("packed"), 6);
        assert_eq!(
            *told.lock().unwrap(),
            [
                "seen 1 false",
                "apple",
                "apple",
                "pear",
                "pear",
                "fig",
                "fig"
            ],
            "{key}: the basket has no put_many"
        );
    }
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
