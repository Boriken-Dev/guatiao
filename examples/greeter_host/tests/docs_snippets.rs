// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The Rust snippets of the landing page, the ownership guide, the migration
//! page, the configuration page, the page on bridges, the wrapper example of
//! the page on kinds and the root README, compiled and checked to still be
//! the text those pages show.
//!
//! Each test holds its own copy of a snippet between marker comments and
//! compares it, line for line, with the matching fenced `rust` block of the
//! page. A snippet that stops compiling fails the build; one that drifts from
//! its page fails the comparison. This crate holds them rather than `guatiao`
//! because the pages sit outside any published crate.

use std::path::Path;

const LANDING: &str = include_str!("../../../docs/index.md");
const README: &str = include_str!("../../../README.md");
const OWNERSHIP: &str = include_str!("../../../docs/ownership.md");
const MIGRATING: &str = include_str!("../../../docs/migrating.md");
const FORMS: &str = include_str!("../../../docs/forms.md");
const CONFIGURATION: &str = include_str!("../../../docs/configuration.md");
const BRIDGES: &str = include_str!("../../../docs/bridges.md");
const KINDS: &str = include_str!("../../../docs/kinds.md");
const DERIVED_GREETER: &str = include_str!("../../derived_greeter/src/lib.rs");

#[test]
fn the_landing_page_builds_and_reads_a_value() -> Result<(), Box<dyn core::error::Error>> {
    // TOUR-VALUE-BEGIN
    use guatiao::Map;

    let mut map = Map::new();
    map.set("host", "10.0.0.1");
    map.set("port", 5900);

    let host: &str = map.required("host")?.try_into()?;
    let port: u16 = map.required("port")?.try_into()?;
    // TOUR-VALUE-END
    assert_eq!((host, port), ("10.0.0.1", 5900));

    assert_eq!(rust_block(LANDING, 0), marked("TOUR-VALUE"));
    Ok(())
}

#[test]
fn the_landing_page_scans_a_directory_for_a_provider() {
    fn tour() -> Result<(), Box<dyn core::error::Error>> {
        // TOUR-REGISTRY-BEGIN
        use guatiao::library::{Registry, scan_dir};
        use std::path::Path;

        let mut registry = Registry::new("my-host", "1.0");
        scan_dir(&mut registry, Path::new("/opt/myapp/plugins"))?;
        let greeter = registry.best("greeter").expect("something serves it");
        // TOUR-REGISTRY-END
        let _ = greeter;
        Ok(())
    }

    // The directory does not exist, so the scan is refused before `best`.
    assert!(tour().is_err());
    assert!(!Path::new("/opt/myapp/plugins").exists());

    assert_eq!(rust_block(LANDING, 1), marked("TOUR-REGISTRY"));
}

#[test]
fn the_kinds_page_guards_a_slot_its_wrapper_was_written_before() {
    // KINDS-WRAPPER-BEGIN
    use guatiao::Status;
    use guatiao::library::ProviderError;

    #[guatiao::kind(wrapper)]
    pub trait Spawner: Send + Sync {
        fn spawn(&self, command: &str) -> Result<String, ProviderError>;
        /// Every command, one at a time.
        #[guatiao(since = 1)]
        fn spawn_all(&self, commands: Vec<String>) -> Result<Vec<String>, ProviderError> {
            commands.iter().map(|c| self.spawn(c)).collect()
        }
    }

    /// Answers every slot itself.
    struct Shell;

    impl SpawnerOffers for Shell {}

    impl Spawner for Shell {
        fn spawn(&self, command: &str) -> Result<String, ProviderError> {
            Ok(format!("ran {command}"))
        }
    }

    /// Refuses `rm`; written when the kind had `spawn` alone.
    struct Guard<S: Spawner>(S);

    impl<S: Spawner> SpawnerWrapper for Guard<S> {
        const KNOWS: u32 = 0;
        fn inner(&self) -> &dyn Spawner {
            &self.0
        }
        fn spawn(&self, command: &str) -> Result<String, ProviderError> {
            if command == "rm" {
                return Err(ProviderError::new(Status::GUATIAO_ERR_BAD_VALUE, "not rm"));
            }
            self.inner().spawn(command)
        }
    }
    // KINDS-WRAPPER-END
    let guard = Guard(Shell);
    let spawner: &dyn Spawner = &guard;
    assert_eq!(spawner.spawn("ls").unwrap(), "ran ls");
    assert!(spawner.spawn_all(vec!["ls".into(), "rm".into()]).is_err());
    assert_eq!(spawner.spawn_all(vec!["ls".into()]).unwrap(), ["ran ls"]);
    assert!(!spawner.has_slot(SpawnerSlot::SpawnAll));

    assert_eq!(rust_block(KINDS, 1), marked("KINDS-WRAPPER"));
}

#[test]
fn the_readme_quick_start_compiles_and_holds() -> Result<(), Box<dyn core::error::Error>> {
    // README-QUICK-START-BEGIN
    use guatiao::Map;

    let mut options = Map::new();
    options.set("compression", 6);

    let mut map = Map::new();
    map.set("host", "10.0.0.1");
    map.set("port", 5900);
    map.set("options", options);

    let host: &str = map.required("host")?.try_into()?;
    let port: u16 = map.required("port")?.try_into()?;
    assert_eq!((host, port), ("10.0.0.1", 5900));
    // README-QUICK-START-END

    assert_eq!(rust_block(README, 0), marked("README-QUICK-START"));
    Ok(())
}

#[test]
fn the_ownership_guide_passes_trees_by_value() -> Result<(), Box<dyn core::error::Error>> {
    // OWN-KIND-BEGIN
    use guatiao::library::ProviderError;
    use guatiao::{Alloc, Map, Text};

    #[guatiao::kind]
    pub trait Store: Send + Sync {
        /// Reads the configuration and keeps none of it: borrowed.
        fn check(&self, config: &Map) -> Result<bool, ProviderError>;
        /// Keeps the configuration: handed over, a move.
        fn save(&self, config: Map) -> Result<(), ProviderError>;
        /// An answer the caller owns, returned by value.
        fn load(&self) -> Result<Map, ProviderError>;
    }
    // OWN-KIND-END

    // OWN-PROVIDER-BEGIN
    use std::sync::Mutex;

    struct Files {
        saved: Mutex<Option<Map>>,
    }

    impl Store for Files {
        fn check(&self, config: &Map) -> Result<bool, ProviderError> {
            Ok(config.contains_key("path"))
        }

        fn save(&self, config: Map) -> Result<(), ProviderError> {
            // The caller's tree, now this provider's: kept as it arrived.
            *self.saved.lock().expect("not poisoned") = Some(config);
            Ok(())
        }

        fn load(&self) -> Result<Map, ProviderError> {
            self.load_in(Alloc::rust())
        }

        // What a call goes through: the answer is built in the allocator
        // the caller carried in, so it crosses back without a copy.
        fn load_in(&self, alloc: Alloc) -> Result<Map, ProviderError> {
            let mut map = Map::new_in(alloc);
            map.set_in("path", Text::new_in(alloc, "/etc/app.toml")?, alloc)?;
            Ok(map)
        }
    }
    // OWN-PROVIDER-END

    // OWN-HOST-BEGIN
    fn configure(store: &dyn Store) -> Result<Map, ProviderError> {
        let mut config = Map::new();
        config.set("path", "/etc/app.toml");
        // Lent to `check` for the call, then handed to `save`: nothing is
        // copied either way.
        if store.check(&config)? {
            store.save(config)?;
        }
        // Built in this side's allocator, by the provider.
        store.load()
    }
    // OWN-HOST-END

    let files = Files {
        saved: Mutex::new(None),
    };
    let loaded = configure(&files)?;
    assert!(loaded.is_local());
    assert!(files.saved.lock().expect("not poisoned").is_some());

    assert_eq!(rust_block(OWNERSHIP, 0), marked("OWN-KIND"));
    assert_eq!(rust_block(OWNERSHIP, 1), marked("OWN-PROVIDER"));
    assert_eq!(rust_block(OWNERSHIP, 2), marked("OWN-HOST"));
    Ok(())
}

