# guatiao (Node.js) — API header

Node.js and TypeScript bindings over the `guatiao` C ABI:
https://github.com/Boriken-Dev/guatiao/
Self-contained — this file ships inside the npm package, so it names no
repository path.

ESM only, typed (`.d.ts` beside every module), Node 22 or later, 64-bit
platforms and 32-bit ARM (`WORD` in `guatiao/ffi` is the pointer width). The one runtime dependency is `koffi`, a foreign-function
interface whose native part comes prebuilt per platform; this package
ships no native code of its own.

## Entry points

| import | what |
| --- | --- |
| `guatiao` | `Value`, `Ref`, `MapRef`, `ListRef`, `Registry`, `Instance`, `Tag`, `Status`, `redact`, `unredact`, `wipingAlloc`, `RevealedBytes`, `useLibrary`, the errors |
| `guatiao/kinds` | `kindsOf`, `kindOf`, `describeKinds`, `Kind`, `slot`, `kind`, `t`, `Implementation`, `Remote`, `ObjectHandle`, `DescribedKind`, `liveObjects`, `onlyRustAndC`; the types a kind written as an interface is spelled with: `u8`..`u32`, `i8`..`i64`, `u64`, `usize`, `isize`, `f32`, `f64`, `BytesMut`, `Borrowed`, `Taken`, `Lent`, `ObjectKind`, `MapAnswer`, `ListAnswer`, `ValueAnswer`, `SensitiveText` |
| `guatiao/describe` | `describeInterfaces`, `floorHashOf`, `DescribeError`: a kind written as TypeScript interfaces, read into its description (needs `typescript` 7.0 or newer, and the library for the floor hash) |
| `guatiao-kind` (bin) | writes `<base>.js` and `<base>.d.ts` from a kinds description, or from TypeScript interfaces |
| `guatiao/provide` | `Provider`, `library`, `libraryOf`, `Library`, `s` (configuration schemas) |
| `guatiao/host` | `providers`, `get`, `bind`, `HostServices`, `ProviderView`: what a library asks its host |
| `guatiao/time` | `PlainDate`, `PlainTime`, `PlainDateTime`, `Span`, instants, exact lengths |
| `guatiao/wire` | `announce`, `send`, `close`, `Receiver`, `Frame`, `Event`, the refusals |
| `guatiao/ffi` | for a package over another guatiao library: `openSurface`, `Surface`, memory, `adopt`, `borrow`, `nodeOf`, `withNodes`, `wireToJS`, `jsToWire` |
| `guatiao/web/wire.mjs` | the wire encoding for a page: `wireToJS`, `jsToWire`, `TapeWriter`, `TapeError`, with no native library and no build step |

JSON, TOML and YAML are the package `guatiao-serde`, forms
`guatiao-intake`: each over its own library, built on `guatiao/ffi`.

## Finding the native library

Importing the package touches nothing native: koffi loads on the first
call that needs it (or when a kind is described), and the library
on the first call that needs it, found in this order:

1. `useLibrary(pathOrUrl)`, when called before that first call: a file
   exporting the ABI, whatever it is called, or a directory. Naming
   another file once one is loaded throws; naming the same one does
   nothing.
2. `GUATIAO_LIBRARY`: a directory holding `guatiao.dll` /
   `libguatiao.so` / `libguatiao.dylib`, or a file, taken as it is.
3. The platform's own library search, by file name.

Not found throws `LibraryNotFound` naming each route. A symbol the loaded
build does not export throws `MissingSymbol` (`.symbol`, `.feature`) when
called.

## Values

`Value` owns a root node; `close()` frees it (`using v = new Value(...)`
does it at the end of the scope; a value dropped unclosed is freed when it
is collected). `Ref` addresses a node inside a tree by a path of keys and
indices, walked fresh on every access, never a cached address: a write
next to a node can move the array it sits in. `MapRef` and `ListRef` are
`Ref`s over a map and a list. `Value` is itself a `Ref` onto its root.

```ts
import { Value } from 'guatiao';

using v = new Value({ host: '10.0.0.1', port: 5900, tags: ['a', 'b'] });
const m = v.asMap();
m.get('port')?.toJS();          // 5900
m.set('port', 5901);
m.keys();                       // ['host', 'port', 'tags']
m.get('tags')!.asList().push('c');
v.toJS();                       // back to a plain object
```

**Construction**: `new Value(x)` converts plain data: `undefined` ->
absent (and `new Value()` is absent), `null` -> null, `boolean`, `number`
and `bigint` -> number (its exact text: `String(n)`, `-0` kept; a
non-finite number is a `RangeError`), `string` -> string (a lone
surrogate is a `TypeError`), `Uint8Array` / `ArrayBuffer` / any typed
array -> bytes, an array -> list, a plain object or a `Map` with string
keys -> map, a `Value` or `Ref` -> a deep copy. Anything else (a `Date`, a
class instance, a cycle) is a `TypeError`. Also `Value.from(x)`,
`Value.absent()`, `.null()`, `.bool(b)`, `.string(s)`, `.bytes(data)`,
`.number(text)` (the exact text, no `number` on the way), `.map()`,
`.list()`. Every builder takes `{ alloc }`, the address (`bigint`) of a
`guatiao_alloc` the caller keeps alive while the tree lives.

**Reading**: `ref.toJS({ numbers, maps })` walks the whole node.
`numbers: 'auto'` (default) gives a `number` for a fraction or an
exponent and for a safe integer, a `bigint` for a larger integer;
`'bigint'` a `bigint` for every integer; `'text'` the exact text. `maps:
'object'` (default) gives plain objects (a key named `__proto__` is data)
and `'map'` gives `Map`s. Text keeps a leading U+FEFF. Absent reads as
`undefined`, bytes as a `Uint8Array` copy. `toJS<T>()` is an unchecked
cast. `ref.boolOr`,
`intOr(fallback: bigint)` (a signed 64-bit integer; a fraction, an
exponent, another kind or out of range falls back, never truncates),
`numberOr`, `stringOr` read one field. Also `ref.tag` (a `Tag`),
`isAbsent()`, `isNull()`, `isSensitive`, `reveal(fn)` (see Secrets),
`toString()`, `asMap()` / `asList()` (`TypeError` for another kind),
`clone()` (a deep, independent `Value`), and `value.wipe()`.

**`MapRef`**: `size`, `has(k)`, `get(k)` (a `Ref`, or `undefined`),
`set(k, v)` (returns the map), `delete(k)` (whether there was one),
`keys()`, `values()`, `entries()` (arrays, as the map is now), iteration
over `[key, Ref]`, `clear()`, `copyFrom(other)`. Keys compare as UTF-8
bytes and keep insertion order.

