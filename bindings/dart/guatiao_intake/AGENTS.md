# guatiao_intake (Dart) — API header

Taking a value in from a person, over the `guatiao_intake` C ABI:
https://github.com/Boriken-Dev/guatiao/
Self-contained — this file ships with the package, so it names no repo path.
Built on package:guatiao (`Value`, `Ref`, its errors,
`package:guatiao/ffi.dart`), at the same version. 32- and 64-bit native
platforms, and the web over the module the page loaded (below).

## Finding the native library

Importing touches nothing native. The first call that needs it opens the
library, through package:guatiao's `openSurface('guatiao_intake')`:

1. a library registered with package:guatiao's `useLibrary` for
   `'guatiao_intake'` (with no `forSurfaces`, any library exporting
   `guatiao_intake_check` is registered for it);
2. `GUATIAO_INTAKE_LIBRARY`: a file taken as it is, or a directory holding
   `guatiao_intake.dll` / `libguatiao_intake.so` /
   `libguatiao_intake.dylib`;
3. `GUATIAO_LIBRARY`: such a directory; or a file, used when it exports
   `guatiao_intake_check` (an application's own library carrying several
   surfaces), else the library beside it;
4. the library this package's build hook bundled, else the one
   package:guatiao's hook bundled when it exports `guatiao_intake_check` (an
   application's own crate);
5. package:guatiao's `libraryDirectory`;
6. the platform's own search, by name.

Not found throws `LibraryNotFound` naming every route. `library()`
answers the opened `NativeLib`. The library carries the core too, so one
file can serve both packages.

## The build hook

`hook/build.dart` builds the crate `guatiao-intake` from source with cargo
for the target a Dart or Flutter build names, with a schema's patterns checked (the core crate's `regex`),
and bundles it as the code asset `package:guatiao_intake/guatiao_intake`: it is
package:guatiao's `buildHook` (`package:guatiao/hook.dart`), and needs
what that does. It builds nothing when package:guatiao's hook built the
application's own crate (`crate:`) or was told `build: false`. Dart 3.10
or newer.

## On the web

The same functions under dart2js and dart2wasm, through the one
WebAssembly module the page loaded with package:guatiao's `loadModule`:
every surface is called in that module, since a value lives in its
memory. The module must carry this surface (`guatiao_intake_check`): an
application's own crate built with it, or for forms
`guatiao_intake.wasm` itself. Without it every function throw `LibraryNotFound`.
`library()` answers the module (`WasmModule`), and every `alloc:` is an
`Address` (package:guatiao/wasm.dart) rather than a `Pointer`.

