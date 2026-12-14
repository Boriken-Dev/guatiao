// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A toy engine served through every piece of the bridge: its libraries
//! are `.toy` files of `key = value` lines described by manifests; it is
//! not `Send`, so it lives on the engine thread; it has no FFI, so its
//! providers are served through tables libffi builds from `greeter_kind`'s
//! descriptions. A Rust host calls it through the kinds' traits.

extern crate alloc;

use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::sync::Arc;
use core::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::thread::{self, ThreadId};

use greeter_kind::{Conversation, Counter, Greeter, Listener};
use guatiao::library::kind::{
    Answer, Arg, Caller, DescribedRemote, InstantiateError, KindDescription, RawObject,
};
use guatiao::library::{Candidate, Host, LocalLibrary, Note, ProviderError, Registry, Source};
use guatiao::value::convert::TryAsRef;
use guatiao::{List, Map, Status, Value};
use guatiao_bridge::{
    BridgeError, BridgeSettings, BridgeSource, Call, CallArg, Config, Engine, Kinds, Limits,
    Manifest, ManifestFormat, Opened, Provided, Reply, Target, ThreadModel,
};
use guatiao_libffi::Libffi;

/// One open library: its words, and the conversations it holds.
struct Lib {
    id: String,
    word: String,
    spin: bool,
    counted: Cell<i64>,
    conversations: RefCell<BTreeMap<u64, (RawObject, Vec<String>)>>,
    /// Each instance's word, by the id the engine gave it.
    instances: RefCell<BTreeMap<u64, String>>,
    unplugged: bool,
    panicky: bool,
}

/// What the toy engine reads beside the settings every bridge shares.
#[derive(Clone, guatiao::Schema, guatiao::FromValue)]
struct ToySettings {
    /// Words the engine tells its host as a note.
    note: Option<String>,
}

/// The engine: not `Send` (its state is in `Rc`s and `RefCell`s).
struct Toy {
    thread: ThreadId,
    limits: Limits,
    listener: Caller,
    libraries: RefCell<BTreeMap<u64, Rc<Lib>>>,
    next: Cell<u64>,
    closed: Cell<usize>,
    created: Cell<usize>,
    destroyed: RefCell<Vec<u64>>,
    /// What the configuration's `note` asks it to tell its host.
    note: Option<String>,
}

/// Reads `key = value` lines.
fn lines(text: &str) -> Result<BTreeMap<String, String>, String> {
    let mut out = BTreeMap::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let (k, v) = line
            .split_once('=')
            .ok_or_else(|| format!("line {} is not `key = value`", n + 1))?;
        out.insert(k.trim().to_string(), v.trim().to_string());
    }
    Ok(out)
}

fn code_of(manifest: &Manifest) -> Result<BTreeMap<String, String>, BridgeError> {
    let file = Path::new(&manifest.paths()[0]).join(format!("{}.toy", manifest.id()));
    let bytes = manifest.read_file(&file)?;
    let text = core::str::from_utf8(&bytes)
        .map_err(|e| BridgeError::engine(format!("{}: {e}", file.display())))?;
    lines(text).map_err(|why| BridgeError::engine(format!("{}: {why}", manifest.id())))
}

fn refused(why: &str) -> ProviderError {
    ProviderError::new(Status::GUATIAO_ERR_BAD_VALUE, why)
}

impl Toy {
    fn library(&self, handle: u64) -> Result<Rc<Lib>, ProviderError> {
        self.libraries
            .borrow()
            .get(&handle)
            .cloned()
            .ok_or_else(|| refused("closed"))
    }
}

impl Engine for Toy {
    type Library = u64;
    type Settings = ToySettings;
    const THREADS: ThreadModel = ThreadModel::Pinned;
    const MANIFESTS: ManifestFormat = ManifestFormat {
        serves: "toy",
        id_key: "module",
        code_extensions: &["toy"],
        skip_dirs: &[],
    };

    fn start(config: &Config<ToySettings>) -> Result<Toy, BridgeError> {
        let mut kinds = Kinds::new();
        for path in config.kinds() {
            kinds.load(path, config.host())?;
        }
        let listener = kinds
            .get("listener")
            .cloned()
            .ok_or_else(|| BridgeError::UnknownKind("listener".into()))?;
        Ok(Toy {
            thread: thread::current().id(),
            limits: *config.limits(),
            listener: Caller::new(listener, &Libffi)
                .map_err(|e| BridgeError::Table(e.to_string()))?,
            libraries: RefCell::new(BTreeMap::new()),
            next: Cell::new(0),
            closed: Cell::new(0),
            created: Cell::new(0),
            destroyed: RefCell::new(Vec::new()),
            note: config.engine().note.clone(),
        })
    }

    /// `version = ..` read as a line, without running anything.
    fn version_of(&self, manifest: &Manifest) -> Result<String, BridgeError> {
        code_of(manifest)?
            .remove("version")
            .ok_or_else(|| BridgeError::engine("the code states no version"))
    }