#[test]
fn the_ownership_guide_builds_where_the_tree_will_live() -> Result<(), Box<dyn core::error::Error>>
{
    // OWN-ALLOC-BEGIN
    use guatiao::{Alloc, Map, Text, ValueError};

    /// What a library builds outside any call, in the allocator its host
    /// offered: in a library, `host.alloc().unwrap_or_else(Alloc::rust)`.
    fn describe(alloc: Alloc) -> Result<Map, ValueError> {
        let mut meta = Map::new_in(alloc);
        meta.set_in("vendor", Text::new_in(alloc, "acme")?, alloc)?;
        Ok(meta)
    }

    let meta = describe(Alloc::rust())?;
    // A tree in hand goes where it is wanted, copied only if it is not
    // already there.
    let kept = meta.into_alloc(Alloc::rust())?;
    // OWN-ALLOC-END
    assert!(kept.is_local());

    assert_eq!(rust_block(OWNERSHIP, 3), marked("OWN-ALLOC"));
    Ok(())
}

#[test]
fn the_ownership_guide_moves_instead_of_copying() -> Result<(), Box<dyn core::error::Error>> {
    // OWN-MOVES-BEGIN
    use guatiao::{List, Map, Value};

    // Build in place: a child goes into its parent by moving.
    let mut child = Map::new();
    child.set("depth", 2);
    let mut parent = Map::new();
    parent.set("child", child);

    // A container becomes a node by moving, and comes back out the same way.
    let node = Value::from(parent);
    let mut parent = Map::try_from(node).expect("a map");

    // Read by borrowing, not by converting into an owned copy.
    let child: &Map = parent.required("child")?.try_into()?;
    let depth: i64 = child.required("depth")?.try_into()?;

    // Take a value out instead of cloning it: `remove` hands it back owned,
    // and `mem::take` leaves a null behind.
    let taken: Value = parent.remove("child").expect("present");
    let mut list: List = ["a", "b"].into_iter().collect();
    let first = core::mem::take(&mut list[0]);

    // Own a tree you were handed: `into_local` copies only what is elsewhere.
    let owned = taken.into_local();
    // OWN-MOVES-END
    assert_eq!(depth, 2);
    assert_eq!(first, Value::from("a"));
    assert_eq!(list[0], Value::null());
    assert!(owned.is_local());

    assert_eq!(rust_block(OWNERSHIP, 4), marked("OWN-MOVES"));
    Ok(())
}

#[test]
fn the_ownership_guide_lends_a_tree_to_be_changed() -> Result<(), Box<dyn core::error::Error>> {
    // OWN-LEND-BEGIN
    use guatiao::library::ProviderError;
    use guatiao::{Map, Text, TryAsRef};

    #[guatiao::kind]
    pub trait Settings: Send + Sync {
        /// Completes the configuration where it stands: lent, and changed.
        fn check(&self, config: &mut Map) -> Result<bool, ProviderError>;
    }

    struct Files;

    impl Settings for Files {
        fn check(&self, config: &mut Map) -> Result<bool, ProviderError> {
            // Built in the allocator the caller's map records, so nothing has
            // to be moved into it once the call returns.
            let alloc = config.alloc()?;
            if !config.contains_key("path") {
                config.set_in("path", Text::new_in(alloc, "/etc/app.toml")?, alloc)?;
            }
            let Some(path) = config.get("path").and_then(TryAsRef::<str>::try_as_ref) else {
                return Ok(false);
            };
            let dir = path.rsplit_once('/').map_or("", |(dir, _)| dir);
            let dir = Text::new_in(alloc, dir)?;
            config.set_in("dir", dir, alloc)?;
            Ok(true)
        }
    }
    // OWN-LEND-END

    // OWN-LEND-HOST-BEGIN
    fn prepare(settings: &dyn Settings) -> Result<Map, ProviderError> {
        let mut config = Map::new();
        config.set("mode", "strict");
        // Lent for the call: filled in where it stands, and still this
        // side's map afterwards.
        if !settings.check(&mut config)? {
            return Err(ProviderError::new(
                guatiao::Status::GUATIAO_ERR_BAD_VALUE,
                "no path",
            ));
        }
        Ok(config)
    }
    // OWN-LEND-HOST-END

    let config = prepare(&Files)?;
    assert_eq!(config.keys().collect::<Vec<_>>(), ["mode", "path", "dir"]);
    let dir: &str = config.required("dir")?.try_into()?;
    assert_eq!(dir, "/etc");
    assert!(config.is_local());

    assert_eq!(rust_block(OWNERSHIP, 5), marked("OWN-LEND"));
    assert_eq!(rust_block(OWNERSHIP, 6), marked("OWN-LEND-HOST"));
    Ok(())
}

#[test]
fn the_ownership_guide_releases_records_on_another_thread()
-> Result<(), guatiao::library::ProviderError> {
    use core::sync::atomic::{AtomicU64, Ordering};
    use guatiao::library::ProviderError;
    use record_kind::{Span, SpanOwner, Spans};

    static RELEASED: AtomicU64 = AtomicU64::new(0);
    /// Frees a word `Words` boxed.
    unsafe extern "C" fn release(data: *mut u8, len: usize) {
        // SAFETY: a boxed slice `Words` leaked, released once.
        drop(unsafe { Box::from_raw(core::ptr::slice_from_raw_parts_mut(data, len)) });
        RELEASED.fetch_add(1, Ordering::SeqCst);
    }
    static OWNER: SpanOwner = SpanOwner {
        size: size_of::<SpanOwner>(),
        release: Some(release),
    };
    struct Words;
    impl Spans for Words {
        fn next(&mut self, spans: &mut [Span]) -> Result<u64, ProviderError> {
            for slot in spans.iter_mut() {
                let word: Box<[u8]> = b"word".as_slice().into();
                let len = word.len();
                // SAFETY: the box is leaked to the span; `OWNER` is static.
                *slot = unsafe { Span::from_raw_parts(Box::into_raw(word).cast(), len, &OWNER) };
            }
            Ok(spans.len() as u64)
        }
    }
    let mut words = Words.into_object();

    // OWN-RECORDS-BEGIN
    let mut spans = [Span::default(), Span::default()];
    let n = words.next(&mut spans)?; // the library writes into your slice
    std::thread::spawn(move || drop(spans)); // released by the library's code
    // OWN-RECORDS-END
    assert_eq!(n, 2);
    let start = std::time::Instant::now();
    while RELEASED.load(Ordering::SeqCst) < 2 {
        assert!(
            start.elapsed().as_secs() < 30,
            "the spans were never released"
        );
        std::thread::yield_now();
    }

    assert_eq!(rust_block(OWNERSHIP, 7), marked("OWN-RECORDS"));
    Ok(())
}

