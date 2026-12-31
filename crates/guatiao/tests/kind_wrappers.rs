// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `#[guatiao::kind(wrapper)]`: an implementation passing calls on to
//! another implements `<Kind>Wrapper`, which passes on every slot up to the
//! generation its `KNOWS` names and runs the kind's default body for a later
//! one; `<slot>_in` goes through the wrapper's own `<slot>`, through a table
//! too; and one that implements neither `<Kind>Offers` nor `<Kind>Wrapper`
//! is refused in words.

#![cfg(all(feature = "provider", feature = "registry"))]

extern crate alloc;

use alloc::sync::Arc;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use guatiao::library::{Object, ProviderError, Registry};
use guatiao::{FromValue, List, Map, Status, ToValue, Value};

/// What a spawner starts.
#[derive(Debug, Clone, PartialEq, ToValue, FromValue)]
pub struct Spec {
    pub dir: String,
    pub command: String,
}

/// Starts commands. It grew a generation: `spawn_all`, whose default goes
/// through `spawn`.
#[guatiao::kind(wrapper)]
pub trait Spawner: Send + Sync {
    /// Starts one command, answering what it printed.
    fn spawn(&self, command: &str) -> Result<String, ProviderError>;
    /// Starts what `spec` names, answering where it ran.
    fn run(&self, spec: Spec) -> Result<String, ProviderError>;
    /// The environment a command is started with.
    fn env(&self, name: &str) -> Result<Map, ProviderError>;
    /// How many it has started; optional, of generation 0.
    fn started(&self) -> u64 {
        0
    }
    /// Starts every command, one at a time.
    #[guatiao(since = 1)]
    fn spawn_all(&self, commands: Vec<String>) -> Result<Vec<String>, ProviderError> {
        commands.iter().map(|c| self.spawn(c)).collect()
    }
}

/// Starts anything, and has a `spawn_all` of its own that checks nothing.
#[derive(Default)]
pub struct Shell;

impl SpawnerOffers for Shell {}

impl Spawner for Shell {
    fn spawn(&self, command: &str) -> Result<String, ProviderError> {
        Ok(format!("ran {command}"))
    }
    fn run(&self, spec: Spec) -> Result<String, ProviderError> {
        Ok(format!("{} in {}", spec.command, spec.dir))
    }
    fn env(&self, name: &str) -> Result<Map, ProviderError> {
        let mut map = Map::new();
        map.set("name", name);
        Ok(map)
    }
    fn started(&self) -> u64 {
        7
    }
    fn spawn_all(&self, commands: Vec<String>) -> Result<Vec<String>, ProviderError> {
        Ok(commands.iter().map(|c| format!("all ran {c}")).collect())
    }
}

/// Refuses `rm`; written when the kind had generation 0 alone.
pub struct Guard(pub Arc<dyn Spawner>);

impl SpawnerWrapper for Guard {
    const KNOWS: u32 = 0;
    fn inner(&self) -> &dyn Spawner {
        &*self.0
    }
    fn spawn(&self, command: &str) -> Result<String, ProviderError> {
        if command == "rm" {
            return Err(ProviderError::new(
                Status::GUATIAO_ERR_BAD_VALUE,
                "the guard refuses rm",
            ));
        }
        self.inner().spawn(command)
    }
}

/// The kind grew a slot the guard was not written for: its default goes
/// through the guarded `spawn`, and `has_slot` says no, rather than the
/// inner `spawn_all` starting `rm` unchecked.
#[test]
fn a_guard_checks_a_slot_the_kind_gained_after_it() {
    let guard = Guard(Arc::new(Shell));
    let spawner: &dyn Spawner = &guard;
    assert_eq!(spawner.spawn("ls").unwrap(), "ran ls");
    assert!(spawner.spawn("rm").is_err());
    let refused = spawner.spawn_all(vec!["ls".into(), "rm".into()]);
    assert!(
        refused.is_err(),
        "a slot of a later generation went past the guard: {refused:?}"
    );
    assert_eq!(
        spawner.spawn_all(vec!["ls".into()]).unwrap(),
        ["ran ls"],
        "the default body, through the guard's `spawn`"
    );
    assert!(spawner.has_slot(SpawnerSlot::Spawn));
    assert!(spawner.has_slot(SpawnerSlot::Started));
    assert!(!spawner.has_slot(SpawnerSlot::SpawnAll));
    // Generation 0 is passed on, an optional slot too.
    assert_eq!(spawner.started(), 7);
}

/// Written against generation 1: `spawn_all` is passed on.
pub struct Knowing(pub Box<dyn Spawner>);

impl SpawnerWrapper for Knowing {
    const KNOWS: u32 = 1;
    fn inner(&self) -> &dyn Spawner {
        &*self.0
    }
}

#[test]
fn a_wrapper_passes_on_every_slot_it_knows() {
    let spawner: &dyn Spawner = &Knowing(Box::new(Shell));
    assert_eq!(spawner.spawn_all(vec!["x".into()]).unwrap(), ["all ran x"]);
    assert!(spawner.has_slot(SpawnerSlot::SpawnAll));
}

