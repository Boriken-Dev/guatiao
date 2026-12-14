// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The source from a Rust host: the Lua greeters called through the
//! kinds' traits, a library edited and served afresh, one deleted and
//! retired, and runaway code stopped at its limits while the host carries
//! on.
//!
//! The source is served two ways: in this process, as a `BridgeSource` a
//! registry holds, and as this crate's own file through
//! `add_source_file`, which `cargo test` builds beside the tests.

#![cfg(feature = "source")]

extern crate alloc;

use alloc::sync::Arc;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use greeter_kind::{Conversation, Counter, Greeter, Listener};
use guatiao::library::{Candidate, Host, LocalLibrary, ProviderError, Registry, Source};
use guatiao::value::convert::TryAsRef;
use guatiao::{List, Map, Status};
use guatiao_bridge::BridgeSource;
use guatiao_libffi::Libffi;
use guatiao_source_lua::LuaEngine;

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

#[path = "../../../testing/artifacts.rs"]
mod artifacts;

/// This crate's own file, beside the test binary's directory.
fn source_file() -> Option<PathBuf> {
    artifacts::library("guatiao_source_lua")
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
struct Held(Arc<BridgeSource<LuaEngine>>);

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
    serving_in(Registry::new("lua-test-host", "1.0"), config)
}

/// [`serving`] in a registry the test set up.
fn serving_in(mut registry: Registry, config: &Map) -> Registry {
    let source = Arc::new(
        BridgeSource::<LuaEngine>::pinned(
            registry.host(),
            guatiao_bridge::BridgeSettings::from_map(config).expect("settings the source declares"),
            "lua-test",
        )
        .expect("Lua starts")
        .with_mechanism(Arc::new(Libffi)),
    );
    registry.add_source("lua", Held(source)).expect("added");
    registry
}

/// A registry checking every file it opens or a source reads: the check
/// records `role:file` for each, replaces a file named `swap` from inside
/// itself with text that is not a library, and refuses one named
/// `refuse`.
fn checking(
    dir: &Path,
    swap: &'static str,
    refuse: Option<&'static str>,
) -> (Registry, Arc<std::sync::Mutex<Vec<String>>>) {
    use guatiao::library::{Checked, Placement, Verify};
    let seen: Arc<std::sync::Mutex<Vec<String>>> = Arc::default();
    let shown = Arc::clone(&seen);
    let check = move |c: &Checked<'_>| {
        let name = c.path.file_name().unwrap().to_string_lossy().into_owned();
        shown
            .lock()
            .unwrap()
            .push(format!("{:?}:{name}", c.role).to_lowercase());
        if name == swap {
            std::fs::write(c.path, b"not a library").unwrap();
        }
        match refuse {
            Some(refused) if refused == name => Err(format!("{name} is not pinned")),
            _ => Ok(()),
        }
    };
    let mut registry = Registry::new("lua-test-host", "1.0");
    registry
        .set_verify(Some(Verify::new(
            Placement::Copy(dir.join("copies")),
            check,
        )))
        .expect("a copy is offered everywhere");
    (registry, seen)
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("guatiao-lua-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// A library of one module: `code` is its file, `id` its name.
fn put(dir: &Path, id: &str, manifest_extra: &str, code: &str) {
    std::fs::write(
        dir.join(format!("{id}.guatiao")),
        format!("type = \"lua\"\nmodule = \"{id}\"\nkinds = [\"greeter\", \"counter\"]\n{manifest_extra}"),
    )
    .expect("written");
    std::fs::write(dir.join(format!("{id}.lua")), code).expect("written");
}

/// The example greeter under another module name, in a directory of its
/// own.
fn copy_greeter(dir: &Path, id: &str) -> PathBuf {
    let code =
        std::fs::read_to_string(repo().join("examples/lua_provider/lua_greeter/lua_greeter.lua"))
            .expect("the example");
    put(dir, id, "", &code);
    dir.join(format!("{id}.lua"))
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
    let hello = greeter(registry, "lua_greeter_hello");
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
        failed.message().contains("a provider bug, on request"),
        "{}",
        failed.message()
    );

    // Not written in Lua: the kind's default runs, through `greet`.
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
        Some("Lua")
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
        .expect("a conversation Lua holds");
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
        .offer::<dyn Counter>("lua_greeter_hello")
        .expect("served")
        .expect("as the trait")
        .shared()
        .expect("an instance");
    let first = counter.count();
    assert_eq!(counter.count(), first + 1);

    let polite = greeter(registry, "lua_greeter_polite");
    assert_eq!(
        greeting(&polite.greet("fa").expect("greeted")),
        "good day, fa"
    );
    assert_eq!(
        polite.greet("").unwrap_err().message(),
        "nobody to greet, politely"
    );

    // From another thread: queued to the Lua state's.
    let from_another = {
        let hello = Arc::clone(&hello);
        std::thread::spawn(move || hello.greet("go").map(|m| greeting(&m).to_string()))
            .join()
            .expect("joined")
    };
    assert_eq!(from_another.expect("greeted"), "hello, go");
}