// --- the migration page --------------------------------------------------
//
// One test per section of `docs/migrating.md`, its blocks in page order.

#[test]
fn migrating_values() -> Result<(), Box<dyn core::error::Error>> {
    let alloc = guatiao::Alloc::rust();

    // MIG-TO-VALUE-BEGIN
    use guatiao::{Alloc, Schema, ToValue, Value, ValueError};

    struct Port(u16);

    // A hand-written impl names the allocator in `to_value_in`.
    impl ToValue for Port {
        fn to_value_in(&self, alloc: Alloc) -> Result<Value, ValueError> {
            self.0.to_value_in(alloc)
        }
    }

    // Building in this binary's allocator names none.
    let port = Port(5900).to_value()?;
    let schema = Vec::<String>::schema()?;

    // Building in another one says so with `_in`.
    let port_there = Port(5900).to_value_in(alloc)?;
    let schema_there = Vec::<String>::schema_in(alloc)?;
    // MIG-TO-VALUE-END
    assert_eq!(port, port_there);
    assert_eq!(schema, schema_there);

    // MIG-SET-BEGIN
    use guatiao::{List, Map, Text};

    // The short forms grow in the container's own allocator and abort if it
    // refuses, as `Vec::push` does: nothing to `?` or `unwrap`.
    let mut map = Map::new();
    map.set("port", 5900);
    let mut list = List::new();
    list.push("a");
    let mut text = Text::new("a");
    text.push_str("b");

    // Where the allocator may refuse and you handle it, say `try_`.
    let mut settings = Map::new_in(alloc);
    settings.try_set("port", 5900)?;
    list.try_push("b")?;
    text.try_push_str("c")?;
    // MIG-SET-END
    assert_eq!(settings.len(), 1);

    // MIG-ITER-MUT-BEGIN
    for (_key, value) in &mut map {
        *value = Value::null();
    }
    // MIG-ITER-MUT-END
    assert_eq!(map.get("port"), Some(&Value::null()));

    let value = Value::from(map);
    // MIG-CLONE-BEGIN
    // A copy in this binary's allocator, whatever the source recorded.
    let copy = value.clone();
    // A copy beside its source, as `clone()` made before.
    let beside = value.clone_in(value.alloc()?)?;
    // MIG-CLONE-END
    assert_eq!(copy, beside);

    // MIG-STATUS-BEGIN
    use guatiao::{Status, Tag};

    fn describe(status: Status) -> &'static str {
        match status {
            Status::GUATIAO_OK => "done",
            Status::GUATIAO_ERR_BUSY => "try again later",
            // Any code is a `Status`, a host's own included.
            _ => "refused",
        }
    }

    let status = Status::from(14u32);
    let code: u32 = u32::from(status);

    let is_map = match value.tag()? {
        Tag::GUATIAO_MAP => true,
        // Tags are appended, so a `match` keeps a `_` arm.
        _ => false,
    };
    // MIG-STATUS-END
    assert_eq!(
        (describe(status), code, is_map),
        ("try again later", 14, true)
    );

    // MIG-SECRET-BEGIN
    use guatiao::{Secret, Wipe};

    // A type of your own held as a secret says how it is overwritten.
    struct Pin([u8; 6]);

    impl Wipe for Pin {
        fn wipe(&mut self) {
            for b in &mut self.0 {
                b.wipe();
            }
        }
    }

    let pin = Secret::new(Pin(*b"123456"));
    // A copy where `Secret<T>` was `Copy`.
    let token = Secret::new(String::from("t0ken"));
    let again = token.clone();
    // MIG-SECRET-END
    assert_eq!(pin.expose().0, *b"123456");
    assert_eq!(again.expose(), "t0ken");

    for (n, name) in [
        "MIG-TO-VALUE",
        "MIG-SET",
        "MIG-ITER-MUT",
        "MIG-CLONE",
        "MIG-STATUS",
        "MIG-SECRET",
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(rust_block(MIGRATING, n), marked(name), "{name}");
    }
    Ok(())
}

