# Changelog

All notable changes to this package will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Fixed

- **The value classes of `dart run guatiao:kind types` keep a record's open
  keys.** Where a schema states `additionalProperties` as `true` or a schema
  beside `properties`, a variant's arm included, the class has `openKeys`
  (`openKeys_` beside a declared field of that name), a map of those keys
  that is read and written back; before, they were dropped. Writing an open
  key that names the tag or a declared key throws `BadValue`. Write such
  files again.

- **The value classes read an IP address.** A `type` beside an `anyOf`
  that only narrows it (`format`, `pattern`, lengths, bounds), which is how
  Rust's `IpAddr` is described, is that type, optional or not; before, the
  schema and every class holding one were refused.

- **The `toString` of a value class shows no secret held in a list or a
  map.** Where the values' schema is marked `x-sensitive` or `writeOnly`, a
  list prints how many it has, and a map or `openKeys` its keys. A field
  whose schema is marked through a `$ref` or inside its optional `anyOf`
  prints `[sensitive]` too. Files written before stay valid; write them
  again to get this.

- **A value class compiles and compares right whatever its keys are
  named.** A key `other` made `==` compare the wrong things, and a key
  `int`, `bool`, `double`, `override` or `identical` made a file that does
  not compile; those five now name a field with a `_` after it.

- **The build hook runs again when a workspace's `Cargo.toml` or
  `Cargo.lock` changes.** It watched the crates' own manifests and sources
  alone, so a dependency revision moved in the workspace left the old library
  in the build. It now watches the root manifest of each workspace, the lock
  file, and the cargo and rustup settings files that exist.

- **A page whose WebAssembly module is missing says how to build it.** On a
  404 `loadModule` names `dart run guatiao_intake:web`, and so do it and
  `loadModuleBytes` for bytes that are no WebAssembly, such as the index page
  a server answers a missing file with, in place of the browser's compile
  error.

- **`dart run guatiao:kind` takes a Rust kind that grew by a slot with a type
  of its own or an object** (`fn read(&self, what: Reading, clerk: &dyn
  Clerk)`): it compared each hash in `generations` with one computed from the
  description, which does not name those types, and refused the document.

- **On macOS the build hook names the SDK (`SDKROOT`) to cargo**: a crate
  compiling C with a system header failed inside an Xcode build, whose `cc`
  finds none by itself (`'TargetConditionals.h' file not found`).

- **`null` for a borrowed `value` argument is a null value**: a remote
  passed a null pointer, which a slot that is not `nullable` refuses, so an
  `Option<T>` argument of a Rust kind could not be left out. Files
  `dart run guatiao:kind` wrote for a kind with a `nullable` argument are
  written again.

### Added

- **The value classes read an untagged choice of several kinds** (`anyOf`
  of a text and a list of texts, say): the field is `Object?`, read and
  written as it is, or the one Dart type every choice makes. Before, such a
  schema was refused. Files written before stay valid.

- `Registry.registerCore()` registers providers from the native library the
  binding already uses and reports a missing entry point or refusal immediately.
- **`buildWebModule`** (`package:guatiao/hook.dart`): builds a crate as the
  WebAssembly module a page loads, for a package's own command.
- **A stored secret does not follow a changed destination.** `unredact`
  throws `SecretsRefused`, a `BadValue` whose `refused` lists each secret to
  type again (`Bound`: its `key`, and `by`, the `x-destination` field that
  changed), where it threw a `BadValue` naming none.
  `destinationsChanged(schema, submitted, stored)` answers that comparison
  and refuses nothing. A list whose elements mark a field `x-identity` pairs
  by it and not by index. On the VM and the web.

- **`secretPlaces(schema, value)`**: where the secrets of a value stand, each
  place `redact` replaces as a `SecretPlace` (its `key` and whether the schema
  marks it `declared`), never a value. On the VM and the web.

