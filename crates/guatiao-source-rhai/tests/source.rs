// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The source from a Rust host: the Rhai greeters called through the
//! kinds' traits, a library edited and served afresh, one deleted and
//! retired, and runaway code stopped at its limits while the host carries
//! on.
//!
//! The source is served two ways: in this process, as a `BridgeSource` a
//! registry holds, and as this crate's own file through
//! `add_source_file`, which `cargo test` builds beside the tests.

extern crate alloc;

use alloc::sync::Arc;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use greeter_kind::{Conversation, Counter, Greeter, Listener};
use guatiao::library::kind::InstantiateError;
use guatiao::library::{Candidate, Host, LocalLibrary, ProviderError, Registry, Source};
use guatiao::value::convert::TryAsRef;
use guatiao::{List, Map, Status, Tag, Value};
use guatiao_bridge::BridgeSource;
use guatiao_libffi::Libffi;
use guatiao_source_rhai::RhaiEngine;

#[path = "../../guatiao/tests/support/c_compiler.rs"]
mod c_compiler;

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn kinds_file() -> String {
    repo()
        .join("examples/greeter_kind/include/greeter_kind.kinds.json")
        .display()
        .to_string()
}

fn library_name(base: &str) -> String {
    format!(
        "{}{base}{}",
        std::env::consts::DLL_PREFIX,
        std::env::consts::DLL_SUFFIX
    )
}

#[path = "../../../testing/artifacts.rs"]
mod artifacts;

/// This crate's own file, beside the test binary's directory.
fn source_file() -> Option<PathBuf> {
    artifacts::library("guatiao_source_rhai")
}

fn texts(items: &[&str]) -> List {
    let mut list = List::new();
    for item in items {
        list.push(*item);
    }
    list
}

fn config(dir: &Path, limits: Option<Map>) -> Map {
    let mut config = Map::new();
    config.set("dirs", texts(&[&dir.display().to_string()]));
    config.set("kinds", texts(&[&kinds_file()]));
    if let Some(limits) = limits {
        config.set("limits", limits);
    }
    config
}

/// The source a registry holds, shared with the test.
struct Held(Arc<BridgeSource<RhaiEngine>>);

impl Source for Held {
    fn list(&self, host: Host) -> Result<Vec<Candidate>, ProviderError> {
        self.0.list(host)
    }
    fn open(&self, host: Host, id: &str) -> Result<LocalLibrary<'static>, ProviderError> {
        self.0.open(host, id)
    }
    fn close(&self, id: &str, stamp: &str) {
        self.0.close(id, stamp);
    }
}

