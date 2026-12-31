# guatiao (Go) — API header

Go bindings over the `guatiao` C ABI:
https://github.com/Boriken-Dev/guatiao/
Self-contained — this file ships in the module, so it names no
repository path.

Module `github.com/Boriken-Dev/guatiao/bindings/go/guatiao`, Go 1.26 or later,
64-bit platforms and 32-bit ARM Linux, cgo (a C compiler at build time: GCC or clang; on
Windows a MinGW-style one, such as llvm-mingw or MinGW-w64 GCC). No
dependencies outside the standard library, and no native library of its
own: guatiao is loaded at run time.

## Packages

| import | what |
| --- | --- |
| `.../bindings/go/guatiao` (package `guatiao`) | `Value`, `Ref`, `MapRef`, `ListRef`, `Number`, `Tag`, `Status`, the errors, `NewValue`, `SchemaOf`, `WipingAlloc`, `Redact`, `Unredact`, `UseLibrary`; `FromWire`, `MarshalWire`, `UnmarshalWire`, `WireAnnounce`, `WireSend`, `WireClose`, `Receiver`; `Registry`, `Instance`; `Kind`, `Remote`; `Single`, `Configured`, `Library`, `LibraryOf`; `Load`, `Adopt`, `WithNodes`, `NodeOf`, `Borrow`, `StatusError`, `Surface` for a package over another guatiao library |
| `.../bindings/go/guatiao/civil` | `Date`, `Time`, `DateTime`, `Span`, `Length`, instants as `time.Time` |
| `.../bindings/go/guatiao/cmd/guatiao-kind` | the command writing a kind package's glue, run by `go generate` |

JSON, TOML and YAML, and taking a value in from a person, are modules of
their own that require this one, each over its own library and with its
own `AGENTS.md`: `github.com/Boriken-Dev/guatiao/bindings/go/guatiao-serde`
(package `serde`, over `guatiao_serde`) and
`github.com/Boriken-Dev/guatiao/bindings/go/guatiao-intake` (package
`intake`, over `guatiao_intake`). The three are released together, under
the same version.

## Finding the native library

`guatiao` and `civil` are over the `guatiao` library. Nothing native is
touched until the first call that needs it; it is then found in this
order:

1. `guatiao.UseLibrary(path)`, called before that first call: a file
   exporting the ABI, whatever it is called, or a directory. Naming
   another file once one is loaded is an error; naming the same one is
   not.
2. `GUATIAO_LIBRARY`: a directory holding `guatiao.dll` /
   `libguatiao.so` / `libguatiao.dylib`, or a file, taken as it is.
3. The platform's own library search, by file name.