#[test]
fn a_rust_host_calls_the_lua_greeters() {
    let mut registry = serving(&config(&repo().join("examples/lua_provider"), None));
    let changed = registry.refresh();
    assert!(changed.refused.is_empty(), "{changed:?}");
    assert_eq!(changed.loaded.len(), 1, "{changed:?}");
    assert_eq!(
        registry.loaded()[0].version,
        "1.0.0",
        "read from `_VERSION`"
    );
    calls_every_slot(&registry);
    assert!(
        registry.refresh().is_empty(),
        "nothing changed, nothing done"
    );
}

#[test]
fn the_source_file_serves_them_too() {
    let Some(file) = source_file() else {
        println!("skipped: this crate's file is not built beside the tests");
        return;
    };
    let mut registry = Registry::new("lua-file-host", "1.0");
    let name = registry
        .add_source_file(&file, &config(&repo().join("examples/lua_provider"), None))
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
            && matches!(why, guatiao::library::Skipped::Source { serves } if serves == "lua")),
        "{report:?}"
    );
}

#[test]
fn an_edit_serves_new_code_and_a_deleted_library_retires() {
    let dir = scratch("edit");
    let file = copy_greeter(&dir, "lua_edited");
    let mut registry = serving(&config(&dir, None));
    assert_eq!(registry.refresh().loaded.len(), 1);
    let old = greeter(&registry, "lua_edited_hello");
    assert_eq!(greeting(&old.greet("ana").expect("greeted")), "hello, ana");

    std::thread::sleep(core::time::Duration::from_millis(50));
    let code = std::fs::read_to_string(&file).expect("read");
    std::fs::write(
        &file,
        code.replace("local GREETING = \"hello\"", "local GREETING = \"howdy\"")
            .replace("_VERSION = \"1.0.0\"", "_VERSION = \"1.0.1\""),
    )
    .expect("edited");
    let second = registry.refresh();
    assert_eq!(second.loaded.len(), 1, "{second:?}");
    assert_eq!(second.retired.len(), 1, "{second:?}");
    let new = greeter(&registry, "lua_edited_hello");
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
    std::fs::remove_file(dir.join("lua_edited.guatiao")).expect("removed");
    let third = registry.refresh();
    assert_eq!(third.retired.len(), 1, "{third:?}");
    assert_eq!(registry.collect().len(), 1, "closed");
    assert!(registry.offer::<dyn Greeter>("lua_edited_hello").is_none());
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
local Spin = { kinds = { "greeter" } }
function Spin:greet(name)
  if name == "loop" then while true do end end
  if name == "stubborn" then while true do pcall(function() while true do end end) end end
  if name == "deep" then local function down(n) return 1 + down(n + 1) end return down(1) end
  if name == "grow" then local s = string.rep("x", 67108864) return { greeting = s } end
  return { greeting = "calm, " .. name }
end
return { _VERSION = "1.0.0", providers = { spin = Spin } }
"#;

#[test]
fn runaway_code_is_stopped_at_its_limits_and_the_host_carries_on() {
    let dir = scratch("limits");
    put(&dir, "lua_spin", "", SPIN);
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
    let spin = greeter(&registry, "lua_spin_spin");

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
        "a pcall around the stopped code does not keep it running"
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
    put(&dir, "lua_slow", "", SPIN);
    let mut registry = serving(&config(&dir, Some(limits(&[("time_ms", 50)]))));
    assert!(registry.refresh().refused.is_empty());
    let started = std::time::Instant::now();
    let stopped = greeter(&registry, "lua_slow_spin")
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
        "lua_loops",
        "version = \"1.0.0\"\n",
        "while true do end",
    );
    put(&dir, "lua_broken", "version = \"1.0.0\"\n", "return {");
    put(&dir, "lua_unversioned", "", "return { providers = {} }");
    put(
        &dir,
        "lua_mismatch",
        "version = \"2.0.0\"\n",
        "return { _VERSION = \"1.0.0\", providers = {} }",
    );
    put(
        &dir,
        "lua_lacking",
        "version = \"1.0.0\"\n",
        "return { providers = { p = { kinds = { 'greeter' } } } }",
    );
    put(
        &dir,
        "lua_nokinds",
        "version = \"1.0.0\"\n",
        "return { providers = { p = {} } }",
    );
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
        reason("lua_loops").contains("operations limit"),
        "{}",
        reason("lua_loops")
    );
    assert!(
        reason("lua_broken").contains("lua_broken"),
        "{}",
        reason("lua_broken")
    );
    assert!(
        reason("lua_unversioned").contains("_VERSION"),
        "{}",
        reason("lua_unversioned")
    );
    assert!(
        reason("lua_mismatch").contains("2.0.0"),
        "{}",
        reason("lua_mismatch")
    );
    assert!(
        reason("lua_lacking").contains("`greet`"),
        "{}",
        reason("lua_lacking")
    );
    assert!(
        reason("lua_nokinds").contains("names no `kinds`"),
        "{}",
        reason("lua_nokinds")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_c_host_calls_the_lua_greeter() {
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
        "lua_c_host.exe"
    } else {
        "lua_c_host"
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
        .arg(repo().join("examples/lua_provider"))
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
        stdout.contains("lua_greeter_hello greets: hello, ana"),
        "{stdout}"
    );
}