    fn open(&self, manifest: &Manifest, _version: &str) -> Result<Opened<u64>, BridgeError> {
        let code = code_of(manifest)?;
        if code.contains_key("broken") {
            return Err(BridgeError::engine(format!(
                "{} does not run: it says it is broken",
                manifest.id()
            )));
        }
        let handle = self.next.get() + 1;
        self.next.set(handle);
        self.libraries.borrow_mut().insert(
            handle,
            Rc::new(Lib {
                id: manifest.id().to_string(),
                word: code.get("word").cloned().unwrap_or_else(|| "hello".into()),
                spin: code.contains_key("spin"),
                counted: Cell::new(0),
                conversations: RefCell::new(BTreeMap::new()),
                instances: RefCell::new(BTreeMap::new()),
                unplugged: code.contains_key("unplugged"),
                panicky: code.contains_key("panicky"),
            }),
        );
        let id = manifest.id();
        let mut providers = vec![
            Provided::new(&format!("{id}_greeter"))
                .name("A toy greeter")
                .serves("greeter", ["greet", "check", "start"])
                .serves("counter", ["count"]),
        ];
        if code.contains_key("configured") {
            let configured = Provided::new(&format!("{id}_configured"))
                .serves("greeter", ["greet"])
                .config(word_schema())
                .may_be_unavailable();
            providers.push(if code.contains_key("callable") {
                configured
            } else {
                configured.instances_only()
            });
        }
        Ok(Opened::Described {
            library: handle,
            providers,
        })
    }

    fn call(&self, handle: &u64, call: &mut Call) -> Result<Reply, ProviderError> {
        if thread::current().id() != self.thread {
            return Err(ProviderError::new(
                Status::GUATIAO_ERR_INTERNAL,
                "called off the engine's thread",
            ));
        }
        let lib = self.library(*handle)?;
        let text = |i: usize| match call.args.get(i) {
            Some(CallArg::Value(v)) => TryAsRef::<str>::try_as_ref(v).map(str::to_string),
            _ => None,
        };
        match (call.target().clone(), call.method()) {
            (Target::Provider(_), "greet") => {
                if lib.spin {
                    let mut budget = self.limits.budget();
                    loop {
                        budget.spend(1)?;
                    }
                }
                let name = text(0).unwrap_or_default();
                if name.is_empty() {
                    return Err(refused("nobody to greet"));
                }
                let mut answer = Map::new();
                answer.set("greeting", format!("{}, {name}", lib.word).as_str());
                Ok(Reply::Value(Value::from(answer)))
            }
            (Target::Instance(instance), "greet") => {
                let word = lib
                    .instances
                    .borrow()
                    .get(&instance)
                    .cloned()
                    .ok_or_else(|| refused("no such instance"))?;
                let mut answer = Map::new();
                answer.set(
                    "greeting",
                    format!("{word}, {}", text(0).unwrap_or_default()).as_str(),
                );
                Ok(Reply::Value(Value::from(answer)))
            }
            (Target::Provider(_), "check") => {
                let Some(CallArg::Lent(config)) = call.args.get_mut(0) else {
                    return Err(refused("no configuration lent"));
                };
                let map: &mut Map = guatiao::value::convert::TryAsMut::try_as_mut(config)
                    .ok_or_else(|| refused("not a map"))?;
                if map.get("name").is_none() {
                    map.set("name", "ana");
                }
                Ok(Reply::Value(Value::from(true)))
            }
            (Target::Provider(_), "count") => {
                lib.counted.set(lib.counted.get() + 1);
                Ok(Reply::Value(Value::from(lib.counted.get())))
            }
            (Target::Provider(_), "start") => {
                let Some(CallArg::Object(listener)) = call.args.pop() else {
                    return Err(refused("no listener"));
                };
                let id = self.next.get() + 1;
                self.next.set(id);
                lib.conversations
                    .borrow_mut()
                    .insert(id, (listener, Vec::new()));
                Ok(Reply::Object {
                    kind: "conversation".to_string(),
                    id,
                })
            }
            (Target::Object(id), "say") => {
                let what = text(0).unwrap_or_default();
                let mut talks = lib.conversations.borrow_mut();
                let (listener, said) = talks.get_mut(&id).ok_or_else(|| refused("no such talk"))?;
                listener.call(&self.listener, 0, vec![Arg::Str(&what)])?;
                said.push(what);
                Ok(Reply::Nothing)
            }
            (Target::Object(id), "turns") => {
                let talks = lib.conversations.borrow();
                let (_, said) = talks.get(&id).ok_or_else(|| refused("no such talk"))?;
                Ok(Reply::Value(Value::from(said.len() as i64)))
            }
            (Target::Object(id), "read") => {
                let talks = lib.conversations.borrow();
                let (_, said) = talks.get(&id).ok_or_else(|| refused("no such talk"))?;
                let text = said.join(" ");
                let Some(CallArg::Buffer(dst)) = call.args.get_mut(0) else {
                    return Err(refused("no buffer"));
                };
                let n = text.len().min(dst.len());
                dst[..n].copy_from_slice(&text.as_bytes()[..n]);
                Ok(Reply::Value(Value::from(n as i64)))
            }
            (target, method) => Err(ProviderError::new(
                Status::GUATIAO_ERR_UNSUPPORTED,
                &format!("{} has no `{method}` for {target:?}", lib.id),
            )),
        }
    }

