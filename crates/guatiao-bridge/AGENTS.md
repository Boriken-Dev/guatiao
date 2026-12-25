# guatiao-bridge — shipped API header

What every guatiao bridge to a language runtime shares: the engine trait
and its thread, manifests and stamps, the glue to guatiao's `Source`,
kinds served from their descriptions, a library's code calling a host's
objects, limits and error mapping, and value conversion checked against
shared vectors. `#![forbid(unsafe_code)]`.
Depends on `guatiao`, `guatiao-serde` (`anycfg`, `json`, `toml`) and `anycfg`
(by git revision until it is published). Manifest formats are the ones
`guatiao_serde::anycfg::register` adds to the bridge's `Formats`: TOML and
JSON always (kind descriptions are JSON, so `guatiao-serde`'s `json` is on
anyway), YAML with the `yaml` feature (off by default; `guatiao-serde`'s YAML
reader). A manifest naming a format not built in is `Found::Broken` in anycfg's words.
Every guatiao source crate turns `yaml` on.

Providers an engine declares are served through tables built from their
kinds' descriptions by a `guatiao::library::kind::Mechanism` the source is
given (`with_mechanism`); `guatiao-libffi`'s `Libffi` is one, and needs a
C build. A runtime that builds its own tables (CPython does, through
ctypes) needs none.

## Writing a bridge

A language crate implements `Engine` and `Convert`, and exports the
source with core's macro:

```rust
fn start(host: Host, settings: BridgeSettings<MySettings>) -> Result<BridgeSource<MyEngine>, ProviderError> {
    Ok(BridgeSource::pinned(host, settings, "my-engine")?)   // or ::shared for Any/Locked
}
guatiao::source!(serves = "mylang", settings = BridgeSettings<MySettings>, make = start);
```