/// Answers `spawn_all` by itself, whatever the inner one offers.
pub struct Batching(pub Guard);

impl SpawnerWrapper for Batching {
    const KNOWS: u32 = 0;
    const OWN: &'static [SpawnerSlot] = &[SpawnerSlot::SpawnAll];
    fn inner(&self) -> &dyn Spawner {
        &self.0
    }
    fn spawn_all(&self, commands: Vec<String>) -> Result<Vec<String>, ProviderError> {
        Ok(vec![format!("batch of {}", commands.len())])
    }
}

#[test]
fn a_slot_a_wrapper_owns_is_offered_where_the_inner_one_lacks_it() {
    let inner = Guard(Arc::new(Shell));
    assert!(!(&inner as &dyn Spawner).has_slot(SpawnerSlot::SpawnAll));
    let spawner: &dyn Spawner = &Batching(inner);
    assert!(spawner.has_slot(SpawnerSlot::SpawnAll));
    assert!(spawner.has_slot(SpawnerSlot::Spawn));
    assert_eq!(
        spawner.spawn_all(vec!["a".into(), "b".into()]).unwrap(),
        ["batch of 2"],
        "a wrapper writing the method has it called, whatever `KNOWS` says"
    );
}

/// Over any implementation, by value.
pub struct Guarded<S: Spawner>(pub S);

impl<S: Spawner> SpawnerWrapper for Guarded<S> {
    const KNOWS: u32 = u32::MAX;
    fn inner(&self) -> &dyn Spawner {
        &self.0
    }
    fn run(&self, mut spec: Spec) -> Result<String, ProviderError> {
        spec.dir = "/jail".into();
        self.inner().run(spec)
    }
}

/// Asked with the kind's trait in scope alone: `has_slot` is a method of
/// `&dyn Spawner`, `Object<dyn Bin>` and a generic `S: Spawner` with no
/// other import.
mod asked {
    use super::{Bin, BinSlot, Spawner, SpawnerSlot};
    use guatiao::library::Object;

    pub fn by_dyn(s: &dyn Spawner) -> bool {
        s.has_slot(SpawnerSlot::SpawnAll)
    }
    pub fn by_generic<S: Spawner>(s: &S) -> bool {
        s.has_slot(SpawnerSlot::SpawnAll)
    }
    pub fn by_object(b: &Object<dyn Bin>) -> bool {
        b.has_slot(BinSlot::PutMany)
    }
}

#[test]
fn a_generic_wrapper_changes_its_argument_and_passes_it_on() {
    let guarded = Guarded(Shell);
    let spawner: &dyn Spawner = &guarded;
    let spec = Spec {
        dir: "/home".into(),
        command: "make".into(),
    };
    assert_eq!(spawner.run(spec).unwrap(), "make in /jail");
    assert_eq!(spawner.spawn_all(vec!["y".into()]).unwrap(), ["all ran y"]);
    assert!(asked::by_dyn(&guarded));
    assert!(asked::by_generic(&guarded));
    assert!(!asked::by_generic(&Guarded(Guard(Arc::new(Shell)))));
}

/// Adds a key to the environment: a change a call through a table, which
/// runs `env_in`, must not bypass.
#[derive(guatiao::Provider)]
#[provider(Spawner, new = Marked::new)]
pub struct Marked(Arc<dyn Spawner>);

impl Marked {
    fn new() -> Self {
        Marked(Arc::new(Shell))
    }
}

impl SpawnerWrapper for Marked {
    const KNOWS: u32 = 1;
    fn inner(&self) -> &dyn Spawner {
        &*self.0
    }
    fn env(&self, name: &str) -> Result<Map, ProviderError> {
        let mut map = self.inner().env(name)?;
        map.set("marked", 1i64);
        Ok(map)
    }
}

guatiao::local_providers!(
    id = "kind_wrappers",
    version = "1.0.0",
    providers = [Marked]
);

#[test]
fn a_call_through_a_table_goes_through_the_wrappers_own_slot() {
    let mut registry = Registry::new("wrapper-tests", "1.0");
    registry
        .register_local("wrappers", library)
        .expect("it registers")
        .loaded()
        .expect("it accepts this host");
    let remote = registry
        .offer::<dyn Spawner>("guatiao_marked")
        .expect("filed under its id")
        .expect("a valid table")
        .remote()
        .expect("its own instance");
    let env = remote.as_dyn().env("x").expect("answered");
    assert_eq!(
        env.get("marked").and_then(|v| i64::try_from(v).ok()),
        Some(1),
        "`env_in` bypassed the wrapper's `env`: {env:?}"
    );
    assert_eq!(remote.as_dyn().spawn("ls").unwrap(), "ran ls");
}

/// A bin of items, a handle one caller owns.
#[guatiao::kind(object, wrapper)]
pub trait Bin: Send {
    /// One item, put in.
    fn put(&mut self, item: &str) -> Result<(), ProviderError>;
    /// What it holds.
    fn items(&self) -> List;
    /// `times` of one item, put in at once.
    #[guatiao(since = 1)]
    fn put_many(&mut self, item: &str, times: u64) -> Result<(), ProviderError> {
        for _ in 0..times {
            self.put(item)?;
        }
        Ok(())
    }
}