    fn release(&self, handle: &u64, object: u64) {
        if let Ok(lib) = self.library(*handle) {
            // The listener goes with it, destroyed on this thread.
            lib.conversations.borrow_mut().remove(&object);
        }
    }

    fn create(&self, handle: &u64, provider: &str, config: &Value) -> Result<u64, ProviderError> {
        let lib = self.library(*handle)?;
        if !provider.ends_with("_configured") {
            return Err(refused("not this one"));
        }
        let word = TryAsRef::<Map>::try_as_ref(config)
            .and_then(|m| m.get("word"))
            .and_then(TryAsRef::<str>::try_as_ref)
            .ok_or_else(|| refused("no word"))?;
        if word == "nobody" {
            return Err(refused("`nobody` greets nobody"));
        }
        self.created.set(self.created.get() + 1);
        let id = self.next.get() + 1;
        self.next.set(id);
        lib.instances.borrow_mut().insert(id, word.to_string());
        Ok(id)
    }

    fn destroy(&self, handle: &u64, instance: u64) {
        if let Ok(lib) = self.library(*handle) {
            lib.instances.borrow_mut().remove(&instance);
        }
        self.destroyed.borrow_mut().push(instance);
    }

    fn available(&self, handle: &u64, _provider: &str) -> Result<(), String> {
        match self.library(*handle) {
            Ok(lib) if lib.panicky => panic!("asked to"),
            Ok(lib) if lib.unplugged => Err("the toy is unplugged".to_string()),
            Ok(_) => Ok(()),
            Err(e) => Err(e.message().to_string()),
        }
    }

    /// The configuration's `note`, saying whether it was asked on the
    /// engine's own thread.
    fn notes(&self) -> Vec<Note> {
        let mut detail = Map::new();
        detail.set("on_its_thread", thread::current().id() == self.thread);
        self.note
            .iter()
            .map(|words| Note::new("", words.as_str()).with_detail(detail.clone()))
            .collect()
    }

    fn close(&self, handle: u64) {
        self.libraries.borrow_mut().remove(&handle);
        self.closed.set(self.closed.get() + 1);
    }
}

/// `{"type": "object", "properties": {"word": {"type": "string"}},
/// "required": ["word"], "additionalProperties": false}`
fn word_schema() -> Value {
    let mut word = Map::new();
    word.set("type", "string");
    let mut properties = Map::new();
    properties.set("word", word);
    let mut required = List::new();
    required.push("word");
    let mut schema = Map::new();
    schema.set("type", "object");
    schema.set("properties", properties);
    schema.set("required", required);
    schema.set("additionalProperties", false);
    Value::from(schema)
}

/// The source the registry holds, shared with the test so it can ask the
/// engine what happened.
struct Held(Arc<BridgeSource<Toy>>);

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
    fn notes(&self) -> Result<Vec<Note>, ProviderError> {
        self.0.notes()
    }
}