// --- instances from a configuration, and availability ------------------------

const CONFIGURED: &str = r#"
local Word = {
  name = "Greets with a word",
  kinds = { "greeter" },
  word = "hello",
  config = {
    type = "object",
    properties = { word = { type = "string" } },
    required = { "word" },
    additionalProperties = false,
  },
}
Word.__index = Word
-- Every instance built, weakly: one the engine let go is collected.
local alive = setmetatable({}, { __mode = "k" })
function Word:new(config)
  if config.word == "nobody" then return nil, "`nobody` greets nobody" end
  if config.word == "loop" then while true do end end
  local instance = setmetatable({ word = config.word }, Word)
  alive[instance] = true
  return instance
end
function Word:greet(name)
  if name == "alive" then
    local n = 0
    for _ in pairs(alive) do n = n + 1 end
    return { greeting = tostring(n) }
  end
  return { greeting = self.word .. ", " .. name }
end

local Only = {
  kinds = { "greeter" },
  instances_only = true,
  config = { type = "object", properties = { word = { type = "string" } } },
}
Only.__index = Only
function Only:new(config) return setmetatable({ word = config.word or "only" }, Only) end
function Only:greet(name) return { greeting = self.word .. ", " .. name } end

local Down = { kinds = { "greeter" }, plugged = false }
function Down:available()
  if not self.plugged then return "the greeter is unplugged" end
end
function Down:greet(name) self.plugged = (name == "plug") return { greeting = "down, " .. name } end

local Broken = { kinds = { "greeter" } }
function Broken:available() error("the probe broke") end
function Broken:greet(name) return { greeting = name } end

local Yes = { kinds = { "greeter" } }
function Yes:available() return true end
function Yes:greet(name) return { greeting = name } end