A web build bundles no library and does not miss the module (loading it
then throws package:guatiao's `ArgumentError`, naming this command): build
it before `flutter build web`, in the application's folder:

`dart run guatiao_intake:web [-o PATH] [--crate DIR] [--source DIR] [--offline]`

- writes `web/guatiao_intake.wasm`: values, schemas and forms, a schema's
  patterns checked, built from source by cargo in release.
- `-o`: another file, or a folder that is there. Paths are from the
  application's folder.
- `--crate`: builds the application's own crate (a `cdylib`) instead; the
  file takes its name.
- `--source`: the guatiao checkout to build from; else the one the package
  sits in, else crates.io at the package's version, as the build hook.
- `--offline`: cargo fetches nothing.
- Exits 0; 1 with a sentence on stderr where cargo, the Rust target
  `wasm32-unknown-unknown` (`rustup target add wasm32-unknown-unknown`), the
  `web` folder or the source is missing, or the build fails; 64 for other
  arguments. Nothing is written unless it exits 0.
- cargo's files are in `.dart_tool/guatiao_intake/web/`, which a second run
  reuses. `dart run` first runs the application's build hooks, so the first
  run also builds the native libraries for this machine. With no cargo at
  all it is a hook that fails: `dart run` exits 255, the same sentence in
  its output.

## Forms

```dart
import 'package:guatiao_intake/guatiao_intake.dart' as intake;

intake.check(schema, formDoc);          // null, or the error map
intake.layout(schema, formDoc);         // [{'section': ..., 'fields': [...]}, ...]
intake.isVisible(schema, formDoc, 'key', values);   // bool
intake.at(value, 'agent[1].name');      // a borrowed Ref, or null
intake.forSchema(schema);               // the form a schema implies (a Value to close)
intake.formFor(formDoc, schema, 'path');   // a Value to close, or null
```

- `Map<String, Object?>? check(Ref schema, Ref form, {alloc})`: `null`
  when `form` fits `schema`, else the error map (`kind`, `at`, and
  whichever of `path`, `id`, `field`, `expected`, `message` apply; a
  refused condition adds the field's `keyword` and `limit`).
- `List<Map<String, Object?>> layout(Ref schema, Ref form, {alloc})`: the fields in
  sections, in order.
- `bool isVisible(Ref schema, Ref form, String key, Ref values)`.
- `Ref? at(Ref value, String path)`: a bracket is a position or a map key
  by what it is applied to; `null` for a path that names nothing or is
  not a path.
- `Value forSchema(Ref schema, {alloc})`: one section per distinct
  `x-section`, ids only, plus each member's own form.
- `Value? formFor(Ref form, Ref schema, String path, {alloc})`: the form
  for the field at `path`, the assigned one laid over the implied one.
- `Value? providerForm(Object? schema, Object? meta, {alloc})`: the form a
  provider is shown with, its own under `meta[providerFormKey]` laid over
  the one `schema` implies; `null` when it has neither. Each argument is
  a `Ref`, plain Dart data (an entry of `Registry.catalog()` holds plain
  maps) or `null`; what is not a map is skipped, as reading the key by
  hand skips it.

## The flat store

A value kept as `key -> text`, one entry per leaf (a tagged
field's discriminant under its key and its payload under `key.member`, a
list as `agent[0].name`, an open map as `env[PATH]`). A leaf is the text
its field spells it as: a number as written, bytes as padded base64, an
open value as compact JSON. `docs/encodings.md` ("A value in a flat store")
has the grammar and `crates/guatiao-intake/tests/vectors/flat.json` the
vectors this package runs:

```dart
intake.resolve(schema, 'auth.password');  // borrowed Ref onto the field, or null
intake.flatKeys(schema, 'auth');          // List<String>; WrongKind for an unknown key
intake.flatten(schema, 'auth', value);    // Map<String, String>; WrongKind when it does not apply
intake.unflatten(schema, 'auth', store);  // Value to close, or null; store is a
                                          // Map<String, String> or a Ref onto one
intake.validateTexts(schema, store);      // null, or the error map
                                          // {key, known | expected keyword limit, message}
```

A container with entries never writes its own key; an empty list is `'[]'`
and an empty object `'{}'` at its key, so an empty list and an absent one
differ. `unflatten` comes back typed (an integer field is a number, a boolean
a bool, bytes are decoded from base64, an open value is read as JSON), drops
an entry the schema does not declare, and leaves out a text that does not
read as its field's kind. It answers `null` only for "nothing stored": no
such field, no entry under it, or a discriminant that names no arm. A store
that is not text to text throws `ArgumentError`.

`validateTexts(schema, store, {alloc})` is the check that names what
`unflatten` would leave out: `null` when every key is declared, reads as its
field's kind and passes the field's constraints, else
`{'key': 'agent[1].port', 'expected' | 'known': ..., 'message': ...}` with the
store key; the text is never quoted. A refused text's map also holds
`keyword`, the JSON Schema keyword that refused (`minimum`), and `limit`,
its value in the schema (`10`), each left out where the schema gives none. A required field is satisfied by any
entry at or under its key.

## Arguments and answers

Every argument is a `Ref` of package:guatiao (a `Value`, a borrowed view
included), built by any guatiao library. What `resolve` and `at` return
is a read-only view: it holds the tree it came from, is found again on
every access, and throws `StateError` once that is closed; any write
throws `StateError`, and `.clone()` copies it out. A `Value` answered is
built in `alloc` (default the library's own allocator); `close()` it. A
refusal throws the status's `GuatiaoException`.

## A provider's form

A provider's form travels in its `meta`, under `providerFormKey`
(`'form'`), beside the configuration schema it is shown with:

```dart
final meta = reg.providerMeta('acme_dialer');    // null when it declares no meta
try {
  final form = meta!.asMap()[intake.providerFormKey]!;
  final schema = reg.providerConfig('acme_dialer')!;
  intake.check(schema, form);                    // null: it fits
  intake.layout(schema, form);
} finally {
  meta?.close();
}
```

## Generated bindings

`lib/src/bindings.g.dart` is written by ffigen from `guatiao_intake.h`,
reusing package:guatiao's types through its symbol file, and is never
edited by hand.