**`ListRef`**: `length`, `at(i)` (negative from the end; `undefined`
outside), `push(...values)` (returns the length), `removeAt(i)`
(`RangeError` outside), `clear()`, iteration over `Ref`s, and `set(i, v)`
and `insert(i, v)`, which are O(n): the C surface only appends and
removes, so they clone every element, clear and push back.

A closed value, or a borrowed view whose source is closed or whose call
has returned, throws `TypeError` on any use.

## Registry

```ts
import { Registry } from 'guatiao';

using reg = new Registry('my-host', '1.0');
reg.scanDir('/path/to/plugins', { rules: 'kind=greeter' });   // rules: newline-separated
reg.providers('greeter');        // plain objects, best first
reg.catalog();                   // every provider, none built: providers() plus available/reason, config, meta, library_key, library_version, digest or digest_error
reg.best('greeter');             // { key, id, version, library, display_name, from, kinds, has_config, vtable_size }
reg.whyNot('codec');             // { available: false, why: 'nothing-claims-it', ... }
const greeter = reg.bind('acme_hello', Greeter);                // a Remote (see Kinds)
using instance = reg.create('acme_shouter', { prefix: 'hey' }); // an Instance
instance.bind(Greeter).greet('ana');
```

Also `loadFile(path)`, `scanPath(spec, { descending, rules })`,
`registerEntry(name, entry)` (the address of a `guatiao_library_entry`),
`registerLibrary(library)` (see Providers), `libraries()`,
`catalog()` (every provider of every loaded library, best first, for a
settings screen, with none built: what `providers()` holds plus
`available` (asked now) and `reason`, `config` and `meta` when it
declares them, `library_key`, `library_version`, and `digest`
(`'sha256:'` and the hex of the file its library was mapped from,
while it is still that file) or `digest_error` saying why not; the
first call reads each library file in full; `providerForm` of
`guatiao-intake` answers the form to show an entry with),
`provider(key)`, `available(kind)`, `providerAvailable(key)` (`{
available, reason? }`), `keyedBy(template)` / `librariesKeyedBy`,
`setPriority` / `priority`, `importSearch` (get and set, `ImportSearch`:
where Windows finds what a file the registry opens imports; `'library'`,
the default, looks beside the file, beside the host's executable and in
the system directory, `'path'` also in the current directory and on
`PATH`, as a Node host adding a Python bridge needs; unix ignores it),
`setVerify(check, { placement, allow, dir }?)` (verified loading: every file
the registry opens from now on is shown to `check(Checked)` as its `role`
(`'library'`, `'source'`, `'import'`, `'file'`), `path`, the exact `data`
bytes and their `sha256` (`digest` spells the hash as a report does);
returning exactly `true` accepts; any other answer (`false`, nothing,
`null`, a number, a string) and throwing refuse, and nothing of the file is
mapped or run: an answer is refused with "the host's check answered X, not
true", a thrown `GuatiaoError` keeping its status and anything else
`CheckRefused` with its text. The check is bound to the host's thread
(`GUATIAO_VERIFY_SAME_THREAD`: koffi would marshal a call from another
thread to the event loop the host is blocked on), so a file a JavaScript,
Lua or Rhai source reads on its engine's own thread is refused ("own
thread") before the check is called and such a library cannot load under a
check; the callbacks are released on the host's thread. A call the check
makes on its own registry is answered `Busy`. `placement` is `'held'` (the
file itself, held) or `'copy'` (kept in `dir`); `allow` lists `'unheld'`,
`'sharedCopyDir'`, `'copyByPath'`, `'changedDeclaration'`. A load's answer is
`{ failed, digest }` when refused and carries `loaded.verified` (`digest`,
`allowances`, `copy`) when accepted; `setVerify(null)` stops checking; a bad
setting is `BadValue`, a placement the platform lacks `Unsupported`, and the
koffi callbacks are unregistered after the core releases the setting),
`providerTable(key, kind?)` (`{ table, size,
ctx }`, `table` `0n` for none), `providerConfig(key)` (a borrowed,
read-only `Ref` onto the schema, never closed), `providerMeta(key)` (a
copy of the provider's `meta` as a `Value` you close, `undefined` when it
declares none, `NotFound` for an unknown key; its form is under `'form'`,
`providerFormKey` of `guatiao-intake`), `kindDescriptions(key)` (the
document of the kinds the provider serves and the object kinds they
reach, what `kindsOf` binds, so no `.kinds.json` is needed; `undefined`
when it carries none, `NotFound` for an unknown key, `BadValue` for one
that is not a description), `host()` (the
`guatiao_host_info *`), `close()` / `using`. Every answer that is data is
a plain object or array, already freed.

