# guatiao (Dart) — API header

`dart:ffi` bindings over the `guatiao` C ABI: https://github.com/Boriken-Dev/guatiao/
Self-contained — this file ships with the package, so it names no repo path.

A plain Dart package, Dart 3.10 or newer. Its dependencies are
`package:ffi`, `package:hooks` and `package:code_assets` for its build
hook (below), and `package:crypto` for the remote protocol's key proof. It does **not** depend on Flutter: a plain Dart package
works inside a Flutter app, and the reverse is not true. 32- and 64-bit
native platforms (`armeabi-v7a` included), and the web: there the same
API runs over the WebAssembly module a page loads (below).

## Finding the native library

Importing any of this package's libraries touches nothing native. A
native call is resolved lazily, on first use, in this order:

1. A library registered with `useLibrary` for the surface.
2. `GUATIAO_LIBRARY` — a directory holding `guatiao.dll` /
   `libguatiao.so` / `libguatiao.dylib`, or a file, taken as it is.
3. The library the package's build hook bundled (below), wherever the
   build put it and whatever it is called: found through its asset id
   `package:guatiao/guatiao`, by the address of one of its symbols
   (`dladdr`, `GetModuleFileNameW`). `bundledLibraryPath` in
   `package:guatiao/ffi.dart` answers it, or `null`. On Android the answer
   may be a bare name for the system loader only. `loadFile` requires a
   filesystem path. Use `registerCore()` for providers in the library
   carrying the core surface.
4. `libraryDirectory`, a settable top-level in
   `package:guatiao/guatiao.dart`. A process cannot set its own
   environment, so this is how an app that ships its own copies says
   where they landed.
5. The platform's own library search, by name.

Not found throws `LibraryNotFound` naming every route. A symbol a build
does not export throws `MissingSymbol` naming it. JSON, TOML and YAML are
the package `guatiao_serde`, forms `guatiao_intake`: each opens its own
library through `openSurface` (below), consulting its own variable
(`GUATIAO_SERDE_LIBRARY`, `GUATIAO_INTAKE_LIBRARY`) before
`GUATIAO_LIBRARY`.

## The build hook

`hook/build.dart` builds the crate `guatiao` (features `load`, `regex`)
from source with cargo for the target a Dart or Flutter build names, and
bundles it as the code asset `package:guatiao/guatiao`. `guatiao_serde`
and `guatiao_intake` do the same with their crates, through the same
code. It never downloads a binary.

- **Source**: the repository checkout the package sits in (a path or git
  dependency: `crates/` three directories up), else the crate on
  crates.io at the package's own version (`=x.y.z`).
- **Cache**: cargo's target directory is in the hook's shared output
  directory (`.dart_tool/hooks_runner/shared/<package>/`). An unchanged
  build is skipped (`Skipping build for guatiao`); a change to a file the
  hook declares runs it again: the sources in cargo's dep-info; each path
  crate's manifest and the root `Cargo.toml` of its workspace; the
  `Cargo.lock` of the application's workspace or of the checkout;
  `.cargo/config.toml`, `.cargo/config`, `rust-toolchain.toml` and
  `rust-toolchain` where cargo runs, above it and in the application's
  workspace root; and `pubspec.yaml`. A file that does not exist yet is
  not watched, so adding one runs nothing by itself. A `Cargo.lock` that
  cargo writes during a build makes the next build run the hook once
  more.
- **Log**: the cargo command, in the hook's `stdout.txt` beside its
  `output.json`; cargo's own output on its stderr.
- **Targets**: Android `aarch64-linux-android`, `armv7-linux-androideabi`
  (clang target `armv7a-linux-androideabi<api>`), `x86_64-linux-android`,
  `riscv64-linux-android`; Linux `aarch64`, `armv7` (gnueabihf),
  `x86_64`, `riscv64gc` `-unknown-linux-gnu`; Windows `aarch64`/`x86_64`
  `-pc-windows-msvc`; macOS `aarch64`/`x86_64` `-apple-darwin`; iOS
  `aarch64-apple-ios`, `aarch64-apple-ios-sim`, `x86_64-apple-ios`. No
  32-bit x86: a `u64` there is aligned to four bytes, which the ABI's
  structs are not written for.