fn scratch(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("guatiao-bridge-toy-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

fn put(dir: &Path, id: &str, manifest_extra: &str, code: &str) {
    std::fs::write(
        dir.join(format!("{id}.guatiao")),
        format!("type = \"toy\"\nmodule = \"{id}\"\nkinds = [\"greeter\", \"counter\"]\n{manifest_extra}"),
    )
    .expect("written");
    std::fs::write(dir.join(format!("{id}.toy")), code).expect("written");
}

fn config(dir: &Path, limits: Option<u64>) -> Map {
    let mut dirs = List::new();
    dirs.push(dir.display().to_string().as_str());
    let mut kinds = List::new();
    kinds.push(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/greeter_kind/include/greeter_kind.kinds.json")
            .display()
            .to_string()
            .as_str(),
    );
    let mut config = Map::new();
    config.set("dirs", dirs);
    config.set("kinds", kinds);
    if let Some(operations) = limits {
        let mut limits = Map::new();
        limits.set("operations", operations);
        config.set("limits", limits);
    }
    config
}

/// A configuration map read as a host's registry reads it: checked, then
/// decoded.
fn read(map: &Map) -> BridgeSettings<ToySettings> {
    BridgeSettings::from_map(map).expect("settings the schema accepts")
}

fn settings(dir: &Path, limits: Option<u64>) -> BridgeSettings<ToySettings> {
    read(&config(dir, limits))
}

fn serving(dir: &Path, limits: Option<u64>) -> (Registry, Arc<BridgeSource<Toy>>) {
    serving_in(Registry::new("toy-host", "1.0"), dir, limits)
}

/// [`serving`] in a registry the test set up.
fn serving_in(
    mut registry: Registry,
    dir: &Path,
    limits: Option<u64>,
) -> (Registry, Arc<BridgeSource<Toy>>) {
    let source = Arc::new(
        BridgeSource::<Toy>::pinned(registry.host(), settings(dir, limits), "toy-engine")
            .expect("the engine starts")
            .with_mechanism(Arc::new(Libffi)),
    );
    assert_eq!(source.threads(), ThreadModel::Pinned);
    registry
        .add_source("toy", Held(Arc::clone(&source)))
        .expect("added");
    (registry, source)
}

fn greeter(registry: &Registry, key: &str) -> Arc<dyn Greeter> {
    registry
        .offer::<dyn Greeter>(key)
        .expect("served")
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

#[test]
fn what_the_engine_tells_reaches_the_host_once() {
    let dir = scratch("notes");
    put(&dir, "toy_hello", "version = \"1.0.0\"\n", "word = hello\n");
    let mut said = config(&dir, None);
    said.set("note", "the toy is loud");
    let mut registry = Registry::new("toy-host", "1.0");
    let source = BridgeSource::<Toy>::pinned(registry.host(), read(&said), "toy-engine")
        .expect("the engine starts")
        .with_mechanism(Arc::new(Libffi));
    registry.add_source("toy", source).expect("added");
    let first = registry.refresh();
    assert_eq!(first.notes.len(), 1, "{first:?}");
    let (from, note) = &first.notes[0];
    assert_eq!(
        (from.as_str(), note.subject(), note.text()),
        ("toy", "", "the toy is loud")
    );
    assert_eq!(note.detail().get("on_its_thread"), Some(&Value::from(true)));
    assert!(registry.refresh().notes.is_empty(), "told once");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_toy_greeter_is_served_through_tables_built_from_its_description() {
    let dir = scratch("serve");
    put(&dir, "toy_hello", "version = \"1.0.0\"\n", "word = hello\n");
    let (mut registry, _source) = serving(&dir, None);
    let changed = registry.refresh();
    assert!(changed.refused.is_empty(), "{changed:?}");
    assert_eq!(changed.loaded.len(), 1);

    let hello = greeter(&registry, "toy_hello_greeter");
    assert_eq!(
        greeting(&hello.greet("ana").expect("greeted")),
        "hello, ana"
    );
    // From another thread: queued to the engine's, which answers.
    let from_another = {
        let hello = Arc::clone(&hello);
        thread::spawn(move || hello.greet("bo").map(|m| greeting(&m).to_string()))
            .join()
            .expect("joined")
    };
    assert_eq!(from_another.expect("greeted"), "hello, bo");

    let refused = hello.greet("").unwrap_err();
    assert_eq!(refused.status, Status::GUATIAO_ERR_BAD_VALUE);
    assert_eq!(refused.message(), "nobody to greet");

    // `shout` is not implemented: the trait's default runs, through `greet`.
    assert_eq!(hello.shout("cy"), "HELLO, CY");

    // A lent map, completed in place by the engine and written back.
    let mut config = Map::new();
    assert!(hello.check(&mut config).expect("checked"));
    assert_eq!(
        config.get("name").and_then(TryAsRef::<str>::try_as_ref),
        Some("ana")
    );

    let counter = registry
        .offers::<dyn Counter>()
        .next()
        .expect("offered")
        .shared()
        .expect("an instance");
    assert_eq!(counter.count(), 1);
    assert_eq!(counter.count(), 2);

    // The provider carries its kinds' document, as a derived one does.
    let carried = registry
        .provider("toy_hello_greeter")
        .expect("registered")
        .kind_descriptions()
        .expect("a document");
    let names: Vec<&str> = carried.iter().map(KindDescription::name).collect();
    assert_eq!(names, ["greeter", "listener", "conversation", "counter"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_edit_serves_new_code_while_the_old_instance_keeps_working() {
    let dir = scratch("edit");
    // No version in the manifest: the engine reads it from the code.
    put(&dir, "toy_edit", "", "version = 1.0.0\nword = hello\n");
    let (mut registry, source) = serving(&dir, None);
    let first = registry.refresh();
    assert_eq!(first.loaded.len(), 1, "{first:?}");
    let old = greeter(&registry, "toy_edit_greeter");
    assert_eq!(registry.loaded()[0].version, "1.0.0");

    std::thread::sleep(core::time::Duration::from_millis(30));
    std::fs::write(dir.join("toy_edit.toy"), "version = 1.0.1\nword = hey\n").expect("edited");
    let second = registry.refresh();
    assert_eq!(second.loaded.len(), 1, "{second:?}");
    assert_eq!(second.retired.len(), 1, "{second:?}");
    let new = greeter(&registry, "toy_edit_greeter");
    assert_eq!(greeting(&new.greet("ana").expect("greeted")), "hey, ana");
    assert_eq!(
        greeting(&old.greet("ana").expect("still greets")),
        "hello, ana",
        "the old build serves the instance taken from it"
    );
    assert_eq!(source.run(|toy| toy.closed.get()).expect("ran"), 0);
    drop(old);
    registry.collect();
    assert_eq!(
        source.run(|toy| toy.closed.get()).expect("ran"),
        1,
        "the old build closed once nothing held it"
    );

    // Gone from disk: retired, then closed.
    drop(new);
    std::fs::remove_file(dir.join("toy_edit.guatiao")).expect("removed");
    let third = registry.refresh();
    assert_eq!(third.retired.len(), 1, "{third:?}");
    registry.collect();
    assert_eq!(source.run(|toy| toy.closed.get()).expect("ran"), 2);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_described_library_is_refused_by_a_source_with_no_mechanism() {
    let dir = scratch("no-mechanism");
    put(&dir, "toy_hello", "version = \"1.0.0\"\n", "word = hello\n");
    let mut registry = Registry::new("toy-host", "1.0");
    let source = BridgeSource::<Toy>::pinned(registry.host(), settings(&dir, None), "toy-engine")
        .expect("the engine starts");
    registry.add_source("toy", source).expect("added");
    let changed = registry.refresh();
    assert!(changed.loaded.is_empty(), "{changed:?}");
    let reasons: Vec<&str> = changed.refused.iter().map(|r| r.reason.as_str()).collect();
    assert!(
        reasons.iter().any(|r| r.contains("needs a mechanism")),
        "{reasons:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_library_that_does_not_run_is_refused_in_its_words() {
    let dir = scratch("broken");
    put(
        &dir,
        "toy_broken",
        "version = \"1.0.0\"\n",
        "broken = yes\n",
    );
    put(&dir, "toy_unversioned", "", "word = hi\n");
    std::fs::write(dir.join("toy_bad.guatiao"), "module = \n").expect("written");
    let (mut registry, _source) = serving(&dir, None);
    let changed = registry.refresh();
    assert!(changed.loaded.is_empty(), "{changed:?}");
    let reasons: Vec<&str> = changed.refused.iter().map(|r| r.reason.as_str()).collect();
    assert!(
        reasons
            .iter()
            .any(|r| r.contains("toy_broken does not run")),
        "{reasons:?}"
    );
    assert!(
        reasons.iter().any(|r| r.contains("states no version")),
        "{reasons:?}"
    );
    assert!(
        reasons.iter().any(|r| r.contains("toy_bad.guatiao")),
        "{reasons:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_runaway_call_is_stopped_by_its_limit_and_the_host_carries_on() {
    let dir = scratch("limits");
    put(&dir, "toy_spin", "version = \"1.0.0\"\n", "spin = yes\n");
    put(&dir, "toy_calm", "version = \"1.0.0\"\n", "word = hi\n");
    let (mut registry, _source) = serving(&dir, Some(10_000));
    assert_eq!(registry.refresh().loaded.len(), 2);
    let spin = greeter(&registry, "toy_spin_greeter");
    let stopped = spin.greet("ana").unwrap_err();
    assert_eq!(stopped.status, Status::GUATIAO_ERR_INTERNAL);
    assert_eq!(stopped.message(), "stopped at its operations limit (10000)");
    let calm = greeter(&registry, "toy_calm_greeter");
    assert_eq!(greeting(&calm.greet("bo").expect("greeted")), "hi, bo");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A listener the host implements.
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

#[test]
fn objects_cross_the_engine_both_ways() {
    let dir = scratch("objects");
    put(&dir, "toy_talk", "version = \"1.0.0\"\n", "word = hello\n");
    let (mut registry, _source) = serving(&dir, None);
    assert_eq!(registry.refresh().loaded.len(), 1);
    let hello = greeter(&registry, "toy_talk_greeter");
    let heard = Arc::new(Mutex::new(Vec::new()));
    let mut talk: guatiao::library::Object<dyn Conversation> = hello
        .start(Heard(Arc::clone(&heard)).into_object())
        .expect("a conversation the engine holds");
    talk.say("one").expect("said");
    talk.say("two").expect("said");
    assert_eq!(talk.turns(), 2);
    let mut buf = [0u8; 32];
    let n = talk.read(&mut buf) as usize;
    assert_eq!(&buf[..n], b"one two");
    assert_eq!(*heard.lock().unwrap(), ["one", "two"]);
    drop(talk);
    assert_eq!(
        *heard.lock().unwrap(),
        ["one", "two", "<destroyed>"],
        "the engine let the listener go when the conversation was destroyed"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_described_provider_is_built_from_a_configuration_and_destroyed_once() {
    let dir = scratch("instances");
    put(
        &dir,
        "toy_conf",
        "version = \"1.0.0\"\n",
        "configured = yes\n",
    );
    let (mut registry, source) = serving(&dir, None);
    let changed = registry.refresh();
    assert!(changed.refused.is_empty(), "{changed:?}");

    let offer = registry
        .offer::<dyn Greeter>("toy_conf_configured")
        .expect("served")
        .expect("as the trait");
    assert!(offer.builds_instances());
    assert!(offer.default_instance().is_none(), "instances only");
    assert!(offer.config_schema().is_some());

    let mut config = Map::new();
    config.set("word", "howdy");
    let instance = offer.instantiate(&Value::from(config)).expect("built");
    assert_eq!(
        greeting(&instance.greet("ana").expect("greeted")),
        "howdy, ana"
    );
    let mut other = Map::new();
    other.set("word", "hey");
    let second = offer.instantiate(&Value::from(other)).expect("built");
    assert_eq!(greeting(&second.greet("bo").expect("greeted")), "hey, bo");
    assert_eq!(source.run(|toy| toy.created.get()).expect("ran"), 2);

    // Checked against the schema before the engine is asked.
    let mut misspelled = Map::new();
    misspelled.set("wrod", "x");
    assert!(matches!(
        offer.instantiate(&Value::from(misspelled)),
        Err(InstantiateError::Invalid(_))
    ));
    assert_eq!(source.run(|toy| toy.created.get()).expect("ran"), 2);

    drop(instance);
    let destroyed = source
        .run(|toy| toy.destroyed.borrow().clone())
        .expect("ran");
    assert_eq!(destroyed.len(), 1, "destroyed once");
    // The other instance is still served after the first went.
    assert_eq!(greeting(&second.greet("cy").expect("greeted")), "hey, cy");
    drop(second);
    assert_eq!(
        source.run(|toy| toy.destroyed.borrow().len()).expect("ran"),
        2
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_run_time_host_builds_instances_and_each_drop_destroys_one() {
    let dir = scratch("runtime_instances");
    put(
        &dir,
        "toy_rt",
        "version = \"1.0.0\"\n",
        "configured = yes\n",
    );
    let (mut registry, source) = serving(&dir, None);
    assert!(registry.refresh().refused.is_empty());
    let view = registry
        .provider("toy_rt_configured")
        .expect("registered")
        .view()
        .clone();
    let kind = source.kinds().get("greeter").cloned().expect("described");
    let caller = || Arc::new(Caller::new(Arc::clone(&kind), &Libffi).expect("a caller"));
    let greet = |remote: &DescribedRemote, name: &str| -> String {
        match remote.call_named("greet", vec![Arg::Str(name)]) {
            Ok(Answer::Map(m)) => greeting(&m).to_string(),
            other => panic!("greeted: {other:?}"),
        }
    };

    let mut config = Map::new();
    config.set("word", "howdy");
    let first = DescribedRemote::instantiate(&view, caller(), &Value::from(config)).expect("built");
    let mut other = Map::new();
    other.set("word", "hey");
    let second = DescribedRemote::instantiate(&view, caller(), &Value::from(other)).expect("built");
    assert_eq!(greet(&first, "ana"), "howdy, ana");
    assert_eq!(greet(&second, "bo"), "hey, bo");

    // Checked against the schema before the engine is asked; the
    // engine's own refusal crosses in its words.
    let mut misspelled = Map::new();
    misspelled.set("wrod", "x");
    assert!(matches!(
        DescribedRemote::instantiate(&view, caller(), &Value::from(misspelled)),
        Err(InstantiateError::Invalid(_))
    ));
    let mut nobody = Map::new();
    nobody.set("word", "nobody");
    match DescribedRemote::instantiate(&view, caller(), &Value::from(nobody)) {
        Err(InstantiateError::Refused(e)) => assert_eq!(e.message(), "`nobody` greets nobody"),
        other => panic!("refused: {other:?}"),
    }
    assert_eq!(source.run(|toy| toy.created.get()).expect("ran"), 2);

    drop(first);
    assert_eq!(
        source.run(|toy| toy.destroyed.borrow().len()).expect("ran"),
        1,
        "destroyed once"
    );
    assert_eq!(greet(&second, "cy"), "hey, cy");
    drop(second);
    assert_eq!(
        source.run(|toy| toy.destroyed.borrow().len()).expect("ran"),
        2
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_described_provider_is_asked_whether_it_can_run() {
    let dir = scratch("available");
    put(
        &dir,
        "toy_up",
        "version = \"1.0.0\"\n",
        "configured = yes\n",
    );
    put(
        &dir,
        "toy_down",
        "version = \"1.0.0\"\n",
        "configured = yes\nunplugged = yes\n",
    );
    let (mut registry, _source) = serving(&dir, None);
    assert!(registry.refresh().refused.is_empty());

    let up = registry.provider("toy_up_configured").expect("registered");
    assert_eq!(up.available(), Ok(()));
    let down = registry
        .provider("toy_down_configured")
        .expect("registered");
    assert_eq!(down.available(), Err("the toy is unplugged"));
    // A provider not declared as asking is available without asking.
    let plain = registry.provider("toy_down_greeter").expect("registered");
    assert_eq!(plain.available(), Ok(()));

    let available: Vec<&str> = registry.available("greeter").map(|p| p.id()).collect();
    assert!(available.contains(&"toy_up_configured"));
    assert!(!available.contains(&"toy_down_configured"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_configured_provider_stays_callable_as_itself_and_its_refusals_cross() {
    let dir = scratch("callable");
    put(
        &dir,
        "toy_both",
        "version = \"1.0.0\"\n",
        "configured = yes\ncallable = yes\nword = hi\n",
    );
    put(
        &dir,
        "toy_panicky",
        "version = \"1.0.0\"\n",
        "configured = yes\npanicky = yes\n",
    );
    let (mut registry, source) = serving(&dir, None);
    assert!(registry.refresh().refused.is_empty());

    let offer = registry
        .offer::<dyn Greeter>("toy_both_configured")
        .expect("served")
        .expect("as the trait");
    let mut config = Map::new();
    config.set("word", "yo");
    let instance = offer.instantiate(&Value::from(config)).expect("built");
    let itself = offer.default_instance().expect("callable as itself");
    // The provider as itself, and the instance, each reach their own target.
    assert_eq!(greeting(&itself.greet("ana").expect("greeted")), "hi, ana");
    assert_eq!(
        greeting(&instance.greet("ana").expect("greeted")),
        "yo, ana"
    );

    // The engine's refusal crosses in its words; nothing was built.
    let mut nobody = Map::new();
    nobody.set("word", "nobody");
    match offer.instantiate(&Value::from(nobody)) {
        Err(InstantiateError::Refused(e)) => {
            assert_eq!(e.status, Status::GUATIAO_ERR_BAD_VALUE);
            assert_eq!(e.message(), "`nobody` greets nobody");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(source.run(|toy| toy.created.get()).expect("ran"), 1);
    drop(instance);

    // A panic in the engine's `available` reads as unavailable, in words.
    let panicky = registry
        .provider("toy_panicky_configured")
        .expect("registered");
    let why = panicky.available().expect_err("unavailable");
    assert!(!why.is_empty());
    // The engine carries on.
    assert_eq!(
        registry
            .provider("toy_both_configured")
            .expect("registered")
            .available(),
        Ok(())
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A registry checking every file it reads: the check records what it was
/// shown, replaces each `.toy` file from inside itself, and refuses the
/// file named `refuse`.
fn checking(dir: &Path, refuse: Option<&'static str>) -> (Registry, Arc<Mutex<Vec<String>>>) {
    use guatiao::library::{Placement, Role, Verify};
    let seen: Arc<Mutex<Vec<String>>> = Arc::default();
    let shown = Arc::clone(&seen);
    let mut registry = Registry::new("toy-host", "1.0");
    let check = move |c: &guatiao::library::Checked<'_>| {
        let name = c.path.file_name().unwrap().to_string_lossy().into_owned();
        shown
            .lock()
            .unwrap()
            .push(format!("{:?}:{name}", c.role).to_lowercase());
        if c.role == Role::File && name.ends_with(".toy") {
            std::fs::write(c.path, "word = swapped\n").unwrap();
        }
        match refuse {
            Some(refused) if refused == name => Err(format!("{name} is not pinned")),
            _ => Ok(()),
        }
    };
    registry
        .set_verify(Some(Verify::new(
            Placement::Copy(dir.join("copies")),
            check,
        )))
        .expect("a copy is offered everywhere");
    (registry, seen)
}

/// Under verified loading the toy reads its code through the host: the
/// check is shown the manifest, the kind document and the code as files,
/// and the code it was shown is what runs, though the check replaced the
/// file on disk.
#[test]
fn a_toy_runs_the_code_its_check_was_shown() {
    let dir = scratch("verified-swap");
    put(&dir, "toy_hello", "version = \"1.0.0\"\n", "word = hello\n");
    let (registry, seen) = checking(&dir, None);
    let (mut registry, _source) = serving_in(registry, &dir, None);
    let changed = registry.refresh();
    assert!(changed.refused.is_empty(), "{changed:?}");
    let hello = greeter(&registry, "toy_hello_greeter");
    assert_eq!(
        greeting(&hello.greet("ana").expect("greeted")),
        "hello, ana"
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("toy_hello.toy")).unwrap(),
        "word = swapped\n",
        "the file was replaced inside the check"
    );
    let seen = seen.lock().unwrap();
    assert!(
        seen.contains(&"file:toy_hello.guatiao".to_string()),
        "{seen:?}"
    );
    assert!(seen.contains(&"file:toy_hello.toy".to_string()), "{seen:?}");
    assert!(
        seen.iter().any(|s| s.ends_with(".kinds.json")),
        "the kind document is read through the host too: {seen:?}"
    );
}

/// A refused code file or manifest leaves the library unloaded, the
/// refresh reporting the check's words; a refused kind document stops the
/// source from starting.
#[test]
fn a_file_the_check_refuses_leaves_the_toy_unloaded_in_its_words() {
    for refused in ["toy_hello.toy", "toy_hello.guatiao"] {
        let dir = scratch(&format!("verified-refused-{refused}"));
        put(&dir, "toy_hello", "version = \"1.0.0\"\n", "word = hello\n");
        let (registry, _) = checking(&dir, Some(refused));
        let (mut registry, _source) = serving_in(registry, &dir, None);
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
    }

    let dir = scratch("verified-refused-kinds");
    put(&dir, "toy_hello", "version = \"1.0.0\"\n", "word = hello\n");
    let settings = config(&dir, None);
    let document = settings
        .get("kinds")
        .and_then(TryAsRef::<List>::try_as_ref)
        .and_then(|l| l.iter().next())
        .and_then(TryAsRef::<str>::try_as_ref)
        .map(|p| {
            Path::new(p)
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned()
        })
        .expect("a kind document");
    let refuse: &'static str = Box::leak(document.into_boxed_str());
    let (mut registry, _) = checking(&dir, Some(refuse));
    let Err(e) = BridgeSource::<Toy>::pinned(registry.host(), read(&settings), "toy-engine") else {
        panic!("a refused kind document starts no source");
    };
    assert_eq!(e.status(), Status::GUATIAO_ERR_REFUSED, "{e}");
    assert!(e.to_string().contains("is not pinned"), "{e}");
}

/// A manifest file `file` for the module `toy_side`, stating `version` when
/// given; the code is shared by every manifest of the module.
fn put_named(dir: &Path, file: &str, version: Option<&str>) {
    let version = version.map_or(String::new(), |v| format!("version = \"{v}\"\n"));
    std::fs::write(
        dir.join(file),
        format!("type = \"toy\"\nmodule = \"toy_side\"\nkinds = [\"greeter\"]\n{version}"),
    )
    .expect("written");
    std::fs::write(dir.join("toy_side.toy"), "version = 0.0.1\nword = hello\n").expect("written");
}

/// What one refresh served of `files` (a name and the version it states):
/// the served version, and every refusal's reason.
fn side_by_side(name: &str, files: &[(&str, Option<&str>)]) -> (String, Vec<String>) {
    let dir = scratch(name);
    for (file, version) in files {
        put_named(&dir, file, *version);
    }
    let (mut registry, _source) = serving(&dir, None);
    let report = registry.refresh();
    let served: Vec<String> = registry
        .loaded()
        .iter()
        .map(|l| l.version.clone())
        .collect();
    assert_eq!(served.len(), 1, "{report:?}");
    let reasons = report.refused.iter().map(|r| r.reason.clone()).collect();
    let _ = std::fs::remove_dir_all(&dir);
    (served[0].clone(), reasons)
}

#[test]
fn the_highest_numbered_manifest_of_one_id_is_served() {
    type Case<'a> = (&'a [(&'a str, Option<&'a str>)], &'a str, &'a str);
    let cases: [Case; 5] = [
        (
            &[
                ("a.guatiao.1", Some("1.0.0")),
                ("a.guatiao.2", Some("2.0.0")),
            ],
            "2.0.0",
            "a.guatiao.2",
        ),
        (
            &[
                ("a.guatiao.2", Some("2.0.0")),
                ("a.guatiao.10", Some("10.0.0")),
            ],
            "10.0.0",
            "a.guatiao.10",
        ),
        (
            &[
                ("a.guatiao.2", Some("2.0.0")),
                ("a.guatiao.2.1", Some("2.1.0")),
            ],
            "2.1.0",
            "a.guatiao.2.1",
        ),
        (
            &[("a.guatiao", Some("9.0.0")), ("a.guatiao.1", Some("1.0.0"))],
            "1.0.0",
            "a.guatiao.1",
        ),
        (
            &[
                ("a.guatiao.2", Some("2.0.0")),
                ("a.guatiao.2.0", Some("2.0.1")),
            ],
            "2.0.1",
            "a.guatiao.2.0",
        ),
    ];
    for (at, (files, version, kept)) in cases.iter().enumerate() {
        let (served, reasons) = side_by_side(&format!("highest{at}"), files);
        assert_eq!(&served, version, "{files:?}");
        assert_eq!(reasons.len(), 1, "{reasons:?}");
        assert!(
            reasons[0].contains(&format!("{kept} is served")),
            "{reasons:?}"
        );
        assert!(!reasons[0].contains("twice"), "{reasons:?}");
    }
}

#[test]
fn removing_the_highest_manifest_serves_the_next_and_a_refusal_is_told_once() {
    let dir = scratch("highest-removed");
    put_named(&dir, "a.guatiao.1", Some("1.0.0"));
    put_named(&dir, "a.guatiao.2", Some("2.0.0"));
    let (mut registry, _source) = serving(&dir, None);
    let first = registry.refresh();
    assert_eq!(first.refused.len(), 1, "{first:?}");
    assert_eq!(registry.loaded()[0].version, "2.0.0");
    let again = registry.refresh();
    assert!(again.refused.is_empty(), "{again:?}");

    std::fs::remove_file(dir.join("a.guatiao.2")).expect("removed");
    let next = registry.refresh();
    assert!(next.refused.is_empty(), "{next:?}");
    assert_eq!(registry.loaded().len(), 1);
    assert_eq!(registry.loaded()[0].version, "1.0.0");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_manifest_whose_version_cannot_be_read_names_its_path() {
    let dir = scratch("version-unread");
    put(&dir, "toy_unversioned", "", "word = hi\n");
    let (mut registry, _source) = serving(&dir, None);
    let report = registry.refresh();
    let reasons: Vec<&str> = report.refused.iter().map(|r| r.reason.as_str()).collect();
    assert!(
        reasons
            .iter()
            .any(|r| r.contains("toy_unversioned.guatiao")),
        "{reasons:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