- **A kind that grew**: a description's `since` and `generations` are
  read and written (`KindSlot(since:)`, `Kind(generations:)`), a slot
  declared `@optional @Since(n)` in Dart is of generation `n`, a table
  served from Dart carries every generation's hash word, and a table read
  from another language is checked word by word, `KindRemote.generations`
  and `has` answering for one built before a later generation; on the VM
  and the web, the hashes from `guatiao_kind_generation_hash`.

- **`dart run guatiao:kind types` types any value**: a schema that accepts
  any value is `Object?`, a map of them `Map<String, Object?>`, a list
  `List<Object?>`, read and written as they are and compared by contents,
  where it refused the document. `toString` prints `[any value]` for such
  a field.

- `code_assets` 2.x is accepted beside 1.x, so an app whose other packages
  need it resolves without an override.
- **`validate(schema, value)`**: `null` when the JSON Schema accepts the
  value, else the refusal map (`key`, `known` or `expected`, and
  `message`) from `guatiao_schema_validate`, never quoting the refused
  value; on the VM and the web.
- **`dart run guatiao:kind` writes a slot named like a remote's own member
  or a keyword** (`size`, `has`, `class`) with a `_` after it, for a local
  remote and a link's client alike, where it refused the whole document.
- **`wireToDartStrict`** is exported from `ffi.dart` and `wasm.dart`, and
  with `dartToWire` from `package:guatiao/wire.dart`: bytes from a peer
  read into plain Dart with no library loaded.
- **A table served from Dart answers a call from any thread** when the
  library carries guatiao-libffi's gate (`guatiao_gate.h`): a kind's
  slots, an object's `destroy`, a provider's `unload`, `available`,
  `create` and `destroy`. On the isolate's own thread a call runs as
  before; from another thread it is posted to the isolate and answered,
  waiting up to five seconds (`gateTimeout`) for the isolate to take it;
  once the isolate has stayed inside one call out for 20 ms (`gateGrace`),
  or has gone, it is refused (`BUSY`, `available` false), an object's `destroy`
  arriving once the isolate is free. The library's entry stays the
  isolate's own. Without the gate nothing changes. The hook's user define
  `threads: true` builds the core with the gate in the same file.
- **Typed clients over a remote link**: `dart run guatiao:kind DOCUMENT -o
  FILE --remote FILE` also writes, per kind, a `<Kind>Client` (a method
  per slot with the slot's Dart types, each a `Future`, objects answered
  as their kind's client) over `package:guatiao/remote.dart`, with no
  `dart:ffi`, so a page calls `GreeterClient.of(provider)!.greet('web')`
  instead of `table.call('greet', ['web'])`. `generateRemoteKinds` writes
  the same from code; `KindClient` and `ObjectClient` are the base
  classes, exported from `package:guatiao/remote.dart`. `--remote-import`
  is `--import` for the second file.
- **Value classes written from a schema**: `dart run guatiao:kind types
  SCHEMA -o FILE [--name NAME] [--check]` and `generateTypes` in
  `package:guatiao/types.dart` write, from a JSON Schema document of the
  vocabulary guatiao's `Schema` derive writes, a final class per object, a
  Dart `enum` per choice of texts and a sealed class per variant, each with
  `fromValue`, `fromDart`, `toDart`, `toValue`, `==`, `hashCode` and
  `toString`. A schema construct with no Dart type is refused naming its
  path. Pure Dart: the same on the VM and the web.
- **The write-back half of `redact`**: `unredact(schema, submitted, stored,
  placeholder: ..)` answers `submitted` with every secret a form left as the
  placeholder put back from `stored`, on the VM and the web.
- **Where a value differs from its schema's defaults or from a baseline**:
  `differences(schema, value, baseline: ..)` answers a list of maps
  `{path, key, value, default}`, on the VM and the web, run against the
  shared vectors.
- **Every provider listed for a settings screen, none built**:
  `Registry.catalog()` answers each provider of every loaded library with
  its availability and reason, configuration schema, `meta`, library key
  and version, and the library file's `digest` (or a `digest_error`
  saying why there is none). `Unsupported` on the web.