- **Linking**: Android links with the NDK clang the build hands the hook
  (Flutter passes the NDK's), else the newest NDK under
  `ANDROID_NDK_HOME`, `ANDROID_NDK_ROOT`, `ANDROID_NDK`,
  `ANDROID_NDK_LATEST_HOME` or `ANDROID_HOME/ndk`, with
  `--target=<clang triple><api>` and 16 KB pages on 64-bit. macOS and iOS
  set `MACOSX_DEPLOYMENT_TARGET` / `IPHONEOS_DEPLOYMENT_TARGET` from the
  build; macOS also `SDKROOT`, from `xcrun`, so that C a crate compiles
  finds the system headers. Linux links with the C compiler the build
  hands the hook (Flutter passes clang), else `cc`; Windows with the MSVC
  rustc finds.
- **Failures**, one sentence each, in this order: cargo not on `PATH` or
  in `~/.cargo/bin`; the Android NDK not found; Xcode not found (`xcrun`
  has no SDK); the Rust target not installed (``run `rustup target add
  <target>` ``). A failed cargo build quotes its last lines.
- **The hook's environment** is the one the Dart SDK passes hooks: `PATH`,
  `HOME`, `USERPROFILE`, the Android variables, the temp and proxy ones.
  **`GUATIAO_LIBRARY` does not reach it**, nor `CARGO_TARGET_*`.

User defines, in the root `pubspec.yaml` (the application's, or a
workspace's), read by the core package's hook:

```yaml
hooks:
  user_defines:
    guatiao:
      crate: native/myapp   # a path, relative to that pubspec
      build: false
```

- `crate`: the application's own crate (a directory holding
  `Cargo.toml`, or the file), whose `[lib]` has `crate-type =
  ["cdylib"]`, built instead of `guatiao` as the asset
  `package:guatiao/guatiao`; cargo runs in its directory, so its own
  toolchain file applies. `guatiao_serde` and `guatiao_intake` then build
  nothing, and each surface resolves to that file when it exports the
  surface's probe. A crate missing a surface the app calls answers
  `LibraryNotFound` for it.
- `source`: a path (relative to that pubspec) to a guatiao checkout, the
  directory holding `crates/`. The crate is built from `crates/<name>`
  there and with that checkout's `Cargo.lock`, instead of from crates.io at
  the package's own version, for a machine that cannot reach the registry
  or a tree that is ahead of it. A directory with no `crates/<name>` fails
  the hook in one sentence. Set it under each of `guatiao`, `guatiao_serde`
  and `guatiao_intake`: a hook reads only its own package's defines, and
  the hook's environment carries no variable of ours.
- `offline: true`: cargo runs with `--offline`; its dependencies must
  already be fetched or vendored. Under each package, as `source`.
- `threads: true`: the core is built with guatiao-libffi's `gate` in the
  same file, so a table served from Dart answers a call from any thread
  (see Isolates). Under `guatiao`; with `crate` it is not read: the crate
  links `guatiao-libffi` with `gate` itself.
- `build: false`: nothing is built or bundled, for the three packages;
  the library comes from `GUATIAO_LIBRARY`, `useLibrary`,
  `libraryDirectory` or the platform search. This package's own
  `pubspec.yaml` says so for its own suites.

`package:guatiao/hook.dart`, for a package's own `hook/build.dart`:

- `buildHook(List<String> arguments, {required String crate,
  List<String> features = const []})`: a hook's `main`, running
  `buildLibrary` and reporting a `HookFailure` as the hook's `BuildError`.
- `buildLibrary(BuildInput input, BuildOutputBuilder output, {required
  String crate, List<String> features = const [], Map<String, String>?
  environment})`: the build itself. A feature `dep/feat` turns on `feat`
  of the crate's dependency `dep`. `environment` is where cargo and the
  NDK are looked for and what cargo runs with (the process's own by
  default). The core package publishes `library` metadata (`guatiao`,
  `app` or `none`) for the hooks of the packages over it.
- `buildWebModule({required String package, required Uri packageRoot,
  required String crate, required Directory workDirectory, List<String>
  features = const [], Uri? source, Uri? appCrate, bool offline = false,
  Map<String, String>? environment}) -> Future<File>`: the crate as the
  WebAssembly module a page loads, for a package's own command, since a web
  build bundles no library. Answers the file cargo wrote under
  `workDirectory`; `package` and `packageRoot` are the calling package's;
  the crate is found as `buildLibrary` finds it, or is the application's at
  `appCrate`. Throws `HookFailure`.
- `rustTarget(OS, Architecture, {IOSSdk? iOSSdk}) -> String?`: the
  target table above; `null` where there is none.
- `missingTarget(String triple) -> String`: the sentence a missing target
  fails with.
- `HookFailure` (`message`): a missing prerequisite or a failed build.

## On the web

The same libraries and API, over one WebAssembly module instead of a
native library: a conditional import picks it under dart2js and dart2wasm.
The module is built from guatiao's sources by one command, the core and
forms in one file: `dart run guatiao_intake:web` in an application with
that package, which writes `web/guatiao_intake.wasm`, or in a checkout

```bash
cargo build -p guatiao-intake --target wasm32-unknown-unknown --release
# target/wasm32-unknown-unknown/release/guatiao_intake.wasm
```

or an application's own crate carrying the surfaces it wants, JSON, TOML
and YAML included. Serve it with the page and load it before the first
call:

```dart
import 'package:guatiao/guatiao.dart';

await loadModule(Uri.parse('guatiao_intake.wasm'));   // relative to the page
final v = Value.fromDart({'host': '10.0.0.1'});
```

- `loadModule(Uri)` fetches and instantiates it; `loadModuleBytes(bytes)`
  takes the file's bytes. **One module per page**: a second load throws
  `StateError`, since every value lives in the loaded module's memory.
  `forgetLibraries()` drops it; a value built in it then throws
  `StateError`. A call before any load throws `LibraryNotFound`.
- A load that finds no module throws `ArgumentError`. A 404 names `dart run
  guatiao_intake:web`, which writes one; so does (from either function) an
  answer not beginning `00 61 73 6d`, saying when it is an HTML page, which
  a server may answer a missing file with. Another HTTP status is told by
  its number; a module that exports no guatiao surface is refused as that.
  A web build succeeds without the module: only the load says.
- `guatiao_serde` and `guatiao_intake` call the same module, so it must
  carry their surfaces: a missing one is `LibraryNotFound`, a format the
  build left out `UnsupportedError` naming its feature.
- Values live in the module's memory; text and bytes are copied in and
  out. `close()` is required as on the VM; a `Finalizer` backstop frees
  both the tree and its root. The memory may grow on any call, and every
  read goes through the module again, so a value stays readable.
- Where the VM names `Pointer<guatiao_value>` or `Pointer<guatiao_alloc>`
  the web has `Address`, an offset into the module's memory:
  `Value.adopt(Address, {Address? alloc})`, `Ref.borrowed(Address)`,
  `value.pointer`, `ref.requireNode()`, `ValueOwner.rootNode` and
  `allocator`, and every `alloc:` parameter.
- **Not on the web**, each throwing `Unsupported` that says so: `Registry`
  (its constructor) and `kindTable`, since a browser maps no libraries.
  `useLibrary` and `package:guatiao/ffi.dart` do not exist there;
  `libraryDirectory` is settable and ignored. `loadModule` and
  `loadModuleBytes` on the VM throw `Unsupported`.
- **dart2js integers** are JavaScript numbers, exact to 2^53: `toDart()`
  answers a `BigInt` for an integer past that, `intOr` falls back, a
  channel or a span field past it is not exact, and a `double` with no
  fraction is an `int` and is written as one (`1`, not `1.0`). dart2wasm
  has 64-bit integers, as the VM does.
- `package:guatiao/wasm.dart` is the web's counterpart of `ffi.dart`, for
  a package over another surface: `WasmModule` (`call`, `provides`,
  memory readers and writers, `alloc`/`free` over
  `guatiao_memory_alloc`, `defaultAlloc`), `Address`, `I64`,
  `withScratch`/`Scratch` (a call's arguments, released together),
  `openSurface`, `takeValue`, `freeNode`, `freeRoot`, `strOf`,
  `wireToDart`/`dartToWire`, and the wasm32 layout constants. It imports `dart:js_interop` and exists on the
  web only.

## Values

`Value` owns a root `guatiao_value`; free it with `close()`, which is
**required**. A `NativeFinalizer` is a backstop that releases the tree on
a dropped value, but not the 40-byte root box, and it runs at the
collector's convenience.

`Ref` addresses a node inside a `Value`'s tree by a path of keys and
indices, walked fresh on every access — never a cached pointer, since a
sibling write can reallocate the array it points into. `MapRef` and
`ListRef` are `Ref`s with the map and list protocols. `Value` is itself a
`Ref` onto its own root.

```dart
import 'package:guatiao/guatiao.dart';

final v = Value.fromDart({'host': '10.0.0.1', 'port': 5900, 'tags': ['a']});
final m = v.asMap();
m['port']!.toDart();          // 5900
m['port'] = 5901;
m.keys;                       // ['host', 'port', 'tags']
m['tags']!.asList().add('b');
v.toDart();                   // back to a plain Map/List tree
v.close();
```

**Construction**: `Value(obj)` converts as `Value.fromDart(obj)` does;
`Value()` is absent. Also `Value.nullValue()`, `.absent()`,
`.boolean(b)`, `.string(s)`, `.bytes(data)`, `.number(text)` (the exact
text, no `double` detour), `.map()`, `.list()`, and `.adopt(pointer)` for
a root a native call filled into `calloc`-allocated storage.

Conversion, for `fromDart` and for anything written into a tree: `null` →
null, `absent` → absent, `bool`, `int` / `double` / `BigInt` → number (a
non-finite `double` is an `ArgumentError`), `String` → string,
`TypedData` → bytes, `List` → list, `Map` with `String` keys → map, a
`Value` or `Ref` → a deep copy.

**Reading**: `ref.toDart({numbers})` walks the whole node.
`Numbers.auto` gives an `int` when the number's text has no `.`/`e`/`E`
and fits 64 bits, a `BigInt` when it does not, a `double` otherwise;
`Numbers.text` gives the exact text, always; `Numbers.bigInt` gives a
`BigInt` for integral text and a `double` for the rest. A node that is
not there reads back as `absent`, which is not `null`.
`ref.boolOr/intOr/doubleOr/stringOr(fallback)` read one field with the
header's own rules (`intOr` never truncates: a wrong kind, a fractional
or exponent spelling, and a value outside a signed 64-bit range all fall
back). Also `ref.tag`, `.isAbsent`, `.isNull`, `.clone()` (a deep,
independent `Value`), `.asMap()`, `.asList()`.

**`MapRef`**: `[]` (a `Ref?` — `null` for no such entry), `[]=`,
`remove`, `keys`, `entries`, `length`, `isEmpty`, `containsKey`,
`clear()`, `copyFrom(other)` (every entry of `other`, replacing
collisions).

**`ListRef`**: `[]` (throws out of range), `[]=`, `add`, `insert`,
`removeAt`, `clear`, `length`, `isEmpty`, `refs`. The C surface exports
only append, discard-by-index and clear — no native "set" or "insert" at
a position — so `[]=` and `insert` are built from what exists (clone
every element, clear, push the new order back) and are O(n); `add` and
`removeAt` use their own direct export.

A key is UTF-8 with no terminator and may hold a NUL, so lookups compare
bytes.

## Registry

```dart
import 'package:guatiao/guatiao.dart';

final reg = Registry('my-host', '1.0');
reg.scanDir('/path/to/plugins', rules: 'kind=greeter');   // rules: newline-separated
reg.providers('greeter');        // List<Map>, best first
reg.best('greeter');             // key, id, version, library, display_name,
                                 // from, kinds, has_config, vtable_size
reg.whyNot('codec');             // {'available': false, 'why': ...}
final found = reg.providerTable('acme_hello', kind: 'greeter');
final instance = reg.create('acme_shouter', {'prefix': 'hey'});
instance.close();
reg.close();
```

`catalog()` is everything a settings screen shows about every provider
of every loaded library, best first, and **builds none**: a list of
plain maps, each what `providers()` holds plus `available` (asked now)
and `reason` when it cannot run, `config` (its schema) and `meta` when it
declares them, `library_key`, `library_version`, and `digest`
(`'sha256:'` and the hex of the file its library was mapped from, only
while that file is still the one loaded, unchanged; absent for a library
from no file) or `digest_error` saying why not. The first call reads
each library file in full. `providerForm(entry['config'], entry['meta'])`
of package:guatiao_intake gives the form to show each with. On the web,
as the rest of the registry, it throws `Unsupported`.

Also `loadFile`, `scanPath`, `libraries()`, `provider(key)`,
`available(kind)`, `keyedBy` / `librariesKeyedBy`, `setPriority` /
`priority`, `importSearch` (get and set: where Windows finds what a file
the registry opens imports; `ImportSearch.library`, the default, looks
beside the file, beside the host's executable and in the system
directory, `ImportSearch.path` also in the current directory and on
`PATH`, as a host adding a Python bridge needs; unix ignores it),
`setVerify(check, {placement, allow, dir})` (verified loading: every file the
registry opens from now on is shown to `check(Checked)` as its `role`
(`Role.library`, `source`, `import`, `file`), `path`, the exact `data` bytes
and their `sha256` (`digest` spells the hash as a report does); returning
accepts, throwing refuses and nothing of the file is mapped or run, a
`GuatiaoException` keeping its status and anything else `CheckRefused` with
its text. The check is bound to the host's thread
(`GUATIAO_VERIFY_SAME_THREAD`: a Dart callback called from another thread
aborts, and an isolate may migrate threads, so the core follows the thread
of the host's latest call, so a file read outside any registry call, such
as a lazy import inside a provider call, is refused once the host's OS
thread has changed since that call, which with an isolate that migrates
threads can come intermittently and always fails closed; a registry's
providers are not shared across isolates, and calling them from another
isolate on the old thread could pass the check with the wrong isolate
entered): a file a JavaScript, Lua or Rhai source reads on
its engine's own thread is refused ("own thread") before the check is
called, such a library cannot load under a check, and the callbacks are
released on the host's thread; a call the check makes on its own registry is
answered `Busy`. `Placement.held` maps the file itself, held; `Placement.copy` maps
a copy kept in `dir`; `allow` is a `Set<Allowance>`. A load's report is
`{failed, digest}` when refused and carries `loaded.verified` (`digest`,
`allowances`, `copy`) when accepted; `setVerify(null)` stops checking; a bad
setting is `BadValue`, a placement the platform lacks `Unsupported`, and the
native callables are closed after the core releases the setting; not on the
web), `providerConfig(key)` (a borrowed, read-only `Ref` onto the
schema — writing through it throws), `providerMeta(key)` (a copy of the
provider's `meta` as a `Value` to close, `null` when it declares none,
`NotFound` for an unknown key; its form is under `'form'`,
`providerFormKey` of package:guatiao_intake), `kindDescriptions(key)`
(the document of the kinds the provider serves and the object kinds they
reach, as a plain `Map`, what `dart run guatiao:kind` writes Dart from;
`null` when it carries none, `NotFound` for an unknown key, `BadValue`
for one that is not a description),
`retire`, `collect`, `unload`. Every answer that is data comes back as a
plain `Map`/`List`, already freed.

`providerTable(key, kind: 'greeter')` answers the table the provider
speaks that kind through; `providerTable(key)` answers its single table
only. `ProviderTable.isEmpty` means there is none.

`retire(libraryKey)` takes a library out of the registry and leaves it
mapped until nothing uses it: `collect()` closes every retired library
whose own `unload` function agrees and returns their keys, as does the
registry's next load, retire or unload; one that refuses is asked again
next time, one with no such function stays mapped. An `Instance` holds
its library open until it is closed, and `close()` reaches the provider
that built it even after a retire, or a refresh that loaded a new build
under the same key. `unload(libraryKey)` unmaps it
**when the library agrees**: `Busy` while another library holds a
pinned answer from it, then its own `unload` function is asked, its
promise that what it can account for is released: `Busy` while an
instance or object it handed out is alive; `Unsupported` when it has no such function; `WrongKind` when it
is linked into the host rather than mapped; `NotFound` for an unknown
key. A refusal leaves it loaded. `unload(key, unchecked: true)` is the
caller insisting on a library with no `unload` function. **Both take the
LIBRARY key** — `librariesKeyedBy`'s template, `%id` by default — not a
provider key. Either way no table, `ctx` or borrowed schema taken from
the library is used again, after an unload or a collect that closed it.

**Sources** — libraries that come and go while the host runs:
`addSourceFile(path, [config]) -> String` maps a file exporting
`guatiao_source` (a bridge to another language, say) and adds the source
it answers for `config` (a map or `Value`); the file is never unmapped
and is not a library. Throws with the source's words: `NotFound` (cannot
map), `WrongKind` (no source), `BadValue` (refused table, or already
added), or the source's own status. `sourceFileSettings(path) -> Map`
answers the JSON Schema a source file declares for its configuration
(with the registry's `import_dirs`) as plain data, without mapping it:
`NotFound` (unreadable), `WrongKind` (no source), `BadValue` (malformed
declaration); native only. `watchDir(directory, rules: ...)`:
each refresh loads a library file that appeared, retires one that
vanished, reloads one that changed. `refresh() -> Map`: `loaded` and
`retired` (`{source, id, stamp, key}`), `skipped` (`{source, id,
skipped, ...}`), `refused` (`{source, id?, why}`), and `notes` (`{source,
subject, text, detail}`) only when a source said something worth showing
that is neither, each note the first refresh its source answers it, not
again while it stays. A changed candidate loads before its old build is
retired, and an `Instance` of the old keeps
working; refusals are part of the answer. Nothing refreshes on its own.

`bind(key, Greeter.kind)` answers the provider's table for that kind as
the kind's remote class (`GreeterRemote`, below), over its own instance:
`NotFound` when it serves no such table, `FloorMismatch` when the table
is not the one the kind describes. `Instance.bind(kind)` does the same
for an instance `create` built. `registerLibrary(library)` files a
library written in Dart (below), `registerEntry(name, entry)` any linked
`guatiao_library_entry`; each answers the load report, and the library
is linked, not mapped (`unload` answers `WrongKind`). `host()` is the
registry's `guatiao_host_info *`, which a library reaching providers
through the host's services is handed.

`registerCore()` calls `registerEntry` for the native library the binding
uses, under its file name. It returns the load report, with `skipped` set
to `already-loaded` and `from` giving the original registration's path on
a repeat registration.
The library stays linked, so `unload` throws `WrongKind` and any verify
policy is bypassed for this registration. A missing
`guatiao_library_entry` throws `NotFound` naming the library and symbol.
A registration refusal throws `BadValue` with the report's reason. On the
web it throws `Unsupported`.

`kindTable<T>(found, floorHash:, floorSize:)` is the low road under
`bind`: it turns a `providerTable` answer into the `Struct` a kind's own
C header declares, checking `found.size` against `floorSize` and the
header's `floor_hash` against `floorHash`, then casts (`FloorMismatch` on
either).