#[test]
fn migrating_schema_and_derives() -> Result<(), Box<dyn core::error::Error>> {
    let mut schema = guatiao::Map::new();
    schema.set("type", "object");
    let mut properties = guatiao::Map::new();
    let mut port = guatiao::Map::new();
    port.set("type", "integer");
    properties.set("port", port);
    let mut verbose = guatiao::Map::new();
    verbose.set("type", "boolean");
    properties.set("verbose", verbose);
    schema.set("properties", properties);
    let schema = guatiao::Value::from(schema);
    let schema = guatiao::schema::SchemaRef::new(&schema).expect("a schema");

    // MIG-VALIDATE-BEGIN
    use guatiao::Map;
    use guatiao::schema::{validate_map, validate_text};

    // Each field holds its own type: a number for an integer, a boolean for
    // a boolean, never their text.
    let mut config = Map::new();
    config.set("port", 5900);
    config.set("verbose", true);
    validate_map(schema, &config.into())?;

    // Text a person typed is checked as text, one field at a time.
    let port = schema.find("port").expect("declared");
    validate_text(port, "5900")?;
    // MIG-VALIDATE-END

    // MIG-NULLABLE-BEGIN
    use guatiao::Schema;
    use guatiao::schema::{KindRef, SchemaRef};

    #[derive(Schema)]
    struct Settings {
        /// `type: ["string", "null"]` now, as `FromValue` reads it.
        proxy: Option<String>,
    }

    let document = Settings::schema()?;
    let settings = SchemaRef::new(&document).expect("a schema");
    for field in settings.fields() {
        // Read through the field, never the `type` key: it is either shape.
        let optional = field.is_nullable();
        let is_text = matches!(field.kind(), KindRef::Str { .. });
        assert!(optional && is_text);
    }
    // MIG-NULLABLE-END
    assert!(Settings { proxy: None }.proxy.is_none());

    let (system, user) = (guatiao::Value::from(guatiao::Map::new()), config_value());
    // MIG-MERGE-BEGIN
    use guatiao::MergeMode;
    use guatiao::schema::merge::{merge_options, merge_overrides};

    // Reading the `x-merge` annotations can fail: past `MAX_DEPTH`.
    let overrides = merge_overrides(settings)?;
    let options = merge_options(settings)?;

    // A path is its segments: `tls.ca` as a key is `["tls.ca"]`.
    let overrides = overrides.with(["tls", "ciphers"], MergeMode::Deep);
    let (merged, provenance) = MergeMode::Substitute.merge_layers_with(
        [("system", &system), ("user", &user)],
        guatiao::Alloc::rust(),
        options,
        Some(&overrides),
    )?;
    let from = provenance.source_of(["tls", "ca"]);
    for (path, layer) in provenance.leaves() {
        println!("{} from {layer}", path.join("."));
    }
    // MIG-MERGE-END
    let _ = (merged, from);

    // MIG-RAW-IDENT-BEGIN
    use guatiao::{FromValue, ToValue};

    #[derive(ToValue, FromValue)]
    struct Record {
        // Keyed `type` now, as serde keys it. To keep reading a stored
        // `r#type`, name that key:
        #[map(rename = "r#type")]
        r#type: String,
    }
    // MIG-RAW-IDENT-END
    let record = Record { r#type: "a".into() }.to_value()?;
    assert!(
        guatiao::TryAsRef::<Map>::try_as_ref(&record)
            .expect("a map")
            .contains_key("r#type")
    );
    assert_eq!(Record::from_value(&record)?.r#type, "a");

    for (n, name) in ["MIG-VALIDATE", "MIG-NULLABLE", "MIG-MERGE", "MIG-RAW-IDENT"]
        .into_iter()
        .enumerate()
    {
        assert_eq!(rust_block(MIGRATING, 6 + n), marked(name), "{name}");
    }
    Ok(())
}

/// A layer for the merge snippet: one leaf under `tls`.
fn config_value() -> guatiao::Value {
    let mut tls = guatiao::Map::new();
    tls.set("ca", "/etc/ca.pem");
    let mut map = guatiao::Map::new();
    map.set("tls", tls);
    map.into()
}

/// A kind and two providers registered in this process, for the kinds and
/// loader sections of the migration page.
mod acme {
    use guatiao::library::{ProviderError, Registry};
    use guatiao::{FromValue, Map, Provider, Schema};

    #[guatiao::kind]
    pub trait Greeter: Send + Sync {
        /// A greeting for `name`.
        fn greet(&self, name: &str) -> Result<Map, ProviderError>;
    }

    #[guatiao::kind(object)]
    pub trait Note: Send {
        /// How many characters the note holds.
        fn size(&self) -> i64;
    }

    /// One instance, built without a configuration.
    #[derive(Default, Provider)]
    #[provider(Greeter, id = "acme_hello")]
    pub struct Hello;

    impl Greeter for Hello {
        fn greet(&self, name: &str) -> Result<Map, ProviderError> {
            let mut map = Map::new();
            map.set("greeting", format!("hello, {name}"));
            Ok(map)
        }
    }

    /// Built only from a configuration.
    #[derive(Schema, FromValue, Provider)]
    #[provider(Greeter, config, id = "acme_shouter")]
    pub struct Shouter {
        /// What every shout starts with.
        pub prefix: String,
    }

    impl Greeter for Shouter {
        fn greet(&self, name: &str) -> Result<Map, ProviderError> {
            let mut map = Map::new();
            map.set(
                "greeting",
                format!("{} {}", self.prefix, name.to_uppercase()),
            );
            Ok(map)
        }
    }

    guatiao::local_providers!(id = "acme", version = "1.0.0", providers = [Hello, Shouter]);

    pub fn registry() -> Registry {
        let mut registry = Registry::new("my-host", "1.0");
        registry
            .register_local("acme", library)
            .expect("the linked library registers")
            .loaded()
            .expect("it accepts this host");
        registry
    }
}

#[test]
fn migrating_kinds_and_providers() -> Result<(), Box<dyn core::error::Error>> {
    use acme::{Greeter, Note};

    let registry = acme::registry();
    let mut config = guatiao::Map::new();
    config.set("prefix", "hey");
    let config = guatiao::Value::from(config);

    // MIG-OFFER-BEGIN
    use guatiao::library::Remote;

    let offer = registry
        .offer::<dyn Greeter>("acme_hello")
        .expect("filed under that key")?;
    // A provider built only from a configuration has no default instance.
    if let Some(greeter) = offer.default_instance() {
        greeter.greet("ana")?;
    }
    // `remote()`, `boxed()` and `shared()` answer an `Option` for the same
    // reason.
    let remote: Option<Remote<dyn Greeter>> = offer.remote();
    // MIG-OFFER-END
    assert!(remote.is_some());

    // MIG-INSTANTIATE-BEGIN
    use guatiao::library::InstantiateError;

    let shouter = registry
        .offer::<dyn Greeter>("acme_shouter")
        .expect("filed under that key")?;
    match shouter.instantiate(&config) {
        Ok(instance) => println!("{:?}", instance.greet("ana")?),
        // The configuration does not fit the provider's schema: the
        // provider was never asked.
        Err(InstantiateError::Invalid(why)) => println!("check the settings: {why}"),
        // The provider's own refusal.
        Err(InstantiateError::Refused(why)) => println!("refused: {why}"),
        Err(other) => return Err(other.into()),
    }
    // MIG-INSTANTIATE-END

    let instance = shouter.instantiate(&config)?;
    // MIG-REMOTE-BEGIN
    // `Remote` is `Clone`, not `Copy`: each holds its library open.
    let remote = offer.remote().expect("a default instance");
    let kept = remote.clone();
    // `Instance::remote()` lends the instance's own; clone it to keep it.
    let owned: Remote<dyn Greeter> = instance.remote().clone();
    // MIG-REMOTE-END
    let _ = (kept, owned);

    // MIG-AVAILABLE-BEGIN
    // The reason is borrowed from the offer, which holds the library open.
    let why_not: Option<String> = offer.available().err().map(str::to_string);
    // MIG-AVAILABLE-END
    assert_eq!(why_not, None);

    // MIG-PARTS-BEGIN
    use guatiao::library::kind::ProviderParts;

    let parts = ProviderParts::builder("acme_hello")
        .name("Hello")
        .version("1.0.0")
        .kinds(&["greeter"])
        // then `.table(..)` per table, `.ctx(..)`, and one call per slot
        // you fill (`.available`, `.create`, `.destroy`, `.config`, `.meta`)
        .build();
    // MIG-PARTS-END
    let _ = parts;

    // MIG-OBJECT-BEGIN
    use guatiao::library::Object;
    use guatiao::library::kind::ObjectCell;

    struct Sticky(String);

    impl Note for Sticky {
        fn size(&self) -> i64 {
            self.0.chars().count() as i64
        }
    }

    // What the kind attribute builds for you:
    let note: Object<dyn Note> = Sticky("hi".into()).into_object();
    // or the cell spelled out, its table chosen by the value's type:
    let cell = Box::new(ObjectCell::new(Sticky("hi".into())));
    let same: Object<dyn Note> = Object::from_cell(cell)?;
    // MIG-OBJECT-END
    assert_eq!(note.size(), same.size());

    for (n, name) in [
        "MIG-OFFER",
        "MIG-INSTANTIATE",
        "MIG-REMOTE",
        "MIG-AVAILABLE",
        "MIG-PARTS",
        "MIG-OBJECT",
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(rust_block(MIGRATING, 10 + n), marked(name), "{name}");
    }
    Ok(())
}

#[path = "../../../testing/artifacts.rs"]
mod artifacts;

/// The example library cargo built beside this test binary.
fn derived_greeter() -> std::path::PathBuf {
    artifacts::library("derived_greeter").expect("the dev-dependency's cdylib is built")
}

#[test]
fn migrating_the_loader_and_handles() -> Result<(), Box<dyn core::error::Error>> {
    use greeter_kind::Greeter;
    use guatiao::library::Registry;

    let path = derived_greeter();
    let mut registry = Registry::new("my-host", "1.0");
    let loaded = registry.load_file(&path)?.loaded().expect("loaded");
    let library_key = loaded.key.to_string();
    let offer = registry
        .offer::<dyn Greeter>("derived_greeter_hello")
        .expect("filed")?;

    // MIG-VIEW-BEGIN
    let view = offer.view();
    let id: &str = view.id();
    let version: Option<&str> = view.version();
    let has_config = view.config().is_some();
    // MIG-VIEW-END
    // No version of its own: the provider's is its library's.
    assert_eq!(
        (id, version, has_config),
        ("derived_greeter_hello", None, false)
    );

    // MIG-HOST-BEGIN
    // The `Host` a library is handed; a registry gives its own.
    let host = registry.host();
    // A view, read under the size its descriptor declares, holding the
    // provider's library open while it lives.
    if let Ok(Some(view)) = host.get("derived_greeter_hello") {
        println!("{} {}", view.id(), view.display_name());
    }
    // MIG-HOST-END

    // MIG-UNLOAD-BEGIN
    use guatiao::library::UnloadError;

    // Drop what you took from the library first: every `Remote`, `Offer`,
    // `Instance`, `Object` and `ProviderView` holds it open.
    drop(offer);
    match registry.unload(&library_key) {
        Ok(()) => println!("unloaded"),
        Err(UnloadError::Busy { leases, .. }) => println!("{leases} handles still hold it"),
        Err(other) => return Err(other.into()),
    }
    // MIG-UNLOAD-END
    assert!(registry.provider("derived_greeter_hello").is_none());

    let dir = path.parent().expect("in a directory");
    // MIG-LOADED-BEGIN
    use guatiao::library::scan_dir;

    let report = scan_dir(&mut registry, dir)?;
    for (path, key) in &report.loaded {
        println!("{} filed as {key}", path.display());
    }
    // MIG-LOADED-END

    // MIG-KEYFIELDS-BEGIN
    use guatiao::library::{KeyFields, KeyTemplate};

    let template = KeyTemplate::library("%source/%id")?;
    let fields = KeyFields::library("device", "1.0.0").with_source("device-0");
    assert_eq!(template.render(fields), "device-0/device");
    // MIG-KEYFIELDS-END

    // MIG-MALFORMED-BEGIN
    use guatiao::library::LoadError;

    match registry.load_file(&path) {
        Err(LoadError::Malformed { path, reason, .. }) => {
            println!("{} refused: {reason}", path.display());
        }
        Err(other) => println!("{other}"),
        Ok(loading) => println!("{loading:?}"),
    }
    // MIG-MALFORMED-END

    // MIG-LOCAL-BEGIN
    use guatiao::library::Host;
    use guatiao::library::kind::LibraryParts;

    // `local_providers!` writes `library(Host) -> Option<LibraryParts>`,
    // built on each call; a describe of your own may answer one by value.
    fn describe(host: Host) -> Option<LibraryParts> {
        acme::library(host)
    }
    registry.register_local("acme", describe)?;
    // MIG-LOCAL-END
    assert!(registry.provider("acme_hello").is_some());

    {
        // MIG-IMPORT-BEGIN
        use guatiao::library::{ImportSearch, Registry};

        let mut registry = Registry::new("my-host", "1.0");
        // What the files opened from now on import may also be found in
        // the current directory and on PATH, as python3.dll is.
        registry.set_import_search(ImportSearch::Path);
        // MIG-IMPORT-END
        assert_eq!(registry.import_search(), ImportSearch::Path);
    }

    {
        // MIG-IMPORTDIRS-BEGIN
        use guatiao::{List, Map};

        let mut config = Map::new();
        let mut dirs = List::new();
        // sys.base_prefix: the directory holding python3.dll.
        dirs.push(r"C:\Python314");
        // The registry's: the source never sees it.
        config.set("import_dirs", dirs);
        // MIG-IMPORTDIRS-END
        assert!(config.get("import_dirs").is_some());
    }

    for (n, name) in [
        "MIG-UNLOAD",
        "MIG-VIEW",
        "MIG-HOST",
        "MIG-LOCAL",
        "MIG-MALFORMED",
        "MIG-LOADED",
        "MIG-KEYFIELDS",
        "MIG-IMPORT",
        "MIG-IMPORTDIRS",
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(rust_block(MIGRATING, 16 + n), marked(name), "{name}");
    }
    Ok(())
}

#[test]
fn migrating_serde_and_intake() -> Result<(), Box<dyn core::error::Error>> {
    let text = "{\"port\": }";

    // MIG-SYNTAX-BEGIN
    use guatiao_serde::text::{Error, json};

    match json::from_str(text, guatiao::Alloc::rust(), Default::default()) {
        Ok(value) => println!("{value:?}"),
        // Where it stopped, and the parser's words; never the text itself.
        Err(error @ Error::Syntax { .. }) => {
            if let Some(at) = error.position() {
                println!("line {}, column {}: {error}", at.line, at.column);
            }
        }
        Err(other) => return Err(other.into()),
    }
    // MIG-SYNTAX-END
    assert!(matches!(
        json::from_str(text, guatiao::Alloc::rust(), Default::default()),
        Err(Error::Syntax {
            position: Some(_),
            ..
        })
    ));

    // MIG-SPLIT-BEGIN
    use guatiao_intake::flat::split;

    // The member is a `Cow`: borrowed unless the key had to be unquoted.
    if let Some((owner, member)) = split("tls[\"a.b\"]") {
        assert_eq!((owner, &*member), ("tls", "a.b"));
    }
    // MIG-SPLIT-END

    for (n, name) in ["MIG-SYNTAX", "MIG-SPLIT"].into_iter().enumerate() {
        assert_eq!(rust_block(MIGRATING, 25 + n), marked(name), "{name}");
    }
    Ok(())
}

// --- a provider's form ----------------------------------------------------

/// The provider the page shows is the example library's own, as compiled.
#[test]
fn the_forms_page_shows_the_example_provider() {
    assert_eq!(
        rust_block(FORMS, 0),
        marked_in(DERIVED_GREETER, "FORM-PROVIDER")
    );
}

#[test]
fn the_forms_page_reads_a_provider_s_form() -> Result<(), Box<dyn core::error::Error>> {
    use greeter_kind::Greeter;
    use guatiao::library::Registry;

    let mut registry = Registry::new("form-host", "1.0");
    registry.load_file(&derived_greeter())?;

    // FORM-HOST-BEGIN
    use guatiao::schema::SchemaRef;
    use guatiao::{Map, Value};
    use guatiao_intake::{FormRef, PROVIDER_FORM_KEY, check, is_visible, layout};

    let offer = registry
        .offer::<dyn Greeter>("derived_greeter_shouter")
        .ok_or("nothing is filed under that key")??;
    let schema = offer.config_schema().and_then(SchemaRef::new);
    let form = offer
        .meta()
        .and_then(|meta| meta.get(PROVIDER_FORM_KEY))
        .and_then(FormRef::new);

    if let (Some(schema), Some(form)) = (schema, form) {
        // A form is data a library wrote: check it before showing it.
        check(schema, form)?;
        for group in layout(schema, form) {
            let title = group.section.map_or("", |s| s.label());
            let keys: Vec<&str> = group.fields.iter().map(|p| p.field.key()).collect();
            println!("{title}: {keys:?}");
        }
        let mut values = Map::new();
        values.set("exclaim", false);
        let shown = is_visible(schema, form, "marks", &Value::from(values))?;
        assert!(!shown, "`marks` waits for `exclaim`");
    }
    // FORM-HOST-END

    assert_eq!(rust_block(FORMS, 1), marked("FORM-HOST"));
    Ok(())
}

/// The configuration page's type, at module level as a program declares
/// it, with the `std` paths a program writes.
#[allow(clippy::std_instead_of_core, clippy::std_instead_of_alloc)]
mod configuration_page {
    // CONFIG-TYPE-BEGIN
    use std::collections::BTreeMap;
    use std::net::{IpAddr, SocketAddr};
    use std::path::PathBuf;

    use guatiao::{FromValue, Schema, ToValue};
    use guatiao_intake::Form;

    /// The certificate the daemon presents.
    #[derive(ToValue, FromValue, Schema, Debug, PartialEq)]
    #[map(untagged, rename_all = "lowercase")]
    pub enum Tls {
        /// The machine's own identity.
        Identity,
        /// A certificate and its key, from files.
        Files { certificate: PathBuf, key: PathBuf },
    }

    #[derive(ToValue, FromValue, Schema, Form, Debug, PartialEq)]
    #[form(section(id = "net", label = "Network"))]
    pub struct Daemon {
        /// Where to listen.
        #[schema(section = "net")]
        #[form(placeholder = "0.0.0.0:7000")]
        pub listen: SocketAddr,
        /// The address to advertise, when it is not the one listened on.
        #[schema(section = "net")]
        pub advertise: Option<IpAddr>,
        pub tls: Tls,
        /// Where state is kept.
        #[map(default = PathBuf::from("/var/lib/daemon"))]
        pub state: PathBuf,
        /// Each plugin's own settings, which the plugin describes.
        #[map(default, with = guatiao_serde::adapt::object)]
        pub plugins: BTreeMap<String, toml::Table>,
    }
    // CONFIG-TYPE-END
}

#[test]
fn the_configuration_page_reads_and_describes_a_daemon() -> Result<(), Box<dyn core::error::Error>>
{
    use configuration_page::{Daemon, Tls};

    let text = String::from(
        "listen = \"0.0.0.0:7000\"\n\
         tls = { certificate = \"/etc/ssl/d.pem\", key = \"/etc/ssl/d.key\" }\n\
         [plugins.scaler]\n\
         factor = 1.5\n",
    );

    // CONFIG-READ-BEGIN
    use anycfg::{Formats, Options};
    use guatiao::schema::SchemaRef;
    use guatiao::schema::validate::validate_map;
    use guatiao::{Alloc, FromValue, Schema, Value};
    use guatiao_serde::Presentation;

    // guatiao-serde's `anycfg` feature registers the formats the build has, TOML,
    // JSON and YAML, as codecs over a value. The rules are the caller's: here a
    // `.cfg` file names its format on its first line, and is TOML without one.
    let mut formats = Formats::<Value>::new();
    guatiao_serde::anycfg::register(&mut formats, Presentation::new())?;
    formats.register_auto(["cfg"], "toml")?;
    let value = formats.from_str(&text, Options::new().name("daemon.toml"))?;

    // The schema refuses what the type does not declare, a misspelled key
    // included, naming the key; reading alone would skip it.
    let schema = Daemon::schema()?;
    validate_map(SchemaRef::new(&schema).ok_or("not a schema")?, &value)?;

    let daemon = Daemon::from_value(&value)?;
    // CONFIG-READ-END
    assert_eq!(daemon.listen.port(), 7000);
    assert!(matches!(daemon.tls, Tls::Files { .. }));
    assert_eq!(daemon.state, std::path::PathBuf::from("/var/lib/daemon"));
    assert_eq!(daemon.plugins["scaler"]["factor"].as_float(), Some(1.5));

    // CONFIG-DESCRIBE-BEGIN
    use guatiao_intake::{FormRef, Screen, check};
    use guatiao_serde::text::json;

    let schema = Daemon::schema()?;
    let form = Daemon::form(Alloc::rust())?;
    check(
        SchemaRef::new(&schema).ok_or("not a schema")?,
        FormRef::new(&form).ok_or("not a form")?,
    )?;

    // The schema is a JSON Schema: an editor that reads one completes and
    // checks the file as it is written.
    let document = json::to_string_pretty(&schema, Presentation::new())?;
    // CONFIG-DESCRIBE-END
    assert!(document.contains("\"anyOf\""));

    assert_eq!(rust_block(CONFIGURATION, 0), marked("CONFIG-TYPE"));
    assert_eq!(rust_block(CONFIGURATION, 1), marked("CONFIG-READ"));
    assert_eq!(rust_block(CONFIGURATION, 2), marked("CONFIG-DESCRIBE"));
    Ok(())
}

#[test]
#[allow(clippy::std_instead_of_core)]
fn the_configuration_page_s_with_module_converts_a_field() -> Result<(), Box<dyn core::error::Error>>
{
    use guatiao::{FromValue, Schema, ToValue};

    // CONFIG-WITH-BEGIN
    mod millis {
        use std::time::Duration;

        use guatiao::schema::KindBuilder;
        use guatiao::{Alloc, FromValue, MapError, Schema, ToValue, Value, ValueError};

        pub fn to_value_in(timeout: &Duration, alloc: Alloc) -> Result<Value, ValueError> {
            let ms = u64::try_from(timeout.as_millis()).map_err(|_| ValueError::OutOfRange)?;
            ms.to_value_in(alloc)
        }

        pub fn from_value(value: &Value) -> Result<Duration, MapError> {
            u64::from_value(value).map(Duration::from_millis)
        }

        pub fn kind(alloc: Alloc) -> KindBuilder {
            u64::kind(alloc).description("milliseconds")
        }
    }

    #[derive(ToValue, FromValue, Schema)]
    struct Retry {
        #[map(with = millis)]
        timeout: std::time::Duration,
    }
    // CONFIG-WITH-END

    let retry = Retry {
        timeout: std::time::Duration::from_millis(1500),
    };
    let value = retry.to_value()?;
    let map: &guatiao::Map = (&value).try_into()?;
    assert_eq!(u64::from_value(map.required("timeout")?)?, 1500);
    assert_eq!(Retry::from_value(&value)?.timeout, retry.timeout);
    let schema = Retry::schema()?;
    let s = guatiao::schema::SchemaRef::new(&schema).ok_or("not a schema")?;
    assert_eq!(
        s.find("timeout").ok_or("no field")?.description(),
        "milliseconds"
    );

    assert_eq!(rust_block(CONFIGURATION, 3), marked("CONFIG-WITH"));
    Ok(())
}

#[test]
fn the_configuration_page_s_serde_fields_convert() -> Result<(), Box<dyn core::error::Error>> {
    // CONFIG-SERDE-BEGIN
    use guatiao::{FromValue, Map, Schema, ToValue};
    use guatiao_serde::Serde;

    #[derive(ToValue, FromValue, Schema)]
    pub struct Plugin {
        #[map(with = guatiao_serde::adapt::any)]
        pub extra: toml::Value,
        pub settings: Serde<toml::Table, Map>,
    }
    // CONFIG-SERDE-END

    // CONFIG-SERDE-WITH-BEGIN
    mod plugin_settings {
        pub use guatiao_serde::adapt::{from_value, to_value_in};

        pub fn kind(alloc: guatiao::Alloc) -> guatiao::schema::KindBuilder {
            guatiao::schema::KindBuilder::any_in(alloc).description("read by the plugin")
        }
    }
    // CONFIG-SERDE-WITH-END

    #[derive(ToValue, FromValue, Schema, Debug, PartialEq)]
    struct Settings {
        #[map(with = plugin_settings)]
        settings: toml::Table,
    }

    let table: toml::Table = "factor = 1.5\n[limits]\nmax = 10\n".parse()?;
    let plugin = Plugin {
        extra: toml::Value::Integer(3),
        settings: Serde::new(table.clone()),
    };
    let back = Plugin::from_value(&plugin.to_value()?)?;
    assert_eq!((&back.extra, &back.settings.0), (&plugin.extra, &table));
    let settings = Settings { settings: table };
    assert_eq!(Settings::from_value(&settings.to_value()?)?, settings);
    let schema = Settings::schema()?;
    let s = guatiao::schema::SchemaRef::new(&schema).ok_or("not a schema")?;
    assert_eq!(
        s.find("settings").ok_or("no field")?.description(),
        "read by the plugin"
    );
    assert_eq!(rust_block(CONFIGURATION, 4), marked("CONFIG-SERDE"));
    assert_eq!(rust_block(CONFIGURATION, 5), marked("CONFIG-SERDE-WITH"));
    Ok(())
}

#[test]
fn the_configuration_page_s_described_type_makes_a_schema_a_form_and_a_value()
-> Result<(), Box<dyn core::error::Error>> {
    // CONFIG-DESCRIBED-BEGIN
    use coqui_builder::Describe;
    use guatiao::schema::SchemaRef;
    use guatiao::{Alloc, Map, Value};
    use guatiao_builder::{from_value_over, schema};

    #[derive(Describe, Debug, PartialEq)]
    struct Listener {
        host: String,
        #[map(default = 8080)]
        port: u16,
    }

    let document = schema(&Listener::description())?;
    let form = guatiao_intake::for_schema(
        SchemaRef::new(&document).ok_or("not a schema")?,
        Alloc::rust(),
    )?;

    let mut value = Map::new();
    value.set("port", 9000u16);
    let listener = from_value_over(
        Listener {
            host: "h".into(),
            port: 1,
        },
        &Value::from(value),
    )?;
    // CONFIG-DESCRIBED-END
    assert_eq!(
        listener,
        Listener {
            host: "h".into(),
            port: 9000
        }
    );
    assert!(
        guatiao_intake::check(
            SchemaRef::new(&document).ok_or("not a schema")?,
            guatiao_intake::FormRef::new(&form).ok_or("not a form")?,
        )
        .is_ok()
    );

    assert_eq!(rust_block(CONFIGURATION, 6), marked("CONFIG-DESCRIBED"));
    Ok(())
}

#[test]
#[allow(clippy::std_instead_of_alloc)]
fn the_configuration_page_s_rest_field_takes_the_undeclared_keys()
-> Result<(), Box<dyn core::error::Error>> {
    // CONFIG-REST-BEGIN
    use guatiao::{FromValue, Map, Schema, ToValue, Value};
    use std::collections::BTreeMap;

    #[derive(Debug, PartialEq, ToValue, FromValue, Schema)]
    struct Plugin {
        name: String,
        #[map(rest)]
        settings: BTreeMap<String, u32>,
    }

    let mut table = Map::new();
    table.set("name", "gzip");
    table.set("level", 6u32);
    let plugin = Plugin::from_value(&Value::from(table))?;
    // CONFIG-REST-END
    assert_eq!(plugin.name, "gzip");
    assert_eq!(plugin.settings, BTreeMap::from([("level".to_string(), 6)]));
    assert!(Plugin::schema().is_ok());

    assert_eq!(rust_block(CONFIGURATION, 7), marked("CONFIG-REST"));
    Ok(())
}

#[test]
fn the_configuration_page_moves_a_renamed_setting() -> Result<(), Box<dyn core::error::Error>> {
    // CONFIG-RENAME-BEGIN
    use guatiao::{FromValue, Map, Schema, ToValue, Value};

    #[derive(Debug, PartialEq, ToValue, FromValue, Schema)]
    struct Limits {
        max_peers: u32,
    }

    // A file written while the field was called `peers`.
    let mut table = Map::new();
    table.set("peers", 8u32);

    // Before the check: the old key's value under the new one, unless the
    // file has both.
    if !table.contains_key("max_peers")
        && let Some(peers) = table.remove("peers")
    {
        table.set("max_peers", peers);
    }
    let limits = Limits::from_value(&Value::from(table))?;
    // CONFIG-RENAME-END
    assert_eq!(limits, Limits { max_peers: 8 });

    assert_eq!(rust_block(CONFIGURATION, 8), marked("CONFIG-RENAME"));
    Ok(())
}

#[test]
fn the_bridges_page_writes_lines_from_any_walk() -> Result<(), Box<dyn core::error::Error>> {
    // BRIDGE-WRITE-BEGIN
    use guatiao::value::visit::{Flat, Sink};
    use guatiao::{ToValue, ValueError, Walk};

    /// Writes any walk as `dotted.path=value` lines: a map's entries
    /// under their keys, a list's elements under their indexes.
    #[derive(Default)]
    struct Lines {
        out: String,
        path: Vec<String>,
        // Per open container: a list's next index, or `None` for a map.
        open: Vec<Option<usize>>,
    }

    impl Lines {
        fn line(&mut self, text: &str) -> Result<(), ValueError> {
            self.out.push_str(&self.path.join("."));
            self.out.push('=');
            self.out.push_str(text);
            self.out.push('\n');
            self.next();
            Ok(())
        }

        /// After an element: a list's next one goes under the next index.
        fn next(&mut self) {
            if let Some(Some(index)) = self.open.last_mut() {
                *index += 1;
                let index = index.to_string();
                if let Some(last) = self.path.last_mut() {
                    *last = index;
                }
            }
        }

        fn close(&mut self) -> Result<(), ValueError> {
            self.open.pop();
            self.path.pop();
            self.next();
            Ok(())
        }
    }

    impl Sink for Lines {
        type Error = ValueError;

        fn absent(&mut self) -> Result<(), ValueError> {
            self.next();
            Ok(())
        }
        fn null(&mut self) -> Result<(), ValueError> {
            self.line("")
        }
        fn bool(&mut self, value: bool) -> Result<(), ValueError> {
            self.line(if value { "true" } else { "false" })
        }
        fn number(&mut self, text: &str) -> Result<(), ValueError> {
            self.line(text)
        }
        fn string(&mut self, text: &str) -> Result<(), ValueError> {
            self.line(text)
        }
        fn bytes(&mut self, _bytes: &[u8]) -> Result<(), ValueError> {
            Err(ValueError::WrongKind)
        }
        fn list_begin(&mut self, _len: Option<usize>) -> Result<(), ValueError> {
            self.open.push(Some(0));
            self.path.push("0".into());
            Ok(())
        }
        fn list_end(&mut self) -> Result<(), ValueError> {
            self.close()
        }
        fn map_begin(&mut self, _len: Option<usize>) -> Result<(), ValueError> {
            self.open.push(None);
            self.path.push(String::new());
            Ok(())
        }
        fn key(&mut self, key: &str) -> Result<(), ValueError> {
            if let Some(last) = self.path.last_mut() {
                *last = key.into();
            }
            Ok(())
        }
        fn map_end(&mut self) -> Result<(), ValueError> {
            self.close()
        }
    }

    #[derive(ToValue)]
    struct Server {
        host: String,
        port: u16,
    }

    #[derive(ToValue)]
    struct Fleet {
        name: String,
        servers: Vec<Server>,
    }

    let fleet = Fleet {
        name: "edge".into(),
        servers: vec![
            Server {
                host: "10.0.0.1".into(),
                port: 5900,
            },
            Server {
                host: "10.0.0.2".into(),
                port: 5901,
            },
        ],
    };
    let mut lines = Lines::default();
    fleet.walk(Flat(&mut lines))?;
    assert_eq!(
        lines.out,
        "name=edge\n\
         servers.0.host=10.0.0.1\nservers.0.port=5900\n\
         servers.1.host=10.0.0.2\nservers.1.port=5901\n"
    );
    // BRIDGE-WRITE-END

    // A value walks into it the same way, and wire bytes do too.
    let mut from_tree = Lines::default();
    fleet.to_value()?.walk(Flat(&mut from_tree))?;
    assert_eq!(from_tree.out, lines.out);
    let bytes = guatiao::value::wire::to_bytes_of(&fleet)?;
    let mut from_bytes = Lines::default();
    guatiao::value::wire::Encoded(&bytes).walk(Flat(&mut from_bytes))?;
    assert_eq!(from_bytes.out, lines.out);

    assert_eq!(rust_block(BRIDGES, 0), marked("BRIDGE-WRITE"));
    Ok(())
}

#[test]
fn the_bridges_page_reads_lines_into_any_type() -> Result<(), Box<dyn core::error::Error>> {
    // BRIDGE-READ-BEGIN
    use guatiao::value::visit::{Build, MapWalker, Seed, Walker};
    use guatiao::{FromValue, FromWalk, Kinds, MapError, Number};

    /// `key=value` lines as one map. The format has no types, so each
    /// value goes to the reader as what it accepts: a number when it takes
    /// one and the text is one, else a string.
    struct Lines<'a>(&'a str);

    struct Entries<'a> {
        lines: core::str::Lines<'a>,
        value: &'a str,
    }

    struct Text<'a>(&'a str);

    impl Walker for Lines<'_> {
        fn build<B: Build>(self, build: B) -> Result<B::Out, MapError> {
            build.map(Entries {
                lines: self.0.lines(),
                value: "",
            })
        }
    }

    impl MapWalker for Entries<'_> {
        fn len_hint(&self) -> Option<usize> {
            None
        }

        fn next_key<R>(&mut self, read: impl FnOnce(&str) -> R) -> Result<Option<R>, MapError> {
            let Some(line) = self.lines.find(|line| !line.is_empty()) else {
                return Ok(None);
            };
            let (key, value) = line.split_once('=').unwrap_or((line, ""));
            self.value = value;
            Ok(Some(read(key)))
        }

        fn value_seed<S: Seed>(&mut self, seed: S) -> Result<S::Out, MapError> {
            seed.read(Text(self.value))
        }
    }

    impl Walker for Text<'_> {
        fn build<B: Build>(self, build: B) -> Result<B::Out, MapError> {
            if build.kinds().intersects(Kinds::NUMBER) && Number::is_number(self.0) {
                build.number(self.0)
            } else {
                build.string(self.0)
            }
        }
    }

    #[derive(FromValue, Debug, PartialEq)]
    struct Endpoint {
        host: String,
        port: u16,
        label: Option<String>,
    }

    let endpoint = Endpoint::from_walk(Lines("host=10.0.0.1\nport=5900\n"))?;
    assert_eq!(
        endpoint,
        Endpoint {
            host: "10.0.0.1".into(),
            port: 5900,
            label: None
        }
    );
    // BRIDGE-READ-END

    // Into a value through the same walker; text a field refuses is an error.
    let value = guatiao::Value::from_walk(Lines("host=h\nport=1\n"))?;
    assert_eq!(Endpoint::from_value(&value)?.port, 1);
    let refused = Endpoint::from_walk(Lines("host=h\nport=many\n"));
    assert!(refused.is_err());

    assert_eq!(rust_block(BRIDGES, 1), marked("BRIDGE-READ"));
    Ok(())
}