- **Secrets kept where they are wiped.** `Value.sensitive(obj)` builds in
  the library's wiping allocator, which overwrites every block before
  releasing it; `Ref.isSensitive`, `Ref.reveal` (`RevealedBytes` over the
  tree's own bytes, readable during the callback only, the value refusing
  to change or be freed meanwhile) and `Value.wipe()`; `toString` shows
  `[sensitive]` for a value holding anything there. A slot a kind
  marks sensitive (`@sensitive` in `describe.dart`, `"sensitive": true` in
  a description, `KindSlot.sensitive`) answers a `Value` kept in the
  wiping allocator, a text answer included.
- **A page's WebTransport datagrams**: `link.datagrams` (`RemoteDatagrams`,
  `null` over a WebSocket) sends and receives the session's datagrams
  beside the calls (`send`, `maxSize`, `received`). `RemoteChannel` gains
  `datagrams`, which a channel of its own answers `null` for.
- **A page's remote link over WebTransport**: `RemoteLink.connect` takes
  an `https://` URL in a browser, the server's certificate pinned by hash
  through `RemoteTls(pins: ...)` (`serverCertificateHashes`), at no
  security, server TLS or mutual TLS where the browser presents a
  certificate; on the Dart VM it is `Unsupported`.

- **A kind born in Dart** (`package:guatiao/describe.dart`): abstract
  interface classes spelled with its marks (`U32`, `Lent<MapRef>`,
  `Taken<Listener>`, `MapAnswer`, `implements ObjectKind`, `@fallible`,
  `@optional`) are read by `dart run guatiao:kind describe FILE.dart -o
  DOCUMENT` (or `describeDeclarations`) into the description document,
  with the floor hash `#[guatiao::kind]` gives the same slots, computed by
  the library (`guatiao_kind_floor_hash`); `dart run guatiao:kind DOCUMENT
  -o FILE` then writes the kind's classes.

- **A server's providers from plain Dart** (`package:guatiao/remote.dart`):
  `RemoteLink.connect(Uri.parse('ws://host:port/'), security:
  RemoteSecurity.none, key: ...)` speaks guatiao's remote protocol over a
  WebSocket with no native library and no module, so a browser page calls
  the providers `guatiao-remote-server --listen ws://...` serves, under
  dart2js and dart2wasm as on the VM. A link's security is one choice
  (`RemoteSecurity.none`, `serverTls`, `mutualTls`, the default): over
  `wss://` a page's browser does the TLS, and on the VM `RemoteTls` pins
  the server and presents an identity.
  Calls are typed by the kinds' descriptions the catalog carries; a page
  serves objects (`Served`) the server calls back while a call is open.
  The package depends on `package:crypto` for the key proof.

### Changed

- **`validate` names the keyword that refused and its limit**:
  `keyword` and `limit` after `expected` in the map it answers, and on the
  wire receiver's `Invalid`.
- **A generated kind states each slot's C signature** (`Kind.signature`,
  in the gate's letters) and brackets a remote's call with `gateEnter` and
  `gateLeave` from `package:guatiao/kind_glue.dart`: regenerate a kind's
  Dart file with `dart run guatiao:kind`.
- **A faster tape writer for text.** `dartToWire` (and `render` in
  `guatiao_serde`, which writes through it) copies ASCII text straight into
  its buffer instead of encoding it into a list of its own first; from the
  first other character the rest is encoded. The bytes written are
  unchanged. Measured locally and provisionally (Windows ARM64, Dart
  3.12.2, medians of alternating runs, the JIT then compiled code): a map
  holding a 1 MiB ASCII string 4.0 ms to 1.3 ms and 2.8 ms to 1.0 ms; the
  same string ending in one non-ASCII character 3.8 ms to 1.3 ms and 2.8 ms
  to 1.0 ms; a map of fifty short strings about 2x faster in both; a 1 MiB
  string of mixed non-ASCII text unchanged within the spread.