## Kinds and providers as classes (`package:guatiao/kinds.dart`)

Native platforms only. **A kind is never declared by hand.** A kind
crate commits its kinds' description beside their C header
(`<crate>.kinds.json`: `{kinds: [{name, floor_hash, object, generations,
slots: [{name, required, fallible, since, args, answer}]}]}`, the format on the
docs site's encodings page), and

```text
dart run guatiao:kind DOCUMENT -o FILE [--import KIND=URI]...
  [--remote FILE [--remote-import KIND=URI]...] [--check]
```

writes the Dart for it (commit the file; `--check` writes nothing and
exits 1 when it is stale), after the library has read each kind
(`checkKinds(document)` from code: what no kind may declare, such as
`bytes_mut` on a provider kind, is a `FormatException`), so it loads the
library. `--import listener=listener_kind.dart` names an
object kind a slot takes or answers that another document describes, with
the library written for that document, which is imported rather than
written again, even when the document embeds a copy of it
(`generateKinds(document, imports: {...})` from code); a
kind may name itself. For each kind, named in PascalCase
(`greeter` is `Greeter`), it declares:

| declaration | what |
| --- | --- |
| `abstract interface class Greeter` | the required slots, each slot's name in camelCase (`greet_into` is `greetInto`), with a `_` after one that is a Dart keyword or a remote's own (`size` is `size_`, `class` is `class_`; the table and errors keep the slot's name); `static final GreeterKind kind` |
| `abstract interface class GreeterShout`, ... | one per optional slot, `<Kind><Slot>`: a provider implements the ones it serves |
| `final class GreeterRemote extends KindRemote implements Greeter, GreeterShout, ...` | what a caller holds: a method per slot |
| `final class GreeterKind extends Kind<GreeterRemote>` | the kind as data, and the glue that calls and serves its table |

`--remote FILE` writes a second library of the same kinds for a program
that reaches providers over a link (see "remote" below), importing no
`dart:ffi` and so fit for a page: per kind a `GreeterClient`. `--check`
covers both files; `--remote-import KIND=URI` is `--import` for it (the
remote library written for the other document).

What each side sees, per description type:

| type | a method receives / returns | a caller passes / gets |
| --- | --- | --- |
| `bool`; `i8`..`i64`, `u8`..`u64`, `isize`, `usize`; `f32`, `f64` | `bool`; `int`; `double` (a `u64` past 2^63 is negative, as Dart carries it: `BigInt.from(x).toUnsigned(64)` is the number) | the same |
| `str` | `String` | `String` |
| `bytes` | `Uint8List`, a copy | `List<int>` |
| `bytes_mut` | `Uint8List`, copied back when the method returns | `Uint8List`, written in place |
| `text` (answer) | `String` | `String` |
| `value` borrowed (`nullable`) | `Ref` (`Ref?`), read-only, valid for the call | a `Ref` or plain data; `null` is a null value, what an optional argument of a Rust kind left out reads (for a `nullable` one, no value at all: `Value.nullValue()` is the null value there) |
| `map` borrowed | `MapRef`, read-only, valid for the call | a `Ref` or a `Map` |
| `value`/`map`/`list` taken | a `Value` it owns and closes, moved into this binding's allocator on arrival (copied only where the caller built it elsewhere), so it may be kept past the caller's library; taken, and freed, even when another argument refuses the call | a `Value` (moved: left absent), a `Ref` (copied) or plain data |
| `value`/`map`/`list` lent | `Ref`/`MapRef`/`ListRef`, writable, valid for the call | a `Ref` onto a tree this side owns, changed where it stands; what the callee built elsewhere, or wrote over it, is moved, once the call returns, into the allocator the tree recorded when it was lent, and a refused move is the call's error (the slot's own refusal first), and so is a key the callee wrote into a lent map that is not UTF-8, removed and freed (bad value) |
| `value`/`map`/`list` (answer) | an `Object?`: a `Value`, a `Ref` or plain data, built where the caller asked | a `Value` to close |
| `object` taken (`K`) | a `KRemote` it owns: `destroy()` ends it | a Dart object implementing `K`, or a `KRemote` handle (given up) |
| `object` lent (`K`) | a `KRemote`, valid for the call | a Dart object implementing `K`, or a `KRemote` |
| `object` (answer, `K`) | a Dart object implementing `K`, or a handle | a `KRemote` it owns: `destroy()` ends it |

**A kind born in Dart** (`package:guatiao/describe.dart`, pure Dart, any
platform): declared as abstract interface classes spelled with that
library's marks, read into the description, from which the command above
writes the Dart as from any other. Nothing implements the declaration.

```text
dart run guatiao:kind describe FILE.dart -o DOCUMENT [--check]
```

`describeDeclarations(source, {file})` answers the document (a `Map`) from
code; a `FormatException` names `file:line:column`. Every `abstract
interface class` of the file is a kind, in the order written, named in
snake_case (`SoundLevel` is `sound_level`; `@KindName('x')` says
otherwise); `implements ObjectKind` makes an object kind. Its methods are
the slots in table order: `@optional` marks one a provider may leave
null, wherever it is, `@fallible` one that can refuse, `@optional
@Since(n)` one added in generation `n` of a kind that grew (after every
slot of an earlier generation; `@Since` without `@optional` is refused, a
slot added after a kind was born may be absent); a method's name in snake_case is the
slot's (capitals in a row refused). `///` comments are the docs. The floor
hash is the one `#[guatiao::kind]` gives the same slots, computed by the
library (`guatiao_kind_floor_hash`, so describing loads it; `@FloorHash(n)`
pins one, and the library reads the kind either way, refusing what no
kind may declare). Plain arguments only; an import prefix is read
through (`k.U32`). Refused as well: a name the generator would not write
back (a kind's class is its name in PascalCase, a method its slot's in
camelCase), two slots or arguments of one name, a slot named `destroy` or
as a remote's own member (`close`, `has`, `kind`, ...), what the library
refuses (`BytesMut` on a provider kind), and any document `generateKinds`
would refuse.

| Dart | description |
| --- | --- |
| `String` | `str`; answered, `text` |
| `Uint8List`, `BytesMut` | `bytes`, `bytes_mut` |
| `bool`, `int`, `double`; `I8`..`I64`, `U8`..`U64`, `Isize`, `Usize`, `F32`, `F64` | the scalar (`int` is `i64`, `double` `f64`) |
| `Ref`, `Ref?`, `MapRef`, `ListRef` | `value`, `value` nullable, `map`, `list`, borrowed: read-only for the call |
| `Lent<T>`, `Taken<T>` of `Ref`, `MapRef`, `ListRef` or an object kind's class | lent, taken (a bare object kind's class is refused) |
| `ValueAnswer`, `MapAnswer`, `ListAnswer`; an object kind's class | the tree answered; the object answered |
| `void` | no answer |

