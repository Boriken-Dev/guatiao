# Dart and Flutter

The Dart packages (`guatiao`, `guatiao_serde`, `guatiao_intake`) build the
libraries they call from guatiao's own sources. An application runs its
usual build and nothing else:

```bash
flutter build apk        # or appbundle, ios, linux, macos, windows; flutter run; dart run
```

Each package's build hook runs cargo for the target being built (on
Android, once per ABI) and the build bundles the library with the app:
beside the executable on Windows, in `lib/` of the Linux bundle, in the
APK's `lib/<abi>/`, as a framework on Apple's platforms. Nothing binary
is downloaded. The packages find what their hook bundled on their own; no
path is configured.

## One-time setup

[rustup](https://rustup.rs) and the Rust targets of the platforms you build
for, beside the platform's usual Flutter setup:

| building for | once, besides rustup |
| --- | --- |
| Windows, Linux | nothing: the machine's own target comes with rustup |
| Android | `rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android`; the NDK is the one Flutter's Android setup installs |
| macOS | `rustup target add aarch64-apple-darwin x86_64-apple-darwin` (a release app is universal); Xcode |
| iOS | `rustup target add aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios`; Xcode |

A missing piece stops the build with one sentence naming it:

```text
The Rust target x86_64-linux-android is not installed: run `rustup target add x86_64-linux-android`.
```

and likewise for cargo itself (looked for on `PATH`, then in
`~/.cargo/bin`), the Android NDK and Xcode. 32-bit x86 is not a target:
the ABI's structs are not laid out for its 4-byte alignment of a 64-bit
integer.

## What a build does

- **Source.** Inside a checkout of this repository (a `path` or `git`
  dependency), the crates in its `crates/`; from pub.dev, the crates on
  crates.io at the package's own version.
- **Cache.** Cargo's output stays in the app's `.dart_tool/`, so the first
  build compiles the crates and later ones reuse them; a build with
  nothing changed does not run the hooks at all. An edited crate is
  rebuilt.
- **Features.** The core is built with the loader and pattern checks,
  `guatiao_serde` with JSON (numbers kept as their text), TOML and YAML,
  `guatiao_intake` with pattern checks.

## Your own library

An application with a library of its own (see
[One library for your application](app-library.md)) names its crate in
its `pubspec.yaml`, and that one file is built and bundled instead of
guatiao's three:

```yaml
hooks:
  user_defines:
    guatiao:
      crate: native/myapp   # a directory holding Cargo.toml, relative to this pubspec
```

Every package then finds its surface in that file, and so does the
application for its own functions:

```dart
import 'package:guatiao/ffi.dart' show openSurface;

final mine = openSurface('guatiao').library;   // the application's own file
```

If the library exports providers through `guatiao_library_entry`,
register them using the library the binding already has open.

```dart
import 'package:guatiao/guatiao.dart';

final registry = Registry('my-host', '1.0');
final report = registry.registerCore();
```

When Android maps the library from the APK, `bundledLibraryPath('guatiao')`
may return a bare name for the system loader. `loadFile` requires a
filesystem path.

Without `crate`, `threads: true` under `guatiao` builds guatiao with the
gate (see Kinds and providers as classes); a crate of its own links
`guatiao-libffi` with its `gate` feature for the same.

## Without the hook

`build: false` builds nothing, for the three packages:

```yaml
hooks:
  user_defines:
    guatiao:
      build: false
```

The library then comes from where it came before: `GUATIAO_LIBRARY`,
`useLibrary`, `libraryDirectory` or the platform's search. A hook runs
with only a few of the environment's variables, so `GUATIAO_LIBRARY`
cannot switch the build off; at run time it still wins over the library a
hook bundled.

## Kinds and providers as classes

A kind crate commits its kinds' [description](encodings.md#a-kind-described)
beside their C header. Dart never declares them again: the `guatiao`
package writes the Dart for a description, which you commit.

```bash
dart run guatiao:kind greeter_kind.kinds.json -o lib/greeter_kind.dart
```

A document embeds every object kind its kinds reach. `--import
KIND=URI` (repeated) names one a library already declares: it is imported
and not written again, even though the document holds a copy.

For each kind it writes an abstract interface class of its required
slots (`Greeter`), one per optional slot (`GreeterShout`), a
remote class a caller holds (`GreeterRemote`), and the kind as the
interface's static `kind`.

**As a host**, a provider's table is called through the remote:

```dart
import 'package:guatiao/guatiao.dart';
import 'greeter_kind.dart';

final reg = Registry('my-host', '1.0')..scanDir(dir, rules: 'kind=greeter');
final greeter = reg.bind('acme_hello', Greeter.kind);
final answer = greeter.greet('ana');            // a Value: close it
if (greeter.has('shout')) print(greeter.shout('ana'));
```

A host that must know what it runs sets a check on its registry. Every file
the registry opens afterwards is read once, hashed, shown to the check and
mapped from those same bytes, so a file replaced while the check runs
changes nothing (not on the web, where the module is the page's own):

```dart
reg.setVerify(
  (file) {
    if (!pinned.contains(file.digest)) {
      throw StateError('${file.path} is not pinned'); // nothing of it runs
    }
  },
  placement: Placement.copy,
  dir: '/var/lib/myapp/verified',
);
final report = reg.loadFile('/opt/myapp/plugins/libgreeters.so');
// (report['loaded'] as Map)['verified']: digest, allowances, copy
```

`Checked` carries the `role`, the `path`, the exact `data` and `sha256`. A
refusal's report is `{failed, digest}`; `reg.setVerify(null)` stops checking.

The check returns nothing: returning accepts, and throwing refuses. It is
bound to the host's thread: a Dart callback called from another thread
aborts the process, so the core never makes that call. A library written in
JavaScript, Lua or Rhai is read by its source's engine on a thread of its
own, so it is refused ("own thread") before the check is called and cannot
load under a check; the check is also released on the host's thread. A file
read outside any registry call (a lazy import inside a provider call) is
refused once the host's OS thread has changed since the registry's latest
call; a Dart isolate can move between OS threads, so that refusal can come
intermittently, and it always fails closed. A registry's providers are not
shared across isolates: calling them from another isolate on the old thread
could pass the check with the wrong isolate entered. A call
the check makes on its own registry is answered `Busy`. What a check does
not cover is in
[what the check does not cover](index.md#what-the-check-does-not-cover).

**As a provider**, a class extends `Provider` and implements the
interfaces of what it serves, which is what the analyzer checks: a
missing required method, or a method taking or answering the wrong type,
does not compile. A `Library` offers it to any host in the process, a
Rust or C caller included:

```dart
import 'package:guatiao/kinds.dart';
import 'greeter_kind.dart';
import 'src/library_identity.g.dart';   // dart run guatiao:kind identity

final class Hello extends Provider implements Greeter, GreeterShout {
  @override
  Map<String, Object?> greet(String name) => {'greeting': 'hello, $name'};

  @override
  String shout(String name) => 'HELLO, ${name.toUpperCase()}';
}

final library = Library.of(packageLibrary, offers: [
  Offer.single(Hello(), named: 'hello', kinds: [Greeter.kind]),
]);
reg.registerLibrary(library);           // my_package_hello
```

`dart run guatiao:kind identity` writes the library's id and version from
`pubspec.yaml`, which an AOT program cannot read. `Offer.configured`
builds an instance per configuration the host checked against a schema.
Dart objects cross as objects of a kind both ways: a listener a host
lends, a conversation a provider hands back.

A table served from Dart runs on the thread of the isolate that built
it. Without the gate a library calling one from another thread ends the
process, as Dart does for any isolate-local callback. With it
(`guatiao_gate.h`: the hook's `threads: true`, or a crate of your own
linking guatiao-libffi with `gate`) a call from another thread is
posted to the isolate and answered, waiting up to five seconds for the
isolate to take it; once the isolate has stayed inside one call out for
20 ms it is refused (`BUSY`, `available` false), an object's `destroy`
then arriving once the isolate is free; after the isolate has gone it
is refused. The library's entry stays the isolate's own. The package's
`AGENTS.md` states each case. In a Flutter app, import the generated file with a prefix: Flutter has a `Listener` of its own.

## Widgets

`package:guatiao_flutter` holds guatiao's Flutter widgets, depending on
`guatiao`, `guatiao_intake`, Flutter's own SDK (3.47 or later) and
`material_ui`, the package whose Material widgets it draws with, so an app
gives it that package's `Theme`. Its first content is a
form renderer: `IntakeFormView` draws a `FormModel`, a schema with the
guatiao_intake form it is shown with and the value being filled in held as a
guatiao value, choosing each control from what the schema says (`type`,
`format`, `enum`, `readOnly`, `x-sensitive`, `contentEncoding`, ...).

```dart
final model = FormModel(
  schema: {
    'type': 'object',
    'properties': {
      'name': {'type': 'string', 'title': 'Name'},
      'retries': {'type': 'integer', 'title': 'Retries', 'minimum': 0},
    },
  },
  value: {'name': 'demo', 'retries': 3},
);
// In a build method, inside a scrollable:
IntakeFormView(model: model, unavailable: {'retries': 'Needs the admin role'})
```

A sensitive field is a password field (a read-only one is masked, with a
reveal toggle and a copy action); one with `format: "new-password"` is typed
twice; a path (`format: "file-path"`, `"new-file-path"`, `"folder-path"`) has a
button where the app gives `onPickPath`; a bytes field is filled and saved through
the `onPickBytes` and `onSaveBytes` callbacks the app supplies;
`unavailable` and `unavailableChoices` grey a field or a choice out with its
reason. `model.check()` answers whether the value may be saved, each shown
field's problem by its path. Every text the form draws or answers, the
schema's and the form's among them (a section's title, a choice's label, a
variant's arm), comes from a `FormWords` an app may subclass
(`FormModel(words: ...)`): a method answering `null` keeps the schema's
words, and each one taking a path is given it also without list positions
and map keys (`agents[1].name` as `agents.name`), one key for every entry.
`model.words` may be set on an open form, which draws anew and keeps what is
typed, folded and focused. It words what the library refused by the keyword
that refused and its limit (`FormWords.invalid`, given a `FormRefusal`). An
app draws fields its own way with `fieldBuilder` or `frame`, each given a
`FormFieldSlot` that reads and sets the field's value; `choicesFor` answers a field's choices
from that slot; `framed` says which fields the `frame`
draws around, and `unsetChoice` which optional booleans offer on, off and not
set in place of a switch. An entry of a list or a map of groups is
drawn by `entryBuilder` from its members' controls and buttons, begun with
what `newEntry` answers, and a field holding nothing is called what
`FieldText.unset` says. The package's own `AGENTS.md` lists every
parameter.

A secret, once revealed, is copied as any text is: it stays in the clipboard's
history and nothing clears it. An app that would keep it otherwise gives the
view a `copySecret`, and brings its own clipboard:

```dart
IntakeFormView(
  model: model,
  // Call the clipboard before awaiting anything: a browser allows it only
  // while it handles the person's action.
  // It answers whether the text was copied.
  copySecret: (context, text) => myClipboard.writeSecret(text),
)
```

It takes every copy and cut of a secret's box, by the read-only field's copy
button, the keys, the menu, a screen reader and, in a browser, the input
element's own events, and a secret's menu then offers cut, copy, paste and
select all alone. A cut takes the text out once the app answers `true`; on
`false` the text stays, and telling the person is the app's part. When the
future fails, the text stays too, nothing reaches the clipboard, and
`FlutterError.onError` hears the failure, so keep the secret out of the error.
In a browser the right-click menu is the browser's own unless the app calls
`BrowserContextMenu.disableContextMenu()`. What Flutter's engine writes to the
clipboard itself does not pass through the app: a soft keyboard's Copy or Cut
key on Android and iOS, and iOS's three-finger gestures.

The whole form can be gone through with arrows and OK alone, as with a
remote: suggestions open on OK, and an arrow into a list or a map lands in
a box or an entry, not on a button that adds or removes.

A field whose schema depends on another, such as a provider's settings by
the provider chosen, is a part: `FormModel(partFor:)` answers, from the
field's slot, a `FormPartReady` with the part's schema and form (drawn as
the field's value, or with `beside: true` next to it in the object holding
it), a `FormPartPending` while it is being asked for, or a
`FormPartUnknown` with why it cannot be had. What a field holds belongs to
the part's `id`: choosing another provider shows its settings empty, or as
the person left them earlier in the form, and choosing the first again
shows what is stored; nothing passes between ids, a secret least of all,
and what was typed for the ones not chosen is wiped at `close`. A pending
part keeps the form from being saved (`check()` reports it); an unknown one
lets it be, its stored settings written back untouched. `partFor` is asked
again after every change and at `partsChanged()`, and a part with the same
`id` costs nothing. `FormModel(held:)` names values a host keeps and the
form may not show: each shows as set and is not checked, and
`value(placeholder: '[redacted]')` writes the placeholder there, which
`unredact` puts back.

## The example

`examples/flutter_app` in the repository is a Flutter app using the three
packages from the checkout. It builds a value, writes it as JSON, reads it
back, finds a field by its path, serves a greeter written in Dart and
calls it back through its table, and prints where each library was loaded
from:

```bash
cd examples/flutter_app
flutter build windows    # or apk, linux, macos
GUATIAO_EXAMPLE_EXIT=1 build/windows/x64/runner/Release/flutter_app.exe
```

```text
guatiao example: json {"host":"10.0.0.1","port":5900,"agent":[{"name":"first"},{"name":"second"}]}, agent[1].name second
guatiao example: kinds: greeter {greeting: hello, ana}, heard [hello, bo]
guatiao example: libraries: guatiao ...\guatiao.dll; guatiao_serde ...\guatiao_serde.dll; guatiao_intake ...\guatiao_intake.dll
```

On Android the same three lines are in the log under the `flutter` tag.
`examples/dart_host` and `examples/dart_provider` are a host and a
library in plain Dart: the host calls greeters written in Rust, C, Python
and Dart through the classes, and has a Rust caller call the Dart one;
`dart build cli` makes it an AOT executable.