- **Breaking: an object handle ends with `destroy()`.** `KindRemote.close()`
  and `isClosed` are `destroy()` and `isDestroyed`, so a kind may have
  slots named `close` and `isClosed`; those two leave the names a slot may
  not take, `destroy` and `isDestroyed` join them. *Migration:* rename the
  calls.
- **Breaking: Dart 3.10 or newer** (Flutter 3.38), the first with build
  hooks; the package asked for 3.6. *Migration:* raise the application's
  `sdk:` constraint to `^3.10.0`.
- **Breaking: JSON, TOML and YAML, and forms, are packages of their own**:
  `guatiao_serde` and `guatiao_intake`, each over its own library and
  built on this one. `package:guatiao/serde.dart` and
  `package:guatiao/intake.dart` are gone, and `Format` and `ParseError`
  are exported by `package:guatiao_serde/guatiao_serde.dart`.
  *Migration:* `dart pub add guatiao_serde guatiao_intake`, then import
  `package:guatiao_serde/guatiao_serde.dart` and
  `package:guatiao_intake/guatiao_intake.dart` with the same prefixes.
- The ffigen symbol file is `package:guatiao/ffi_symbols.yaml`, its types
  imported from `package:guatiao/ffi.dart`; it was
  `package:guatiao/src/symbols.yaml`.

### Added

- **Kinds and providers as classes** (`package:guatiao/kinds.dart`, native
  platforms). `dart run guatiao:kind DOCUMENT -o FILE` writes, from the
  description a kind crate commits beside its C header, an abstract
  interface class per kind (its required slots) and per appended slot, a
  `<Kind>Remote` a caller holds, and the `Kind` as the interface's static
  `kind`; `--check` fails on a stale file. `Registry.bind(key, kind)` and
  `Instance.bind(kind)` answer a remote; a class extending `Provider` and
  implementing the interfaces is served through `Offer.single` or
  `Offer.configured` in a `Library`, which `Registry.registerLibrary`
  files for any host in the process (Rust and C callers included) and
  `dart run guatiao:kind identity` names from `pubspec.yaml`. Dart objects
  cross as objects of a kind both ways, lent or handed over. The analyzer
  refuses a missing or mistyped slot; a missing required slot is also an
  `ArgumentError` naming it when the library is built. Also
  `Registry.registerEntry` and `Registry.host`.
- `wireToDart` and `dartToWire` (`package:guatiao/ffi.dart`,
  `package:guatiao/wasm.dart`): plain Dart read from and written as wire
  bytes in Dart, answering what `Value.fromWire(...).toDart()` and
  `Value.fromDart(...).toWire()` do with no tree built, for a package
  whose library answers a whole document as wire bytes.