return {
  _VERSION = "1.0.0",
  providers = { word = Word, only = Only, down = Down, broken = Broken, yes = Yes },
}
"#;

fn word(word: &str) -> guatiao::Value {
    let mut config = Map::new();
    config.set("word", word);
    guatiao::Value::from(config)
}

#[test]
fn a_configured_provider_builds_instances_each_with_its_own_settings() {
    let dir = scratch("instances");
    put(&dir, "lua_conf", "", CONFIGURED);
    let mut registry = serving(&config(&dir, Some(limits(&[("operations", 200_000)]))));
    let changed = registry.refresh();
    assert!(changed.refused.is_empty(), "{changed:?}");

    let offer = registry
        .offer::<dyn Greeter>("lua_conf_word")
        .expect("served")
        .expect("as the trait");
    assert!(offer.builds_instances());
    assert!(offer.config_schema().is_some());
    // Callable as itself too, with the table's own settings.
    assert_eq!(
        greeting(
            &offer
                .default_instance()
                .expect("itself")
                .greet("ana")
                .expect("greeted")
        ),
        "hello, ana"
    );

    let howdy = offer.instantiate(&word("howdy")).expect("built");
    let hey = offer.instantiate(&word("hey")).expect("built");
    assert_eq!(greeting(&howdy.greet("bo").expect("greeted")), "howdy, bo");
    assert_eq!(greeting(&hey.greet("cy").expect("greeted")), "hey, cy");

    // The schema refuses before `new` runs; `new`'s refusal crosses in
    // its words; a runaway `new` stops at its limit.
    let mut misspelled = Map::new();
    misspelled.set("wrod", "x");
    assert!(matches!(
        offer.instantiate(&guatiao::Value::from(misspelled)),
        Err(guatiao::library::kind::InstantiateError::Invalid(_))
    ));
    match offer.instantiate(&word("nobody")) {
        Err(guatiao::library::kind::InstantiateError::Refused(e)) => {
            assert_eq!(e.status, Status::GUATIAO_ERR_BAD_VALUE);
            assert_eq!(e.message(), "`nobody` greets nobody");
        }
        other => panic!("refused: {other:?}"),
    }
    match offer.instantiate(&word("loop")) {
        Err(guatiao::library::kind::InstantiateError::Refused(e)) => {
            assert_eq!(e.message(), "stopped at its operations limit (200000)");
        }
        other => panic!("stopped: {other:?}"),
    }
    let alive = |offer: &guatiao::library::kind::Offer<dyn Greeter>| -> String {
        greeting(
            &offer
                .default_instance()
                .expect("itself")
                .greet("alive")
                .expect("counted"),
        )
        .to_string()
    };
    assert_eq!(alive(&offer), "2");
    drop(howdy);
    assert_eq!(alive(&offer), "1", "the dropped instance was destroyed");
    assert_eq!(greeting(&hey.greet("di").expect("greeted")), "hey, di");
    drop(hey);
    assert_eq!(alive(&offer), "0");

    let only = registry
        .offer::<dyn Greeter>("lua_conf_only")
        .expect("served")
        .expect("as the trait");
    assert!(only.default_instance().is_none(), "instances only");
    let built = only.instantiate(&word("solo")).expect("built");
    assert_eq!(greeting(&built.greet("ed").expect("greeted")), "solo, ed");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_provider_says_whether_it_can_run_each_time_it_is_asked() {
    let dir = scratch("available");
    put(&dir, "lua_avail", "", CONFIGURED);
    let mut registry = serving(&config(&dir, None));
    assert!(registry.refresh().refused.is_empty());

    let down = registry.provider("lua_avail_down").expect("registered");
    assert_eq!(down.available(), Err("the greeter is unplugged"));
    greeter(&registry, "lua_avail_down")
        .greet("plug")
        .expect("greeted");
    let down = registry.provider("lua_avail_down").expect("registered");
    assert_eq!(down.available(), Ok(()), "asked again, never cached");

    let broken = registry.provider("lua_avail_broken").expect("registered");
    let why = broken.available().unwrap_err();
    assert!(why.contains("the probe broke"), "{why}");
    // Only nil is available: any other answer is a reason saying so.
    let yes = registry.provider("lua_avail_yes").expect("registered");
    let why = yes.available().unwrap_err();
    assert!(why.contains("answered a boolean"), "{why}");
    // Without `available`, a provider is available.
    let plain = registry.provider("lua_avail_word").expect("registered");
    assert_eq!(plain.available(), Ok(()));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_malformed_configuration_declaration_is_refused_in_words() {
    let dir = scratch("conf_refused");
    let library = |providers: &str| {
        format!(
            "local P = {{ kinds = {{ 'greeter' }} }}\nfunction P:greet(n) return {{ greeting = n }} end\n{providers}\nreturn {{ providers = {{ p = P }} }}"
        )
    };
    put(
        &dir,
        "lua_nonew",
        "version = \"1.0.0\"\n",
        &library("P.config = { type = 'object' }"),
    );
    put(
        &dir,
        "lua_noconf",
        "version = \"1.0.0\"\n",
        &library("function P:new(c) return {} end"),
    );
    put(
        &dir,
        "lua_onlyalone",
        "version = \"1.0.0\"\n",
        &library("P.instances_only = true"),
    );
    put(
        &dir,
        "lua_badconf",
        "version = \"1.0.0\"\n",
        &library("P.config = 'object'\nfunction P:new(c) return {} end"),
    );
    put(
        &dir,
        "lua_badavail",
        "version = \"1.0.0\"\n",
        &library("P.available = 'yes'"),
    );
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
    assert!(
        reason("lua_nonew").contains("no `new`"),
        "{}",
        reason("lua_nonew")
    );
    assert!(
        reason("lua_noconf").contains("no `config`"),
        "{}",
        reason("lua_noconf")
    );
    assert!(
        reason("lua_onlyalone").contains("`instances_only`"),
        "{}",
        reason("lua_onlyalone")
    );
    assert!(
        reason("lua_badconf").contains("not a JSON Schema"),
        "{}",
        reason("lua_badconf")
    );
    assert!(
        reason("lua_badavail").contains("not a function"),
        "{}",
        reason("lua_badavail")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A library whose module requires `words` for its word.
fn put_requiring(dir: &Path, id: &str) {
    std::fs::write(dir.join("words.lua"), "return { word = \"checked\" }\n").expect("written");
    put(
        dir,
        id,
        "version = \"1.0.0\"\n",
        "local words = require(\"words\")\nlocal Says = { kinds = { \"greeter\" } }\nfunction Says:greet(name) return { greeting = words.word .. \", \" .. name } end\nreturn { _VERSION = \"1.0.0\", providers = { says = Says } }\n",
    );
}

/// Under verified loading every module is read through the host: the check
/// is shown the manifest, the library's module and the module it requires
/// as files, and the required module it was shown runs, though it replaced
/// the file on disk with text that does not parse.
#[test]
fn a_library_runs_the_modules_its_check_was_shown() {
    let dir = scratch("verified-swap");
    put_requiring(&dir, "lua_checked");
    let (registry, seen) = checking(&dir, "words.lua", None);
    let mut registry = serving_in(registry, &config(&dir, None));
    let changed = registry.refresh();
    assert!(changed.refused.is_empty(), "{changed:?}");
    assert_eq!(
        greeting(
            &greeter(&registry, "lua_checked_says")
                .greet("ana")
                .expect("greeted")
        ),
        "checked, ana"
    );
    assert_eq!(
        std::fs::read(dir.join("words.lua")).unwrap(),
        b"not a library",
        "the module was replaced inside the check"
    );
    let seen = seen.lock().unwrap();
    for file in [
        "file:lua_checked.guatiao",
        "file:lua_checked.lua",
        "file:words.lua",
        "file:greeter_kind.kinds.json",
    ] {
        assert!(seen.iter().any(|s| s == file), "{file}: {seen:?}");
    }
    drop(seen);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A library whose module loads `helper.lua` with `how` (`dofile`,
/// `loadfile` or `require`) for its word.
fn put_loading(dir: &Path, id: &str, how: &str) {
    std::fs::write(dir.join("helper.lua"), "return { word = \"loaded\" }\n").expect("written");
    let load = match how {
        "dofile" => "dofile(\"helper.lua\")",
        "loadfile" => "assert(loadfile(\"helper.lua\"))()",
        _ => "require(\"helper\")",
    };
    put(
        dir,
        id,
        "version = \"1.0.0\"\n",
        &format!(
            "local words = {load}\nlocal Says = {{ kinds = {{ \"greeter\" }} }}\nfunction Says:greet(name) return {{ greeting = words.word .. \", \" .. name }} end\nreturn {{ _VERSION = \"1.0.0\", providers = {{ says = Says }} }}\n"
        ),
    );
}

/// `dofile`, `loadfile` and `require` of a file under the library's
/// directory are read through the host: the check is shown the file, and
/// the bytes it was shown are the ones run.
#[test]
fn code_a_library_loads_by_file_is_shown_to_the_check() {
    for how in ["dofile", "loadfile", "require"] {
        let dir = scratch(&format!("loads-{how}"));
        put_loading(&dir, "lua_loading", how);
        let (registry, seen) = checking(&dir, "helper.lua", None);
        let mut registry = serving_in(registry, &config(&dir, None));
        let changed = registry.refresh();
        assert!(changed.refused.is_empty(), "{how}: {changed:?}");
        assert_eq!(
            greeting(
                &greeter(&registry, "lua_loading_says")
                    .greet("ana")
                    .expect("greeted")
            ),
            "loaded, ana",
            "{how}"
        );
        let seen = seen.lock().unwrap();
        assert!(
            seen.iter().any(|s| s == "file:helper.lua"),
            "{how}: {seen:?}"
        );
        drop(seen);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// A file the check refuses is not run, whichever way it is loaded.
#[test]
fn code_a_library_loads_by_file_can_be_refused() {
    for how in ["dofile", "loadfile", "require"] {
        let dir = scratch(&format!("refuses-{how}"));
        put_loading(&dir, "lua_loading", how);
        let (registry, _) = checking(&dir, "", Some("helper.lua"));
        let mut registry = serving_in(registry, &config(&dir, None));
        let changed = registry.refresh();
        assert!(changed.loaded.is_empty(), "{how}: {changed:?}");
        assert!(
            changed
                .refused
                .iter()
                .any(|r| r.reason.contains("helper.lua is not pinned")),
            "{how}: {changed:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// With no check the same loads work.
#[test]
fn code_loaded_by_file_works_without_a_check() {
    for how in ["dofile", "loadfile", "require"] {
        let dir = scratch(&format!("plain-{how}"));
        put_loading(&dir, "lua_loading", how);
        let mut registry = serving(&config(&dir, None));
        let changed = registry.refresh();
        assert!(changed.refused.is_empty(), "{how}: {changed:?}");
        assert_eq!(
            greeting(
                &greeter(&registry, "lua_loading_says")
                    .greet("ana")
                    .expect("greeted")
            ),
            "loaded, ana",
            "{how}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// A module, a module it requires or a manifest the check refuses leaves
/// the library unloaded, the refresh reporting the check's words.
#[test]
fn a_module_the_check_refuses_never_runs() {
    for refused in ["lua_refused.lua", "words.lua", "lua_refused.guatiao"] {
        let dir = scratch(&format!("verified-{refused}"));
        put_requiring(&dir, "lua_refused");
        let (registry, _) = checking(&dir, "", Some(refused));
        let mut registry = serving_in(registry, &config(&dir, None));
        let changed = registry.refresh();
        assert!(changed.loaded.is_empty(), "{refused}: {changed:?}");
        let words = format!("{refused} is not pinned");
        assert!(
            changed
                .refused
                .iter()
                .any(|r| r.reason.contains(&words) && r.reason.contains("the host's check")),
            "{refused}: {changed:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