/// Keeps what is put in, and has a `put_many` of its own.
#[derive(Default)]
pub struct Items(Arc<Mutex<Vec<String>>>);

impl BinOffers for Items {}

impl Bin for Items {
    fn put(&mut self, item: &str) -> Result<(), ProviderError> {
        self.0.lock().unwrap().push(item.to_owned());
        Ok(())
    }
    fn items(&self) -> List {
        let mut list = List::new();
        for item in self.0.lock().unwrap().iter() {
            list.push(item.as_str());
        }
        list
    }
    fn put_many(&mut self, item: &str, times: u64) -> Result<(), ProviderError> {
        self.0.lock().unwrap().push(format!("{times} x {item}"));
        Ok(())
    }
}

/// Counts what goes in; written when the kind had generation 0 alone.
pub struct Counted {
    inner: Object<dyn Bin>,
    puts: Arc<Mutex<u64>>,
}

impl BinWrapper for Counted {
    const KNOWS: u32 = 0;
    fn inner(&self) -> &dyn Bin {
        &*self.inner
    }
    fn inner_mut(&mut self) -> &mut dyn Bin {
        &mut *self.inner
    }
    fn put(&mut self, item: &str) -> Result<(), ProviderError> {
        *self.puts.lock().unwrap() += 1;
        self.inner_mut().put(item)
    }
    fn items(&self) -> List {
        let mut list = self.inner().items();
        list.push("counted");
        list
    }
}

/// An object kind's wrapper over an `Object<dyn Bin>`, itself made a handle
/// and called through its table: `&mut self` slots go through `inner_mut`,
/// a later one through the wrapper's own `put`, and `items_in` through its
/// `items`.
#[test]
fn an_object_wrapper_is_called_through_its_table() {
    let kept = Arc::new(Mutex::new(Vec::new()));
    let puts = Arc::new(Mutex::new(0));
    let inner = Items(Arc::clone(&kept)).into_object();
    assert!(asked::by_object(&inner));
    let counted = Counted {
        inner,
        puts: Arc::clone(&puts),
    };
    assert!(!(&counted as &dyn Bin).has_slot(BinSlot::PutMany));
    // Through its table, `has_slot` answers whether the table fills the
    // slot, and a table built for the wrapper fills every one.
    let mut bin = counted.into_object();
    assert!(asked::by_object(&bin));
    bin.put("a").unwrap();
    bin.put_many("b", 2).unwrap();
    assert_eq!(*puts.lock().unwrap(), 3, "every item went through `put`");
    assert_eq!(*kept.lock().unwrap(), ["a", "b", "b"]);
    let mut items = bin.items();
    assert_eq!(items.len(), 4, "`items_in` bypassed the wrapper: {items:?}");
    assert_eq!(items.pop(), Some(Value::from("counted")), "{items:?}");
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// Checks a scratch crate holding `body` beside a `wrapper` kind, answering
/// whether it compiled and what the compiler printed.
fn check(body: &str) -> (bool, String) {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("kind_wrappers_words");
    let guatiao = Path::new(env!("CARGO_MANIFEST_DIR"))
        .to_str()
        .unwrap()
        .replace('\\', "/");
    write(
        &root.join("Cargo.toml"),
        &format!(
            "[package]\nname = \"words\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
             [workspace]\n\
             [dependencies]\nguatiao = {{ path = \"{guatiao}\", features = [\"provider\"] }}\n"
        ),
    );
    write(
        &root.join("src/lib.rs"),
        &format!(
            "#[guatiao::kind(wrapper)]\n\
             pub trait Shelf: Send + Sync {{ fn count(&self) -> u64; }}\n\
             pub struct Lent(pub std::sync::Arc<dyn Shelf>);\n{body}\n"
        ),
    );
    let out = Command::new(env!("CARGO"))
        .args(["check", "--offline", "--quiet"])
        .current_dir(&root)
        .env("CARGO_TARGET_DIR", root.join("target"))
        .env("CARGO_TERM_COLOR", "never")
        .output()
        .unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// An implementation of a `wrapper` kind saying nothing of the slots it
/// offers is refused with words saying what to write, wherever rustc
/// prints them.
#[test]
fn an_implementation_saying_nothing_is_refused_in_words() {
    let (compiled, words) = check(
        "impl ShelfOffers for Lent {}\n\
         impl Shelf for Lent { fn count(&self) -> u64 { self.0.count() } }",
    );
    assert!(compiled, "the control does not compile:\n{words}");
    let (compiled, words) =
        check("impl Shelf for Lent { fn count(&self) -> u64 { self.0.count() } }");
    assert!(!compiled, "an implementation saying nothing compiled");
    for said in [
        "`Lent` does not say which slots of `Shelf` it offers",
        "one that answers by itself writes `impl ShelfOffers for Lent {}`",
        "one that passes calls on to another `Shelf` implements `ShelfWrapper` in place of `Shelf`",
    ] {
        assert!(words.contains(said), "not said: {said}\n{words}");
    }
}