- **A build hook that builds the library from source**: `flutter build`
  (or `dart run`, `dart test`, `dart build`) runs cargo for the target
  being built and bundles the library with the app. One-time setup:
  rustup and the Rust targets. A missing piece stops the build with one
  sentence naming it. In the application's `pubspec.yaml`, `hooks:
  user_defines: guatiao: crate: <path>` builds its own crate instead (one
  file for every surface), and `build: false` builds nothing. The library
  is found through its asset id after `GUATIAO_LIBRARY`
  (`bundledLibraryPath` in `package:guatiao/ffi.dart`).
  `package:guatiao/hook.dart` is the build, for other packages' hooks.
- **32-bit platforms**: `armeabi-v7a` and armhf Linux, whose 4-byte
  pointers the package refused; the suites run on 32-bit ARM.
- **The web**: the same API under dart2js and dart2wasm, over the
  WebAssembly module a page loads with `loadModule(url)` or
  `loadModuleBytes(bytes)`; one module per page, every package using it.
  Nodes and allocators are an `Address` there; `Registry` and `kindTable`
  throw `Unsupported`. `package:guatiao/wasm.dart` is the web's
  counterpart of `ffi.dart`. `pubspec.yaml` declares `web`.
- **Values on the wire and channels**: `ref.toWire()` and
  `Value.fromWire(bytes)`; `package:guatiao/wire.dart` with `announce`,
  `send` and `close` frames and a `Receiver` whose `accept(frame)`
  answers an `Event` or throws the refusal (`Malformed`, `NoSchema`,
  `NotASchema`, `Invalid`, each also the status's exception).
- `package:guatiao/ffi.dart`: what a package over another guatiao library
  builds on: the generated bindings, `openSurface` (a surface's library,
  found through its own variable, then `GUATIAO_LIBRARY`: a directory, or
  a file exporting the surface, else the file beside it), `NativeLib`,
  `strOf`, `takeValue`, `freeNode`, `checkStatus`.

- `Registry.providerMeta(key)`: a copy of the provider's `meta` as a
  `Value` to close, `null` when it declares none, `NotFound` for an unknown
  key; and `providerFormKey` in `package:guatiao/intake.dart`, the key its
  form is under, so a host checks a provider's form against
  `providerConfig` with `intake.check`.
- `package:guatiao/time.dart`: dates, times of day, civil date-times,
  instants, spans and exact lengths, each read and written by the
  library's own functions so every language accepts the same text.
  `PlainDate`, `PlainTime` and `PlainDateTime` keep a civil date or time
  to the nanosecond (a `DateTime` would carry a zone); an instant is a
  UTC `DateTime`, an exact length a `Duration`, both to the microsecond;
  `Span` is a calendar length, applied with `PlainDate.add` and
  `PlainDateTime.add`. Text a grammar refuses throws `Unparsed`, with
  the byte offset.
- `redact(schema, value)`: a copy with every field the schema marks
  secret replaced by a placeholder.
- Sources: `Registry.addSourceFile(path, [config])` adds a source file
  (one exporting `guatiao_source`, such as a bridge to another
  language), `watchDir(directory, rules: ...)` keeps a directory in step
  with disk, and `refresh()` makes the registry agree with what every
  source serves now, answering what loaded, retired, was skipped or
  refused.

### Fixed

- **One call never has a value lent and borrowed, or lent twice.** A slot
  taking a lent map and a borrowed one, called with one value for both
  (in either order, or a node of it and the value), handed the callee a
  `&mut` and a `&` onto one tree. A borrow now marks the value for the
  call as a lend does, and the second throws `StateError` before the
  call; a change or free of a value a call borrows throws too. A call
  whose undo throws while it closes still lifts its marks.
- **`dart run guatiao:kind` refuses two arguments one name in Dart**
  (`foo_bar` and `fooBar`), rather than writing code that does not
  compile.
- **The remote client lets go of what a refused call handed over.** A
  call the page refused before running it (made during a call that had
  returned, past its `maxCalls`, on a slot its `Served` does not fill)
  kept the peer's objects handed in it, and this side's own given back,
  until the link ended; a call refused while its objects were received
  kept the later ones. Each is now released or dropped.
- **A remote call waiting for a place answers `Busy` at its timeout.**
  Past the peer's `max_calls` a call waited for a place with no bound;
  the call's timeout now bounds that wait and the answer together.
- **An object lent for a remote call cannot come back handed over.** A
  peer naming it as handed over, in a call or an answer, got it; that is
  now `WrongKind`, and the object stays lent.
- **A WebSocket that opens after its timeout is closed** on the Dart VM,
  where it was left open.
- **The remote client reads a peer's values strictly.** It took a length
  not in its shortest form, a number outside the JSON number grammar, a
  bool byte other than 0 or 1 and a repeated key; each is now a
  malformed frame naming the byte.
- **Text keeps a leading U+FEFF** where `wireToDart` and the remote client
  read it: Dart's UTF-8 decoder dropped it.
- **Under dart2js an integer past 53 bits is a `BigInt`** where numbers
  are read from text (`toDart`, `wireToDart`, the remote client's
  values); 2^60 and other integers a double holds exactly came back as
  `int`.
- **A tree a kind's slot answers outlives its library**, whatever
  allocator the slot built it in: one that ignored the carrier built it in
  its own, freed after the unload through code that was gone. It is moved
  into this binding's on arrival (`guatiao_value_make_local`; a library
  older than that export is left as it answered). What a slot grew a lent
  tree with is moved, once the call returns, into the allocator the tree
  recorded when it was lent, so a slot that wrote a fresh tree over it in
  its own allocator is moved home too.

## [0.0.0-alpha.1] - 2026-10-19

### Changed

- A retired library is closed once nothing uses it: by the new
  `Registry.collect()`, which returns the keys it closed, or by the
  registry's next load, retire or unload. A `ProviderTable` taken from
  it is valid until then. Migration: close an `Instance` before its
  library is retired, and drop a `ProviderTable` before the next call.
- `unload` also answers `Busy` while another library holds a pinned
  answer from the library through the host's services.
- The generated bindings follow the C header: the status enum's tag is
  `guatiao_status_code`, and `guatiao_status` is the plain integer
  typedef. No name this package exports changes.
- `pubspec.yaml` declares the platforms the package runs on (Android, iOS,
  Linux, macOS and Windows). `dart:ffi` is not available on the web, so
  pub.dev no longer lists it there.

### Added

- `package:guatiao/intake.dart` wraps the flat `key -> text` projection:
  `resolve`, `flatKeys`, `flatten` and `unflatten`.
- `loads` reads through the `_parse_ex` entry points and throws
  `ParseError` (a `BadValue` and a `FormatException`) carrying `format`,
  `line` and `column`.
- `Ref.borrowedFrom(source, find)`: a read-only view of a node inside
  another `Ref`, which holds `source` and finds the node again on every
  access.

### Fixed

- `guatiao_value` and `guatiao_alloc` are exported from
  `package:guatiao/guatiao.dart`, which the public API names in its
  signatures; a consumer can write `Pointer<guatiao_value>` without
  importing a `src/` file.
- What `intake.resolve` and `intake.at` return no longer outlives the
  schema or value it borrows from: it holds its owner, and reading it after
  the owner is closed throws a `StateError` instead of reading freed memory.
- Every write through a borrowed `Ref` throws, including `remove`,
  `removeAt` and `clear`, which used to change the tree they viewed.
- `intake.unflatten` throws an `ArgumentError` for a `Ref` store that is not
  a map of strings, as it already did for a `Map`; `null` stays the answer
  for nothing stored.
- A parse refusal that is not a syntax error keeps the library's message in
  the thrown exception.
- `ParseError`'s message is located from the struct's size, not a pinned
  offset, and a process with pointers that are not eight bytes wide gets an
  `UnsupportedError` when the first library loads.
- The 3.6.0 test leg no longer fails to compile on a suite that needs
  `NativeCallable.isolateGroupBound`; that suite runs on the stable leg only.

## [0.0.0-alpha.0] - 2026-09-27

### Added

- First release: `dart:ffi` bindings over the guatiao C ABI.
  - `Value`, `Ref`, `MapRef` and `ListRef`: a value tree built, read and
    changed in place, or converted to and from plain `Map`/`List` data.
    A number keeps its exact text, and `toDart` reads it back as an
    `int`, a `BigInt`, a `double` or the text itself.
  - `Registry` and `Instance`: load a library by file or by scan, list
    providers best first, rank them, read a provider's configuration
    schema, build an instance from a configuration, and take a library
    back out with `retire` or `unload`.
  - `kindTable`: a provider's function table, checked against the size
    and the floor hash the kind's own C header declares.
  - `package:guatiao/serde.dart`: JSON, TOML and YAML.
  - `package:guatiao/intake.dart`: `check`, `layout`, `isVisible`.
  - `libraryDirectory`, for an app that ships its own copies of the
    libraries and cannot set its own environment.