**A remote** (`KindRemote`): a method per slot, `has(slotName)` (the C
name: `has('greet_into')`; false for a slot past the table's reach),
`generations` (how many of its kind's generations the table declares),
`kind`, `table`, `size`, `ctx`, `destroy()`
(destroys an object this side owns, once; does nothing otherwise),
`isDestroyed`; a kind's slots may be named `close` or `isClosed`. A slot the provider left null throws `Unsupported`; a refusal
throws its status's `GuatiaoException` with the provider's words.
A handle dropped unclosed is destroyed when it is collected.

**A kind that grew.** Generated code declares a later slot as
`KindSlot(..., since: n)` and the kind's hashes as `generations: [..]`,
one per generation after the first; a kind that never grew writes
neither, and its code is what it was. A table built from Dart writes every
generation's hash word before its slots, the slots a provider does not
serve null. A table read from elsewhere is checked as the Rust runtime
checks it: a word equal to its generation's hash declares it, a word of 0
with every slot after it null declares nothing from there, and a size
ending inside a generation, a word of another hash, or a word of 0 beside
a filled slot is refused (`FloorMismatch`, naming the kind, the
generation and the sizes); a table built before generation `n` answers
`has` false and `Unsupported` for its slots. `generateKinds` and
`describeDeclarations` refuse a document whose generations are out of
order or whose `generations` do not hold one hash per later generation;
the hashes themselves are taken from the document, as `floor_hash` is.

**A Dart object as an object of a kind**: any object implementing the
kind's interface (and the optional ones it serves). Its table is built
once per set of interfaces it implements and kept for the process; it is
held until its holder destroys it (handed over), when it is told through
`Disposable.dispose()` if it implements `Disposable`, or until the call
returns (lent). `liveObjects()` counts what a C caller can reach.

**A refusal**: a method throws a `GuatiaoException` (`BadValue(
Status.badValue.code, 'nobody to greet')`) and the caller reads its
status and words; anything else crosses as `GUATIAO_ERR_INTERNAL` with
`"Type: text"`. A slot that cannot fail has no `err`: the error is
printed to stderr and the status crosses alone.

### Providers

```dart
final class Hello extends Provider implements Greeter, GreeterShout {
  @override
  Map<String, Object?> greet(String name) {
    if (name.isEmpty) throw BadValue(Status.badValue.code, 'nobody to greet');
    return {'greeting': 'hello, $name'};
  }

  @override
  String shout(String name) => 'HELLO, ${name.toUpperCase()}';
}

final class Shouter extends Provider implements Greeter {
  Shouter(Map<String, Object?> config) : prefix = config['prefix']! as String;
  final String prefix;
  @override
  Map<String, Object?> greet(String name) => {'greeting': '$prefix $name'};
}

final library = Library.of(packageLibrary, offers: [
  Offer.single(Hello(), named: 'hello', kinds: [Greeter.kind]),
  Offer.configured(Shouter.new, named: 'shouter', kinds: [Greeter.kind],
      schema: {'type': 'object', 'properties': {'prefix': {'type': 'string'}},
               'required': ['prefix']}),
]);
registry.registerLibrary(library);
```

**A provider** extends `Provider` and implements its kinds' interfaces,
which is what the analyzer checks: a missing required method is
`non_abstract_class_inherits_abstract_member`, a wrong argument or answer
type (an optional slot's included) `invalid_override`. A misspelled
optional method implements nothing, and is not caught.

**`Offer.single(instance, named:, kinds:, id?, displayName?, version?,
meta?, available?)`**: the instance is the provider, its tables built
from what it implements. **`Offer.configured(create, named:, kinds:,
schema:, ...)`**: an instance per configuration the host checked against
`schema` (a JSON Schema), `create` receiving it as plain Dart; the tables
are those of the class `create` builds. `available` answers `null` when
the provider can run here, else why not. Each provider's id is
`{library id}_{named}` unless `id` says. A required slot an instance or
class lacks is an `ArgumentError` naming it when the library is built
(`silent does not implement greet, which the greeter kind requires`), as
is an object kind among `kinds`. `Provider.dispose()` runs when the host
destroys an instance, or when the library holding a single instance
closes.

**`Library(id, version, offers:, meta?)`**, or **`Library.of(identity,
offers:, meta?)`** with a `LibraryIdentity`: `dart run guatiao:kind
identity [-o FILE] [--pubspec FILE] [--check]` writes one from the
package's `pubspec.yaml` (its `name`, `version`, `description` as
`summary` and its URLs), as `const packageLibrary` in
`lib/src/library_identity.g.dart` by default, since an AOT program has no
pubspec to read. A `Library` builds its descriptor now and keeps it for
the process: `entry` (the `guatiao_library_entry`), `info`, `kinds`,
`liveInstances()`, `close()` (lets go of each single instance; the entry
answers null from then on). Its `unload` slot answers `GUATIAO_ERR_BUSY`
while an instance lives.

## Value classes from a schema (`package:guatiao/types.dart`)

Pure Dart, the same on the VM and the web: the generated file imports
`package:guatiao/guatiao.dart` (`Ref`, `Value`), `package:guatiao/time.dart`
and this library's helpers (prefix `g`), never `dart:ffi`. A type is
described once, by the schema a server's `Schema` derive writes; the
classes a Flutter or Dart client reads its values into are written from it:

```text
dart run guatiao:kind types SCHEMA -o FILE [--name NAME] [--check]
```

`SCHEMA` is a JSON Schema document (commit it beside the Rust type's
rendering of it); `--name` is the root's class when the schema has no
`title`; `--check` writes nothing and exits 1 when `FILE` is stale. From
code, `generateTypes(schema, {name, source, command})` answers the text
(`schema` a `Map` or a `Ref`). The file starts with `// dart format off`;
commit it. A construct the generator does not read is a `FormatException`
naming its place (`#/properties/policy`), never a field typed `Object?`:
that is what a schema accepting any value has.

A class per object (the root and each `$defs` entry, an inline nested
object named by its parents: `SettingsTls`), a Dart `enum` per `enum` of
texts, a `sealed class` per `x-variant-tag` with a `final class` per arm
(`AuthUserPass`). Each class has:

- `const Name({required ..})`, final fields, named by the key in
  lowerCamelCase (`soft_max` is `softMax`; a Dart reserved word or a name
  the class itself uses gets a trailing `_`: `class_`, `int_`, `override_`);
- `Name.fromValue(Ref value)` and `Name.fromDart(Object? plain, [path])`,
  strict: a missing required field or a node of another kind throws
  `BadValue` naming its path (`$.limits['cpu'].max: expected an integer,
  found text`) and never quoting the value; keys the schema does not
  declare are ignored, unless it leaves the record open (below);
- `toDart()` (plain `Map`/`List` data, an absent optional left out) and
  `toValue()` (a `Value` to close);
- `==`, `hashCode` (lists and maps by contents) and `toString`, which prints
  nothing the schema marks `x-sensitive` or `writeOnly`: a marked field
  prints `[sensitive]`, a list holding a marked value at any depth how many
  it has (`[2 sensitive]`), and such a map, `openKeys` included, its keys
  (`{db: [sensitive]}`). A record in a list or a map prints through its own
  class.

An enum has `wire` (the text), `fromValue`, `fromDart` and `toValue`; its
`x-enum-labels` are the constants' doc comments.

| schema | Dart |
| --- | --- |
| `string` | `String` |
| `string`, `format: date` / `date-time` / `duration` | `time.PlainDate` / `DateTime` (UTC) / `time.Span` |
| `string`, the time-of-day / civil date-time `pattern` of the encodings page | `time.PlainTime` / `time.PlainDateTime` |
| `integer` | `int`; `BigInt` when `minimum` or `maximum` leaves the signed 64-bit range (a `u64`) |
| `number`, `boolean`, `bytes` | `double`, `bool`, `Uint8List` |
| `array` with `items` | `List<T>` (`uniqueItems` too) |
| `object` with `additionalProperties` a schema | `Map<String, T>` |
| `object` with `properties` | a class; a field is `T?` unless it is in `required` |
| the same with `additionalProperties` `true` or a schema | the class also has `openKeys`, a `Map<String, T>` of that schema's values |
| `enum` of texts | an `enum` |
| `oneOf` with `x-variant-tag` | a sealed class and one subclass per arm |
| `type: [T, "null"]`, `anyOf: [T, null]`, `enum` with `null` | `T?` (a required one is written as `null`, an optional one left out) |
| `$ref: "#/$defs/Name"`, a lone `allOf` | that definition's type |
| `type` beside an `anyOf` that only narrows it, each arm naming `format`, `pattern`, lengths or bounds alone (an IP address) | what `type` makes |
| any other `anyOf` of several schemas (an untagged enum) | the one Dart type they all make, else `Object?` as for any value; every arm must be one this reads, and a definition may hold itself through such a choice |
| any value: `true`, `{}`, or only words about it (`description`, `default`, an `x-` key) | `Object?`: plain Dart as `Ref.toDart()` answers it, read and written as it is; so `Map<String, Object?>` for an `object` with `additionalProperties: {}` or neither fields nor values named, `List<Object?>` for an `array` with `items: {}` or none |

A field holding any value, a choice of several kinds included, compares by
its contents and prints `[any value]`: no one schema says whether a secret
is in it.

**Open keys.** A record, or a variant's arm, with `properties` and
`additionalProperties` `true` or a schema keeps the keys it declares no
name for in `openKeys` (`openKeys_` beside a declared field of that name):
`const {}` unless given, never null, compared, hashed and printed as a map
field is. Reading never puts a declared key or the tag there, and refuses a
value of another kind by its path (`$.job.retries`); `toDart()` and
`toValue()` throw `BadValue` for an open key that names the tag or a
declared key. `toString` prints what a map field of those values would, so
only the keys where the values' schema marks them secret. With
`additionalProperties: false`, or none, there is no such member.

Refused: a tuple
(`prefixItems`), a `type` list of several types, an `anyOf` of `null` alone,
a `oneOf` without `x-variant-tag`, an `enum` or `const` that is not text, a
remote `$ref`, a `$ref` cycle through no class and no untagged choice, an
arm that pins no `const` tag, two names that make one Dart name, a class
named as a core type (`String`). The generated file holds no bounds check:
the schema's `minimum`, `pattern` and the like are the server's to
enforce.

## time: dates, times, instants, spans, exact lengths

The forms are text in a value (an exact length is `[seconds,
nanoseconds]`), fixed at <https://boriken-dev.github.io/guatiao/encodings/>.
Every text is read and written by the library's own functions.

```dart
import 'package:guatiao/time.dart' as time;

time.PlainDate(2026, 10, 21)            // checked; '2026-10-21'
time.PlainDate.parse('2026-10-21'); time.PlainDate.fromDateTime(dt)
date.year / month / day; date.add(span) // years+months (clamped), weeks, days
time.PlainTime(13, 45, 0, 500000000)    // hour, minute, second, [nanosecond]
time.PlainTime.parse('13:45:00.5'); time.PlainTime.fromDateTime(dt)
time.PlainDateTime(date, t); time.PlainDateTime.parse('2026-10-21T13:45:00.5')
at.date / at.time; at.add(span)         // then time units, across midnight
time.parseTimestamp('2026-10-21T19:15:00+05:30')  // DateTime, isUtc
time.formatTimestamp(moment)            // '...Z', any DateTime
time.normalize(time.TextForm.span, '1h 30m')       // 'PT1H30M', every ns kept
time.toDuration(v)                      // [s, ns], seconds, {secs, nanos}; Ref, Value or data
time.fromDuration(d)                    // [seconds, nanoseconds]; negative: ArgumentError
time.Span(days: 1, hours: 2)            // named units, one sign; '-P1D' is Span(days: -1)
time.Span.parse('P1DT2H'); span.years .. span.nanoseconds; -span
span.isZero; span.isNegative            // == unit by unit; hashable
```

- **The `Plain` classes** (named after JavaScript's Temporal) exist
  because `DateTime` always carries a time and a zone: a local one moves
  a time a daylight-saving change skips. They keep nanoseconds, are
  `Comparable`, and `toString()` is the canonical text. A constructor is
  checked by the library and throws `BadValue` for a day the month does
  not have, a time off the clock, or a field past its C width.
- **Text the grammar refuses throws `Unparsed`** (a `BadValue` and a
  `FormatException`; exported from `guatiao.dart` too) with `form`, `at`
  (the byte offset in the UTF-8 text) and `expected`; it never quotes the
  text.
- **`DateTime` and `Duration` count microseconds**: reading into one
  drops the nanoseconds below, toward the past. `toDuration` throws
  `RangeError` past what a `Duration` holds (2^63 - 1 microseconds),
  `BadValue` for anything that is no exact length.
- **`add`** throws `BadValue` for a span with time units on a date and a
  result outside the years 0000 to 9999. `Span(...)` throws `BadValue`
  for fields of both signs or nanoseconds of a second or more.

## A value's display text

`ref.toString()` (any `Ref`, VM and web) is the node as one line of text for a
report or a log. **Its form is not a contract and may change**; today it is JSON
form: no spaces, a number as its text, bytes as a `"data:;base64,..."` string, a
map in its order. Never parse it. A node in the wiping allocator prints
`[sensitive]`, an absent one `absent`, a node 128 levels down `...`; none
throws. A closed `Value` gives `Value(closed)`, a path that no longer leads to a
node `Ref(path)`. The text is in `docs/encodings.md` and pinned by
`tests/vectors/display.json`.

## wire: values as bytes, and channels

`ref.toWire() -> Uint8List` (any `Ref`) and `Value.fromWire(List<int>
data, {alloc})` are the wire encoding: a tag byte per node, LEB128
lengths, a number as its own text, bytes as bytes, a map in its order,
the same bytes in every language. `fromWire` throws `BadValue` for bytes
that are not exactly one value.

A channel announces a schema before its values; a receiver checks every
value against it. A frame is `kind:u8 channel:LEB128 payload`; the
transport says where one ends.

```dart
import 'package:guatiao/wire.dart' as wire;

final frames = [wire.announce(1, schema), wire.send(1, {'greeting': 'hi'}), wire.close(1)];
final receiver = wire.Receiver();
for (final frame in frames) {
  final event = receiver.accept(frame);   // Event(kind, channel, value)
  event.value?.close();                   // the schema's copy, or the checked value
}
receiver.close();
```

- `announce(int channel, Object? schema)`, `send(int channel, Object?
  value)` (a `Value`, a `Ref` or what `Value.fromDart` takes),
  `close(int channel)`, each a `Uint8List`. A channel is 64 bits: Dart's
  `int` carries the ones past 2^63 as negative numbers.
- `Receiver()`; `accept(List<int> frame) -> Event`; `close()`
  (idempotent; a `NativeFinalizer` is the backstop). `Event`: `kind` a
  `Frame` (`schema`, `value`, `close`, with `.code` the
  `GUATIAO_FRAME_*` byte), `channel`, `value` a `Value?` the caller
  closes.
- A refusal throws a `Refused` (`channel`, `kind`, `message`) that is
  also the status's exception: `Malformed` (a `BadValue`, `at` the byte
  of the frame), `NoSchema` (`NotFound`), `NotASchema` (`WrongKind`),
  `Invalid` (`BadValue`; `key` the field, `expected` or `known`, and
  `keyword` and `limit`: the JSON Schema keyword that refused and its
  value in the schema, `null` where it has none). It changes nothing the receiver keeps and quotes nothing it was given.

## remote: a server's providers, from plain Dart

`package:guatiao/remote.dart` speaks guatiao's remote protocol over a
WebSocket in plain Dart: no native library, no module, the same code on
the VM, under dart2js and under dart2wasm. The server is
`guatiao-remote-server --listen ws://ADDRESS:PORT --security none --range
CIDR --key-file PATH ...`, or `--listen wss://... --security server-tls`
(or mutual TLS, the default), or for a page `--listen https://...`
(WebTransport) (the Rust crate `guatiao-source-remote`, feature `ws`,
`tls` for `wss://`, `webtransport` for `https://`).

```dart
final link = await RemoteLink.connect(Uri.parse('ws://192.0.2.21:7000/'),
    security: RemoteSecurity.none, key: keyBytes);
final catalog = await link.list();                 // RemoteCatalog
final library = catalog.libraries.first;
await link.open(library);                          // its providers answer from now on
final greeter = library.providers.first.table('greeter')!;   // RemoteTable
await greeter.call('greet', ['web']);              // {greeting: hello, web}
final chat = await greeter.call('start', [Served('listener', {'heard': (a) => print(a[0])})]);
await (chat as RemoteObject).call('say', ['hi']);  // the listener hears 'hi' during the call
chat.release();
await link.close();
```

- `RemoteLink.connect(Uri url, {RemoteSecurity security = mutualTls,
  List<int>? key, String? token, RemoteTls? tls, Duration? timeout = 30 s,
  Duration handshakeTimeout = 10 s, int maxFrame = 64 MiB, int maxCalls =
  64}) -> Future<RemoteLink>`. `RemoteSecurity.none` (`ws://` alone; HELLO
  trust 1, HMAC-SHA256 over the key both ways, `key` required),
  `serverTls` (`wss://`; trust 3, the key proved when the server's WELCOME
  carries a proof, else a `token`; one of them required), `mutualTls`
  (`wss://`; trust 2, the client certificate the browser's user installed,
  or on the VM `tls`'s identity; a `token` if the server asks). A URL
  that disagrees, or nothing to prove with, is an `ArgumentError` before
  anything opens. `RemoteTls({List<String> pins, String? identity})`, the
  VM only over `ws`/`wss` (a page passing it there is an `ArgumentError`):
  pins alone decide the server (`sha256:<hex>` of its DER certificate; no
  certificate authority then), `identity` is PEM text of a certificate
  and its PKCS#8 key. **`https://host:port/path`** is WebTransport, a
  page's only (on the VM `Unsupported`), at any of the three securities:
  `RemoteTls(pins: hashes)` becomes the browser's
  `serverCertificateHashes` (what the server says as `certificate
  hashes`); an `identity` there is an `ArgumentError`, and mutual TLS
  needs a client certificate the browser presents (else `Gone`).
  One bidirectional stream carries each frame behind its `u32` LE
  length; a frame over `maxFrame` ends the link. A session that does not
  open, or a certificate matching no pin, is `Gone`. `link.datagrams`
  (`RemoteDatagrams?`, `null` over a WebSocket) carries the session's
  datagrams beside the calls, the payload alone: `int maxSize` (the
  browser's `maxDatagramSize`), `send(Uint8List)` (`BadValue` past
  `maxSize`, `Gone` once the link ended; a lost one is not said),
  `Stream<Uint8List> received` (listened to once, done when the link
  ends).
  `RemoteLink.over(RemoteChannel,
  {RemoteTrust trust = trusted, List<int>? key, String? token, ...})` runs
  the handshake over any message transport: `RemoteChannel` is `messages`
  (a `Stream<Uint8List>`, one frame body each), `send(Uint8List)`,
  `close()`, `datagrams` (`null` for a channel without them).
  `timeout: null` waits as long as the link lives; a call waiting for a
  place under the peer's `max_calls` counts against its timeout and
  answers `Busy` when it runs out.
- A server that does not prove the key fails the connect with
  `BadValue` ("the server does not hold this link's key"); a server that
  refuses the client's proof ends the link, and the first call answers
  `Gone` with its words. A handshake past its bound, or a WebSocket that
  does not open, is `Gone`; one that opens after that is closed.
- `link.list() -> Future<RemoteCatalog>` (`kinds`: `RemoteKind` by name,
  `libraries`: `RemoteLibrary` (`id`, `version`, `stamp`, `providers`),
  `providers`); `link.open(RemoteLibrary)`, `link.closeLibrary(..)`;
  `link.ping() -> Future<Duration>`; `link.close()`; `link.alive`,
  `link.why`, `link.done` (a `Future<String>`: why it ended),
  `link.objectsHeld` (this side's objects the peer holds).
- **INSTANTIATE** (`0x07`, a provider built from a configuration) is in
  the codec (`Instantiate`) and passes the shared vectors, but the client
  does not build instances yet: the catalog ignores a provider's `create`,
  `config` and `only_instances`, and an INSTANTIATE a peer sends this side
  is refused `Unsupported`.
- `RemoteProvider`: `id`, `name`, `meta`, `tables` by kind,
  `table(kind) -> RemoteTable?`. `RemoteTable`: `kind` (`RemoteKind`),
  `id`, `slots` (what the far table fills), `has(slot)`, `generations`,
  `call(slot, [args]) -> Future<Object?>`. A slot the table does not fill
  is `Unsupported`, sending nothing: a description carries no default body.
- **A kind that grew.** `RemoteKind.generations` is the hash of each
  generation after the first and `RemoteSlot.since` the generation a slot
  was added in. A table or object counts the generations the far table
  declares (`generations`: the catalog's for a table, the count an object
  crosses with), and `has(slot)` is false for a slot of a later one. A
  `Served` crosses as every generation the catalog's description of its
  kind has.
- **Arguments and answers** follow the slot's description: `bool`;
  integers as `int`, or `BigInt` past what an `int` holds exactly (2^53
  under dart2js, 64 bits elsewhere), checked against the type's range
  (`ArgumentError`); `f32`/`f64` as `num`; `str`/`text` as `String`;
  `bytes` as `List<int>`; `bytes_mut` as a `Uint8List` written back in
  place; `value`/`map`/`list` as plain Dart (`absent` is ABSENT, `null` is
  null), a lent map or list written back in place (it must be
  modifiable); `object` as a `Served` (this side's) or a `RemoteObject`
  (the peer's, handed back to it). An answered object of the peer's is a
  `RemoteObject`, one of this side's comes back as its `Served`.
- `Served(String kind, Map<String, FutureOr<Object?> Function(List<Object?>
  args)> slots)`: an object this side serves. A lent one is the peer's to
  call until the call returns; a handed one until the peer releases it.
  A slot it does not fill is refused `Unsupported`; a handler that throws
  a `GuatiaoException` refuses with its status and words, anything else
  `InternalError`. A call refused before its handler runs releases the
  peer's objects handed in it and drops this side's own given back. An
  object lent for a call cannot come back handed over or answered:
  `WrongKind`, and it stays lent. The peer's calls run on the event loop
  as they arrive; a call a handler makes names the call it runs in as its
  parent.
- `RemoteObject`: `kind`, `id`, `generations`, `alive`, `has(slot)`,
  `call`, `release()`
  (idempotent; a `Finalizer` is the backstop). A handle lent for one call
  answers `Gone` once it returns.
- A call past its timeout sends CANCEL and answers `Gone`; an object its
  late answer carries is released. A lost link answers `Gone` for every
  open call. A refusal is the status's exception. A malformed frame from
  the peer ends the link (GOODBYE) and throws `MalformedFrame` (a
  `BadValue`, `fault` a `FrameFault`, `at` the byte) where a caller reads
  it; a value in it is read as strictly as the wire encoding states (a
  length in its shortest form, the JSON number grammar, a bool byte of 0
  or 1, no key repeated).
- **Typed clients**: `dart run guatiao:kind DOCUMENT -o FILE --remote
  FILE` writes, per kind, `GreeterClient` (`final class ... extends
  KindClient`; an object kind extends `ObjectClient`), a method per slot
  with the slot's Dart types, each returning a `Future` and converting
  as `RemoteCallee.call` does. `GreeterClient(table)` wraps a
  `RemoteTable` (`ArgumentError` for another kind's), `GreeterClient.of(
  provider)` answers `null` when the provider has no such table; an
  object answered is its kind's client (`ConversationClient`), with
  `release()` and `alive`. Types: integers `int` (an answer a 64-bit
  `int` or `dart2js` cannot hold exactly is a `RangeError`: use
  `call`), `f32`/`f64` `double`, `str`/`text` `String`, `bytes`
  `List<int>`, `bytes_mut` a `Uint8List` written in place, `value`
  `Object?`, `map` `Map<String, Object?>` and `list` `List<Object?>`
  (lent ones written back in place), an object taken or lent `Object`: a
  `Served` of that kind or another client. `has('greet_into')` asks
  whether the far side fills an optional slot, and `generations` how many
  of the kind's generations its table declares; one unfilled throws
  `Unsupported`. A slot named `callee`, `has`, `generations`, `invoke`,
  `object`, `alive` or `release` is refused when writing the clients. No sync
  interfaces here: a provider this side serves is a `Served`.
- `RemoteKind` (`name`, `object`, `slots`, `slot(name)`), `RemoteSlot`
  (`name`, `index`, `required`, `fallible`, `args`, `answer`),
  `RemoteArg` (`name`, `type`, `kind`, `pass`, `nullable`),
  `RemoteAnswer` (`type`, `kind`): a kind as the catalog describes it.

## Secrets

```dart
final shown = redact(schema, value, placeholder: '[redacted]');  // close it
```


`schema` and `value` are `Ref`s, `Value`s or plain data. Every field a
schema marks (`x-sensitive` or `writeOnly`) is replaced at any depth, and
whatever the schema does not describe is hidden too. Local `$ref`s are
followed. `WrongKind` for a schema that is not a map.

`unredact(schema, submitted, stored, {placeholder = '[redacted]'})` puts them
back: `submitted` is what a form returned from a `redact`ed `stored`, and the
copy has every secret position holding `placeholder` replaced by the value at
the same position in `stored`; a retyped secret is kept, and a value not at a
secret position is kept as submitted. Redacting then unredacting an unchanged
form returns `stored`. Positions pair by key and the arm a variant selects,
and a list's elements by the field marked `x-identity`. With no such field
they pair by content: an element as redaction shows it, so no secret counts,
an undeclared key not counting, and a declared key left out, null or empty,
or holding its default being one and the same. A content one element of each
list has pairs them wherever they stand; one several have pairs each with its
own place, only when those places are the same in both lists, not counting an
added one that holds no placeholder; then one element left over on each side,
at one place, pairs. Anything else pairs with nothing and is refused: two
entries edited in one call, or one moved and edited. A new `Value`; close it.
The same on the web.

**A schema with no `x-destination` protects nothing**: whoever may submit
the form changes the host beside a password and receives it. Mark what
decides who receives a secret, in the field's schema:

| keyword | on |
| --- | --- |
| `'x-destination': true` | a host, port, address or certificate authority: any change counts |
| `'x-destination': 'origin'` | a `format: 'uri'` field: only a change of scheme, user, host or port counts |
| `'x-identity': true` | the field of a list's element that names it |
| `'x-secret-name': true` | the name of a secret kept elsewhere |

`unredact` throws `SecretsRefused` (a `BadValue`) for a placeholder bound by
a destination that changed, appeared or was taken out, and for one nothing
is stored for. Its `refused` lists **every** secret to type again, in the
document's order, as `Bound` (`key` `relays[0].key`, `by` `relays[0].url`,
`by` `null` where nothing is stored). No value is in it or in its message.

`destinationsChanged(schema, submitted, stored, {placeholder =
'[redacted]'})` answers the same `List<Bound>` and refuses nothing: every
secret a changed destination binds, typed new or left alone, each
`x-secret-name` bound or changed, and each placeholder nothing is stored
for. Ask it when some people may keep a secret on a change, or when secrets
are kept apart from the settings. When a form can change the provider its
settings belong to, refuse every placeholder yourself. The rule:
`docs/encodings.md`. The same on the VM and the web.

**Where the secrets stand.** `secretPlaces(schema, value)` answers the places
`redact` replaces, in the document's order, as `List<SecretPlace>`:
`SecretPlace(key, declared)`, `key` the path (`relays[0].key`, empty for the
whole value) and `declared` whether the schema marks a secret there (`false`
where nothing describes the value: an undeclared key, a value no arm takes, a
container where a scalar is named; the host may decide it by a rule of its
own). A null is a place, a secret holding a map or a list is one. No value is
in it or in its `toString`. For a host that keeps secrets apart from its
settings, taking each out when they are saved. `WrongKind` for a schema that is
not a map. The same on the VM and the web.

**Checking a value**: `validate(schema, value)` answers `null` when
`schema` accepts `value`, else the error map `guatiao_schema_validate`
writes (`key`, `known` or `expected`, and `message`), never quoting the
refused value. A refused value's map also holds `keyword`, the JSON Schema
keyword that refused (`minLength`, `required`), and `limit`, its value in
the schema (`20`, the missing member's name), each left out where the
schema gives none: what an application words in its own language.
`docs/encodings.md` lists every keyword. `WrongKind` for a schema that is not a map. The same on
the VM and the web.

**Where a value differs**: `differences(schema, value, {baseline,
placeholder = '***'})` lists where `value` departs from `baseline`, or from
the schema's defaults when there is none. A new `Value` to close: a list of
maps `{path: [segments], key: 'tls.ca', value: .., default: ..}`, `value`
and `default` left out where that side has nothing. Declared fields, an open
map's keys and a variant's fields (the same arm on both sides) are places of
their own; a list, a tuple (a duration), an enumeration and a variant that
changed arm are one place each, compared whole. A field a side leaves out
reads as its schema default; a secret that differs is listed as the
placeholder on each side. The same on the VM and the web.

**Where a secret lives**: the library's wiping allocator overwrites every
block with zeros before releasing it, the one a growing string or list
leaves included. The same on the VM and the web. A wiping allocator is
recognised by the `GUATIAO_ALLOC_WIPES` bit of `guatiao_alloc.flags`
(`package:guatiao/ffi.dart`), which every copy of the library reads, so an
allocator of your own that overwrites every block in its `free` sets the
bit and the trees built in it are sensitive everywhere.

```dart
final secret = Value.sensitive({'token': 't0ken'});   // built in the wiping allocator
secret.isSensitive;                                    // true
secret.toString();                                     // '[sensitive]'
secret.asMap()['token']!.reveal((bytes) => use(bytes)); // RevealedBytes: the tree's own bytes
secret.close();                                        // overwritten, then freed
other.wipe();                                          // any Value: overwritten, freed, left null
```

- `Ref.reveal<R>(R Function(RevealedBytes bytes) use)`: a read-only
  `List<int>` over a string's, number's or bytes' own memory (native, or
  the module's on the web), which throws `StateError` once `use` returns;
  while `use` runs, `close()`, `wipe()`, handing the value to a kind's
  slot, lending it to one and every change to it throw `StateError`; a
  reveal through `Ref.borrowedFrom(v, ..)` counts against `v`. While a
  value is lent to a call, a reveal of it, a change, `close()`, `wipe()`,
  another lend and a borrow throw `StateError`; while a call borrows it, a
  change, `close()`, `wipe()` and a lend do. So one call never has a value
  lent and borrowed, or lent twice (`remote.f(v, v)` for a slot
  `f(&mut Map, &Map)` throws before the call), nor a node of it and the
  value itself. A mark holds the whole value, so lending `v['a']` and
  borrowing `v['b']` in one call throws too (`clone()` one first); a view
  `Ref.borrowedFrom(v, ..)` answers, `intake.at(v, ..)`'s included, counts
  as `v`. One isolate runs one call at a
  time, so two `close()`s cannot interleave: nothing more is needed there. `StateError` for any other node.
- `Ref.isSensitive`; `toString` of a `Value` holding anything in the
  wiping allocator is `[sensitive]`. `Value.wipe()` overwrites
  every byte a tree holds, in any allocator, and frees it.
- **A slot marked sensitive** (`@sensitive` in `describe.dart`;
  `"sensitive": true` in a description; not part of the floor hash): the
  generated remote names the wiping allocator and answers a `Value` kept
  there, a text answer included (the interface's type is `Object`: a
  provider returns a `String` or a `Value` holding one), never a
  `String`. `KindSlot.sensitive` says it. A Dart provider's answer is
  built there.
  The caller builds the text, bytes, map, list and value arguments it
  converts there (a `Value` it already holds is passed as it is), and a
  refusal is redacted: the message and any answer are wiped unread and the
  exception keeps the status with the message `[sensitive]`. A Dart
  provider builds its refusal message there, and a failure of a slot that
  cannot fail is logged as `[sensitive]`.
- **What cannot be wiped**: a Dart `String` (`toDart()`, `utf8.decode`
  make one), which the collector keeps and may have copied, and a
  provider's own `String`.

## Reading memory you do not own

`Ref.borrowed(Pointer<guatiao_value>)` is a read-only view of a tree
someone else keeps alive: a value an engine hands a callback, or one a
registry lends. Writing through it throws and nothing frees it. It does not
keep that memory alive: that is the caller's (`Ref.borrowedFrom(source,
find)` is the form that does, for a view inside another `Ref`). Reading
touches no library and no top-level state, so it works inside an
`isolateGroupBound` callback that a native thread calls. Any function
taking a `Ref` takes a borrowed one, with no copy.

## Embedding, and sharing the types

`useLibrary(DynamicLibrary, {Iterable<String>? forSurfaces, String path})`
registers an open library ahead of every other route. With no
`forSurfaces` it is registered for each surface it exports and no other,
so a host that carries the value and intake surfaces in one file registers
that file once. It is also the way in when the symbols are already in
the process and there is no file to open. When omitted, `path` comes from
the platform's symbol lookup when available. `forgetLibraries()` undoes it.
`surfaces` lists the three base names.

## ffi: for a package over another guatiao library

`package:guatiao/ffi.dart` is what `guatiao_serde` and `guatiao_intake`
build on, and what any package binding a C library that takes and
answers guatiao values may use. Supported API, versioned with this
package.

- **The generated bindings** of `guatiao.h`: `GuatiaoBindings`, every
  struct (`guatiao_value`, `guatiao_alloc`, `guatiao_str`, ...) and
  constant. `package:guatiao/ffi_symbols.yaml` is an ffigen symbol file: a
  package generating its own bindings over a header that includes
  `guatiao.h` lists it under `import: symbol-files:`, and its bindings
  then import these types from `package:guatiao/ffi.dart` rather than
  defining their own, which is the only way a pointer crosses between the
  two packages: Dart's FFI structs are nominal. Its generated file aliases
  them (`typedef guatiao_value = imp$1.guatiao_value`): import it with
  `hide guatiao_alloc, guatiao_str, guatiao_value` beside `ffi.dart`.
- `openSurface(basename, {String? variable, String? probe}) ->
  NativeLib`: the library carrying a surface, opened once: the one
  registered with `useLibrary` for it, else `variable` (a file taken as
  it is, a directory holding the platform filename), else
  `GUATIAO_LIBRARY` (a directory; or a file, taken when it exports
  `probe`, else its sibling), else the library a build hook bundled
  (`bundledLibraryPath(basename, probe:)`: the surface's own, else the
  core's when it exports `probe`), else `libraryDirectory`, else the
  platform search. `'guatiao_serde'` and `'guatiao_intake'` know their own
  variable and probe. `resolveLibraryPath` is the path half alone.
- `NativeLib`: `.path`, `.library` (the `DynamicLibrary`, for a
  package's own generated bindings), `.bindings` (the core's, over the
  same file), `.alloc` (its `guatiao_alloc_default`, filled once),
  `.provides(name)`, `.require(name, {feature})`.
- `strOf(arena, text)`: a `guatiao_str` over a copy of `text`, valid until
  `arena` is released. `takeValue(node)`: reads a `calloc`ed root a call
  filled as plain Dart, then frees its tree and the box.
  `freeNode(node)`: frees what a node owns through the core library.
  `checkStatus(code, [message])`: throws the status's
  `GuatiaoException`. `Status`, `Tag`, `Value`, `Ref` as in
  `guatiao.dart`.
- `Object? wireToDart(Uint8List data, {Numbers numbers = Numbers.auto})`:
  the plain Dart wire bytes hold, read in Dart with no tree built; what
  `Value.fromWire(data).toDart(numbers:)` answers. For bytes a library
  just wrote (a call answering a whole document as wire bytes): it checks
  only that each body is whole (`BadValue` otherwise), so bytes from
  anywhere else go through `Value.fromWire`. Text keeps a leading U+FEFF. `Uint8List dartToWire(Object?
  obj)`: the wire bytes of what `Value.fromDart(obj)` would build, the
  same objects and errors. One crossing per document, where reading a
  tree costs one per node. `wireToDartStrict(data, {numbers})` is
  `wireToDart` for bytes a peer sent: it refuses what the wire encoding
  does (`BadValue` naming the byte). Pure Dart, so `wasm.dart` exports the
  three too, and `package:guatiao/wire.dart` the strict one and
  `dartToWire`, for a program that loads no library.

**A tree crosses libraries as its root node**: `Value.adopt(root,
{alloc})` takes over a `calloc`ed root a call wrote (in `alloc`, default
the core library's), `value.pointer` / `ref.requireNode()` lend one to a
call, `Ref.borrowedFrom(source, find)` views a node another call found.
Built by one library, a tree is read and freed by any other, since a
value records its own allocator; the library that built it stays loaded
while the tree lives.

## Errors

Every failing `guatiao_status` throws `GuatiaoException` (`code` the raw
number, `status` the `Status` it names or `null` for one this binding
does not know, `message` a provider's own words when there were any), as
one of `BadValue`, `AllocFailed`, `WrongKind`, `NotFound`,
`NullArgument`, `Gone`, `Unsupported`, `Busy`, `CheckRefused` (a host's check
refused a file a library asked it to read), `InternalError`.

`LibraryNotFound`, `MissingSymbol` and `FloorMismatch` are this
binding's own, and are not status failures. A refusal the library words
itself carries those words in `message`.
A process whose pointers are not four or eight bytes wide gets
`UnsupportedError` when the first library loads.

## Not offered

- Kinds and providers on the web: a kind table is native code's (a
  page calls a server's providers through `remote.dart`).
- Presenting a chosen client certificate from a page (a browser does
  not); pinning a server over a page's WebSocket (only WebTransport takes
  pins).
- Serving Dart to a host that is not this Dart process (a bridge, as
  guatiao-source-py is for Python).

## Isolates

A `Value` and a `Registry` are used from the isolate that made them, like
the C handles they wrap. A table this binding serves (a provider, an
object handed or lent to a library) runs its methods on the thread of
the isolate that built it.

Without the gate, a library calling one from any other thread ends the
process, as Dart does for every isolate-local callback; its calls are the
isolate's own, made while that isolate is inside a native call.

With the gate (the library exports `guatiao_gate_new`, from
guatiao-libffi's `gate` feature: the hook's `threads: true`, or an
application crate linking `guatiao-libffi` with `gate`), each isolate
makes one gate the first time it serves a table, and every function it
hands a host answers a call from any thread: a kind's slots, an object's
`destroy`, a provider's `unload`, `available`, `create` and `destroy`.
What the calling thread sees:

- **The isolate's own thread**: the call runs at once, as without the
  gate (measured locally, about 20 ns more per call).
- **Another thread, the isolate between calls**: the call is posted to
  the isolate and the caller blocks until it has run, then gets its
  answer. The isolate takes it from its event loop, so a caller waits
  while the isolate runs Dart code; up to `gateTimeout` (five seconds)
  for the isolate to take it, and once taken, to its end.
- **Another thread, the isolate inside a call out** (a remote's slot, an
  object's `destroy`, a registry call that reaches a library, each made
  between `gateEnter` and `gateLeave`): waited for as above, but refused
  once the isolate has stayed inside that one call for `gateGrace` (20
  ms), since it may be waiting for that very thread. A run of short calls
  out refuses no one. A slot answering a status
  answers `BUSY` (a `Busy` to a Dart caller), one answering a bool (`available`)
  false. An object's `destroy` (`void(ctx)`) is never refused: it
  is posted and runs once the isolate is free, the caller not waiting. A
  void slot with more arguments is dropped.
- **Not taken in time**: refused as above; the call never runs later.
- **After the isolate has gone**: refused. A native finalizer closes the
  gate when the isolate shuts down; calls waiting are refused.

The library's entry is not behind the gate: it answers a pointer, which
no gate signature names, so a host asks for the descriptor from the
isolate's thread. A served method runs on the isolate's thread in every
case, so the isolate's own state needs no lock. On the web there is one
thread and no gate.

## Generated bindings

`lib/src/bindings.g.dart` (and `lib/ffi_symbols.yaml`) is written by
ffigen from the committed `guatiao.h` and is never edited by hand. Regenerate with `dart run ffigen
--config ffigen.yaml`, then **check the file is still over two thousand
lines**: ffigen does not fail on an entry point it cannot find, it writes
an empty file. The header's `static inline` helpers have no symbol in any
library and are skipped by design; `value.dart` reimplements them over
the generated structs, which is why reading a value needs no library at
all.