fn serving(config: &Map) -> Registry {
    let mut registry = Registry::new("rhai-test-host", "1.0");
    let source = Arc::new(
        BridgeSource::<RhaiEngine>::pinned(
            registry.host(),
            guatiao_bridge::BridgeSettings::from_map(config).expect("settings the source declares"),
            "rhai-test",
        )
        .expect("Rhai starts")
        .with_mechanism(Arc::new(Libffi)),
    );
    registry.add_source("rhai", Held(source)).expect("added");
    registry
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("guatiao-rhai-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// A library of one module: `code` is its file, `id` its name.
fn put(dir: &Path, id: &str, manifest_extra: &str, code: &str) {
    std::fs::write(
        dir.join(format!("{id}.guatiao")),
        format!("type = \"rhai\"\nmodule = \"{id}\"\nkinds = [\"greeter\", \"counter\"]\n{manifest_extra}"),
    )
    .expect("written");
    std::fs::write(dir.join(format!("{id}.rhai")), code).expect("written");
}

/// The example greeter under another module name, in a directory of its
/// own.
fn copy_greeter(dir: &Path, id: &str) -> PathBuf {
    let code = std::fs::read_to_string(
        repo().join("examples/rhai_provider/rhai_greeter/rhai_greeter.rhai"),
    )
    .expect("the example");
    put(dir, id, "", &code);
    dir.join(format!("{id}.rhai"))
}

fn greeter(registry: &Registry, key: &str) -> Arc<dyn Greeter> {
    registry
        .offer::<dyn Greeter>(key)
        .unwrap_or_else(|| panic!("{key} is served"))
        .expect("as the trait")
        .shared()
        .expect("an instance")
}

fn greeting(answer: &Map) -> &str {
    answer
        .get("greeting")
        .and_then(TryAsRef::<str>::try_as_ref)
        .unwrap_or("")
}

struct Heard(Arc<Mutex<Vec<String>>>);

impl Listener for Heard {
    fn heard(&mut self, what: &str) {
        self.0.lock().unwrap().push(what.to_string());
    }
}

impl Drop for Heard {
    fn drop(&mut self) {
        self.0.lock().unwrap().push("<destroyed>".to_string());
    }
}

/// Every slot of the example greeter, through the kinds' traits.
fn calls_every_slot(registry: &Registry) {
    let hello = greeter(registry, "rhai_greeter_hello");
    assert_eq!(
        greeting(&hello.greet("ana").expect("greeted")),
        "hello, ana"
    );

    let refused = hello.greet("").unwrap_err();
    assert_eq!(refused.status, Status::GUATIAO_ERR_BAD_VALUE);
    assert_eq!(refused.message(), "nobody to greet");
    let failed = hello.greet("panic").unwrap_err();
    assert_eq!(failed.status, Status::GUATIAO_ERR_INTERNAL);
    assert!(
        failed.message().contains("Division by zero"),
        "{}",
        failed.message()
    );

    // Not written in Rhai: the kind's default runs, through `greet`.
    assert_eq!(hello.shout("cy"), "HELLO, CY");

    let mut config = Map::new();
    assert!(hello.check(&mut config).expect("checked"));
    assert_eq!(
        config.get("name").and_then(TryAsRef::<str>::try_as_ref),
        Some("ana")
    );
    assert_eq!(
        config
            .get("checked_by")
            .and_then(TryAsRef::<str>::try_as_ref),
        Some("Rhai")
    );

    let mut named = Map::new();
    named.set("name", "di");
    assert_eq!(
        greeting(&hello.greet_from(named).expect("greeted")),
        "hello, di"
    );

    let heard = Arc::new(Mutex::new(Vec::new()));
    let mut lent = Heard(Arc::clone(&heard));
    hello.greet_into("ed", &mut lent).expect("told");
    assert_eq!(*heard.lock().unwrap(), ["hello, ed"]);
    drop(lent);

    let heard = Arc::new(Mutex::new(Vec::new()));
    let mut talk: guatiao::library::Object<dyn Conversation> = hello
        .start(Heard(Arc::clone(&heard)).into_object())
        .expect("a conversation Rhai holds");
    talk.say("one").expect("said");
    talk.say("two").expect("said");
    assert_eq!(talk.say("").unwrap_err().message(), "nothing to say");
    assert_eq!(talk.turns(), 2);
    let mut buf = [0u8; 32];
    let n = talk.read(&mut buf) as usize;
    assert_eq!(&buf[..n], b"one two");
    assert_eq!(*heard.lock().unwrap(), ["one", "two"]);
    drop(talk);
    assert_eq!(
        *heard.lock().unwrap(),
        ["one", "two", "<destroyed>"],
        "the listener went with the conversation"
    );

    let counter = registry
        .offer::<dyn Counter>("rhai_greeter_hello")
        .expect("served")
        .expect("as the trait")
        .shared()
        .expect("an instance");
    let first = counter.count();
    assert_eq!(counter.count(), first + 1);

    let polite = greeter(registry, "rhai_greeter_polite");
    assert_eq!(
        greeting(&polite.greet("fa").expect("greeted")),
        "good day, fa"
    );
    assert_eq!(
        polite.greet("").unwrap_err().message(),
        "nobody to greet, politely"
    );

    // From another thread: queued to the Rhai engine's.
    let from_another = {
        let hello = Arc::clone(&hello);
        std::thread::spawn(move || hello.greet("go").map(|m| greeting(&m).to_string()))
            .join()
            .expect("joined")
    };
    assert_eq!(from_another.expect("greeted"), "hello, go");
}

#[test]
fn a_rust_host_calls_the_rhai_greeters() {
    let mut registry = serving(&config(&repo().join("examples/rhai_provider"), None));
    let changed = registry.refresh();
    assert!(changed.refused.is_empty(), "{changed:?}");
    assert_eq!(changed.loaded.len(), 1, "{changed:?}");
    assert_eq!(
        registry.loaded()[0].version,
        "1.0.0",
        "read from `const VERSION`"
    );
    calls_every_slot(&registry);
    assert!(
        registry.refresh().is_empty(),
        "nothing changed, nothing done"
    );
}

#[test]
fn a_manifest_in_toml_json_or_yaml_is_served_and_the_old_name_is_not_found() {
    let dir = scratch("formats");
    let code = std::fs::read_to_string(
        repo().join("examples/rhai_provider/rhai_greeter/rhai_greeter.rhai"),
    )
    .expect("the example");
    let kinds = "\"greeter\", \"counter\"";
    let manifests = [
        (
            "plain",
            format!("type = \"rhai\"\nmodule = \"plain\"\nkinds = [{kinds}]\n"),
        ),
        (
            "as_toml",
            format!("#!toml\ntype = \"rhai\"\nmodule = \"as_toml\"\nkinds = [{kinds}]\n"),
        ),
        (
            "as_json",
            format!(
                "#!json\n{{\"type\": \"rhai\", \"module\": \"as_json\", \"kinds\": [{kinds}]}}\n"
            ),
        ),
        (
            "as_yaml",
            "#!yaml\ntype: rhai\nmodule: as_yaml\nkinds: [greeter, counter]\n".to_string(),
        ),
    ];
    for (id, manifest) in &manifests {
        std::fs::write(dir.join(format!("{id}.guatiao")), manifest).expect("written");
        std::fs::write(dir.join(format!("{id}.rhai")), &code).expect("written");
    }
    // The name before manifests became `.cfg` files.
    std::fs::write(
        dir.join("old.guatiao.toml"),
        format!("type = \"rhai\"\nmodule = \"old\"\nkinds = [{kinds}]\n"),
    )
    .expect("written");
    std::fs::write(dir.join("old.rhai"), &code).expect("written");

    let mut registry = serving(&config(&dir, None));
    let changed = registry.refresh();
    assert!(changed.refused.is_empty(), "{changed:?}");
    assert_eq!(changed.loaded.len(), manifests.len(), "{changed:?}");
    for (id, _) in &manifests {
        let hello = greeter(&registry, &format!("{id}_hello"));
        assert_eq!(
            greeting(&hello.greet("ana").expect("greeted")),
            "hello, ana",
            "{id}"
        );
    }
    assert!(registry.offer::<dyn Greeter>("old_hello").is_none());

    // An unknown format line is listed as refused, naming the file.
    std::fs::write(
        dir.join("odd.guatiao"),
        format!("#!ini\ntype = \"rhai\"\nmodule = \"odd\"\nkinds = [{kinds}]\n"),
    )
    .expect("written");
    let again = registry.refresh();
    assert!(
        again
            .refused
            .iter()
            .any(|r| r.reason.contains("odd.guatiao")),
        "{again:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_source_file_serves_them_too() {
    let Some(file) = source_file() else {
        println!("skipped: this crate's file is not built beside the tests");
        return;
    };
    let mut registry = Registry::new("rhai-file-host", "1.0");
    let name = registry
        .add_source_file(&file, &config(&repo().join("examples/rhai_provider"), None))
        .unwrap_or_else(|e| panic!("the source was refused: {e}"));
    let changed = registry.refresh();
    assert!(changed.refused.is_empty(), "{changed:?}");
    assert!(changed.loaded.iter().all(|s| s.source == name));
    calls_every_slot(&registry);
    // A scan names the file a source, not a library.
    let mut scanner = Registry::new("scanner", "1.0");
    let report =
        guatiao::library::scan_dir(&mut scanner, file.parent().unwrap()).expect("readable");
    assert!(
        report.skipped.iter().any(|(path, why)| path == &file
            && matches!(why, guatiao::library::Skipped::Source { serves } if serves == "rhai")),
        "{report:?}"
    );
}

#[test]
fn an_edit_serves_new_code_and_a_deleted_library_retires() {
    let dir = scratch("edit");
    let file = copy_greeter(&dir, "rhai_edited");
    let mut registry = serving(&config(&dir, None));
    assert_eq!(registry.refresh().loaded.len(), 1);
    let old = greeter(&registry, "rhai_edited_hello");
    assert_eq!(greeting(&old.greet("ana").expect("greeted")), "hello, ana");

    std::thread::sleep(core::time::Duration::from_millis(50));
    let code = std::fs::read_to_string(&file).expect("read");
    std::fs::write(
        &file,
        code.replace("const GREETING = \"hello\"", "const GREETING = \"howdy\"")
            .replace("const VERSION = \"1.0.0\"", "const VERSION = \"1.0.1\""),
    )
    .expect("edited");
    let second = registry.refresh();
    assert_eq!(second.loaded.len(), 1, "{second:?}");
    assert_eq!(second.retired.len(), 1, "{second:?}");
    let new = greeter(&registry, "rhai_edited_hello");
    assert_eq!(greeting(&new.greet("ana").expect("greeted")), "howdy, ana");
    assert_eq!(
        greeting(&old.greet("ana").expect("still greets")),
        "hello, ana",
        "the old build answers the instance taken from it"
    );
    assert!(registry.collect().is_empty(), "the old build is still held");
    drop(old);
    assert_eq!(
        registry.collect().len(),
        1,
        "the old build closed once let go"
    );

    drop(new);
    std::fs::remove_file(dir.join("rhai_edited.guatiao")).expect("removed");
    let third = registry.refresh();
    assert_eq!(third.retired.len(), 1, "{third:?}");
    assert_eq!(registry.collect().len(), 1, "closed");
    assert!(registry.offer::<dyn Greeter>("rhai_edited_hello").is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

fn limits(pairs: &[(&str, u64)]) -> Map {
    let mut map = Map::new();
    for (k, v) in pairs {
        map.set(k, *v);
    }
    map
}

const SPIN: &str = r#"
const VERSION = "1.0.0";
fn down(n) { 1 + down(n + 1) }
let spin = #{ kinds: ["greeter"], greet: |name| {
    if name == "loop" { loop {} }
    // A catch around the stopped code does not keep it running.
    if name == "stubborn" { loop { try { loop {} } catch { } } }
    if name == "deep" { return down(1); }
    if name == "grow" { return #{ greeting: "x".pad(67108864, 'x') }; }
    #{ greeting: `calm, ${name}` }
} };
#{ providers: #{ spin: spin } }
"#;

#[test]
fn runaway_code_is_stopped_at_its_limits_and_the_host_carries_on() {
    let dir = scratch("limits");
    put(&dir, "rhai_spin", "", SPIN);
    let mut registry = serving(&config(
        &dir,
        Some(limits(&[
            ("operations", 200_000),
            ("memory", 16 * 1024 * 1024),
            ("depth", 150),
        ])),
    ));
    let changed = registry.refresh();
    assert!(changed.refused.is_empty(), "{changed:?}");
    let spin = greeter(&registry, "rhai_spin_spin");

    let stopped = spin.greet("loop").unwrap_err();
    assert_eq!(stopped.status, Status::GUATIAO_ERR_INTERNAL);
    assert_eq!(
        stopped.message(),
        "stopped at its operations limit (200000)"
    );

    let stubborn = spin.greet("stubborn").unwrap_err();
    assert_eq!(
        stubborn.message(),
        "stopped at its operations limit (200000)",
        "a try/catch around the stopped code does not keep it running"
    );

    let deep = spin.greet("deep").unwrap_err();
    assert_eq!(deep.message(), "stopped at its depth limit (150)");

    let grown = spin.greet("grow").unwrap_err();
    assert_eq!(
        grown.status,
        Status::GUATIAO_ERR_ALLOC,
        "{}",
        grown.message()
    );

    assert_eq!(
        greeting(&spin.greet("after").expect("the state carries on")),
        "calm, after"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn time_stops_a_call_too() {
    let dir = scratch("time");
    put(&dir, "rhai_slow", "", SPIN);
    let mut registry = serving(&config(&dir, Some(limits(&[("time_ms", 50)]))));
    assert!(registry.refresh().refused.is_empty());
    let started = std::time::Instant::now();
    let stopped = greeter(&registry, "rhai_slow_spin")
        .greet("loop")
        .unwrap_err();
    assert_eq!(stopped.message(), "stopped at its time_ms limit (50)");
    assert!(started.elapsed() < core::time::Duration::from_secs(5));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_library_that_does_not_load_is_refused_in_its_words() {
    let dir = scratch("refused");
    put(
        &dir,
        "rhai_loops",
        "version = \"1.0.0\"\n",
        "loop {}\n#{ providers: #{} }",
    );
    put(
        &dir,
        "rhai_broken",
        "version = \"1.0.0\"\n",
        "#{ providers: ",
    );
    put(&dir, "rhai_unversioned", "", "#{ providers: #{} }");
    put(
        &dir,
        "rhai_mismatch",
        "version = \"2.0.0\"\n",
        "const VERSION = \"1.0.0\";\n#{ providers: #{} }",
    );
    put(
        &dir,
        "rhai_lacking",
        "version = \"1.0.0\"\n",
        "#{ providers: #{ p: #{ kinds: [\"greeter\"] } } }",
    );
    put(
        &dir,
        "rhai_nokinds",
        "version = \"1.0.0\"\n",
        "#{ providers: #{ p: #{} } }",
    );
    // No version in the manifest: it is read from the parse, which runs
    // none of the loop below, so the library is listed and refused only
    // when it is opened.
    put(
        &dir,
        "rhai_unlisted_loop",
        "",
        "const VERSION = \"1.0.0\";\nloop {}\n#{ providers: #{} }",
    );
    put(&dir, "rhai_noproviders", "version = \"1.0.0\"\n", "42");
    let mut registry = serving(&config(&dir, Some(limits(&[("operations", 100_000)]))));
    let changed = registry.refresh();
    assert!(changed.loaded.is_empty(), "{changed:?}");
    let reason = |id: &str| -> String {
        changed
            .refused
            .iter()
            .find(|r| r.id.as_deref() == Some(id))
            .map(|r| r.reason.clone())
            .unwrap_or_else(|| panic!("{id} refused: {changed:?}"))
    };
    assert!(
        reason("rhai_loops").contains("operations limit"),
        "{}",
        reason("rhai_loops")
    );
    assert!(
        reason("rhai_broken").contains("rhai_broken"),
        "{}",
        reason("rhai_broken")
    );
    assert!(
        reason("rhai_unversioned").contains("const VERSION"),
        "{}",
        reason("rhai_unversioned")
    );
    assert!(
        reason("rhai_mismatch").contains("2.0.0"),
        "{}",
        reason("rhai_mismatch")
    );
    assert!(
        reason("rhai_lacking").contains("`greet`"),
        "{}",
        reason("rhai_lacking")
    );
    assert!(
        reason("rhai_nokinds").contains("names no `kinds`"),
        "{}",
        reason("rhai_nokinds")
    );
    assert!(
        reason("rhai_unlisted_loop").contains("operations limit"),
        "{}",
        reason("rhai_unlisted_loop")
    );
    assert!(
        reason("rhai_noproviders").contains("no `providers` map"),
        "{}",
        reason("rhai_noproviders")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_c_host_calls_the_rhai_greeter() {
    let Some(file) = source_file() else {
        println!("skipped: this crate's file is not built beside the tests");
        return;
    };
    let Some(cc) = c_compiler::find() else {
        println!("skipped: no C compiler");
        return;
    };
    let Some(guatiao_dir) = std::env::var_os("GUATIAO_LIBRARY").map(PathBuf::from) else {
        println!(
            "skipped: GUATIAO_LIBRARY names no guatiao build (with `load`) for the C host to link"
        );
        return;
    };
    let exe = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(if cfg!(windows) {
        "rhai_c_host.exe"
    } else {
        "rhai_c_host"
    });
    let mut compile = c_compiler::command(&cc);
    compile
        .args(["-std=c11", "-Wall", "-Wextra", "-Werror"])
        .arg("-I")
        .arg(repo().join("crates/guatiao/include"))
        .arg("-I")
        .arg(repo().join("examples/greeter_kind/include"))
        .arg("-o")
        .arg(&exe)
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/c_host.c"));
    if cfg!(windows) {
        compile.arg(guatiao_dir.join("guatiao.dll.lib"));
    } else {
        compile
            .arg(format!("-L{}", guatiao_dir.display()))
            .arg("-lguatiao")
            .arg(format!("-Wl,-rpath,{}", guatiao_dir.display()));
    }
    let compiled = compile.output().expect("the compiler runs");
    assert!(
        compiled.status.success(),
        "the C host did not build:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let mut run = std::process::Command::new(&exe);
    run.arg(&file)
        .arg(repo().join("examples/rhai_provider"))
        .arg(kinds_file());
    if cfg!(windows) {
        // Where Windows finds guatiao.dll for the host it just linked.
        let path = std::env::var_os("PATH").unwrap_or_default();
        let mut dirs = vec![guatiao_dir.clone()];
        dirs.extend(std::env::split_paths(&path));
        run.env("PATH", std::env::join_paths(dirs).expect("paths join"));
    }
    let ran = run.output().expect("the C host runs");
    let stdout = String::from_utf8_lossy(&ran.stdout);
    assert!(
        ran.status.success() && stdout.contains("all checks passed"),
        "stdout:\n{stdout}\nstderr:\n{}",
        String::from_utf8_lossy(&ran.stderr)
    );
    assert!(
        stdout.contains("rhai_greeter_hello greets: hello, ana"),
        "{stdout}"
    );
}

const SHAPES: &str = r#"
const VERSION = "1.0.0";
let shapes = #{ kinds: ["greeter"], greet: |name| {
    if name == "number" { return #{ exact: guatiao::number("1.10"), plain: guatiao::number("7"), sum: guatiao::number("1.10") + 1 }; }
    if name == "absent" { return #{ here: 1, gone: guatiao::ABSENT, nothing: () }; }
    if name == "bytes" { return #{ raw: blob(3, 255), text: "abc" }; }
    if name == "status" { throw guatiao::refuse(7, "a status by number"); }
    if name == "named" { throw guatiao::refuse("not_found", "a status by name"); }
    if name == "thrown" { throw 42; }
    if name == "map" { throw #{ not: "a refusal" }; }
    if name == "import" { import "elsewhere" as e; return e::x; }
    if name == "caught" {
        try { throw guatiao::refuse("busy", "tried"); } catch (e) { return #{ greeting: `${e.status} ${e.code} ${e.message}` }; }
    }
    #{ greeting: name }
} };
#{ providers: #{ shapes: shapes } }
"#;

#[test]
fn a_script_has_the_guatiao_module_and_its_failures_cross_as_statuses() {
    let dir = scratch("shapes");
    put(&dir, "rhai_shapes", "", SHAPES);
    let mut registry = serving(&config(&dir, None));
    let changed = registry.refresh();
    assert!(changed.refused.is_empty(), "{changed:?}");
    let shapes = greeter(&registry, "rhai_shapes_shapes");

    let numbers = shapes.greet("number").expect("answered");
    let text = |map: &Map, key: &str| {
        map.get(key)
            .and_then(TryAsRef::<guatiao::value::types::Number>::try_as_ref)
            .map(|n| n.to_string())
    };
    assert_eq!(
        text(&numbers, "exact").as_deref(),
        Some("1.10"),
        "kept as text"
    );
    assert_eq!(text(&numbers, "plain").as_deref(), Some("7"));
    assert_eq!(
        text(&numbers, "sum").as_deref(),
        Some("2.1"),
        "computed through a float"
    );

    let absent = shapes.greet("absent").expect("answered");
    assert!(absent.get("here").is_some());
    assert_eq!(
        absent.get("gone").and_then(|v| v.tag().ok()),
        Some(Tag::GUATIAO_ABSENT),
        "guatiao::ABSENT crosses as absent"
    );
    assert_eq!(
        absent.get("nothing").and_then(|v| v.tag().ok()),
        Some(Tag::GUATIAO_NULL),
        "() is null"
    );

    let bytes = shapes.greet("bytes").expect("answered");
    assert_eq!(
        bytes.get("raw").and_then(TryAsRef::<[u8]>::try_as_ref),
        Some(&[255u8, 255, 255][..])
    );
    assert_eq!(
        bytes.get("text").and_then(TryAsRef::<str>::try_as_ref),
        Some("abc")
    );

    let status = shapes.greet("status").unwrap_err();
    assert_eq!(status.status, Status::from(7));
    assert_eq!(status.message(), "a status by number");
    let named = shapes.greet("named").unwrap_err();
    assert_eq!(named.status, Status::GUATIAO_ERR_NOT_FOUND);
    let thrown = shapes.greet("thrown").unwrap_err();
    assert_eq!(thrown.status, Status::GUATIAO_ERR_INTERNAL);
    assert!(
        thrown.message().contains("threw a i64"),
        "{}",
        thrown.message()
    );
    let map = shapes.greet("map").unwrap_err();
    assert_eq!(map.status, Status::GUATIAO_ERR_INTERNAL);
    let import = shapes.greet("import").unwrap_err();
    assert_eq!(import.status, Status::GUATIAO_ERR_INTERNAL);
    assert!(
        import.message().contains("elsewhere"),
        "{}",
        import.message()
    );
    assert_eq!(
        greeting(&shapes.greet("caught").expect("a script catches a refusal")),
        &format!("busy {} tried", u32::from(Status::GUATIAO_ERR_BUSY))
    );
    let _ = std::fs::remove_dir_all(&dir);
}

struct Reenter(Arc<dyn Greeter>, Arc<Mutex<Vec<String>>>);

impl Listener for Reenter {
    fn heard(&mut self, _what: &str) {
        let said = match self.0.greet("again") {
            Ok(m) => greeting(&m).to_string(),
            Err(e) => format!("{:?}: {}", e.status, e.message()),
        };
        self.1.lock().unwrap().push(said);
    }
}

#[test]
fn a_provider_called_again_while_it_runs_is_busy_and_another_is_not() {
    let mut registry = serving(&config(&repo().join("examples/rhai_provider"), None));
    assert!(registry.refresh().refused.is_empty());
    let hello = greeter(&registry, "rhai_greeter_hello");
    let polite = greeter(&registry, "rhai_greeter_polite");

    let seen = Arc::new(Mutex::new(Vec::new()));
    hello
        .greet_into("ed", &mut Reenter(Arc::clone(&hello), Arc::clone(&seen)))
        .expect("told");
    let busy = seen.lock().unwrap().pop().expect("heard");
    assert!(busy.contains("already running"), "{busy}");

    hello
        .greet_into("ed", &mut Reenter(polite, Arc::clone(&seen)))
        .expect("told");
    assert_eq!(
        seen.lock().unwrap().pop().as_deref(),
        Some("good day, again"),
        "another provider answers from inside a call"
    );
}

#[test]
fn a_size_limit_stops_what_one_container_cannot_hold() {
    let dir = scratch("memory");
    let code = r#"
const VERSION = "1.0.0";
let sizes = #{ kinds: ["greeter"], greet: |name| {
    if name == "string" { let s = "x"; loop { s += s; } }
    if name == "array" { let a = []; loop { a.push(1); } }
    if name == "map" { let m = #{}; for i in 0..5000 { m[`k${i}`] = i; } return #{ greeting: "map" }; }
    #{ greeting: name }
} };
#{ providers: #{ sizes: sizes } }
"#;
    put(&dir, "rhai_sizes", "", code);
    let mut registry = serving(&config(
        &dir,
        Some(limits(&[("memory", 64 * 1024), ("operations", 1_000_000)])),
    ));
    assert!(registry.refresh().refused.is_empty());
    let sizes = greeter(&registry, "rhai_sizes_sizes");
    for what in ["string", "array"] {
        let stopped = sizes.greet(what).unwrap_err();
        assert_eq!(stopped.status, Status::GUATIAO_ERR_ALLOC, "{what}");
        assert_eq!(stopped.message(), "stopped at its memory limit (65536)");
    }
    assert_eq!(
        greeting(&sizes.greet("fine").expect("still serves")),
        "fine"
    );
    // Rhai does not count a map filled entry by entry (`m[key] = value`):
    // only the operations limit bounds it. The test names the gap.
    assert_eq!(
        greeting(
            &sizes
                .greet("map")
                .expect("5000 entries are not refused (the limit is 1024)")
        ),
        "map"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Providers built from a configuration: `tuned` callable as itself and
/// through instances, `only` through instances alone, its state the
/// configuration itself.
const TUNED: &str = r#"
const VERSION = "1.0.0";
let tuned = #{
    kinds: ["greeter", "counter"],
    config: #{
        type: "object",
        properties: #{ word: #{ type: "string" }, spin: #{ type: "boolean" } },
        required: ["word"],
        additionalProperties: false,
    },
    word: "hi",
    built: 0,
    create: |config| {
        if config.word == "nobody" { throw "`nobody` greets nobody"; }
        if config.spin == true { loop {} }
        this.built += 1;
        #{ word: config.word, built: this.built }
    },
    greet: |name| #{ greeting: `${this.word}, ${name}` },
    count: || this.built,
};
let only = #{
    kinds: ["greeter"],
    config: #{ type: "object" },
    instances_only: true,
    greet: |name| #{ greeting: `${this.word}, ${name}` },
};
#{ providers: #{ tuned: tuned, only: only } }
"#;

fn word(w: &str) -> Value {
    let mut config = Map::new();
    config.set("word", w);
    Value::from(config)
}

#[test]
fn a_provider_builds_instances_from_a_configuration() {
    let dir = scratch("instances");
    put(&dir, "rhai_tuned", "", TUNED);
    let mut registry = serving(&config(&dir, Some(limits(&[("operations", 100_000)]))));
    let changed = registry.refresh();
    assert!(changed.refused.is_empty(), "{changed:?}");

    let offer = registry
        .offer::<dyn Greeter>("rhai_tuned_tuned")
        .expect("served")
        .expect("as the trait");
    assert!(offer.builds_instances());
    assert!(offer.config_schema().is_some());
    let howdy = offer.instantiate(&word("howdy")).expect("built");
    let hey = offer.instantiate(&word("hey")).expect("built");
    assert_eq!(
        greeting(&howdy.greet("ana").expect("greeted")),
        "howdy, ana"
    );
    assert_eq!(greeting(&hey.greet("bo").expect("greeted")), "hey, bo");
    let itself = offer.default_instance().expect("callable as itself");
    assert_eq!(greeting(&itself.greet("cy").expect("greeted")), "hi, cy");

    // Each instance's state is its own; `create` ran with the provider's
    // map as `this`.
    let counters = registry
        .offer::<dyn Counter>("rhai_tuned_tuned")
        .expect("served")
        .expect("as the trait");
    let third = counters.instantiate(&word("yo")).expect("built");
    assert_eq!(third.count(), 3);
    let provider = counters.default_instance().expect("callable as itself");
    assert_eq!(provider.count(), 3);

    // A configuration the schema refuses never reaches the script.
    let mut misspelled = Map::new();
    misspelled.set("wrod", "x");
    assert!(matches!(
        offer.instantiate(&Value::from(misspelled)),
        Err(InstantiateError::Invalid(_))
    ));
    // The script's refusal crosses in its words.
    match offer.instantiate(&word("nobody")) {
        Err(InstantiateError::Refused(e)) => {
            assert_eq!(e.status, Status::GUATIAO_ERR_BAD_VALUE);
            assert_eq!(e.message(), "`nobody` greets nobody");
        }
        Err(other) => panic!("{other:?}"),
        Ok(_) => panic!("built for nobody"),
    }
    // `create` runs under the limits, and the source carries on.
    let mut spin = Map::new();
    spin.set("word", "x");
    spin.set("spin", true);
    match offer.instantiate(&Value::from(spin)) {
        Err(InstantiateError::Refused(e)) => {
            assert_eq!(e.status, Status::GUATIAO_ERR_INTERNAL);
            assert_eq!(e.message(), "stopped at its operations limit (100000)");
        }
        Err(other) => panic!("{other:?}"),
        Ok(_) => panic!("a loop built an instance"),
    }
    assert_eq!(provider.count(), 3, "nothing else was built");

    // Dropping one leaves the others served.
    drop(howdy);
    assert_eq!(greeting(&hey.greet("di").expect("greeted")), "hey, di");

    // An instances-only provider is built, never offered as itself; with
    // no `create`, its state is the configuration.
    let only = registry
        .offer::<dyn Greeter>("rhai_tuned_only")
        .expect("served")
        .expect("as the trait");
    assert!(only.default_instance().is_none(), "instances only");
    let plain = only.instantiate(&word("plain")).expect("built");
    assert_eq!(greeting(&plain.greet("ed").expect("greeted")), "plain, ed");
    let _ = std::fs::remove_dir_all(&dir);
}

const ASKED: &str = r#"
const VERSION = "1.0.0";
let greet = |name| #{ greeting: name };
#{ providers: #{
    up: #{ kinds: ["greeter"], available: || (), greet: greet },
    down: #{ kinds: ["greeter"], available: || "the device is unplugged", greet: greet },
    thrown: #{ kinds: ["greeter"], available: || { throw "no power"; }, greet: greet },
    odd: #{ kinds: ["greeter"], available: || 42, greet: greet },
    plain: #{ kinds: ["greeter"], greet: greet },
} }
"#;

#[test]
fn a_provider_is_asked_whether_it_can_run() {
    let dir = scratch("available");
    put(&dir, "rhai_asked", "", ASKED);
    let mut registry = serving(&config(&dir, None));
    let changed = registry.refresh();
    assert!(changed.refused.is_empty(), "{changed:?}");
    let asked = |key: &str| {
        registry
            .provider(key)
            .unwrap_or_else(|| panic!("{key} registered"))
            .available()
            .map_err(str::to_string)
    };
    assert_eq!(asked("rhai_asked_up"), Ok(()));
    assert_eq!(
        asked("rhai_asked_down"),
        Err("the device is unplugged".to_string())
    );
    assert_eq!(asked("rhai_asked_thrown"), Err("no power".to_string()));
    let odd = asked("rhai_asked_odd").expect_err("unavailable");
    assert!(odd.contains("`available` answers"), "{odd}");
    assert_eq!(asked("rhai_asked_plain"), Ok(()));
    let available: Vec<&str> = registry.available("greeter").map(|p| p.id()).collect();
    assert!(available.contains(&"rhai_asked_up"));
    assert!(!available.contains(&"rhai_asked_down"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_key_of_the_wrong_type_refuses_the_library() {
    let dir = scratch("wrong-keys");
    let library = |provider: &str| {
        format!(
            "const VERSION = \"1.0.0\";\n#{{ providers: #{{ p: #{{ kinds: [\"greeter\"], greet: |n| #{{}}, {provider} }} }} }}"
        )
    };
    put(
        &dir,
        "rhai_wrongonly",
        "",
        &library("instances_only: \"yes\", config: #{}"),
    );
    put(&dir, "rhai_noconfig", "", &library("instances_only: true"));
    put(
        &dir,
        "rhai_badcreate",
        "",
        &library("config: #{}, create: 1"),
    );
    put(&dir, "rhai_badconfig", "", &library("config: 7"));
    put(&dir, "rhai_badavailable", "", &library("available: \"no\""));
    put(&dir, "rhai_createonly", "", &library("create: |c| c"));
    let mut registry = serving(&config(&dir, None));
    let changed = registry.refresh();
    assert!(changed.loaded.is_empty(), "{changed:?}");
    let reason = |id: &str| -> String {
        changed
            .refused
            .iter()
            .find(|r| r.id.as_deref() == Some(id))
            .map(|r| r.reason.clone())
            .unwrap_or_else(|| panic!("{id} refused: {changed:?}"))
    };
    for (id, words) in [
        (
            "rhai_wrongonly",
            "the provider `p` has `instances_only` a string, not a boolean",
        ),
        ("rhai_noconfig", "instances only, with no configuration"),
        (
            "rhai_badcreate",
            "the provider `p` has `create` a number, not a function",
        ),
        (
            "rhai_badconfig",
            "the provider `p` has `config` a number, not a map (a JSON Schema)",
        ),
        (
            "rhai_badavailable",
            "the provider `p` has `available` a string, not a function",
        ),
        (
            "rhai_createonly",
            "the provider `p` has `create` and no `config` to build from",
        ),
    ] {
        assert!(reason(id).contains(words), "{id}: {}", reason(id));
    }
    let _ = std::fs::remove_dir_all(&dir);
}