`guatiao::source!` writes `unsafe extern "C"` code, so the crate calling
it cannot `forbid(unsafe_code)` at its root. It also declares the schema
of the settings, committed as `include/<serves>.settings.json` (start it as
`{}`, run the crate's tests with `GUATIAO_WRITE_HEADER=1` to write it); an
engine with no settings of its own names `NoSettings`.

## `Engine`

```rust
pub trait Engine: 'static {
    type Library: Clone + Send + Sync + 'static;     // the engine's key for an opened library
    type Settings: Schema + FromValue + Clone + Send + Sync + 'static; // its own keys; NoSettings for none
    const THREADS: ThreadModel;                       // Any | Locked | Pinned
    const MANIFESTS: ManifestFormat;
    fn start(config: &Config<Self::Settings>) -> Result<Self, BridgeError>;            // on the thread it is called from
    fn stack_size(config: &Config<Self::Settings>) -> Option<usize>;                // Pinned thread's stack; default: None
    fn version_of(&self, m: &Manifest) -> Result<String, BridgeError>; // default: refused
    fn host(&self, host: Host);                                         // default: ignored; told just before each open; may be scoped (`Registry::scope_source`), so keep it per library, never replaced by a later open's
    fn open(&self, m: &Manifest, version: &str) -> Result<Opened<Self::Library>, BridgeError>;
    fn call(&self, lib: &Self::Library, call: &mut Call) -> Result<Reply, ProviderError>; // default: UNSUPPORTED
    fn release(&self, lib: &Self::Library, object: u64);                // default: nothing
    fn create(&self, lib: &Self::Library, provider: &str, config: &Value)
        -> Result<u64, ProviderError>;                                  // default: UNSUPPORTED
    fn destroy(&self, lib: &Self::Library, instance: u64);              // default: nothing
    fn available(&self, lib: &Self::Library, provider: &str) -> Result<(), String>; // default: Ok
    fn notes(&self) -> Vec<Note>;                                      // default: none
    fn close(&self, lib: Self::Library);
}
pub enum Opened<L> {
    Built { library: L, descriptor: LocalLibrary<'static> },   // the engine built its own tables
    Described { library: L, providers: Vec<Provided> },        // the bridge builds them (with_mechanism)
}
Provided::new(id).name(n).serves(kind, ["slot", ..]).meta(map)
    .config(schema)          // built from a configuration: create/destroy served
    .instances_only()        // no default instance (needs config)
    .may_be_unavailable()    // available served: a host asks Engine::available
```

- **`ThreadModel`**: `Any` (thread-safe, called at once), `Locked` (the
  engine serialises itself, as CPython's GIL), both through
  `BridgeSource::shared` (needs `E: Send + Sync`); `Pinned` through
  `BridgeSource::pinned(host, settings, thread_name)`, which starts `E::start` on a
  thread it owns for the life of the source: calls from other threads
  are queued and waited for; a call made **on** that thread (the engine
  calling one of its own providers through the host) runs there and then.
  A call that waits a long time calls `guatiao_bridge::yield_calls()`
  between looks (below). A `Pinned` engine need not be `Send`. Its thread's stack is
  `E::stack_size(&config)` bytes (`None`, the default: the platform's):
  reserved address space, used only as deep as the engine goes (on Linux
  the reservation counts toward the commit limit, and one larger than
  memory and swap is refused). A size the system will not reserve refuses
  the source, `Unavailable` (`GUATIAO_ERR_UNSUPPORTED`).
- **Every method takes `&self`**, and is re-entered when the engine calls
  itself through the host.
- **A panic** in any call is caught; it answers `EngineGone`
  (`GUATIAO_ERR_INTERNAL`) and the engine carries on.
- `Built` (CPython): the engine keeps what the descriptor points into
  until `close`. `Described`: a provider's ctx is its position; a slot left
  out of `serves` is null in the table, so the caller runs the kind's
  default; a required one left out refuses the library, naming the slot;
  a kind with no description given refuses it too.
- **Instances** (`Provided::config(schema)`): a host's
  `Offer::instantiate(&config)` checks `config` against `schema`, then
  reaches `Engine::create(lib, provider_id, config)`; the id it answers is
  what the instance's slots name as `Target::Instance(id)`, and dropping
  the instance's last owner reaches `Engine::destroy(lib, id)` once. The
  provider stays callable as itself (`Target::Provider`) unless
  `instances_only()`, which offers no default instance; `instances_only()`
  without `config` refuses the library.
- **Availability** (`Provided::may_be_unavailable()`): every
  `available()`/`why_not` a host asks reaches `Engine::available(lib,
  provider_id)` on the engine's thread, never cached; `Err(words)` is the
  reason the host reads. Every distinct reason is kept until the library
  closes: answer with stable words. Without it a provider is available.

## A call (`Described`)

```rust
pub struct Call { pub args: Vec<CallArg>, .. }      // target(), kind(), slot(), slot_description(), method()
pub enum Target { Provider(String), Object(u64), Instance(u64) }   // #[non_exhaustive]
pub enum CallArg { Value(Value), Lent(Value), Buffer(Vec<u8>),
                   Object(RawObject), LentObject(LentHandle) }      // guatiao::library::kind's
pub enum Reply { Nothing, Value(Value), Object { kind: String, id: u64 }, Handed(RawObject) }
```

- **Arguments are owned**, so a call crosses to an engine thread:
  scalars, text and bytes as values, a borrowed tree **copied**, a taken
  one moved. A `Lent` tree and a `Buffer` are written back over the
  caller's after the call (a lent map left as something else is
  `GUATIAO_ERR_WRONG_KIND`). A `LentHandle` is callable until the call
  returns, then answers `GUATIAO_ERR_GONE`.
- **A float that is not finite** has no value to cross as:
  `GUATIAO_ERR_BAD_VALUE`.
- **A `Reply::Value`** is narrowed to the slot's answer by core
  (`FromValue`, exact): a number that does not fit is refused.
- **`Reply::Object { kind, id }`**: an object the engine holds. Its table
  is built when the library opens, for every object kind a provider's
  slots answer (transitively); its slots arrive as `Target::Object(id)`
  and its destruction as `Engine::release`.
- **An error in a slot that cannot fail** answers its status alone; a
  Rust caller treats that as a broken contract (it panics).

## `yield_calls`

```rust
pub fn yield_calls() -> usize   // how many queued calls it ran
```

A pinned engine runs one call at a time, so a call that waits (a script
looping until a program ends) holds every other call, a `cancel` of what it
waits for among them. `yield_calls()`, called from such a call on the engine's
thread, runs the calls queued behind it now, each to its end (up to 64), and
answers how many ran; the engine exposes it to its scripts. A call that runs
there runs **inside** the waiting one: it returns before the waiting one goes
on, and what it changes the waiting one finds changed. Only calls into a
library run (a slot, creating or dropping an instance, `available`);
`open`, `close`, `version_of` and `notes` wait until no call is open. It
runs nothing, and answers 0, off an engine's thread and when eight calls
already wait inside one another. An engine that never calls it behaves as
before.

## `BridgeSource<E>`

`impl Source`. `shared(host, settings)`, `pinned(host, settings, thread)` (`settings` a
`BridgeSettings<E::Settings>`; `host`
the one `make` was given: the kind documents are read through it),
`with_mechanism(Arc<dyn Mechanism>)` (serve `Opened::Described`; without
one such a library is refused, `Unavailable`), `config()`, `kinds()`,
`threads()`, `run(|e| ..)` (reach the engine where its thread model says;
`T: Send + 'static`).

- **list**: every manifest of the engine's type in `dirs` (and their
  immediate subdirectories) and `manifests`, each once, in path order. Runs no code
  except `version_of` for a manifest without `version`. A manifest that
  does not parse is listed under its path; one whose version cannot be
  read, under its id with no kinds: opening either says why.
- **open**: `GUATIAO_ERR_NOT_FOUND` for an id no longer listed;
  `GUATIAO_ERR_BAD_VALUE` with the engine's or the manifest's words.
- **close**: by the stamp the id was listed under; `Engine::close`.
- **A library's own files are read through the host**: every manifest is
  read through the host that lists or opens it (`Host::read_file`), and an
  engine reads its library's code, the modules it imports and any file
  beside it with `manifest.read_file(path) -> Result<Buffer, BridgeError>`,
  never by the path. Under the host registry's verified loading each is
  shown to its check first (`Role::File`) and the bytes answered are the
  ones to interpret; a refusal is `BridgeError::Refused { path, why }`
  (`GUATIAO_ERR_REFUSED`), a refused manifest is listed broken in the
  check's words, and either way the refresh reports them for that library.
- **notes**: `Engine::notes`, asked after every listing where the
  engine's calls run: what the engine wants its host to see that is
  neither a refusal nor a skip (`guatiao::library::Note`), the whole set
  each time; a refresh tells each the first time it appears. An engine
  that cannot be reached is a refusal.

## Settings (`BridgeSettings<S>`)

The source declares one schema: the keys every bridge shares, with the
engine's own `S` (`Engine::Settings`, `#[map(flatten)]`) beside them. A host
reads it before the file is mapped; a configuration that does not fit, a key
no one declares included, is refused before the source runs. The table is
rendered from the schema, not written by hand: read it with
`Registry::source_file_settings`.

| key | holds |
| --- | --- |
| `dirs`, `manifests` | lists of paths: the source reads libraries from there and runs their code |
| `kinds` | kind description documents to load (`Kinds::load`, through `config.host()`) |
| `limits` | `LimitsSettings`: `operations`, `memory`, `time_ms`, `depth`, whole numbers, each optional, none set by default |
| the engine's | `S`'s fields |

`Config<S>` is `BridgeSettings<S>` read into paths and `Limits`, with the
engine's own settings under `config.engine()`. `BridgeSettings::from_map(&map)`
reads a map as a registry does (checked against the schema, then decoded),
for a Rust host that starts a `BridgeSource` itself.

`kinds` here is a list of **paths** of description documents, read when the
source starts (an unreadable one refuses the source); a manifest's `kinds`
is a different key, the kind names its providers serve. Manifest naming and
versions (of the manifests with one id the highest `(major, minor)` in the
name is served, each other refused naming it), every reason a refresh
can refuse a library, and what the configuration's `kinds` does are written
up in `docs/language-bridges.md`, "Many providers from one source"
(<https://github.com/Boriken-Dev/guatiao/blob/main/docs/language-bridges.md>).

A key holding anything but a list of text, or one the schema does not
declare, is `GUATIAO_ERR_BAD_VALUE`. `text_list(&map, key)` reads a list of
text out of a map, for what an engine reads from a manifest.
`Config::reading_through(host)` is the same configuration reading through
`host` (what `BridgeSource` does); `config.host()` answers it, `None` for one
built with `from_settings` alone. An engine's `start` loads its kinds with
`kinds.load(path, config.host())`.

## Manifests (`manifest`)

```rust
pub struct ManifestFormat { pub serves, pub id_key, pub code_extensions, pub skip_dirs }
manifest::TYPES = ["python", "js", "lua", "wasm", "rhai", "julia", "remote"]
manifest::find(&format, dirs, files, host: Option<Host>) -> Vec<Found>
manifest::read(&format, path, host: Option<Host>) -> Option<Found>   // through host.read_file when Some
manifest::content_stamp(&bytes) -> String   // FNV-1a 64-bit, 16 hex digits
manifest::escapes_library(name) -> Option<&'static str>   // why a name joined onto `paths` could leave them
Manifest: path() id() version() kinds() paths() stamp() table() read_file(path)
Found::{Library(Manifest), Broken { path, stamp, why }}
```

A manifest is a file named `<name>.guatiao[.<major>[.<minor>]]` (`<name>` not
empty, ASCII digits; `x.guatiao.bak`, `x.guatiao.1.2.3`, `x.guatiao.cfg` are not
manifests). Its first line `#!toml|json|yaml` names the format and is removed (one
UTF-8 BOM skipped first); else TOML. A key repeated in one table or object is
refused in every format: the manifest is `Found::Broken`. The file name never
chooses the format, and a
file listed in `files` is read whatever it is called. A stated `version`'s major
(and minor, when the name has one) must equal the name's, else the manifest is
`Found::Broken` naming both; with no `version` the name is not checked. `type` (required, text)
names the source that serves it, `serves`: a manifest of another type
in `TYPES` is passed over without a word (`read` answers `None`), and
one with no `type`, or a type neither in `TYPES` nor the format's own,
is `Found::Broken`. `id_key` (required, text; a dotted name or a relative path of plain
components, since an engine joins it onto `paths`: an absolute path, a `..` component, `:` or
`\` is `Found::Broken`), `version` (optional), `kinds`, `paths`
(default `["."]`, made absolute, not canonical). Stamp: `content_stamp`
of the manifest's bytes, `:`, the newest modification time of a code file under
its paths (at most 10 000 files, 8 levels, `skip_dirs` skipped); a
format with no `code_extensions` walks nothing, its stamp the manifest's
bytes alone. `remote` is guatiao-source-remote's: a peer, not a library.

## A library's code calling a host's object

What an engine needs when a script calls a slot of an object (or a
provider) the host gave it. The engine reads its own values; the rest is
here, so every engine refuses alike.

```rust
pub enum Held { Provider(DescribedRemote), Object(Option<RawObject>), Lent(LentHandle) }
held.call(&caller, slot, args) -> Result<Answer, ProviderError>
held.hand_back(&caller, kind) -> Result<RawObject, ProviderError>   // a script answering it
held.argument::<T, B, O>(&caller, kind, pass, home: O, what) -> Result<PreparedArg<T, B, O>, String>
held.put_back(object)                                               // after a lend
held.generations(&caller) -> Result<usize, ProviderError>   // how many the table declares; GONE when spent
held.implements(&caller, slot) -> bool                      // fills the slot: no past its end, null or spent
pub enum PreparedArg<T = (), B = (), O = ()> { Bool, Int, Uint, Float, Str, Bytes,
    Buffer(Vec<u8>, Option<B>), Value(Option<Value>), Map, List, TakenValue, TakenMap,
    TakenList, LentValue(Value, Option<T>), LentMap(..), LentList(..),
    Object(Option<RawObject>, O), LentOwned(Option<RawObject>, O), LentPassed(LentHandle) }
PreparedArg::scalar(Reading, shown, Scalar, what) -> Result<Self, String>
PreparedArg::tree(value, Tree, Pass, home: Option<T>, what) -> Result<Self, String>
PreparedArg::with_args(&mut [Self], |args: Vec<Arg>| ..) -> R
pub trait ObjectHome { fn give_back(self, object: RawObject); }
pub struct PreparedArgs<T, B, O: ObjectHome>   // Deref/DerefMut to [PreparedArg<T, B, O>]
PreparedArgs::with_capacity(n) -> Self;  args.push(arg)
pub enum Reading { Bool(bool), Int(i64), Float(f64), Exact(String), Other }
```

- `T` is where a lent tree is written back after the call, `B` where a
  buffer is, `O` the handle a taken object came out of, `()` for what an
  engine has none of.
- **`PreparedArgs`** holds a call's arguments: build them into it, call
  through `with_args` (it derefs to the slice), write lent trees and
  buffers back from it, and drop it. On drop, every object taken out of a
  handle that the callee did not take over goes back to its `O` through
  `ObjectHome::give_back` (which the engine implements, usually with
  `Held::put_back`): one lent for the call, and one handed over to a call
  refused before it ran, at a later argument or anywhere else. So a refused
  call or a failed write-back leaves the script's handle as it was. An `O`
  that cannot take it back drops it, and so destroys it.
- **`with_args`** runs the call with the arguments as core takes them:
  what is handed over is taken out of the slice, the rest stays for the
  engine to write back and `PreparedArgs` to give back. A lent object
  passed on is lent for as long as its own lend lasts.
- **Refusals** are text (`what` names the argument: `` `greet`'s argument
  `name` ``); the engine raises them as its own (`GUATIAO_ERR_BAD_VALUE`
  for every engine here). A whole number reads from an integer, a float
  that is one and below 2^64 in size, or exact text; past the slot's
  type it is `` {what}: {n} does not fit ``; a fraction is
  `` {what}: 1.5 is not a whole number ``. A map or list argument must be
  one (`` {what} is a map ``).
- `Held::call` on an object handed on or closed is `GUATIAO_ERR_GONE`;
  `hand_back` refuses a lent object or a provider
  (`GUATIAO_ERR_WRONG_KIND`), and an object of another kind:
  `` an object of `k` is answered, not of `h` ``.

## Errors and limits

`BridgeError::{Config, Manifest, NotListed, Unavailable, Engine, Limit,
UnknownKind, Table, EngineGone, Refused}`; `status()` and `From<BridgeError> for
ProviderError`:

| error | status |
| --- | --- |
| `Config`, `Manifest`, `Engine`, `Table` | `BAD_VALUE` |
| `NotListed`, `UnknownKind` | `NOT_FOUND` |
| `Unavailable` | `UNSUPPORTED` |
| `Limit { Memory }` | `ALLOC` |
| `Limit { .. }`, `EngineGone` | `INTERNAL` |
| `Refused { path, why }` (the host's check refused a library's file) | `REFUSED` |

A limit's words: `stopped at its operations limit (10000)`.
`Limits::budget()` counts operations and time for an engine that keeps its
own count: `budget.spend(n)?`.

## `Kinds`

`add(KindDescription)`, `add_value(&Value)` and `add_json(&str)` (a
document or one kind), `load(path, host: Option<Host>)` (through
`host.read_file` when `Some`), `get(name)`, `names()`. The same
description twice is a no-op; two different ones of one name are refused.

`document(served) -> Result<String, BridgeError>`: the kinds named, each
followed by the object kinds its slots take or answer (in slot order,
transitively, every kind once), as compact JSON `{"kinds":[..]}`;
a name not known is left out, and none known is `""`. A described
provider carries it (`Provider::kind_descriptions()` on the host), as
`#[derive(Provider)]` does for a Rust provider.

## `Convert` and `conformance`

```rust
pub trait Convert {
    type Native<'a> where Self: 'a;
    type Error: Display;
    fn to_native<'a>(&'a self, v: &Value) -> Result<Self::Native<'a>, Self::Error>;
    fn to_value<'a>(&'a self, n: Self::Native<'a>) -> Result<Value, Self::Error>;
}
conformance::values() -> Vec<(String, Value)>                  // the shared wire vectors
conformance::round_trip(&c) -> Vec<(String, Outcome)>         // Same | Changed(Value) | Refused(String)
```

`vectors/wire.json` is a copy of the core's `tests/vectors/wire.json`,
compared byte for byte by a test.

## Gotchas

- **A call that waits for long holds the pinned engine**: its thread runs one
  call at a time, and the others queue behind it, until it calls
  `yield_calls()`. Calls that run inside it are not served in the order their
  waiting ones began: one that waits in turn holds the ones below it.
- **A pinned engine waits on itself if it waits on another thread** that
  calls back into it: a call from that thread is queued behind the job
  that is waiting. Calls the engine makes on its own thread run inline.
- **The engine thread lives while anything can call it**: the source and
  every table a library it opened still has (a handle's lease keeps
  them). Dropping the registry closes nothing, as in core.
- **Arguments are copied to cross to the engine**: a borrowed tree is
  cloned once per call, even for a `Shared` engine.
- **A required slot an engine leaves out refuses the whole library** on
  open, in words naming the provider, the slot and the kind.
- **`guatiao-libffi` builds libffi from C**: see its header; the bridge
  itself builds no C.
