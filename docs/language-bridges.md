# Writing a bridge to another language

A **language bridge** makes libraries written in another language
providers that any guatiao host loads, in any language. It is a
[source](python.md#serving-python-to-any-host): a file the host adds once,
whose libraries are that language's modules, listed without running them,
opened when they appear or change, and closed once nothing holds them.
`guatiao-source-py` is one for Python, [`guatiao-source-lua`](lua.md) one for Lua,
`guatiao-source-js` is QuickJS as one, serving libraries written as the Node
binding's providers ([JavaScript without Node](js.md)), and
`guatiao-source-wasm` one for WebAssembly modules compiled from any language
([providers compiled to WebAssembly](wasm.md#providers-compiled-to-webassembly)),
and `guatiao-source-julia` one for Julia packages
([serving Julia to any host](julia.md#serving-julia-to-any-host)).
`guatiao-bridge` is what every such bridge shares, so a bridge for a new
language is its runtime and its value conversion, and nothing else.
The Rhai source ([rhai.md](rhai.md)) is a worked example of a pinned
engine with limits.

## The pieces

| piece | what it does |
| --- | --- |
| `Engine` | the runtime: start from the host's configuration, open the library a manifest describes, answer calls into it, close it |
| `ThreadModel` | where the runtime may be called from |
| `manifest` | libraries described without running them, and the stamps that tell a refresh they changed |
| `BridgeSource` | the engine as guatiao's `Source`: what the bridge's file serves |
| `Kinds` | kinds known from their descriptions (`<crate>.kinds.json`) |
| `Limits`, `BridgeError` | what a library's code may use, and the status every refusal crosses as |
| `Convert`, `conformance` | the runtime's values both ways, checked against the shared vectors |

## An engine

```rust
use guatiao::library::{Host, ProviderError};
use guatiao::Map;
use guatiao_bridge::{BridgeError, BridgeSettings, BridgeSource, Call, CallArg, Config, Engine,
                     Manifest, ManifestFormat, NoSettings, Opened, Provided, Reply, ThreadModel};

struct Toy { /* the runtime */ }

impl Engine for Toy {
    type Library = u64;                         // the engine's key for an open library
    type Settings = NoSettings;                 // the keys it reads beside the shared ones
    const THREADS: ThreadModel = ThreadModel::Pinned;
    const MANIFESTS: ManifestFormat = ManifestFormat {
        serves: "toy",                          // type = "toy" in greeters.guatiao
        id_key: "module",                       // module = "greeters": the library's id
        code_extensions: &["toy"],              // what a stamp follows
        skip_dirs: &[],
    };

    fn start(config: &Config<NoSettings>) -> Result<Toy, BridgeError> { /* .. */ }

    fn open(&self, manifest: &Manifest, version: &str) -> Result<Opened<u64>, BridgeError> {
        // Read the module through the host, never by its path, run it,
        // then say what it serves:
        let code = manifest.read_file(&Path::new(&manifest.paths()[0]).join("greeters.toy"))?;
        Ok(Opened::Described {
            library: 1,
            providers: vec![Provided::new("greeters_hello").serves("greeter", ["greet", "check"])],
        })
    }

    fn call(&self, library: &u64, call: &mut Call) -> Result<Reply, ProviderError> {
        match call.method() {
            "greet" => { /* call.args[0] is the name, as a value */ }
            _ => {}
        }
        /* .. */
    }

    fn close(&self, library: u64) { /* drop the module */ }
}
```

The bridge's file exports it with core's macro, which writes the
`guatiao_source` entry any host adds:

```rust
fn start(host: Host, settings: BridgeSettings<NoSettings>)
    -> Result<BridgeSource<Toy>, ProviderError>
{
    Ok(BridgeSource::pinned(host, settings, "toy")?)
}
guatiao::source!(serves = "toy", settings = BridgeSettings<NoSettings>, make = start);
```

The settings are a type, `BridgeSettings<S>`: the keys every bridge shares
and the engine's own `S` (`Engine::Settings`) beside them. The file
declares their schema, committed as `include/toy.settings.json` (start it as
`{}` and run the crate's tests with `GUATIAO_WRITE_HEADER=1` to write it),
so a host reads the keys before it maps the file and refuses a
configuration that does not fit, a key the schema does not declare
included. A source file that declares no settings is refused.

`guatiao::source!` serves any `Source`, not only a bridge's:
[`examples/source_library`](https://github.com/Boriken-Dev/guatiao/tree/main/examples/source_library)
is a source written in Rust that a Rust host and a C host add.

### Where it is called from

| `ThreadModel` | the runtime | started with |
| --- | --- | --- |
| `Any` | is thread-safe: called from any thread, at once | `BridgeSource::shared` |
| `Locked` | serialises itself (CPython's GIL): called from any thread, a call waits on its lock | `BridgeSource::shared` |
| `Pinned` | lives on one thread (Lua, QuickJS, Rhai): the bridge starts it there; a call from another thread is queued and waited for, and a call it makes into itself through the host runs there and then | `BridgeSource::pinned` |

A pinned runtime need not be `Send`: it is created on its thread and
never leaves it. A runtime that recurses on the native stack asks for
that thread's stack with `Engine::stack_size(config)`, from the limits
it was given: the size is reserved, and memory is used only as deep as
the runtime goes.

## Manifests and stamps

A library is a manifest, a small file named `<name>.guatiao` (or
`<name>.guatiao.<major>[.<minor>]`) beside its code, TOML unless a `#!json`
or `#!yaml` first line says otherwise (a bridge always reads JSON, and YAML when guatiao-bridge
is built with its `yaml` feature, which guatiao's own sources do)
([the format](encodings.md#a-library-manifest)):

```toml
type = "toy"                     # the format's `serves`: the source that reads it
module = "greeters"              # the format's id key: the library's id
version = "1.0.0"                # optional: else Engine::version_of reads it from the code
kinds = ["greeter"]              # every kind its providers serve
paths = ["."]                    # where its code is, relative to this file
```

The host's configuration names where they are. The table is the shared
part of the schema the source declares (`Registry::source_file_settings`
answers the whole of it):

| key | holds |
| --- | --- |
| `dirs` | directories whose manifests, and those of their immediate subdirectories, are libraries |
| `manifests` | manifest files |
| `kinds` | kind description documents |
| `limits` | `{"operations": n, "memory": bytes, "time_ms": n, "depth": n}`, each optional, none set by default |
| the engine's own | `Engine::Settings` (`guatiao-source-py`'s `paths`) |

What is found under `dirs` and `manifests` runs as code in the source; the
registry tells a host that gives a setting at other than its default with a
note on the source's first refresh, and `schema::differences` lists them for
a host that applies its own profile.

A source lists the manifests of its own type and passes over those of
guatiao's sources (`manifest::TYPES`: `python`, `js`, `lua`, `wasm`,
`rhai`, `julia`); one with no `type`, or a type that is neither, is listed and
refused when opened. A bridge of your own picks a type no other source
uses, as `guatiao::source!` names it; guatiao's sources report its
manifests as naming none of theirs, so keep its libraries in directories
of their own.

A refresh lists the manifests, running nothing; the stamp of each is the
manifest's content and the newest modification of a code file under its
paths. A new stamp opens the new build first and retires the old one,
which closes once nothing holds it: an edit is served at the next
refresh while an instance taken from the old build still answers. A
manifest that does not parse, or a version that cannot be read, is
listed and refused when opened, in words naming the file.

## Many providers from one source

One source file serves any number of script libraries. Each library is
its own manifest, opened, versioned, retired and closed on its own, and
each offers its own providers under ids of their own, so a host adds the
source once and drops a manifest in a directory for every library it
wants. Nothing in the source names the libraries ahead of time.

A host adds a source file, or a bridge its program carries, and refreshes:

```rust,ignore
let mut config = Map::new();
config.set("dirs", List::from_iter(["/opt/myapp/scripts"]));
config.set("kinds", List::from_iter(["/opt/myapp/greeter_kind.kinds.json"]));
registry.add_source_file(Path::new("guatiao_source_js.so"), &config)?;
// or, for an engine the program links, a source of its own:
//   let settings = BridgeSettings::from_map(&config)?;
//   let source = BridgeSource::<JsEngine>::pinned(host, settings, "guatiao-source-js")?
//       .with_mechanism(Arc::new(Libffi));
//   registry.add_source("scripts", source)?;
for refused in registry.refresh().refused {
    eprintln!("{}: {:?}: {}", refused.source, refused.id, refused.reason);
}
```

The provider ids a library offers come from its engine: `<library
id>_<name>` in [JavaScript](js.md) and [Rhai](rhai.md), where the script
names each provider. The library id is the manifest's id key (`module`,
and `name` for JavaScript), so two manifests with the same id are one
library, as below.

### Manifest names and versions

A manifest is named `<name>.guatiao`, `<name>.guatiao.<major>` or
`<name>.guatiao.<major>.<minor>`. `<name>` is not empty and may hold dots
(`a.b.guatiao.3`); a number is ASCII digits (`.02` is allowed, `.x`, `.2.1.3`
and `.bak` are not manifests). Case matters: `.GUATIAO` is not one. A
directory scan reads only names of this form, and a file named in
`manifests` is read whatever it is called.

The first line of the file may name the format: `#!toml`, `#!json` or
`#!yaml` (one byte order mark before it is skipped), else it is TOML. The
file's name never chooses the format. JSON is always read, and YAML when
guatiao-bridge is built with its `yaml` feature, which every
guatiao source is. A repeated key in one table is refused in every
format. `type` is required and names the source that serves the library
(`python`, `js`, `lua`, `wasm`, `rhai`).

The numbers in the name are checked, and they choose between manifests:

- When the manifest states a `version`, its major must be the name's major,
  and its minor the name's minor when the name has one. `1.0.0` in
  `a.guatiao.1` and `2.7.1` in `a.guatiao.2.7` agree; `3.0.0` in
  `a.guatiao.2` does not, and the manifest is refused naming both. With no
  `version`, or no numbers in the name, nothing is compared.
- Manifests that name one library id are one library, and the source serves
  the one with the highest `(major, minor)` in its name, compared as numbers
  (`a.guatiao.10` over `a.guatiao.2`, `a.guatiao.2.1` over `a.guatiao.2`). A
  name with no numbers is lowest, a missing minor counts as 0, and of
  `a.guatiao.2` and `a.guatiao.2.0` the one stating more numbers wins. Each
  other is refused, once, naming the one served (``a.guatiao.1: a.guatiao.2
  is served for the library id `a` ``); remove the highest and the next
  refresh serves the next. Path order never picks. To serve two versions at
  once, give them different ids.
- A library with no `version` in its manifest has its engine read it from
  the code without running it (Python reads the module's literal
  `__version__`; JavaScript the `package.json` beside the manifest). One it
  cannot read is refused when opened, and listed meanwhile with no kinds.

The registry keeps what changed: a manifest whose content, or whose newest
code file under `paths`, changed is a new build, opened before the old
one retires.

### What `refresh()` refuses

`refresh()` returns what it loaded, retired, skipped and refused. A
refused entry names the source (the file's path, or the name given to
`add_source`), the library id when there is one, and the reason: `source`,
`id` and `reason` in Rust, `{source, id?, why}` in Python. A refusal is
never fatal: the other libraries load. A library refused at its open is
not tried again until its stamp changes, so a refusal is reported once,
and an edit to the manifest or to its code under `paths` is tried at the
next refresh. The reasons, as the code words them:

Reasons that name a manifest, listed under its path as the `id`:

- A manifest that does not parse, or is not a table: the path, the
  parser's words and `at line N, column M`, never the file's text. A format
  that is not built in says so: ``this format is not built in
  (guatiao-bridge's `yaml` feature)``.
- A manifest named in `manifests` that cannot be read: the path and the
  system's words.
- `type` missing or not text: ``<path>: `type` is missing or not text: it
  names the source that serves the library (python, js, lua, wasm, rhai,
  remote)``.
- `type` that no source serves: ``<path>: `type` names none of the sources:
  python, js, lua, wasm, rhai, remote``. A source adds its own type to
  that list when it is not in it.
- The id key, `version`, `kinds` or `paths` of the wrong kind: ``<path>:
  `module` is missing or not text``, ``<path>: `version` is not text``,
  ``<path>: `kinds` is not a list of text``.
- A module that names code outside the library: ``<path>: `module` is an
  absolute path: it must name code inside the library`` (also a `..`
  component, a `:` and a `\`). The id key is joined onto `paths`, so it is a
  dotted name (`a.b`) or a relative path of plain components.
- A `version` the name's numbers contradict: ``<path>: `version` 3.0.0 does
  not agree with the 2 in the file name a.guatiao.2``.

Reasons that name a library, listed under its id:

- A version the engine cannot read: `<id>: ` and the engine's words.
- The library does not load: the engine's words, which name the library.
  An import that throws, or a provider serving a kind the manifest does not
  list: ``quickjs_greeter: the provider `hello` serves `counter`, which the
  manifest does not list``.
- A required slot the library leaves out: ``hello does not implement greet,
  which the greeter kind requires`` (each engine words it with its own
  names for the provider).
- A kind with no description in the source's `kinds`: ``no description of
  the kind `counter` was given``.
- Two manifests with one id, each but the highest-numbered: ``a.guatiao.1:
  a.guatiao.2 is served for the library id `a` ``.
- A library that opens as another id than its manifest's: ``the source
  listed `a` and opened a library that calls itself `b```.
- Described providers on a source that was given no mechanism: ``serving
  described providers needs a mechanism: give the source one with
  `with_mechanism```.
- A manifest that left the directory between the listing and the open: ``no
  manifest describes `a` now``.
- A library the registry cannot take: no providers (``<source:a> loaded
  but lists no providers, so nothing was registered``), a descriptor it
  refuses, or two providers rendering one key.

Reasons with no `id`: the source could not list, or could not tell its
notes (`the source could not list its libraries`, in its own words or
the status it answered).

A manifest of another source's type is not in the list: a source passes
over a manifest whose `type` another of guatiao's sources serves, without
a word. A directory named in `dirs` that does not exist lists nothing and
refuses nothing.

A provider id that is already registered, by another library or another
source, is not refused: its library goes on loading without it and the
refresh reports it under `skipped`, as ``its provider `a_hello` is already
registered by <the first library's path>``.

An example, one refresh over a directory with a manifest of the wrong
version, a typo in `type` and a library that does not implement a slot:

```text
<…>/guatiao_source_js.so  <…>/old.guatiao.2  <…>/old.guatiao.2: `version` 3.0.0 does not agree with the 2 in the file name old.guatiao.2
<…>/guatiao_source_js.so  <…>/typo.guatiao   <…>/typo.guatiao: `type` names none of the sources: python, js, lua, wasm, rhai, remote
<…>/guatiao_source_js.so  hello_lib          hello_lib: Hello does not implement greet, which the greeter kind requires
```

### The `kinds` of a source configuration

The source configuration's `kinds` and a manifest's `kinds` are different
things.

- A manifest's `kinds` lists the kinds its library's providers serve, by
  name. The engine checks it against what the library declares and refuses
  a provider serving a kind it does not list. The registry does not read it.
- The configuration's `kinds` is a list of **paths** of kind description
  documents (`<crate>.kinds.json`, `{"kinds": [...]}` or one kind),
  read once when the source starts. These are the descriptions the source
  builds its tables from, for a kind a script serves. Two documents with
  the same description of a kind are one; two that differ under one name
  fail the start (`two descriptions of the kind `greeter` differ (floor
  hashes …)`), and a path that cannot be read, or is not a description,
  fails it with the path and the reason, so `add_source_file` answers an
  error rather than a refresh.

A source gets its descriptions from the host alone. A kind a library
serves that has no description in `kinds` is refused when the library
opens (`no description of the kind `counter` was given`, `NOT_FOUND`); a
host adds every description of the kinds its script libraries may serve to
`kinds` before it adds the source, in Rust or through the configuration
map any binding passes. A module written with `guatiao-kind` carries the
floor hash of the description it was generated from, and the JavaScript
source refuses a library whose hash is not the host's (`the kind `greeter`
its module describes (floor hash …) is not the one the host gave (…)`):
a script does not bring a description of its own. Lua and Rhai name their
kinds in a provider's `kinds` and are served from the host's descriptions;
Python builds its tables itself and does not need the configuration's
`kinds`, though it reads them the same at start.

What a script library may reach through the host is a separate list,
named by the application with `Registry::scope_source`, and never read from
a manifest or the configuration.

### A kind that grew

A kind that grew ([encodings](encodings.md#a-kind-that-grew)) is served
from the description the source was given. The table built from it fills
every generation's word and leaves null each slot the library does not
write, so a script written before a slot was added still offers its
generation, with that slot absent; a slot the script writes that the given
description lacks is not served. A script declares no `since`: its kinds
come from the host's documents, and two documents that differ in a kind's
generations fail the start (`two descriptions of the kind `shelf` differ in
their generations`). An object a host hands a script is read under the
same rules, and a call to a slot it lacks, as a basket a host built before
the kind grew lacks `put_many`, is refused with `GUATIAO_ERR_UNSUPPORTED`
("the table ends before `put_many`, of generation 1: it was built before
the kind grew it"), which the script catches and goes on without, or asks
first: a handle in Lua, Rhai or JavaScript answers `has(name)`, whether its
table fills the slot, and `generations`, how many of the kind's
generations the table declares (`Held::implements` and
`Held::generations` for an engine of your own). Python
builds its own tables from classes marked with `@since` ([Python](python.md)).

## Kind tables

A runtime with an FFI of its own builds its tables itself, as CPython
does through ctypes, and answers `Opened::Built` with the library's
descriptor.

A runtime with none answers `Opened::Described`: each provider, the kinds
it serves and the slots it implements. The bridge builds each kind's
table from its description, every slot a closure that becomes a `Call`
into the engine. Rust cannot make a function pointer for a signature it
learns at run time, so the closures come from a mechanism the source is
given, `guatiao-libffi`'s `Libffi` over libffi:

```rust,ignore
BridgeSource::pinned(host, settings, "lua")?.with_mechanism(Arc::new(Libffi))
```

Without one, a described library is refused when opened. What the
closures do:

- **arguments arrive owned**, so a call crosses to an engine thread:
  numbers, text and bytes as values, a borrowed tree copied, a handed-over
  one moved. A lent tree or buffer the engine changes is written back over
  the caller's after the call; a lent object is callable until the call
  returns.
- **the reply** is a value, converted to the slot's answer (a number
  narrowed to its width, or refused when it does not fit), or an object
  the engine holds, served through a table built when the library opened;
  its destruction reaches `Engine::release`.
- **a slot left out** is null in the table, so a Rust caller runs the
  kind's default body; a required one left out refuses the library,
  naming it.

A provider can also be built from a configuration and asked whether it
can run, as one written in Rust or C can:

```rust,ignore
Provided::new("greeters_custom")
    .serves("greeter", ["greet"])
    .config(schema)          // a JSON Schema, as a value
    .instances_only()        // offered only through what it builds
    .may_be_unavailable()    // a host asks the engine before using it
```

- **an instance**: a host's `Offer::instantiate(&config)` checks the
  configuration against the schema, then calls `Engine::create(library,
  provider, config)`; the id the engine answers is what the instance's
  slots name (`Target::Instance(id)`), and `Engine::destroy(library, id)`
  hears once when its last owner drops it.
- **availability**: every time a host asks, `Engine::available(library,
  provider)` answers `Ok` or the words a person reads (`no device
  attached`). Every distinct reason is kept until the library closes, so
  answer with words that do not change from one call to the next.

The Lua, JavaScript, Rhai and WebAssembly sources declare both in their
own terms, and differ in the details:

| source | what builds an instance | `config` with nothing to build it | callable as itself too | `available` answers |
| --- | --- | --- | --- | --- |
| Lua ([guatiao-source-lua](lua.md)) | `provider:new(config)`, the instance table | refuses the library | yes, unless `instances_only = true` | `nil` when it can run; text is the reason; anything else is unavailable, saying what it answered |
| JavaScript ([guatiao-source-js](js.md)) | the class, `new Class(config)` | the class is always there | no, unless `static default = true` | `undefined` or `null` when it can run; anything else is the reason, as text |
| Rhai ([guatiao-source-rhai](rhai.md)) | `create(config)`, the instance's state | the state is the configuration itself | yes, unless `instances_only` | `()` when it can run; text is the reason; anything else is unavailable, saying what it answered |
| WebAssembly ([guatiao-source-wasm](wasm.md)) | the export `guatiao_guest_create`, an instance id | refuses the library | yes, unless declared `instances_only` | the export `guatiao_guest_available`: nothing when it can run, else the reason |

In Lua, JavaScript and Rhai an error raised while answering `available`
is unavailable, in its words. In all four, building an instance runs
under the same limits as a call.

The tables come from the kinds' descriptions, the same documents the
bindings read. Core offers them to any Rust code, bridge or not, with no
feature: `ServedTable` builds a table of a described kind over one
handler, and `Caller` calls any table of one, so an engine can call an
object it was handed or a provider a registry offers (`DescribedRemote`),
or an instance of one built from a configuration
(`DescribedRemote::instantiate`).
Both take the mechanism (`&Libffi`); another one, written against
`guatiao::library::kind::Mechanism`, plugs in the same way.

A script calling such an object goes through guatiao-bridge as well:
`Held` is what the script's handle calls, and `PreparedArgs` holds the
call's arguments (each a `PreparedArg`) while it runs (`with_args`), lent
trees and buffers kept to write back after it. However the call ends, an
object an argument took out of the script's handle and the callee did not
take over goes back to that handle (the engine's `ObjectHome`), so a call
refused at a later argument destroys nothing the script holds. The engine
reads only its own values: a number
into a `Reading` for `PreparedArg::scalar`, a tree into a `Value` for
`PreparedArg::tree`, text and bytes as they are, so a whole number, a
map or an object of the wrong kind is refused in the same words by every
engine.

## Limits and refusals

`Limits` comes from the configuration; the engine enforces what it can
(an instruction count, fuel, a memory limit, an interrupt) and
`Limits::budget()` counts for one that keeps its own. A refusal crosses
as:

| | status |
| --- | --- |
| a configuration, manifest or library that does not load | `GUATIAO_ERR_BAD_VALUE` |
| an id no longer listed, a kind with no description | `GUATIAO_ERR_NOT_FOUND` |
| a runtime that cannot start here | `GUATIAO_ERR_UNSUPPORTED` |
| a memory limit | `GUATIAO_ERR_ALLOC` |
| any other limit, a panic, an engine gone | `GUATIAO_ERR_INTERNAL` |

with words a person reads: `stopped at its operations limit (10000)`.

## Values

`Convert` is the runtime's values both ways. `conformance::round_trip`
runs the shared wire vectors through it and back, the ones every
language's implementation is checked against, and says for each whether
it came back the same, changed or was refused: a runtime whose numbers
are doubles says which vectors it cannot keep, and why.