`bind(key, kind)` answers the provider's table for that kind as a
`Remote` over its own instance: `NotFound` when it serves none,
`FloorMismatch` when the table is not the one the kind describes. An
`Instance` (`create(key, config)`, the configuration checked against the
provider's schema first) binds the same way; its `close()` reaches the
provider that built it, even after a retire or a refresh that loaded a
new build under the key.

`retire(libraryKey)` takes a library out and leaves it mapped until
nothing uses it; `collect()` closes every retired library whose own
`unload` agrees and answers their keys, as does the next load, retire or
unload. `unload(libraryKey, { unchecked })` unmaps when the library
agrees: `Busy` while something it handed out lives, `Unsupported` with no
`unload` function, `WrongKind` for a library linked rather than mapped,
`NotFound` for none. **Both take the LIBRARY key** (`%id` by default). No
table, `ctx` or borrowed schema taken from it is used again.

**Sources**: `addSourceFile(path, config)` maps a file exporting
`guatiao_source` (a bridge to another language) and adds the source it
answers, refusing with its words; `sourceFileSettings(path)` answers the
JSON Schema a source file declares for its configuration (with the
registry's `import_dirs`) as plain data, without mapping it (`NotFound`,
`WrongKind`, `BadValue` as the status says); `watchDir(dir, { rules })` watches a
directory; `refresh()` makes the registry agree with every source,
answering `{ loaded, retired, skipped, refused, notes? }`. `notes`
(`{ source, subject, text, detail }[]`) is there only when a source said
something worth showing that is neither a refusal nor a skip, each note
the first refresh its source answers it (the remote source names its TLS
settings that differ from modern there, `detail` `{ setting, value, modern }`).
Nothing refreshes on its own.

## Kinds: calling a table, serving one

**A kind that exists is loaded, never declared again.** A kind crate
commits its kinds' description beside their C header
(`<crate>.kinds.json`: `{ kinds: [{ name, floor_hash, object,
slots: [{ name, required, fallible, args, answer }] }] }`, the format on
the docs site's encodings page). Two ways to load it:

- **`guatiao-kind DOCUMENT [--out BASE] [--from MODULE] [--import KIND=MODULE]... [--check]`**
  writes `BASE.js` (it calls `kindsOf` on the document, embedded) and
  `BASE.d.ts`, both committed. For each kind the declarations hold an
  interface of the kind's name in PascalCase (`greeter` is `Greeter`; its
  required slots as methods, the others optional, each slot's name
  in camelCase), a `<Kind>Remote` interface (what a caller holds), and a
  value of the kind's name (`DescribedKind<Greeter, GreeterRemote>`):
  TypeScript merges the two, so `implements Greeter` and `static kinds =
  [Greeter]` name one import. `BASE` defaults to the document's path
  without `.kinds.json`; `--from` is the guatiao package's specifier
  (default `guatiao`); `--check` writes nothing and exits 1 when the files
  are not what it would write. A slot naming an object kind outside the
  document is refused unless `--import kind=./other_kind.js` names the
  module written for the document that describes it (repeated per kind;
  `generate(document, { imports })` from code): the module loads it as a
  known kind and the declarations import its interfaces. A kind named by
  `--import` is imported, never declared, even when the document embeds a
  copy of it.
- **`guatiao-kind FILE.ts... --out BASE [--document FILE] [--project
  TSCONFIG] [--from MODULE] [--check]`** reads the kinds from TypeScript
  interfaces (below) instead, writes the document (`BASE.kinds.json`, or
  `--document`) and then the same two files from it. `--out` is required
  (the files cannot go beside the `.ts`); the files are read through the
  `tsconfig.json` above them, or `--project`. `--check` compares all
  three files.
- **`kindsOf(document, { known? })`** (the object, or its JSON text)
  answers each kind by its name; **`kindOf(description, { known? })`** one
  kind. An object kind a slot names is found in the document, else among
  `known`. An object kind may name itself (a node answering nodes), or a
  kind that names it back; such a kind is reached once both are made.
  `TypeError` naming the kind, the slot and the argument for a document
  that is not one, a `type` it does not know, or a kind that is no object
  kind named by itself through its slots. **A kind only Rust and C
  carry** (a slot lending records, or one opening an object of such a
  kind) is a property that throws `TypeError` when read: "the kind run
  is not bound from JavaScript: slot `pull` takes records (`Unit`), which
  only Rust and C carry"; the other kinds bind. `guatiao-kind` writes a
  comment in its place. **`onlyRustAndC(kinds)`** answers those kinds'
  reasons, by name.

```ts
import { Greeter } from './greeter_kind.js';   // written by guatiao-kind
export class Hello extends Provider implements Greeter {
  static override readonly kinds = [Greeter];
  greet(name: string) { return { greeting: `hello, ${name}` }; }
}
```

**A kind defined here**, with no header behind it, is a class extending
`Kind` whose static fields describe it: `kind` (its name; default the
class name in snake_case), `floorHash`, `object` (an object kind), `doc`,
and `slots`, a `slot(...args)` per slot in table order, refined by
`.returns(answer)`, `.required()`, `.fallible()`, `.sensitive()`,
`.doc(text)`, `.named(...argNames)` (the arguments' names in the
description, one per argument or a `TypeError` when the kind is described;
default `arg0`, `arg1`) and `.since(n)`; `generations` names the hash of
each generation after the first for a kind that grew (below). The class itself is
the kind wherever one is asked for; it is described on first use, which
must be at module level like `kind()`. `Implementation<typeof Echo>` and
`Remote<typeof Echo>` read its statics.

```js
import { Kind, slot, t } from 'guatiao/kinds';

export class Echo extends Kind {
  static kind = 'echo';
  static floorHash = 0x6563686f;
  static slots = {
    echo: slot(t.str).returns(t.text).required().fallible(),
  };
}
```

**`describeKinds(kinds)`** answers the document of `kinds` (anything a
provider lists: a class extending `Kind`, a value `kind()` or `kindsOf()`
made) and the object kinds their slots reach, each once, in the format
`kindsOf` loads and the Dart generator reads. A method's slot name is its
snake_case (`greetInto` is `greet_into`); a method that would not come
back the same (`parseHTTP`) throws `TypeError`, as do two different kinds
of one name. A borrowed `t.value` is described as not null, and
`t.nullable(t.value)` as `nullable`.
`describeKinds(Object.values(kindsOf(document)))` equals `document`.

**A kind written as TypeScript interfaces** (`guatiao/describe`),
`await describeInterfaces(files, { project? })`: the document of every
exported interface of the file or files, then the object kinds their slots
reach, whichever file they are in. Needs the `typescript` package, 7.0 or
newer (its compiler API, marked unstable there; an optional peer
dependency): `DescribeError` says so when it is missing, and names file,
line and column for an interface that is not a kind. The files are read
through `project` (a `tsconfig.json`, which says where `guatiao/kinds`
is), else the nearest one above each file.

- An interface is a kind named after it in snake_case (`@kind name` says
  otherwise); `extends ObjectKind` makes it an object kind, and extending
  anything else is refused. A doc comment is the kind's `doc`.
- A method is a slot, in order: `name?(...)` an optional one, a plain one
  required, in any order. `@throws` marks it fallible; `@sensitive` (or
  `SensitiveText` as its answer) marks it sensitive; `@since n` marks a
  slot added in generation `n`, which must be optional (`name?`);
  its doc comment is the slot's. A name must come back from its snake_case
  (`methodName(slotName(m)) === m`). No type parameters, optional or rest
  arguments; an answer is always written (`: void` for none).
- The types, found by the `@guatiaoType` tag on their declaration, so an
  alias (`type Id = u64`) or a renamed import reads the same:

| TypeScript | as an argument | as an answer |
| --- | --- | --- |
| `u8` `u16` `u32` `i8` `i16` `i32` `f32` `f64` `u64` `i64` `usize` `isize` | the scalar | the scalar |
| `boolean` | `bool` | `bool` |
| `string` | `str` | `text` |
| `Uint8Array`, `BytesMut` | `bytes`, `bytes_mut` | -- |
| `Ref`, `MapRef` (or `Borrowed<...>`); `Ref \| null` | `value`, `map` borrowed; a value that may be null | -- |
| `Taken<Ref>`, `Taken<MapRef>`, `Taken<ListRef>` | the tree handed over | -- |
| `Lent<Ref>`, `Lent<MapRef>`, `Lent<ListRef>` | the tree lent | -- |
| `Taken<K>`, `Lent<K>`; `K`, an object kind | `object` taken, lent | `object` of `K` |
| `ValueAnswer`, `MapAnswer`, `ListAnswer`, `SensitiveText` | -- | `value`, `map`, `list`, sensitive `text` |

  A bare `number` or `bigint`, a union (but `Ref | null`), a bare object
  kind as an argument, a bare list, or anything else is refused. The
  scalar types mark a plain `number` or `bigint` without changing it: a
  plain value fits a `u32`, and a `u32` is not an `i32`. `Taken<K>` and
  `Lent<K>` of an object kind are `K` (with `close()` and `Disposable`
  for `Taken`): close to what a provider is handed, not the `Remote`.
- The floor hash is `@floorHash N` when written, else the library's
  `guatiao_kind_floor_hash` (so describing loads it): the FNV-1a (32-bit)
  of `provider` or `object` and every slot in table order as
  `name(args)->answer` spelled as Rust spells them (`&str`, `&mutMap`,
  `Result<Map,ProviderError>`, `()`): a trait's slots hash the same,
  except where one passes or answers an object, which Rust spells with the
  trait's own name (`floorHashOf(object, slots)`).

**Underneath all of these, `kind()`**: a method per slot in the header's order
(the `methods` object's order), the shapes from `t`, and the header's
`<table>_FLOOR_HASH`. TypeScript infers what a provider implements and
what a caller holds.

```ts
import { type Implementation, kind, t } from 'guatiao/kinds';

export const Listener = kind('listener', {
  floorHash: 1867921573,
  object: true,
  methods: { heard: { args: [t.str], required: true } },
});
export const Greeter = kind('greeter', {
  floorHash: 2032737757,
  methods: {
    greet: { args: [t.str], answer: t.map, required: true, fallible: true },
    shout: { args: [t.str], answer: t.text },
    greetInto: { args: [t.str, t.lent(Listener)], fallible: true },
    check: { args: [t.lent(t.map)], answer: t.bool, fallible: true },
  },
});
export type Greeter = Implementation<typeof Greeter>;
```

`kind(name, { floorHash, object?, methods })`: `required` marks a slot
every table fills, wherever it is, `fallible` one ending in
`guatiao_provider_error *err`, `sensitive` one whose answer is a secret
(not part of the floor hash; text answers a `Value` kept in
`wipingAlloc()`, `SensitiveText` on the implementation), `object: true` an
object kind (`destroy` first). A slot is found by position, so a method's name is free; it may
not be `has`, `close`, `closed`, `kind`, `ctx`, `size`, `table`, `then`
or a name `Object.prototype` has. A description that is not one throws
`TypeError` naming the method. `Implementation<typeof K>` is what a
provider or an object implements (required methods mandatory, the rest
optional); `Remote<typeof K>` what a caller holds; `ObjectHandle<typeof
K>` an object of an object kind the caller owns.

| shape | C | a caller passes / gets | a method receives / returns |
| --- | --- | --- | --- |
| `t.bool`, `t.i8`..`t.i32`, `t.u8`..`t.u32`, `t.f32`, `t.f64` | the scalar | `boolean` / `number`, range-checked (`RangeError`) | the same |
| `t.i64`, `t.u64`, `t.usize`, `t.isize` | the scalar | `number` or `bigint` / `bigint` | `bigint` / `number` or `bigint` |
| `t.str` | `guatiao_str` | `string` | `string` (`BadValue` if not UTF-8) |
| `t.bytes` | `guatiao_bytes` | a `Uint8Array`, `ArrayBuffer` or typed array | a `Uint8Array` copy |
| `t.bytesMut` | `guatiao_bytes_mut` | a `Uint8Array`, written in place | a `Uint8Array`, copied back when it returns |
| `t.text` (answer) | `guatiao_string *out` | `string` | `string` |
| `t.value` | `const guatiao_value *` | a `Ref` or plain data; `null` and `undefined` are a null value, what an `Option<T>` argument of a Rust kind reads as `None` | a read-only `Ref`, valid for the call |
| `t.nullable(t.value)` (`nullable` in a description, `Ref \| null` in an interface) | `const guatiao_value *` that may be null | a `Ref` or plain data; `null` and `undefined` are no value at all, a null pointer, and `Value.null()` the null value | a read-only `Ref`, or `null` for no value |
| `t.map` | `const guatiao_map *` | a `Ref` or plain data | a read-only `MapRef`, valid for the call |
| `t.list` | `const guatiao_list *` | a `Ref` or plain data | a read-only `ListRef`, valid for the call |
| `t.taken(t.map)`, `t.taken(t.list)`, `t.taken(t.value)` | a tree handed over | a `Value` (moved: left absent), a `Ref` (copied) or plain data | a `Value` it owns, moved into this binding's allocator on arrival (copied only where the caller built it elsewhere), so it may be kept past the caller's library; taken, and freed, even when another argument refuses the call |
| `t.lent(t.map)`, `t.lent(t.list)`, `t.lent(t.value)` | a tree lent (`&mut`) | a `Value` or `Ref`, changed where it stands | a writable `MapRef` / `ListRef` / `Ref`, valid for the call; what it adds is built in the allocator the tree records, and what a callee built elsewhere, or wrote over it, is moved, once the call returns, into the allocator the tree recorded when it was lent; a refused move is the call's error (the slot's own refusal first), and so is a key the callee wrote into a lent map that is not UTF-8, removed and freed (bad value), what it answered freed |
| `t.map`, `t.list`, `t.value` (answer) | `guatiao_map/list/value *out`, a carrier | a `Value` to close | a `Value`, a `Ref` or plain data, built in the allocator the carrier names; a `Value` answered is moved into this binding's allocator on arrival when the slot built it in its own |
| `t.taken(K)`, `K` an object kind | `guatiao_object` | an object implementing `K`, or an `ObjectHandle` | an `ObjectHandle` it owns |
| `t.lent(K)` | `const guatiao_object *` | an object implementing `K`, or an `ObjectHandle` | a `Remote`, valid for the call |
| `K` (answer) | `guatiao_object *out` | an `ObjectHandle`; `close()` destroys it once | an object implementing `K`, or an `ObjectHandle` |
| no `answer` | -- | `undefined` | anything, ignored |

A description names the same shapes: its scalars as `t` does (`i64`,
`usize`, ...), `str`, `bytes`, `bytes_mut` (`t.bytesMut`), `text`;
`value`/`map`/`list` with `pass` `borrowed` (`t.value`, `t.map`, `t.list`;
a `nullable` value `t.nullable(t.value)`),
`taken` (`t.taken(...)`) or `lent` (`t.lent(...)`); `object` with its
`kind`, `pass` `taken` or `lent`, and as an answer the object kind
itself. `kind()`, a kind class and `kindsOf` refuse, as `#[guatiao::kind]`
and the library's reader do, a kind with no slot, two arguments of one
slot with one name (`argNames`), a slot named `header`, `t.bytesMut` on a
kind that is not an object kind, and an object
passed or answered on a slot that is not `fallible` (`TypeError`).

**A kind that grew.** A slot added after the kind was born says the
generation it came in (`since: n` in `kind()` and a description,
`.since(n)` in a class, `@since n` on an interface method), from 1 in the
order of the slots with none left out, and is optional; the kind says
`generations`, the hash of each later generation in order (the header's
`<KIND>_GENERATION_<n>`; `describeInterfaces` computes them with
`generationHashesOf`, which `@generations` beside a pinned `@floorHash`
overrides). A required later slot, a `since` of 0 or on the first slot, a
generation left out or out of order, and `generations` of another length
than the slots reach are a `TypeError`. Each later generation's slots
follow a pointer-sized word holding its hash; a table served from
JavaScript fills every word and leaves null the methods its object lacks.
A remote reads a table at any generation: a slot of a generation the
table was built before is absent, a word holding another hash, a word of
0 beside a filled slot or a size ending inside a generation is
`FloorMismatch`, and a word of 0 with its slots null is a generation not
offered. `kind.generations` and `kind.floor` (generation 0's size) say
the kind; `kindsOf`, `describeKinds` and `guatiao-kind` read and write
`since` and `generations`.

**A `Remote`**: a method per slot, plus `has(name)` (whether the table
carries it: no for a null slot and for one of a generation the table was
built before), `generations` (how many of the kind's generations the
table declares), `kind`, `table`, `size`, `ctx`. A slot past the table's size
or null throws `Unsupported` (a Rust caller would run the kind's default
body, which JavaScript cannot); a refusal throws the status's
`GuatiaoError` with the provider's words; a slot that cannot fail and
fails throws its status. Valid while the library is. `kind.bind(table,
size, ctx)` makes one over any table. **An `ObjectHandle`** is a `Remote`
whose `destroy()` (or `using`, or `close()`) calls `destroy` once; one
dropped unclosed is destroyed when collected; handed to a slot that takes
it, it is the callee's and `destroy()` does nothing. A kind with a slot
named `close` or `closed` (a channel's) has it shadow the handle's own
`close()` and `closed`; `destroy()` and `using` still end the object.
A slot named `destroy`, `has`, `kind`, `ctx`, `size`, `table` or `generations` is refused.

**A JavaScript object as an object of a kind**: any object with the
required methods. Its table is built once per kind and set of methods it
has (a missing optional method's slot is null) and kept for the process.
It is held until its holder destroys it (handed over), when its
`[Symbol.dispose]()` runs if it has one, or until the call returns
(lent). `liveObjects()` counts what is held.

**A refusal**: a method throws a `GuatiaoError` (`new
BadValue('nobody to greet')`) and the caller reads that status and
message; any other error crosses as `GUATIAO_ERR_INTERNAL` with `"Name:
message"`. A slot that cannot fail has no `err`: the error is reported as
a `GuatiaoWarning` (`process.emitWarning`) and the status crosses alone
(a sensitive slot's warning says `[sensitive]` in place of the message).
A method answers before it returns: a promise is refused as `Internal`.

**Describe kinds and build libraries at module level.** koffi cannot
register a callback from inside one, so `kind()` and `kindsOf()` register
every slot's callback when they run, a kind class when it is first used,
and `library()` its descriptor's; each throws when called inside a call a
library is making into this binding.

## Providers written in TypeScript or JavaScript

```ts
// greeters.ts, in a package named node_greeter
import { BadValue } from 'guatiao';
import { Provider, s } from 'guatiao/provide';
import { Counter, Greeter } from './greeter_kind.js';

export class Hello extends Provider implements Greeter, Counter {
  static override readonly kinds = [Greeter, Counter];
  static override readonly displayName = 'Hello, in Node';
  #n = 0n;
  greet(name: string) {
    if (!name) throw new BadValue('nobody to greet');
    return { greeting: `hello, ${name}` };
  }
  count() {
    return ++this.#n;
  }
}

export const ShouterConfig = s.object({ prefix: s.string() });
export class Shouter extends Provider implements Greeter {
  static override readonly kinds = [Greeter];
  static override readonly config = ShouterConfig;
  readonly #prefix: string;
  constructor(config: s.Infer<typeof ShouterConfig>) {
    super();
    this.#prefix = config.prefix;
  }
  greet(name: string) {
    return { greeting: `${this.#prefix} ${name.toUpperCase()}` };
  }
}
```

**A provider** extends `Provider`, `implements` its kinds' types (which is
what makes `tsc --strict` check its methods) and lists them in `static
kinds`. A method a kind requires and the class lacks is a `TypeError` when
a library is built from it, as is an object kind among its kinds. Static
fields: `named` (default: the class name in snake_case), `id` (default
`{library id}_{named}`), `displayName`, `version` (empty: the library's),
`meta` (plain data), `config`, `configSchema`, `default`, and `static
available()` (`undefined` or `null` when it can run here, else why not;
asked every time a host asks). Methods must be on the prototype: an arrow
function in a field is not seen.

**In plain JavaScript** the same class drops the types and `override`
(`static kinds = [Greeter, Counter];`) and runs as it is, with no build
step; a missing required method is the same `TypeError` (`Hello does not
implement greet, which the greeter kind requires`). With `// @ts-check`,
`/** @implements {Greeter} */` above the class has an editor check its
methods against the generated `.d.ts`.

**Configuration**: with neither `config` nor `configSchema` the provider is
its one instance, `new cls()`, built with the library. `static config =
s.object({...})` builds an instance per configuration the host checked
against the schema `s` wrote, the constructor receiving the built object
(defaults filled in); `configSchema` (a raw JSON Schema) does the same and
the constructor receives plain data. `default = true` also offers `new
cls()`. An instance its host destroys runs its `[Symbol.dispose]()` when
it has one.

**`s`**: `s.string(kw?)`, `s.integer(kw?)` (a `number`; an integer a
`number` cannot hold exactly is a `RangeError`), `s.number(kw?)`,
`s.boolean(kw?)`, `s.literal(...values)`, `s.any(kw?)`, `s.array(item,
kw?)`, `s.record(value, kw?)`, `s.nullable(inner)`, `s.optional(inner, {
default? })`, `s.object(fields, kw?)` (refuses keys it does not declare;
a member not `optional` is required); `kw` are JSON Schema keywords added
to what the builder writes. `s.Infer<typeof X>` is the built type, `.json`
the schema, `.build(data)` the configuration.

**A module is a library**: `await libraryOf(urlOrPath)` imports an ES
module and builds its library once: its id is the nearest `package.json`'s
`name` (with the module's path in the package appended, extension
dropped, when it is not the package's entry point), its version that
file's `version`, its providers the `Provider` subclasses it exports in
the order a module namespace lists them (export names sorted), its `meta`
that file's `description` (as `summary`), `license`, `author` and
`contributors` (as `authors`), `homepage`, `repository` and `bugs` (as
`urls`), and each licence file (`LICENSE*`, `LICENCE*`, `COPYING*`) as a
`notices` entry. `TypeError` for a module outside a package, a package
with no name or version, or a module exporting no provider.

`library(id, version, { providers, meta })` is the same without a module.
A `Library` has `id`, `version`, `providers`, `kinds`, `meta`, `entry` (a
`guatiao_library_entry`), `infoAddress`, `liveInstances()` and `close()`
(lets go of each provider's own instance; the entry answers null from
then on). Its descriptor and callbacks are kept for the process, and its
`unload` slot answers `GUATIAO_ERR_BUSY` while an instance lives.
`Registry.registerLibrary(library)` files it under its id and keeps it:
it is linked, not mapped, so `unload` answers `WrongKind` and `retire`
takes it out.

## host: a library asks its host for providers

```ts
import { providers, get, bind } from 'guatiao/host';

for (const view of providers(Greeter)) {   // every provider claiming the kind, in the host's order
  if (view.available()) return bind(view, Greeter).greet('ana');   // unavailable ones are listed too
}
get('acme_hello');            // by key; NotFound when none
view.key; view.kinds; view.displayName; view.version;
view.serves(Greeter);         // has a table for the kind (a name or a kind)
view.available(); view.whyNot();   // asked of the provider each time; whyNot() is undefined when it can run
```

`providers(kind)` takes a name or a kind, none for every provider, and
answers `[]` when none serves it. `bind(view, kind)` is the `Remote` that
`Registry.bind` answers, over the provider's table and `ctx` (`NotFound` for
no table of the kind, `FloorMismatch` for another kind's table). A view holds
the host's pin on its provider's library until it is garbage collected, and
so does a bound remote: the host's `unload` answers `Busy` meanwhile.
All of it is synchronous, as the rest of the API.

The functions answer for **the host that loaded the library whose code is
running**: a slot, a constructor a host's `create` runs, or `available()`
of a provider of a `Library` a registry has asked for its descriptor.
From any other code they throw. There is no lookup at load time: a module
runs before any host has read the library, so look a peer up from a slot, on
every call. `new HostServices(address)` is the same over a
`guatiao_host_info *` in hand (`Registry.host()`; `get(key)`, `list(kind)`,
`bind(view, kind)`), for code that is not a library's. A host may scope
what its libraries see (`Registry::host_scoped`, `scope_source` in Rust and
the C ABI; this binding's `Registry` does not expose them): a provider
outside the scope is absent, `NotFound` from `get` and left out of
`providers`. `Library.host` is the
address of the host that last asked for its descriptor (`null` before).

## time

The forms are text in a value (an exact length is `[seconds,
nanoseconds]`), fixed at <https://boriken-dev.github.io/guatiao/encodings/>,
and every text is read and written by the library's own functions.

```ts
import { PlainDate, PlainDateTime, PlainTime, Span, normalize, parseTimestamp } from 'guatiao/time';

new PlainDate(2026, 10, 21);             // checked; toString() '2026-10-21'
PlainDate.parse('2026-10-21').add(Span.parse('P1M'));
new PlainTime(13, 45, 0, 500_000_000);   // hour, minute, second, nanosecond
PlainDateTime.parse('2026-10-21T13:45:00.5');
parseTimestamp('2026-10-21T19:15:00+05:30');   // a Date
formatTimestamp(date);                   // '...Z'
normalize('span', '1h 30m');             // 'PT1H30M', every nanosecond kept
toDuration(v);                           // { seconds: bigint, nanoseconds }
fromDuration({ seconds: 90n, nanoseconds: 0 });  // [90n, 0], what new Value() takes
new Span({ days: 1, hours: 2 });         // 'P1DT2H'; fields are bigint, nanoseconds a number
```

- **`PlainDate`, `PlainTime`, `PlainDateTime`** (named after Temporal's)
  hold a civil date and time to the nanosecond with no zone. A
  constructor is checked by the library: `BadValue` for a day the month
  lacks, a time off the clock, or a field past its C width. `equals`,
  `static compare`, `toString()` and `toJSON()` give the canonical text.
- **An instant is a `Date`**, which counts milliseconds: reading drops
  what is below one, toward the past; the offset it was written with is
  not kept. An invalid `Date` is a `RangeError`.
- **An exact length** is `{ seconds: bigint, nanoseconds: number }`;
  `toDuration` reads `[s, ns]`, a number of seconds or `{secs, nanos}` (a
  `Ref` or plain data) and throws `BadValue` for anything else.
- **`Span`** is immutable; `Span.parse` reads ISO 8601 and the friendly
  form (`1h 30m`); `negated()`, `isZero`, `isNegative`, `equals` (unit by
  unit: a day is not 24 hours). Fields of both signs, nanoseconds of a
  second or more, or a unit past a signed 64-bit integer are `BadValue`.
- **Text the grammar refuses throws `Unparsed`** (a `BadValue`) with
  `.form`, `.at` (the byte offset in the UTF-8 text) and `.expected`; it
  never quotes the text.

## wire: values as bytes, and channels

`ref.toWire(): Uint8Array` (any `Ref`) and `Value.fromWire(data,
options?)` are the wire encoding: a tag byte per node, LEB128 lengths, a
number as its own text, bytes as bytes, a map in its order, the same
bytes in every language. `fromWire` throws `BadValue` for bytes that are
not exactly one value.

A channel announces a schema before its values; a receiver checks every
value against it. A frame is `kind:u8 channel:LEB128 payload`; the
transport says where one ends.

```ts
import * as wire from 'guatiao/wire';

const frames = [wire.announce(1, schema), wire.send(1, { greeting: 'hi' }), wire.close(1)];
using receiver = new wire.Receiver();
for (const frame of frames) {
  const event = receiver.accept(frame); // { kind, channel, value }
  event.value?.close();                 // the schema's copy, or the checked value
}
```

- `announce(channel, schema)`, `send(channel, value)` (a `Value`, a `Ref`
  or plain data), `close(channel)`, each a `Uint8Array`. A channel is
  `number | bigint`, 0 to 2^64 - 1.
- `new Receiver()`; `accept(frame: Uint8Array): Event`; `close()` or
  `using` (a `FinalizationRegistry` is the backstop). `Event`: `kind` a
  `Frame` (`Frame.SCHEMA` 0, `VALUE` 1, `CLOSE` 2), `channel` a `bigint`,
  `value` a `Value` the caller closes, or `null`.
- A refusal throws one of `Refused` (`channel`, `kind`, `message`), each
  also the status's class: `Malformed` (a `BadValue`, `at` the byte of the
  frame), `NoSchema` (`NotFound`), `NotASchema` (`WrongKind`), `Invalid`
  (`BadValue`; `key` the field, `expected` or `known`, and `keyword` and
  `limit`: the JSON Schema keyword that refused and its value in the
  schema, a number as its text, `undefined` where it has none). It changes nothing
  the receiver keeps and quotes nothing it was given.

## web/wire.mjs: the wire encoding for a page

`guatiao/web/wire.mjs` reads the wire encoding into plain JavaScript data
and writes it, as one ES module with its types (`wire.d.mts`) beside it:
it imports nothing, names nothing of Node, needs no native library and no
build step, so a page loads the file as it is (copied beside the page, or
served from `node_modules/guatiao/web/`). It needs a runtime with
`String.prototype.isWellFormed` and `Object.hasOwn`.

- `wireToJS(data: Uint8Array, { numbers?, maps?, strict? }) -> unknown`:
  absent is `undefined`, a number as `numbers` says (`'auto'`, the
  default: a `number` for a fraction or an exponent and for a safe
  integer, else a `bigint`; `'bigint'`: a `bigint` for every integer;
  `'text'`: the exact text), bytes a `Uint8Array` copy, a map a plain
  object (`maps: 'map'`: a `Map`), a key named `__proto__` data. `data` is
  a `Uint8Array`: wrap an `ArrayBuffer` first. It throws `TapeError` for
  bytes cut short, bytes after the value, an unknown tag, text that is not
  UTF-8 and nesting past `MAX_DEPTH` (128), and `TypeError` for another
  `numbers`.
- `strict: true`, for bytes no library wrote (a server's, a file's), also
  refuses a length not in its shortest form or past what remains, a number
  outside the JSON number grammar, a bool byte other than 0 or 1 and a key
  repeated. Without it those are not checked: what such bytes read as, or
  throw, is unspecified.
- A refusal of bytes names the byte (`... at N`); nesting too deep names
  none. `TapeError` is an `Error` of this module, not a `GuatiaoError`.
- `jsToWire(value, { embed?, copyAscii? }) -> Uint8Array`: `undefined`,
  `null`, booleans, finite numbers and bigints (as their text, `-0` kept),
  strings, `ArrayBuffer`s and views of one (as bytes), arrays, `Map`s with
  string keys and plain objects. It throws `TypeError` for anything else (a
  class instance, a cycle, a lone surrogate, a key that is no string),
  `RangeError` for a number that is not finite and `TapeError` past
  `MAX_DEPTH`. `embed(object)` is asked for every object first, and what it
  answers (the wire bytes of one value, not checked) is written in its
  place; `copyAscii(text, into, at) -> boolean` is a faster copy of long
  ASCII text, false and nothing written for anything else.
- `new TapeWriter(options)`, for bytes of a layout of one's own: `byte(b)`,
  `leb(n)`, `raw(data)`, `bytes(data)` (behind its length), `text(s)`
  (likewise), `value(v)` (as `jsToWire`), `done()` (a view of what was
  written).
- Also `readNumber(text, numbers)`, `numberTextFor(value)`,
  `isPlainObject(value)`, `asBytes(value)`, `define(target, key, value)`,
  and the types `ReadOptions`, `TapeReadOptions`, `WriteOptions`,
  `CopyAscii`.

## Secrets

```ts
using shown = redact(schema, value, '[redacted]');
```

Every field a schema marks (`x-sensitive` or `writeOnly`) is replaced at
any depth, and whatever the schema does not describe is hidden too.
Local `$ref`s are followed. `WrongKind` for a schema that is not a map.

`unredact(schema, submitted, stored, placeholder = '[redacted]')` puts them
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

**A schema with no `x-destination` protects nothing**: whoever may submit
the form changes the host beside a password and receives it. Mark what
decides who receives a secret, in the field's keywords
(`s.string({ 'x-destination': true })` in a configuration):

| keyword | on |
| --- | --- |
| `'x-destination': true` | a host, port, address or certificate authority: any change counts |
| `'x-destination': 'origin'` | a `format: 'uri'` field: only a change of scheme, user, host or port counts |
| `'x-identity': true` | the field of a list's element that names it |
| `'x-secret-name': true` | the name of a secret kept elsewhere |

`unredact` throws `SecretsRefused` (a `BadValue`) for a placeholder bound by
a destination that changed, appeared or was taken out, and for one nothing
is stored for. Its `refused` lists **every** secret to type again, in the
document's order, as `Bound` (`{ key: 'relays[0].key', by: 'relays[0].url' }`,
`by` left out where nothing is stored). No value is in it or in its message.

`destinationsChanged(schema, submitted, stored, placeholder = '[redacted]')`
answers the same `Bound[]` and refuses nothing: every secret a changed
destination binds, typed new or left alone, each `x-secret-name` bound or
changed, and each placeholder nothing is stored for. Ask it when some people
may keep a secret on a change, or when secrets are kept apart from the
settings. When a form can change the provider its settings belong to, refuse
every placeholder yourself. The rule: `docs/encodings.md`.

**Where the secrets stand.** `secretPlaces(schema, value)` answers the places
`redact` replaces, in the document's order, as `SecretPlace[]`
(`{ key: 'relays[0].key', declared: true }`). `key` is the path (empty for the
whole value); `declared` is `true` where the schema marks a secret there and
`false` where nothing describes the value (an undeclared key, a value no arm
takes, a container where a scalar is named), which the host may decide by a
rule of its own. A null is a place, and a secret holding a map or a list is
one. No value is in it. For a host that keeps secrets apart from its settings,
taking each out when they are saved. `WrongKind` for a schema that is not a
map. Local `$ref`s are followed.

**Where a secret lives.** `wipingAlloc()` is the library's wiping
allocator: every block freed through it is overwritten with zeros first,
the one a growing string or list leaves included. A wiping allocator is
recognised by the `ALLOC_WIPES` bit (`guatiao/ffi`, `GUATIAO_ALLOC_WIPES`,
1) of the allocator's `flags` word (`ALLOC.flags`), which every copy of
the library reads: an allocator you build whose `free` overwrites every
block sets it, and a tree built in it is sensitive everywhere.

```ts
using secret = new Value({ token: 't0ken' }, { alloc: wipingAlloc() });
secret.isSensitive;                 // true: some part lives there
secret.toString();                  // 'Value [sensitive]' (inspect too)
secret.asMap().get('token')!.reveal((bytes) => use(bytes));
// secret.close() overwrites, then frees; other.wipe() overwrites any Value and frees it
```

- `Ref.reveal(fn)`: passes a read-only `RevealedBytes` view over a
  string's, number's or bytes' own memory (no copy made), released when
  `fn` returns (`TypeError` for any other node or after `fn` returns); a
  node no `Value` owns (`Registry.providerConfig`) is revealed through a
  private copy in the wiping allocator, wiped when `fn` returns; the view
  hands itself, never the raw array or its buffer, to `valueOf` and every
  iteration callback; while `fn` runs, `close()`, `wipe()`, handing over (`t.taken`), lending
  (`t.lent`) and changes to it throw `TypeError`; a reveal through
  `borrow(v, ..)` counts against `v`. While a value is lent to a call,
  `reveal(fn)`, changes, `close()`, `wipe()`, a second lend and borrowing
  it throw `TypeError`; while borrowed by a call, changes, `close()`,
  `wipe()` and lending it do, so one call never has one value lent and
  borrowed, or lent twice.
- `Ref.isSensitive`; `inspect` and `toString()` show `[sensitive]` when
  true (`Value <closed>` once closed). `Value.wipe()` overwrites every
  byte a tree holds, in any allocator, and frees it, leaving it null.
- **A slot marked sensitive** (`slot().sensitive()`, `@sensitive` or
  `SensitiveText` in interfaces, `"sensitive": true` in a description;
  not hashed): names `wipingAlloc()` in its carrier and answers a `Value`
  kept there, text included (`SensitiveText` on the provider interface,
  `Value` on the remote), never a JS `string`; a Node provider builds its
  answer and refusal message there. A refusal the caller gets holds the
  status and `[sensitive]`, never the words: the message is overwritten
  and freed unread, as is any answer the slot wrote; text, bytes, map,
  list and value arguments built from JS data go into the wiping
  allocator, and a `Value` you already hold is passed as it is.
- **What cannot be wiped**: a JS `string` (`toJS()`, `stringOr()`,
  `GuatiaoError.message`) or copied `Uint8Array` (`bytes.slice()`), and
  a provider's own `string`.

## ffi: for a package over another guatiao library

`guatiao/ffi` is what `guatiao-serde` and `guatiao-intake` build on, and
what any package binding a C library that takes and answers guatiao
values may use. Supported API, versioned with this package. Such a
package never loads koffi itself: this one's koffi declares every library
and the by-value structs (`guatiao_str`, `guatiao_bytes`,
`guatiao_object`).

```ts
import * as n from 'guatiao/ffi';

const lib = n.openSurface('mylib', [
  ['uint32_t guatiao_alloc_default(void *out)'],
  ['uint32_t mylib_parse(guatiao_str text, void *alloc, void *out)'],
], { variable: 'MYLIB_LIBRARY', probe: 'mylib_parse' });
const out = n.alloc(n.SIZE.value);
n.raiseForStatus(lib.fn.mylib_parse!(n.str('a=1'), lib.alloc, out));
using value = n.adopt(out, lib.alloc);       // a Value; it frees the tree and `out`
```

- `openSurface(basename, exports, { chosen?, variable?, probe? }) ->
  Surface`: `chosen` (a file, or a directory holding the platform's file
  name), then the variable `variable` (the same), then `GUATIAO_LIBRARY`
  (a directory; or a file, used when it exports `probe` or no `probe` is
  given, else the file beside it), then the platform's search.
  `LibraryNotFound` names every place tried. Not cached: keep the
  `Surface`. `exports` are `[prototype, feature?]` pairs in koffi's C
  syntax; one the library lacks becomes a function throwing
  `MissingSymbol` naming `feature`. `libraryFilename(basename)`.
- `Surface`: `.path`, `.fn[name]`, `.missing` (a set of names), `.alloc`
  (the address of its `guatiao_alloc_default`, filled once).
- Memory: `alloc(len)` / `release(ptr)` (zeroed memory koffi keeps),
  `str(text)` and `bytesArg(data)` (`guatiao_str` and `guatiao_bytes`
  arguments), readers `u8`, `u32`, `i32`,
  `u64`, `i64`, `ptrAt`, `size`, `bytesAt`, `textAt`, `stringText` (an
  owned `guatiao_string`), writers `setU8`, `setU32`, `setU64`, `setPtr`,
  `setSize` (`ptrAt`, `size`, `setPtr` and `setSize` are a word wide);
  `withView(ptr, len, use)` runs `use` over a `Uint8Array` of the bytes in
  place, which it must not keep, and detaches it before returning;
  `freeNode(node)` frees what a node owns through the core library. The
  layout, in bytes for this platform: `WORD`, `SIZE`, `VALUE`, `ENTRY`,
  `OWNED`, `VIEW` (a borrowed array's `ptr`, `len`, `stride`), `ALLOC`;
  `Status`, `Tag`.
  `koffi()` is the one koffi, for a package's own callbacks. Read memory
  through these, not `koffi.view`: Node frees a view by posting to its
  event loop from the thread that collects it, and on Windows one
  collected while the process exits aborts it.
- Trees: `adopt(root, alloc?) -> Value` takes over a root a call wrote
  into memory from `alloc()`; `withNodes(items, body)` lends `Ref`s as
  they are and plain data built for the call; `nodeOf(ref)` is a `Ref`'s
  node now; `borrow(source, find) -> Ref` views the node `find()` answers,
  read-only, refused once `source` closes. `raiseForStatus(status,
  message?)` throws the status's `GuatiaoError`.
- Documents as wire bytes, with no tree and no library:
  `wireToJS(bytes, { numbers?, maps? })` reads them as
  `Value.fromWire(bytes).toJS(options)` would, and `jsToWire(data) ->
  Uint8Array` writes what `new Value(data).toWire()` would (the same data
  taken, the same errors, a `Ref` written as its node). Both stop at
  `MAX_DEPTH` (128) nested containers with `BadValue`. The reader refuses
  bytes cut short, bytes after the value, an unknown tag and text that is
  not UTF-8, and checks nothing else: it is for bytes a library wrote. A
  package whose library answers a whole document as wire bytes crosses
  once this way rather than once per node (`guatiao-serde`'s `parse` and
  `render`).

**A tree crosses libraries as its root node**: built by one library, it
is read and freed by any other, since a value records its own allocator.
The library that built it stays loaded while the tree lives.

## Errors

Every failing `guatiao_status` throws a `GuatiaoError` (`.status` the raw
code, `.message` the other side's own words, empty when it gave none), as
one of `BadValue`, `AllocFailed`, `WrongKind`, `NotFound`,
`NullArgument`, `Gone`, `Unsupported`, `Busy`, `CheckRefused` (a host's check
refused a file a library asked it to read), `Internal`.
`new BadValue('why')` carries its class's status. `Unparsed` extends
`BadValue`. `LibraryNotFound`, `MissingSymbol` and
`FloorMismatch` are this binding's own. The codes and every class but those
three live in `src/status.ts`, which imports nothing, and guatiao-remote
compiles it in.

## Threads

Everything here runs on the thread that loaded it, Node's main thread: a
`Value`, a `Registry` and a `Remote` are used there, never shared.

A library may call a table this binding serves (a provider, a lent or
handed-over object) from any thread. A call from a thread Node did not
start is queued and runs on Node's main thread when its event loop next
turns, the calling thread waiting for the answer, so calls into
JavaScript are serialised. **A native call made synchronously from Node's
thread that waits for such a thread never returns**: the queued call
cannot run until it does.

koffi runs a synchronous native call on a stack of its own. Another
runtime embedded in the process that judges its stack by address can
misjudge it: CPython 3.14 takes that stack for an overflowing one and never
deallocates an object dropped during such a call. On Linux and macOS the
guatiao-source-py bridge tells CPython which stack the call runs on (from
`/proc/self/maps`, or `mach_vm_region`), and it frees, as it does on Windows
and FreeBSD.