Another guatiao library (`guatiao_serde`, `guatiao_intake`, a `Surface`
of any package) is found the same way, with its own variable
(`GUATIAO_SERDE_LIBRARY`, ...) consulted first, and a file
`GUATIAO_LIBRARY` names taken when it exports that library (an
application's own library carrying several surfaces), else the library
beside it.

Not found is a `*guatiao.LibraryNotFound` (`Basename`, `Looked`). An
export the loaded build lacks is a `*guatiao.MissingSymbol` (`Path`,
`Symbol`, `Feature`) when it is used; a file missing an export every
build has is refused when it is opened. A library stays loaded for the
process.

## Values

`*Value` owns a root node. `Close()` frees it and does nothing on a second
call. `Close()` and `Wipe()` return `ErrBusy` during `Reveal` or while an
active call is using its memory. A Value dropped unclosed is freed when
the garbage collector finds it and every `Ref` into it unreachable.
`Ref` addresses a node by a path of keys and indices walked again on
every access, since a write beside a node can move the array it sits in.
`MapRef` and `ListRef` embed a `Ref` over a map and a list; `Value`
embeds a `Ref` onto its root. The zero `Ref` names nothing.

```go
v, err := guatiao.NewValue(map[string]any{"host": "10.0.0.1", "port": 5900, "tags": []string{"a", "b"}})
defer v.Close()
m, err := v.Map()
m.Set("port", 5901)
tags, _ := v.Key("tags").List()
tags.Push("c")
v.Key("port").IntOr(22)   // 5901
m.Keys()                  // [host port tags]
var back struct{ Host string `guatiao:"host"` }
v.Decode(&back)
```

**Building**: `NewValue(x, opts...) (*Value, error)` converts Go data (see
below); `Absent() *Value`, `Null()`, `NewMap()`, `NewList()`. Option
`InAllocator(alloc unsafe.Pointer)`: the address of a `guatiao_alloc` the
caller keeps alive while every tree built through it lives. A failed
conversion frees what it built.

**Reading** (on `Ref`, so on `Value` too): `Key(k)` and `Index(i)` extend
the path (negative counts from the end) without checking; `Tag()`,
`IsAbsent()`, `IsNull()`; `BoolOr`, `IntOr(int64)` (a signed 64-bit
integer; a fraction, an exponent, another kind or out of range falls
back, never truncates), `FloatOr`, `StringOr`; `Text() (string, bool)`,
`NumberText() (Number, bool)`, `Bytes() ([]byte, bool)` (a copy);
`Any() (any, error)` (plain data); `Decode(dst any) error`; `Map()
(MapRef, error)` and `List() (ListRef, error)` (`ErrWrongKind` for another
kind, `ErrNotFound` for nothing there); `Clone() (*Value, error)`;
`Path()`, the path in the intake grammar.

**`MapRef`**: `Len`, `Has(k)`, `Get(k) (Ref, bool)`, `Set(k, x) error`
(replaces in place), `Delete(k) (bool, error)`, `Keys()`, `All()
iter.Seq2[string, Ref]`, `Clear()`, `CopyFrom(src Ref)`. Keys compare as
UTF-8 bytes and keep insertion order.

**`ListRef`**: `Len`, `At(i) (Ref, bool)`, `Push(xs ...any) error`,
`RemoveAt(i)`, `Clear()`, `All() iter.Seq2[int, Ref]`, and `Set(i, x)` and
`Insert(i, x)`, which are O(n): the C surface only appends and removes, so
they copy every element, clear and push back.

**`Number`** is a number's exact text (`type Number string`): `Int64()`,
`Uint64()` (strict), `Float64()` (nearest; an error when not finite).

A closed Value, or a view whose source is closed or whose call has
returned, reads as absent and answers `ErrClosed` from every call that
returns an error. A borrowed view answers `ErrReadOnly` from every write.

## Go values and trees

`NewValue`, `Set`, `Push` and every kind call convert Go data; `Decode`
converts back, as `encoding/json` does:

| Go | value |
| --- | --- |
| `nil`, nil pointer or interface | null (a nil pointer *field* is left out) |
| `bool` | boolean |
| `int*`, `uint*`, `float*`, `Number`, `*big.Int` | number, its exact text (a float's shortest; `-0` kept; NaN and infinities refused) |
| `string` | string (UTF-8 or refused) |
| `[]byte` | bytes |
| slice, array | list (decoding into an array refuses another length) |
| `map[K]V`, K string, integer, bool or TextMarshaler | map, keys written sorted (integers by value) |
| struct | map: exported fields by `guatiao` tag, else `json` tag, else name; `-` skips, `omitempty` drops a zero value; untagged embedded structs lend their fields |
| `time.Time` | an instant's text, UTC (`2026-10-21T13:45:00.5Z`) |
| `time.Duration` | an exact length `[seconds, nanoseconds]`; decoding reads its three spellings; negative or past ~292 years refused |
| `Marshaler` (`MarshalGuatiao() (any, error)`), `Unmarshaler` (`UnmarshalGuatiao(Ref) error`) | what it says |
| `encoding.TextMarshaler` / `TextUnmarshaler` | string |
| `*Value`, `Ref`, `MapRef`, `ListRef` | a deep copy; decoding into `*Value` takes one |

Decoding into `any` gives `nil`, `bool`, `Number`, `string`, `[]byte`,
`[]any`, `map[string]any`. Decoding refuses a number that does not fit its
target and never rounds; an absent node leaves the target as it was; keys
a struct has no field for are ignored. Both directions stop past 128
nested containers. A failure is a `*guatiao.Error` with `BadValue` naming
the path (`at agent[1].port: want an integer, got string`).

**`SchemaOf[T]() (*Value, error)`** (and `SchemaFor(reflect.Type)`): the
JSON Schema of what `T` encodes to, properties in field order. A struct
refuses keys it does not declare; a field is required unless it is a
pointer (which may also be null), `omitempty`, or has a default; a
`schema` tag adds keywords, `schema:"minLength=1,default=hey"`, each value
read as JSON when it is JSON and as text otherwise. Integer types state
their bounds; `time.Time` is `date-time`, `time.Duration` and the civil
types their forms; a `GuatiaoSchema() map[string]any` method states a
type's own. A recursive type is refused.

`ValueFromRaw(root unsafe.Pointer) *Value` takes over a root node a C
function answered (a `guatiao_value` in C `malloc` memory); `Ref.Raw()`
is a node's address now, for a C function taking one.

## Registry

```go
reg, err := guatiao.NewRegistry("my-host", "1.0")
defer reg.Close()
reg.ScanDir("/path/to/plugins", guatiao.Rules("kind=greeter"))
providers, err := reg.Providers("greeter")   // []map[string]any, best first
best, err := reg.Best("greeter")             // key, id, version, library, display_name, from, kinds, has_config, vtable_size
why, err := reg.WhyNot("codec")              // {available: false, why: "nothing-claims-it", ...}
greeter, err := greeterkind.GreeterKind.Bind(reg, "acme_hello")   // a remote (see Kinds)
inst, err := reg.Create("acme_shouter", map[string]any{"prefix": "hey"})
defer inst.Close()
shouter, err := greeterkind.GreeterKind.BindInstance(inst)
```

`NewRegistry(id, version, opts...)` (`InAllocator` names the allocator its
answers are built in and that it offers libraries). Every answer that is
data is plain Go data, already freed (numbers as `Number`). Also
`LoadFile(path)`, `RegisterEntry(name, entry unsafe.Pointer)` (a
`guatiao_library_entry`), `RegisterLibrary(lib)` (see Providers),
`ScanDir(dir, opts...)` and `ScanPath(spec, opts...)` with `Rules(...)`
(`[!]KEY=VALUE`, matched against what a library declares) and
`Descending()`, `Libraries()`, `Provider(key)`, `Available(kind)`,
`ProviderAvailable(key) (bool, string, error)`, `KeyedBy(template)` /
`LibrariesKeyedBy`, `SetPriority` / `Priority`, `SetImportSearch(s)` /
`ImportSearch()` (where Windows finds what a file the registry opens
imports: `ImportSearchLibrary`, the default, looks beside the file, beside
the host's executable and in the system directory, `ImportSearchPath` also
in the current directory and on `PATH`, as a Go host adding a Python
bridge needs; unix ignores it), `SetVerify(&Verify{Check, Placement, Allow, Dir})`
(verified loading: every file the registry opens from now on is shown to
`Check(Checked) error` as `Checked{Role, Path, Data, SHA256}` (`Digest()`
spells the hash as a report does), `Role` one of `RoleLibrary`,
`RoleSource`, `RoleImport`, `RoleFile`; a nil error accepts, any other
refuses and nothing of the file is mapped or run, an `*Error` keeping its
status and anything else `CheckRefused` with its text. `PlacementHeld` maps
the file itself, held; `PlacementCopy` maps a copy kept in `Dir`; `Allow`
adds up `AllowUnheld`, `AllowSharedCopyDir`, `AllowCopyByPath` and
`AllowChangedDeclaration`. A load's report is `{"failed", "digest"}` when
refused and carries `loaded.verified` (`digest`, `allowances`, `copy`) when
accepted; `SetVerify(nil)` stops checking; a bad setting is `ErrBadValue`,
a placement the platform lacks `ErrUnsupported`, and the callback state (a
cgo handle) is freed only when the core releases the setting. `Check` may
run on any thread, two at once (a script source reads its library's files on
its engine's own thread, a provider call may load on its caller's), so it
must be safe to share, and what it uses must stay valid until that release,
which can come after a replacement, `SetVerify(nil)` or `Close` returned. A
check calling its own registry is answered `ErrBusy`), `ProviderTable(key, kind)
(Table, error)` (`ErrNotFound` for none; `kind` "" for a single table),
`ProviderConfig(key) (Ref, bool, error)` (a borrowed, read-only view of the
schema), `Catalog() ([]map[string]any, error)` (every provider of
every loaded library, best first, for a settings screen, with none
built: what `Providers` holds plus `available` (asked now) and
`reason`, `config` and `meta` when it declares them, `library_key`,
`library_version`, and `digest` (`sha256:` and the hex of the file its
library was mapped from, while it is still that file) or
`digest_error` saying why not; the first call reads each library file
in full; `intake.ProviderForm(entry["config"], entry["meta"])`
answers the form to show an entry with),
`ProviderMeta(key) (*Value, bool, error)` (what the provider
declared beyond its schema, its notices or its form under
`intake.ProviderFormKey`: a copy the caller closes, outliving the library;
false when it declares nothing, `ErrNotFound` for an unknown key),
`KindDescriptions(key) (*Value, bool, error)` (the document of the kinds
the provider serves and the object kinds they reach, what `guatiao-kind
-description` reads, a copy the caller closes; false when it carries
none, `ErrNotFound` for an unknown key, `ErrBadValue` for one that is not
a description), `Host() unsafe.Pointer` (the `guatiao_host_info *`), `Close()`.

`Create(key, config)` checks the configuration against the provider's
schema first (`ErrBadValue` with the field), then builds an `*Instance`;
its `Close()` reaches the provider that built it, even after a retire or a
refresh that loaded a new build under the key.

`Retire(libraryKey)` takes a library out and leaves it mapped until nothing
uses it; `Collect()` closes every retired library whose own `unload`
agrees, and answers their keys, as does the next load, retire or unload.
`Unload(libraryKey)` unmaps when the library agrees: `ErrBusy` while
something it handed out lives, `ErrUnsupported` with no `unload` function,
`ErrWrongKind` for a library linked rather than mapped, `ErrNotFound` for
none; `UnloadUnchecked` insists. **Both take the LIBRARY key** (`%id` by
default). No table, ctx or borrowed schema taken from it is used again.

**Sources**: `AddSourceFile(path, config)` maps a file exporting
`guatiao_source` (a bridge to another language) and adds the source it
answers, refusing with its words (a configuration that does not fit the
file's declared settings is `ErrBadValue`, before anything is mapped);
`SourceFileSettings(path)` answers that settings schema as a map without
mapping the file (`ErrNotFound` unreadable, `ErrWrongKind` not a source),
with the registry's `import_dirs` property added; `WatchDir(dir, rules...)` watches a
directory; `Refresh()` makes the registry agree with every source,
answering `{loaded, retired, skipped, refused}`, and `notes`
(`[{source, subject, text, detail}]`) only when a source said something
worth showing that is neither, each note the first refresh its source
answers it (the remote source names its TLS settings that differ from modern
there, `detail` `{setting, value, modern}`). Nothing refreshes on its
own.

A Registry is not safe for concurrent use: a host sharing one between
goroutines guards it, as the C surface asks. An `Instance`'s `Close` is a
call on its registry.

## Kinds: calling a table, serving one

A kind is a Go interface naming its required slots, marked
`//guatiao:kind <name> [<C table>]`; each optional slot is an interface of
its own, as `io.WriterTo` stands beside `io.Writer`; every method returns
an `error` last, and an object kind's interface has `Destroy() error`, its
`destroy` slot. The command `guatiao-kind` reads the kinds' description
(`-description <crate>.kinds.json`, the document a kind crate commits) or
their C header (`-header`, which needs the C table name; it defaults to
`<name>_vtable`): slot order, floor hash, which argument is handed over,
lent or borrowed, which slot can refuse. It reads the interfaces too, and writes the glue:
`<Interface>Kind` (a `*guatiao.Kind[*<Interface>Remote]`), a remote with
a method per slot implementing every interface, and the cgo calling and
serving each slot.

```go
// The floor hash of a kind born outside Rust, from one kind of a kinds
// document as JSON ("object" and "slots" read): FNV-1a over the shape and
// every slot in table order as #[guatiao::kind] spells them.
func KindFloorHash(kind []byte) (uint32, error) // *Error ErrBadValue: not a kind
// The hash of generation n of a kind that grew (0: the floor hash), what
// the word starting that generation holds; computed by the library.
func KindGenerationHash(kind []byte, n uint32) (uint32, error) // ErrNotFound past the last
```

```go
package greeterkind

//go:generate go run github.com/Boriken-Dev/guatiao/bindings/go/guatiao/cmd/guatiao-kind -description ../include/greeter_kind.kinds.json

import guatiao "github.com/Boriken-Dev/guatiao/bindings/go/guatiao"

type Greeting struct {
	Greeting string `guatiao:"greeting"`
}

//guatiao:kind greeter greeter_vtable
type Greeter interface {
	Greet(name string) (Greeting, error)
}

type Shouter interface{ Shout(name string) (string, error) }
type Checker interface{ Check(config guatiao.MapRef) (bool, error) }

//guatiao:kind listener listener_vtable
type Listener interface {
	Heard(what string) error
	Destroy() error
}
```

The binding must be imported as `guatiao`. A slot's method is its C name
in CamelCase (`greet_into` is `GreetInto`); `guatiao-kind -check` fails
when the glue is not what it would write.

**A kind born in Go** (no description, no header): `guatiao-kind -document
<file>` reads the interfaces into the description, writes it there (from
the package's directory; `-check` compares it instead), and the glue from
it. Directives in doc comments say what a Go type cannot: on the kind's
interface `//guatiao:optional <Iface>...` (optional slots, an interface
of one method each, in table order after the kind's methods) and
`//guatiao:floorhash <n>` (else computed by the library,
`guatiao.KindFloorHash`, as `#[guatiao::kind]` computes it for the same
slots); on a method of the kind's interface `//guatiao:optional
<Iface>...` (optional slots before it); on any slot's method
`//guatiao:infallible` (else fallible) and `//guatiao:lent`,
`//guatiao:taken`, `//guatiao:nullable`, `//guatiao:mut` followed by
argument names. `//guatiao:sensitive` marks the slot and can name a C
answer shape. See Secrets. The library reads every kind described, including
those with pinned hashes, so `-document` needs it found. It refuses what
no trait declares (an object on an `//guatiao:infallible` slot, a slot
named `header`, bytes written in place on a kind with no `Destroy`); so does
`-header` reading a C header, which also refuses a table with no slot and
a slot naming one parameter twice. A `Ref`/`MapRef`/`ListRef` is borrowed,
`*guatiao.Value` a value handed over, a struct or map
type a map, a slice a list, `any` a value (borrowed unless `taken`),
`[]byte` bytes (`mut`: written in place), an object kind's interface an
object handed over unless `lent`; answered, a struct or map is a map. A
kind's name is its marker's, a slot's its method's in snake_case
(capitals in a row are refused), docs its doc comments, an optional
slot's falling back to its interface's; the document lists the kinds in
the order the package declares them (files by name). Types from another
package are refused, object kinds of another package included, as are
two kinds of one name, two slots of one name, an optional slot's
method declared in a second interface, a slot named `destroy`, and what
the library refuses (`mut` bytes on a provider kind: object kinds only).
With `-document`, `-description` or `-header` alike, a slot whose method
would be named as one of the remote's own (`Begin`, `Destroy`, `Destroyed`,
`Generations`, `Has`, `Kind`, `Table`) is refused, and so is a header table with
`guatiao_bytes_mut` and no `destroy`; `-description` has the library read
the document first (`GUATIAO_LIBRARY`). A refusal writes nothing.

| C | a method takes / returns |
| --- | --- |
| `guatiao_str` | `string` (`ErrBadValue` served when not UTF-8) |
| `guatiao_bytes` | `[]byte` (a copy) |
| `guatiao_bytes_mut` | `[]byte` over the caller's memory, written in place, valid for the call: never keep it |
| `bool`, `int8_t`..`uint64_t`, `size_t`, `intptr_t`, `uintptr_t`, `float`, `double` | `bool`, `int8`..`uint64`, `uint`, `int`, `uintptr`, `float32`, `float64` |
| `const guatiao_value *`, `const guatiao_map *`, `const guatiao_list *` | `guatiao.Ref`, `MapRef`, `ListRef`, read-only and valid for the call, or any Go type it decodes into; a caller's zero `Ref` is a null value, what an `Option<T>` argument of a Rust kind reads as `None`, and a null pointer is refused (`ErrNullArgument`) |
| `const guatiao_value *`, `nullable` in a description or marked `//guatiao:nullable` | `guatiao.Ref`; a caller's zero `Ref` is no value at all, a null pointer, arriving as the zero `Ref` (`Ref.IsZero()`, a decoded Go type left its zero), and a null value is a `*Value` of `nil`'s `Ref` |
| the same without `const`, the slot's comment calling it lent | `Ref`, `MapRef`, `ListRef`, writable, valid for the call; what is added is built in the allocator the tree records, and what a callee built elsewhere, or wrote over it, is moved, once the call returns, into the allocator the tree recorded when it was lent; a refused move is the call's error (the slot's own refusal first), and so is a key the callee wrote into a lent map that is not UTF-8, removed and freed (bad value), what it answered freed |
| the same without `const`, handed over | `*guatiao.Value` the method owns (and closes), moved into this binding's allocator on arrival (copied only where the caller built it elsewhere), so it may be kept past the caller's library; taken, and freed, even when another argument refuses the call; or any Go type it decodes into (the tree is freed where it stands) |
| `guatiao_value/map/list *out` | the answer: a `*guatiao.Value` or any Go type, built in the allocator the carrier names; a `*Value` answered is handed over, moved into this binding's allocator on arrival when the slot built it in its own |
| `guatiao_string *out` | `string` |
| `T *out` | the Go scalar |
| `guatiao_object` (handed over) | the object kind's interface; the method owns it and closes it |
| `const guatiao_object *` (lent) | the object kind's interface, valid for the call; its `Destroy` does nothing |
| `guatiao_object *out` | the object kind's interface: a Go value serving it, or a remote this side owns, which the caller then owns |

**A kind that grew** (`docs/encodings.md`, "A kind that grew"): a slot
appended after the kind was born says the generation it came in, and is
optional, so its method is in an interface of its own, never the kind's:
a later slot whose method is in the kind's interface is refused ("a slot
added after a kind was born may be absent, so it is optional"). With
`-description` the document's `since` and `generations` say it (a header's
`uintptr_t <kind>_generation_<n>` words and `<KIND>_GENERATION_<n>` too);
the method may repeat it as `//guatiao:since <n>`, refused when it says
another generation. Born in Go, `//guatiao:since <n>` on the optional
slot's method says it, and the document gets the slot's `since` and the
kind's `generations`, each hash computed by the library
(`KindGenerationHash`). Generations numbered other than from 1 in table
order with none left out, a `since` of 0, `generations` of another length
than the slots reach, and a slot named `<kind>_generation_<n>` are
refused. The generated `KindSpec` carries `Generations` and each later
slot's `Since`; a kind that never grew gets neither, and its glue is what
it was. `Kind.Generations()` is the kind's hashes.

A table served from Go fills every generation's word, each slot the Go
type lacks null. A remote reads a table of any generation, bounded by the
smaller of the size its holder gives and the header's `struct_size`: one
ending before a generation lacks its slots, one going past this side's
generations is read no further, and a word of 0 with its generation's
slots null is a generation not offered; a size ending inside a
generation, a word holding another hash and a word of 0 beside a filled
slot are a `*FloorMismatch` naming the kind and the generation. The same
holds for an object handed over, lent or answered.

**A remote** (`*GreeterRemote`) has a method per slot, `Has(slot)` (the
header's slot name; no for a slot the table leaves null or ends before),
`Generations()` (how many of the kind's generations the table declares,
counting no further than this side's: 1 for one built as the kind was
born), `Kind()`, `Table()`, `Destroy()` (ends an object
this side owns, once; nothing for a provider's table or a lent object) and
`Destroyed()`, so a kind's own slots may be named `close` and `closed`. A slot past the table's size or null answers `ErrUnsupported`
(a Rust caller would run the kind's default body, which Go cannot); a
refusal is the status's `*Error` with the provider's words; a slot that
cannot fail and fails answers its status. Valid while the library is.
`Kind.BindTable(table, size, ctx)` makes one over any table, a
`*FloorMismatch` when the table ends before the kind's first generation
does or has another floor hash. An object this side owns and drops unclosed is
destroyed when the collector finds it.

**A Go value as an object of a kind**: any value implementing the object
kind's interface. Its table is built once per kind and Go type (a slot for
each optional interface it implements, null for the rest) and kept for the
process. What C holds of it is a `cgo.Handle`, shaped like an address, so a
call naming one released answers `ErrGone`. It is held until its holder
destroys it (handed over or answered), when its `Destroy` runs, or until the
call returns (lent). `guatiao.LiveObjects()` counts what is held.

**A refusal**: a method returns an error; a `*guatiao.Error` (or one an
`errors.As` finds) crosses as its status and words, anything else as
`Internal` with its text, a panic as `Internal` with `panic: ...`. A slot
that cannot fail reports the failure to `guatiao.Warn` (`log.Printf`
unless set) and its status crosses alone.

## Providers written in Go

```go
type Hello struct{ asked atomic.Int64 }

var _ greeterkind.Greeter = (*Hello)(nil) // the compiler checks it

func (h *Hello) Greet(name string) (greeterkind.Greeting, error) {
	if name == "" {
		return greeterkind.Greeting{}, guatiao.Errorf(guatiao.BadValue, "nobody to greet")
	}
	return greeterkind.Greeting{Greeting: "hello, " + name}, nil
}

type ShouterConfig struct {
	Prefix string `guatiao:"prefix" schema:"minLength=1"`
}

func NewShouter(c ShouterConfig) (*Shouter, error) { return &Shouter{prefix: c.Prefix}, nil }

lib, err := guatiao.LibraryOf(
	guatiao.Single("hello", &Hello{}, greeterkind.GreeterKind, greeterkind.CounterKind,
		guatiao.DisplayName("Hello, in Go")),
	guatiao.Configured("shouter", NewShouter, greeterkind.GreeterKind),
)
reg.RegisterLibrary(lib)
```

**A provider** is any Go value implementing the kinds it names:
`Single(name, instance, opts...)` is its one instance; `Configured(name,
build func(C) (P, error), opts...)` builds an instance per configuration,
the host's configuration checked against `SchemaOf[C]()` and decoded into
a `C`. Options: a kind (`*Kind` is one); `ID` (default `{last element of
the library id}_{name}`), `DisplayName`, `ProviderVersion` (empty: the
library's), `ProviderMeta`, `AvailableIf(func() error)` (nil when it can
run here, else why not; asked every time a host asks), `Default(instance)`
(offered beside a Configured provider's instances; a `P`), `ConfigSchema`
(a raw schema in place of `C`'s). A value that does not implement a kind it
names, an object kind among its kinds, or two providers sharing an id is
refused when the library is made. An instance (or a Single's instance)
that has `Destroy() error` is ended when its host destroys it (when
`Library.Close` runs).

**A library**: `LibraryOf(parts...)` is the providers' Go package: id its
import path (the build's main package path for package `main`), version
that of the module holding it, as the build records it, the leading `v`
dropped. **A build that names no version** (`(devel)`: a checkout, a test
binary) is refused unless `LibraryVersion` says one. Meta: `module`, and
`vcs` (`system`, `revision`, `time`, `modified`) as the build recorded
them for the main module; `Summary`, `License`, `Authors`, `URL(label,
url)`, `Notice(component, text)` and `LibraryMeta` add the rest;
`LibraryID` overrides the id. `NewLibrary(id, version, parts...)` is the
same with both given. A `*Library` has `ID()`, `Version()`, `Providers()`,
`Kinds()`, `Meta()`, `LiveInstances()`, `Entry() (unsafe.Pointer, error)`
(its `guatiao_library_entry`), `Answer(host) unsafe.Pointer` and
`Close()`. Its descriptor is built on first use and kept for the process,
with its `unload` answering `ErrBusy` while an instance lives; a process
builds at most 64 libraries and 256 providers. `Registry.RegisterLibrary`
files it under its id and keeps it: linked, not mapped, so `Unload`
answers `ErrWrongKind` and `Retire` takes it out.

**A library file**: built with `-buildmode=c-shared`, a package `main`
exports the entry, and a C file `guatiao_declares` for a scan by kind:

```go
var library, _ = gogreeter.Library()

//export guatiao_library_entry
func guatiao_library_entry(host unsafe.Pointer) unsafe.Pointer { return library.Answer(host) }

func main() {}
```

```c
__declspec(dllexport) /* or __attribute__((visibility("default"))) */
const char guatiao_declares[] = "kind=greeter\0";
```

`Answer` builds the descriptor on first use and answers nil (declining
the host, with the reason sent to `Warn`) when it cannot, so a library
whose own guatiao is missing never aborts the process that mapped it. The
library finds guatiao as any program using this module does
(`GUATIAO_LIBRARY` or the platform's search). **A c-shared Go library is
never unmapped**: its `unload` always answers `ErrBusy`, since the Go
runtime inside it cannot be unloaded. A Go host may load such a file like
any other; the file then runs a Go runtime of its own beside the host's,
so a Go host usually links the provider's package instead.

## civil: dates, times, spans, exact lengths

The forms are text in a value, fixed at
<https://boriken-dev.github.io/guatiao/encodings/>, and every text is read
and written by the library's own functions.

```go
d, err := civil.NewDate(2026, time.October, 21)      // checked
d2, err := d.Add(civil.Span{Months: 1})
t, err := civil.ParseTime("13:45:00.5")
dt, err := civil.ParseDateTime("2026-10-21T13:45:00.5")
at, err := civil.ParseTimestamp("2026-10-21T19:15:00+05:30") // time.Time, UTC
text, err := civil.FormatTimestamp(at)               // "...Z"
s, err := civil.ParseSpan("1h 30m")                  // ISO 8601 or friendly
text, err = civil.Normalize(civil.SpanForm, "1h 30m") // "PT1H30M"
l, err := civil.ReadLength(value)                    // [s, ns], seconds, {secs, nanos}
```

- **`Date`** (`Year`, `Month time.Month`, `Day`), **`Time`** (`Hour`,
  `Minute`, `Second`, `Nanosecond`), **`DateTime`** (`Date`, `Time`): a
  civil date and time to the nanosecond, no zone. `New*` and every
  `MarshalText` check through the library: `ErrBadValue` for a day the
  month lacks, a time off the clock, or a field past its C width.
  `Compare`, `String`, `MarshalText`/`UnmarshalText`, `Add(Span)` on
  `Date` and `DateTime`.
- **An instant is a `time.Time`**, nanoseconds kept; read in UTC, the
  offset it was written with not kept. Outside the years 0 to 9999 is
  `ErrBadValue`.
- **`Length`** (`Seconds uint64`, `Nanoseconds uint32`): an exact length
  to 18446744073709551615 seconds; `LengthOf(time.Duration)`,
  `Length.Duration()` (`ErrBadValue` past ~292 years); written `[s, ns]`.
- **`Span`**: eight signed fields with one sign for the whole; `==`
  compares unit by unit (`P1D` is not `PT24H`); `ParseSpan`, `Negated`,
  `IsZero`, `IsNegative`, `String`; fields of both signs or a unit out of
  range are `ErrBadValue` when written.
- **Text the grammar refuses is a `*civil.Unparsed`** (`Form`, `At` the
  byte offset in the UTF-8 text, `Expected`), an `ErrBadValue`; it never
  quotes the text.

## Values on the wire, and channels

```go
func (r Ref) ToWire() ([]byte, error)                     // any Ref, a *Value included
func FromWire(data []byte, opts ...Option) (*Value, error) // ErrBadValue: not exactly one value

func MarshalWire(x any) ([]byte, error)     // Go data to wire bytes, no tree built
func UnmarshalWire(data []byte, dst any) error // wire bytes into what dst points at, no tree built

func WireAnnounce(channel uint64, schema any) ([]byte, error) // a Value, a view or plain data
func WireSend(channel uint64, value any) ([]byte, error)
func WireClose(channel uint64) ([]byte, error)

func NewReceiver() (*Receiver, error)
func (r *Receiver) Accept(frame []byte) (Event, error)    // ErrClosed after Close
func (r *Receiver) Close() error
type Event struct { Kind Frame; Channel uint64; Value *Value } // Value: close it; nil for a close
type Frame uint32      // FrameSchema 0, FrameValue 1, FrameClose 2 (GUATIAO_FRAME_*)
type Refusal uint32    // RefusalMalformed, RefusalNoSchema, RefusalNotASchema, RefusalInvalid
type Refused struct {
	Refusal  Refusal
	Status   Status   // BadValue, NotFound, WrongKind, BadValue respectively
	Channel  uint64   // 0 when the frame ended before one
	Kind     Frame    // the frame's kind byte, an unknown one included
	At       int      // RefusalMalformed: the byte of the frame
	Key      string   // RefusalInvalid: the field
	Expected string   // RefusalInvalid: what it accepts
	Known    []string // RefusalInvalid on an unknown field: the fields there are
	Keyword  string   // RefusalInvalid: the JSON Schema keyword that refused ("minLength")
	Limit    any      // RefusalInvalid: its value in the schema, plain Go data; nil for none
	Message  string
}
```

The wire encoding is a tag byte per node, LEB128 lengths, a number as its
own text, bytes as bytes, a map in its order: the same bytes in every
language. A frame is `kind:u8 channel:LEB128 payload`; the transport says
where one ends. A `Receiver` keeps each channel's schema and checks every
value against it. A refusal is a `*Refused`: `errors.Is` matches the
sentinel of its status, `errors.As` finds it as an `*Error` too; it
changes nothing the receiver keeps and quotes nothing the frame carried.
`Accept` may be called from several goroutines (calls are serialised); a
receiver dropped unclosed is freed by a cleanup.

`MarshalWire(x)` writes the bytes `NewValue(x)` then `ToWire` would, in
Go, with the same rules and errors; `UnmarshalWire(data, &dst)` reads
them as `FromWire` then `Decode` would. Neither builds a tree or calls the
library, except for a `time.Time`, a `time.Duration`, a `*Value` or an
`Unmarshaler` (which read through it). `UnmarshalWire` refuses bytes cut
short, bytes after the value, an unknown tag, a length not in its
shortest form or past what remains, text that is not UTF-8, a number
outside the grammar and nesting past 128, all `ErrBadValue`; it does not
look for a repeated key (the last is kept). A package whose library
answers a whole document as wire bytes crosses once this way, not once
per node: `serde.Unmarshal` and `serde.Emit` of Go data do.

## Secrets

`WipingAlloc() (unsafe.Pointer, error)` gives an allocator for
`InAllocator(alloc)`. Guatiao overwrites each block it releases through
this allocator, including during growth. `AllocWipes` is the bit
(`GUATIAO_ALLOC_WIPES`) of a `guatiao_alloc`'s `flags` that says its
`free` does the same: an allocator of your own that sets it is a wiping
allocator in every copy of the library. `(Ref).IsSensitive()` checks
whether the node's tree holds a buffer in a wiping allocator: any
allocator whose `flags` carry `AllocWipes` (`GUATIAO_ALLOC_WIPES`). `String()` and Go-syntax formatting show `[sensitive]`
for that tree. `(Value).Wipe()` overwrites owned bytes in any allocator,
then closes the value. Use `Close()` for regular release.

`(Ref).Reveal(func(*RevealedBytes)) error` lends a read-only view over a
string, number or byte node's memory for the callback: `Len`, `At`,
`CopyTo(dst) int` and `Equal([]byte) bool`, with no method returning the
bytes; any use after the callback returns panics. Keep the source of a
borrowed node valid throughout. A reveal refuses other tags with `ErrWrongKind` and
trees lent to another call with `ErrBusy`. Changes, handovers, lending,
close and wipe return `ErrBusy` while the value is revealed, and one
value is not lent twice, or lent and borrowed, in one call (`ErrBusy`).
Go strings, `CopyTo` copies and other Go copies live outside the wiping
allocator. Decode errors for a sensitive value name the tag and no number
text or key; a borrowed plain-data argument of a sensitive slot is built
in the wiping allocator and wiped after the call.

Sensitive slots (`"sensitive": true` in a description) name the wiping
allocator in tree carriers. Their value, map, list and text answers are
`*Value`s that the caller closes. The Go provider hands the value over
and the binding moves it into wiping storage. The status of a refusal
crosses with its message hidden: the caller's `*Error` holds the status
and `[sensitive]`, the message is overwritten and freed unread, as is any
answer the slot wrote, and a handed-over argument of a call that never
happens is wiped. On an interface method,
`//guatiao:sensitive` writes the mark with `-document` or supplies it with
`-header`. A `*Value` result is a `value` on the C surface by default.
`//guatiao:sensitive text`, `map` or `list` specifies that answer shape.
A description read by `-description` carries both the mark and the
answer shape. The mark leaves the floor hash unchanged.

```go
shown, err := guatiao.Redact(schema, value, "[redacted]")
```

Every field a schema marks (`x-sensitive` or `writeOnly`) is replaced at
any depth, and whatever the schema does not describe is hidden too. Local
`$ref`s are followed. `ErrWrongKind` for a schema that is not a map.

`guatiao.Unredact(schema, submitted, stored, "[redacted]")` puts them back:
`submitted` is what a form returned from a `Redact`ed `stored`, and the copy
has every secret position holding the placeholder replaced by the value at
the same position in `stored`; a retyped secret is kept, and a value not at
a secret position is kept as submitted. Redacting then unredacting an
unchanged form returns `stored`. Positions pair by key and the arm a variant
selects, and a list's elements by the field marked `x-identity`. With no
such field they pair by content: an element as redaction shows it, so no
secret counts, an undeclared key not counting, and a declared key left out,
null or empty, or holding its default being one and the same. A content one
element of each list has pairs them wherever they stand; one several have
pairs each with its own place, only when those places are the same in both
lists, not counting an added one that holds no placeholder; then one element
left over on each side, at one place, pairs. Anything else pairs with
nothing and is refused: two entries edited in one call, or one moved and
edited. A `*Value` to close.

**A schema with no `x-destination` protects nothing**: whoever may submit
the form changes the host beside a password and receives it. Mark what
decides who receives a secret, in the field's keywords (a struct's
`schema:"x-destination=true"`):

| keyword | on |
| --- | --- |
| `x-destination=true` | a host, port, address or certificate authority: any change counts |
| `x-destination=origin` | a `format=uri` field: only a change of scheme, user, host or port counts |
| `x-identity=true` | the field of a list's element that names it |
| `x-secret-name=true` | the name of a secret kept elsewhere |

`Unredact` answers a `*guatiao.SecretsRefused` (`errors.Is(err,
ErrBadValue)`) for a placeholder bound by a destination that changed,
appeared or was taken out, and for one nothing is stored for. Its `Refused`
lists **every** secret to type again, in the document's order, as `Bound`
(`Key` `relays[0].key`, `By` a pointer to `relays[0].url`, nil where nothing
is stored). No value is in it or in its message.

`guatiao.DestinationsChanged(schema, submitted, stored, "[redacted]")`
answers the same `[]Bound` and refuses nothing: every secret a changed
destination binds, typed new or left alone, each `x-secret-name` bound or
changed, and each placeholder nothing is stored for. Ask it when some people
may keep a secret on a change, or when secrets are kept apart from the
settings. When a form can change the provider its settings belong to, refuse
every placeholder yourself. The rule: `docs/encodings.md`.

**Where the secrets stand.** `guatiao.SecretPlaces(schema, value)` answers the
places `Redact` replaces, in the document's order, as `[]SecretPlace`: `Key`
the path (`relays[0].key`, empty for the whole value) and `Declared` whether
the schema marks a secret there (false where nothing describes the value: an
undeclared key, a value no arm takes, a container where a scalar is named; the
host may decide it by a rule of its own). A null is a place, and a secret
holding a map or a list is one. No value is in it or in its `String`. For a
host that keeps secrets apart from its settings, taking each out when they are
saved. `ErrWrongKind` for a schema that is not a map. Local `$ref`s are
followed.

## For a package over another guatiao library

The `guatiao` package exports what the `guatiao-serde` and
`guatiao-intake` modules build on, and what any package binding a C
library that takes and answers guatiao values may use. A tree crosses as the address of its root
`guatiao_value`. Built by one library, it is read and freed by any
other, since a value records its own allocator; the library that built
it stays loaded while the tree lives.

- `Load() error`: opens the guatiao library now, as the first call needing
  it would.
- `Adopt(root, alloc unsafe.Pointer) *Value`: a Value taking over `root`,
  a `guatiao_value` in memory from C's `calloc` that a call wrote, built
  in the `guatiao_alloc` at `alloc`; the Value frees the tree and that
  memory. `Load` must have succeeded.
- `WithNodes(items []any, body func(nodes []unsafe.Pointer) error) error`:
  each item as a node for the call: a `Ref` or `*Value` as it is, plain
  data built for it in the core's allocator and freed after.
- `NodeOf(item any) (unsafe.Pointer, bool, error)`: the node a `Ref` or
  `*Value` names now; false for anything else.
- `Borrow(find func() unsafe.Pointer, keep any) (Ref, error)`: a read-only
  `Ref` onto what `find` answers, asked again on every access, refused
  once `keep`'s value is closed.
- `StatusError(status uint32, message string) error`: nil for OK, else
  the `*Error` for the status, carrying the library's words.

Its own library is a `*Surface`, declared once in a package-level
variable and never copied:

```go
var library = &guatiao.Surface{
	Basename: "guatiao_serde",          // guatiao_serde.dll, libguatiao_serde.so, libguatiao_serde.dylib
	Variable: "GUATIAO_SERDE_LIBRARY",  // its own variable, before GUATIAO_LIBRARY; "" for none
	Probe:    "guatiao_json_parse_ex",  // an export only it has; "" takes a GUATIAO_LIBRARY file as it is
	Exports:  map[string]string{"guatiao_json_parse_ex": "", "guatiao_toml_parse_ex": "toml"},
}
```

`Exports` maps each export the package calls to the feature a build needs
for it: `""` for one every build has, which a file must export to be
opened. It is found as "Finding the native library" says, with
`Variable` as its own variable.

- `(*Surface) Use(where string) error`: the file or directory to open
  instead of looking; another once it is open is an error.
- `(*Surface) Find() (string, error)`: the file the lookup settles on now,
  without opening it; a `*LibraryNotFound` naming every route.
- `(*Surface) Open() error`: opens the guatiao library as `Load` does, then
  this one, resolving `Exports` and `guatiao_alloc_default`; once open it
  stays open and Open does nothing. Not found is a `*LibraryNotFound`,
  kept for the process; a file lacking a required export a
  `*MissingSymbol`.
- `(*Surface) Symbol(name string) (unsafe.Pointer, error)`: opens it, then
  the address of an export `Exports` names, to call from the package's
  own C through a pointer of the export's type; a `*MissingSymbol` naming
  the feature when this build lacks it.
- `(*Surface) Alloc() unsafe.Pointer`: its default `guatiao_alloc`, kept
  for the process; nil before Open. `(*Surface) Path() string`: the file
  it was opened from.

## Errors

A failing `guatiao_status` is a `*guatiao.Error` (`Status`, `Message`: the
other side's own words, empty when it gave none), matched with
`errors.Is` against `ErrBadValue`, `ErrAllocFailed`, `ErrWrongKind`,
`ErrNotFound`, `ErrNullArgument`, `ErrGone`, `ErrUnsupported`,
`ErrBusy`, `ErrCheckRefused` (a host's check refused a file a library asked it
to read), `ErrInternal`. The `Status` constants are `OK`, `BadValue`,
`AllocFailed`, `WrongKind`, `NotFound`, `NullArgument`, `Gone`,
`Unsupported`, `Busy`, `CheckRefused`, `Internal`; `guatiao.Errorf(status, format,
args...)` builds one. `ErrClosed`, `ErrReadOnly`, `*LibraryNotFound`,
`*MissingSymbol` and `*FloorMismatch` are this binding's own;
`*civil.Unparsed` (and `guatiao-serde`'s `*serde.ParseError`) unwrap to `ErrBadValue`; a
channel's `*Refused` unwraps to the `*Error` of its status, and
`Unredact`'s `*SecretsRefused` to `ErrBadValue`.

## Threads

A Value is not safe for concurrent use; reading one from several
goroutines at once is. A Registry is not; a remote may be called from any
goroutine, as the provider behind it allows.

A slot this module serves (a provider, an object) runs on the thread that
calls it, a thread Go did not start included: nothing is queued, so a
library's own threads may call a Go provider at once, and the provider
guards what it shares as any Go value shared between goroutines does.

On Windows Go's runtime aborts a callback entered on a thread it did not
start when more than 64 MiB of stack lie below the call (`needm`, "bad g0
stack"). The C trampolines (`internal/native/pools.c`, and the ones
`guatiao-kind` writes) check that with `VirtualQuery` and answer
`ErrUnsupported` instead, with a message where the slot can carry one; a
destroy or release slot is skipped. A Rhai engine's thread is the case: its
stack is sized from its limits (`guatiao-source-rhai`'s `limits.rs`), about 300 MiB
in a debug build.