/// The `index`-th fenced `rust` block of `md`, minus doctest-hidden lines
/// (`#` alone or `# ` first).
fn rust_block(md: &str, index: usize) -> String {
    let mut found = 0;
    let mut inside = false;
    let mut out: Vec<&str> = Vec::new();

    for line in md.lines() {
        if !inside {
            if line.trim_end() == "```rust" {
                if found == index {
                    inside = true;
                }
                found += 1;
            }
            continue;
        }
        if line.trim_end() == "```" {
            return out.join("\n");
        }
        if line == "#" || line.starts_with("# ") {
            continue;
        }
        out.push(line);
    }
    panic!("no closed rust block number {index}");
}

/// The lines of this file between `// <name>-BEGIN` and `// <name>-END`,
/// dedented by the four spaces they carry for being inside a function; a
/// snippet nested one function deeper carries eight.
fn marked(name: &str) -> String {
    marked_in(include_str!("docs_snippets.rs"), name)
}

/// [`marked`], in another source file.
fn marked_in(source: &str, name: &str) -> String {
    let begin = format!("// {name}-BEGIN");
    let end = format!("// {name}-END");
    let mut inside = false;
    let mut lines: Vec<&str> = Vec::new();

    for line in source.lines() {
        let trimmed = line.trim_start();
        if !inside {
            inside = trimmed == begin;
            continue;
        }
        if trimmed == end {
            let indent = lines
                .iter()
                .filter(|l| !l.is_empty())
                .map(|l| l.len() - l.trim_start().len())
                .min()
                .unwrap_or(0);
            let body: Vec<&str> = lines
                .iter()
                .map(|l| if l.len() >= indent { &l[indent..] } else { *l })
                .collect();
            return body.join("\n");
        }
        lines.push(line);
    }
    panic!("the markers for {name} are missing");
}
