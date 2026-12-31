# guatiao (Python) — API header

ctypes bindings over the `guatiao` C ABI: https://github.com/Boriken-Dev/guatiao/
Self-contained — this file ships inside the wheel, so it names no repo path.

## Finding the native library

Importing `guatiao` touches no native library. A native call is resolved
lazily, on first use, in this order:

1. `GUATIAO_LIBRARY` — a file, or a directory holding
   `guatiao.dll` / `libguatiao.so` / `libguatiao.dylib`.
2. `ctypes.util.find_library("guatiao")`.

The package is pure Python and carries no native library.

`guatiao.use_library(path)` names the library instead, before the first
native call (a file whatever it is called, or a directory); it wins over
`GUATIAO_LIBRARY`, and `RuntimeError` when one is already loaded from
elsewhere.

Not found raises `guatiao.LibraryNotFound` naming every place it
looked. JSON, TOML and YAML are the package `guatiao-serde` (`import
guatiao_serde`), forms `guatiao-intake` (`import guatiao_intake`): each
finds and loads its own library, and builds on `guatiao.ffi`.

## Values

`Value` owns a root `guatiao_value`; free it with `close()`, or use it as
a context manager. `Ref` addresses a node inside a `Value`'s tree by a
path of keys/indices, walked fresh on every access -- never a cached
pointer, since a sibling mutation can reallocate the array it points
into. `Map` and `List` are `Ref`s with the mapping and sequence
protocols. `Value` is itself a `Ref` onto its own root.

```python
from guatiao import Value, ABSENT

v = Value(host="10.0.0.1", port=5900, tags=["a", "b"])
m = v.as_map()
m["port"].to_python()          # 5900
m["port"] = 5901
list(m)                        # ["host", "port", "tags"]
m["tags"].as_list().append("c")
v.to_python()                  # back to a plain dict/list tree
v.close()
```

**Construction**: `Value(obj)` takes what the builtins would -- `Value(1)`,
`Value(True)`, `Value("x")`, `Value([1, 2])`, `Value({"host": "h"})` --
and, as `dict` does, `Value(host="h", port=5900)` and
`Value(mapping, port=1)`. `Value()` is absent. `alloc` is a reserved
keyword, so a field of that name goes in a mapping. `Value.from_python(obj,
*, alloc=None)` is the same conversion by name. Also `Value.null()`,
`.absent()`, `.bool(b)`, `.string(s)`, `.bytes_(b)`, `.number(text)` (the
exact text, no float/Decimal detour), `.map()`, `.list()`. Conversion:
`None` -> null, `bool`, `int` -> number, `float`
(`repr`) and `decimal.Decimal` (its own text) -> number (non-finite
raises `ValueError`), `str` -> string, `bytes`/`bytearray` -> bytes,
`list`/`tuple` -> list, a mapping with `str` keys -> map, a `Value`/`Ref` ->
a deep copy.

**Reading**: `ref.to_python(numbers="auto")` walks the whole node --
`"auto"` gives `int` when the number's text has no `.`/`e`/`E`, else
`float`; `"decimal"` gives `Decimal`; `"str"` the exact text, always.
Absent reads back as `guatiao.ABSENT` (falsy, distinct from `None`).
`ref.bool_or/int_or/float_or/str_or(fallback)` read one field with the
header's own rules (`int_or` never truncates: wrong kind, a fractional
or exponent spelling, or a value outside a signed 64-bit range all fall
back). `ref.tag`, `.is_absent()`, `.is_null()`. `ref.clone()` deep-copies
the node into a new, independent `Value`.

**`Map`**: `__getitem__`/`__setitem__`/`__delitem__`/`__len__`/`__iter__`
(over keys)/`__contains__`, `keys()`, `items()`, `clear()`,
`copy_from(other)` (every entry of `other`, replacing collisions).

**`List`**: `__getitem__`/`__delitem__`/`__len__`/`__iter__`, `append`,
`clear`. `guatiao`'s C surface exports only append, discard-by-index and
clear -- no native "set" or "insert" at a position -- so `__setitem__`
and `insert` are built from what exists (clone every element, clear,
push back in the new order) and are O(n); `append` and `del list[i]` use
their own direct export.

## Registry

```python
from guatiao.registry import Registry

with Registry("my-host", "1.0") as reg:
    reg.scan_dir("/path/to/plugins", rules="kind=greeter")  # rules: newline-separated
    reg.providers("greeter")        # list of dicts, best first
    reg.best("greeter")             # dict: key, id, version, library, display_name,
                                     # from, kinds, has_config, vtable_size
    reg.why_not("codec")            # {"available": False, "why": "nothing-claims-it", ...}
    table, size, ctx = reg.provider_table("acme_hello", kind="greeter")
    instance = reg.create("acme_shouter", {"prefix": "hey"})
    instance.close()
```

`catalog()` is everything a settings screen shows about every provider
of every loaded library, best first, and **builds none**: a list of
dicts, each what `providers()` holds plus `available` (asked now) and
`reason` when it cannot run, `config` (its schema) and `meta` when it
declares them, `library_key`, `library_version`, and `digest`
(`"sha256:"` and the hex of the file its library was mapped from, only
while that file is still the one loaded, unchanged; absent for a
library from no file) or `digest_error` (why not, such as "the file
changed since it was loaded"). The first call reads each library file
in full; a digest is kept, an error is not. The form to show each with is
`guatiao_intake.provider_form(entry.get("config"), entry.get("meta"))`.

Also: `load_file`, `scan_path`, `register_entry(name, EntryFn(...))`, `libraries()`,
`provider(key)`, `available(kind)`, `provider_available(key)`,
`keyed_by`/`libraries_keyed_by`, `set_priority`/`priority`,
`set_import_search(ImportSearch.PATH)`/`import_search()` (where Windows
finds what a file the registry opens imports: `ImportSearch.LIBRARY`, the
default, looks beside the file, beside the host's executable, in the
system directory and in `os.add_dll_directory` directories;
`ImportSearch.PATH` then looks for a library the file imports itself
and those leave missing in the current directory and on `PATH`, as a non-Python
host adding a Python bridge needs; unix ignores it),
`set_verify(check, placement=Placement.HELD, allow=Allowance.NONE, dir=None)`
(verified loading: every file the registry opens from now on, a library, a
source file, a library's import or a source's own file, is first shown to
`check(Checked)` as `Checked.role` (`Role.LIBRARY`, `SOURCE`, `IMPORT`,
`FILE`), `path`, the exact `data` bytes that will be mapped or interpreted,
and their `sha256`/`digest`; the check accepts only by answering `True`
and refuses by raising (`CheckRefused` with its words; a `GuatiaoError`
keeps its own status) or by answering anything else (`False`, `None`, a
number, a reason: the refusal names it), and nothing of a refused file is
mapped or run. `Placement.HELD` maps the file itself,
held; `Placement.COPY` maps a copy kept in `dir`. `allow` is the
`Allowance` bits the host lets a load use rather than refuse, and a
load's report says which it used: `report["loaded"]["verified"]` is
`{"digest", "allowances": [...], "copy"?}`, a refusal's report `{"failed",
"digest"}`. `None` stops checking; a bad setting raises `BadValue`, a
placement the platform lacks `Unsupported`. The check is called on
whichever thread reads a file: the calling thread for a library or a
source file, a script source's own thread for the files it reads (a Rhai,
JavaScript or Lua library's script), the thread calling a provider for a
Python module imported then; two may run at once, taking the GIL in turn.
A check calling its own registry is answered `Busy`. The binding keeps the
callbacks alive until the core releases them, which may be after
`set_verify` or `close` returned, on the thread of a source's last read),
`provider_config(key)` (a borrowed, read-only `Ref` onto the schema --
writing through it raises `TypeError`, and it is never `.close()`d),
`provider_meta(key)` (a copy of the provider's `meta` as a `Value` you
close, `None` when it declares none, `NotFound` for an unknown key; its
form is under the key `"form"`, `guatiao_intake.PROVIDER_FORM_KEY`),
`kind_descriptions(key)` (the document of the kinds the provider serves
and the object kinds they reach, as a plain `dict`, so no `.kinds.json`
is needed; `None` when it carries none, `NotFound` for an unknown key,
`BadValue` for one that is not a description), `host()` (the raw `host_info` pointer, for driving
a `guatiao_library_entry` by hand). Every answer that is data comes back
as a plain `dict`/`list`, already freed.

`provider_table(key, kind="greeter")` answers the table the provider
speaks that kind through (its per-kind table, else its single table when
it claims the kind); `provider_table(key)` answers its single table only.
A null table and size 0 mean there is none.

`Registry.retire(library_key)` takes a library out of the registry and
leaves it mapped until nothing uses it: `Registry.collect()` closes every
retired library whose own `unload` function agrees and answers their
keys, as does the registry's next load, retire or unload; one that
refuses is asked again next time, one with no such function stays
mapped. An `Instance` holds its library open until it is closed, and
`close()` reaches the provider that built it even after a retire, or a
refresh that loaded a new build under the same key.
`Registry.unload(library_key)` unmaps it **when the
library agrees**: `Busy` while another library holds a pinned answer
from it, then its own `unload` function is asked, its promise that
what it can account for is released: `Busy` while an
instance or object it handed out is alive; `Unsupported` when it has no
such function; `WrongKind` when it is linked into the host rather than
mapped; `NotFound` for an unknown key. A refusal leaves it loaded.
`unload(key, unchecked=True)` is the caller insisting on a library with no
`unload` function. **Both take the LIBRARY key** -- `libraries_keyed_by`'s
template, `%id` by default -- not a provider key. Either way no table,
`ctx` or borrowed schema taken from the library is used again, after an
unload or a collect that closed it.

**Sources** -- libraries that come and go while the host runs:

```python
reg.add_source_file("/opt/app/guatiao_source_py.so", {"dirs": ["/opt/app/py"]})  # answers its name, the path
reg.watch_dir("/opt/app/plugins", rules="kind=greeter")
changed = reg.refresh()   # {"loaded": [...], "retired": [...], "skipped": [...], "refused": [...], "notes"?: [...]}
```

`add_source_file(path, config=None) -> str` maps a file exporting
`guatiao_source` (a bridge to another language, say) and adds the source
it answers for `config`; the file is never unmapped and is not a library.
Raises with the source's words: `NotFound` (cannot map), `WrongKind` (no
source), `BadValue` (refused table, or already added), or the source's
own status. `source_file_settings(path) -> Value` answers the JSON Schema a source
file declares for its configuration (with the registry's `import_dirs`)
without mapping it; close it. `NotFound` (unreadable), `WrongKind` (no
source), `BadValue` (malformed declaration); `add_source_file` checks its
configuration against it first, so a misfit is `BadValue` in its words.
`watch_dir(directory, *, rules=None)`: each refresh loads a
library file that appeared (by `rules`), retires one that vanished, and
reloads one that changed. `refresh() -> dict`: `loaded` and `retired`
(`{source, id, stamp, key}`), `skipped` (`{source, id, skipped, ...}`),
`refused` (`{source, id?, why}`), and `notes` (`{source, subject, text,
detail}`) only when a source said something worth showing that is
neither: each note the first refresh its source answers it, not again
while it stays (`changed.get("notes", [])`; the remote source names its
TLS settings that differ from modern there, `detail` `{setting, value,
modern}`). A changed candidate loads before its
old build is retired, and an `Instance` of the old keeps working; a
library retired by hand stays out until its stamp changes; refusals are
part of the answer, never an exception. Nothing refreshes on its own.

`Registry.bind(key, kind)` (a kind class or a `kinds.Kind`) answers the provider as a `kinds.Remote`
calling its table with its own `ctx`; `Instance.bind(kind)` the same for
an instance. `NotFound` when it serves no table for the kind,
`kinds.FloorMismatch` when the table is not the one `kind` describes.

## Kinds: calling a table, serving one

A kind is a typed `Protocol` class written from its C header: a method per
slot, in the header's order, the shapes read from the annotations.

```python
from typing import Protocol

from guatiao import Map
from guatiao.kinds import I64, KindProtocol, Lent, MapAnswer, Taken, fallible, required

class Listener(KindProtocol, Protocol, kind="listener", floor_hash=1867921573, is_object=True):
    @required
    def heard(self, what: str) -> None: ...

class Greeter(KindProtocol, Protocol, kind="greeter", floor_hash=2032737757):
    @required
    @fallible
    def greet(self, name: str) -> MapAnswer: ...
    def shout(self, name: str) -> str: ...
    @fallible
    def greet_into(self, name: str, listener: Lent[Listener]) -> None: ...
    @fallible
    def check(self, config: Lent[Map]) -> bool: ...

greeter = reg.bind("acme_greeter", Greeter)    # the class stands for its Kind
greeter.greet("ana").to_python()     # {"greeting": "hello, ana"}
greeter.has("shout")                 # whether this table carries the slot
greeter.generations                  # how many of the kind's generations its table declares
```

`class K(KindProtocol, Protocol, kind="name", floor_hash=N, is_object=False,
struct=None)`: `floor_hash` is the `<table>_FLOOR_HASH` the header
defines, as written there. Left out (with `kind=` or `is_object=` given),
the kind is one born in Python: its floor hash is the library's
`guatiao_kind_floor_hash`, computed as `#[guatiao::kind]` computes it from
every slot in table order spelled as Rust spells them, an object kind named
by its kind name in PascalCase, so a trait or a TypeScript interface
declaring the same slots agrees. Defining such a class loads the library.
`kinds.describe_kinds(*kinds)` writes such classes (or any kinds) as the
description document, each followed by the object kinds it reaches, the
class and method docstrings as docs: what Node, Dart and the other
generators read. `struct` a hand-written
`ctypes.Structure` to check the methods against field by field. Listing
`Protocol` makes it a protocol for mypy: a plain object with the methods
is a `Listener`, and a provider class that inherits `Greeter` is checked
against its signatures. `kinds.kind_of(K)` (or `K.kind`) is the `Kind`
built; every API taking a `Kind` takes the class. `@required` marks a slot
every table fills, wherever it is declared; `@fallible` a slot with a
`guatiao_provider_error *err`
last (a Rust method answering `Result`).

**A kind that grew.** `@since(n)` marks a slot added in generation `n`
(from 1, in the order of the slots, none left out), and
`generations=(H1, ...)` in the class line names each later generation's
hash, the header's `<KIND>_GENERATION_<n>`; with `floor_hash` left out
the library computes both (`guatiao_kind_generation_hash`). Such a slot
is optional: `@since` with `@required`, a `since` on the first slot, a
generation left out, an earlier generation after a later one, and
`generations` of another length than the slots reach are a `TypeError`.
The table carries a pointer-sized field `<kind>_generation_<n>` before
each later generation's slots; a method may not take that name. A remote
or an object reads a table at any generation: `has(name)` is false and a
call raises `Unsupported` for a slot of a generation the table was built
before, and `generations` is how many the table declares; a word holding
another hash, a word of 0 beside a filled slot, or a size ending inside a
generation is `FloorMismatch`. A table served from Python fills every
word and leaves null the slots the class does not define. A document's
`since` and `generations` are read by `kinds_of`, written by
`describe_kinds`, and `python -m guatiao.kinds` writes `@since(n)` and
`generations=`.

**Annotations to shapes**, checked when the class is created (a
`TypeError` names the method):

| annotation | as an argument | as an answer |
| --- | --- | --- |
| `str` | `guatiao_str` | `guatiao_string *out` (owned text) |
| `bytes` / `bytearray` | `guatiao_bytes` / `guatiao_bytes_mut` (an object kind's only) | -- |
| `bool`, `float` (F64), `kinds.I8`..`I64`, `U8`..`U64`, `USIZE`, `ISIZE`, `F32` | the scalar | the scalar |
| `int` | refused: say its width | refused |
| `Map`, `List`, `Ref` / `Value` | `const guatiao_map *`, `const guatiao_list *`, `const guatiao_value *`; `None` given is a null value, what an `Option<T>` argument of a Rust kind reads as `None` | -- |
| `Optional[Ref]` (`nullable` in a description) | `const guatiao_value *` that may be null: `None` is no value at all, a null pointer, arriving as `None`; `Value.null()` gives the null value | -- |
| `kinds.MapAnswer` (or `Map`), `kinds.ListAnswer` (or `List`), `kinds.ValueAnswer` (or `Value`) | -- | `guatiao_map/list/value *out`, a carrier |
| `Taken[Map]`, `Taken[List]`, `Taken[Value]` | a tree handed over | -- |
| `Lent[Map]`, `Lent[List]`, `Lent[Ref]` | a tree lent (`&mut`) | -- |
| `Taken[K]` / `Lent[K]`, `K` an object kind class | `guatiao_object` / `const guatiao_object *` | -- |
| `K`, an object kind class | refused bare | `guatiao_object *out` |
| `None` | -- | no answer |

A kind class's annotations are read in its module: define it at module
level. A class naming itself, or a class defined after it, in an annotation
(`Taken[Directory]` inside `Directory`) has its methods read the first time
they are used, when the module has defined both. A method may not be named `has`, `kind`, `ctx`, `size`, `generations` (a
remote's own) or start with `_`; a slot is found by position, so name it
otherwise. A slot may be named `close`: on a `kinds.Object` whose kind has
one, `close()` calls it, and `destroy()` ends the object. A required method may follow an optional one. `Kind` refuses,
as `#[guatiao::kind]` and the library's reader do, a kind with no method,
two arguments of one method with one name (`arg_names`), a method named
`header`, a `bytearray` (`BYTES_MUT`) argument on a kind that is not an
object kind, and an object passed or answered on a method that is not
`fallible` (`TypeError`). A `Map`, `List` or `Value` argument is
borrowed, read-only for the call; `Lent[...]` lends it, `Taken[...]`
hands it over.

What crosses, each way:

| shape | caller passes / gets | a Python method receives / returns |
| --- | --- | --- |
| scalars | `bool`/`int`/`float`, range-checked (`OverflowError`) | the same |
| text in | `str` | `str` (`BadValue` if not UTF-8) |
| bytes / out-buffer | bytes-like / a writable buffer | `bytes` / a `bytearray`, copied back when it returns |
| borrowed `Ref`, `Map`, `List` | a `Value`, `Ref` or plain data | a read-only `Ref`/`Map`/`List`, valid for the call |
| `Taken[..]` tree | a `Value` (moved: left ABSENT), a `Ref` (cloned) or plain data | a `Map`/`List` over a whole tree it owns, or a `Value`, moved into this binding's allocator on arrival (copied only where the caller built it elsewhere), so it may be kept past the caller's library; taken, and freed, even when another argument refuses the call |
| `Lent[..]` tree | a `Value` or `Ref`, changed where it stands; what a callee built elsewhere, or wrote over it, is moved, once the call returns, into the allocator the tree recorded when it was lent, and a refused move is the call's error (the slot's own refusal first), and so is a key the callee wrote into a lent map that is not UTF-8, removed and freed (bad value) | a writable `Map`/`List`/`Ref`, valid for the call; what it adds is built in the allocator the tree records |
| tree answer | a `Value` the caller closes | a `Value` or a view of a whole one (moved), another `Ref`, or plain data, built in the allocator the carrier names |
| text answer | `str` | `str` |
| `Taken[K]` | a Python object implementing `K`, or a `kinds.Object` | a `kinds.Object` the method owns; a method that raises gives up every object and tree it was handed, so one kept past the raise answers GONE |
| `Lent[K]` | a Python object, or a `kinds.Object` | a `kinds.Remote`, valid for the call |
| `K` answer | a `kinds.Object`; `destroy()` (or `close()`, when `K` has no `close` slot, or leaving a `with` block) calls `destroy` once | a Python object implementing `K`, or a `kinds.Object` |

**A view lent for one call** (a borrowed or lent tree, a lent object)
raises `ValueError` if used after the call returned.

**A Python object as an object of a kind**: any object with a method per
slot, inheriting the kind class or not. The table is built once per kind
and class and kept for the process; a slot for a method the class does
not define itself (the kind class's own placeholder does not count) is
null, so a Rust caller runs the kind's default; a missing `required`
method is `TypeError`. Its `ctx` is held until the holder calls `destroy`
(handed over) or the call returns (lent); `kinds.live_objects()` counts
what is held.

**A refusal**: a Python method raises a `guatiao.GuatiaoError`
(`BadValue("nobody to greet")` carries `BadValue`'s status), and the
caller reads that status and message. `NotImplementedError` crosses as
`GUATIAO_ERR_UNSUPPORTED`; anything else as `GUATIAO_ERR_INTERNAL` with
`"TypeName: message"`. A slot that cannot fail has no `err`: the
exception is logged on `logging.getLogger("guatiao.kinds")` and the
status crosses alone; a Rust caller panics on it, as its proxy does for
any provider failing a method that cannot fail.

**A `Remote` calling a table**: each method of the kind is a method of
the `Remote` (untyped: `reg.bind` answers a `Remote`). A slot past the
table's size or null raises `guatiao.Unsupported` (the Rust proxy would
run the kind's default body, which Python cannot); a refusal raises the
status's `GuatiaoError` with the provider's words; a slot that cannot
fail and fails raises its status too. Valid while the library is: until
unloaded, or, once retired, collected.

**Threads**: a C caller may call a table this binding built from any
thread; ctypes takes the GIL for the call, so calls into Python are
serialised by it.

**From a description**: `kinds.kinds_of(document, *, known=())` (the
document a kind crate commits as `<crate>.kinds.json`, its JSON text or
parsed, or what `Registry.kind_descriptions` answers) answers each `Kind`
by name, the same a kind class builds. An object kind a slot names is
found in the document, else among `known` (kind classes or `Kind`s), and
may be the kind itself or one that names it back; `TypeError` names the
kind and slot for what is not a description or a type it does not know.
A kind only Rust and C carry (a slot lending records, or one opening an
object of such a kind) is answered too, and building it raises
`TypeError` naming it and why ("the kind `run` is not bound from Python:
slot `pull` takes records (`Unit`), which only Rust and C carry");
`generate` writes a comment in its place.
`kinds.generate(document, *, source="", command="")` answers the module
of the kinds as typed `Protocol` classes (object kinds first, docs as
docstrings, `source`/`command` in its first lines); `python -m
guatiao.kinds DOCUMENT -o MODULE.py [--check]` writes it, or exits 1
when the module is not what it would write.

**By hand**: `Kind(name, struct=None, *, floor_hash, methods,
is_object=False)` with `Method(name, args=(), returns=None, *,
fallible=False, required=False)` and the shapes of `guatiao.kinds.shapes`
(`STR`, `MAP`, `taken(MAP)`, `lent(kind)`, `nullable(VALUE)`, ...) is the same description
without a class; the class builds one.

## Providers written in Python

**The module is the library.** Its id is the module's `__name__` (in full:
`pkg.greeters`), its version `__version__` (required, text), its providers
the `provide.Provider` subclasses it exports: those in `__all__`, in its
order (other names are ordinary exports), or without `__all__` those it
defines itself, in definition order. `__main__` is refused: import it by
name. Provider ids are `{library id}_{name}`.

```python
# greeters.py
from dataclasses import dataclass
from typing import Dict

from guatiao import BadValue, provide
from greeter_kind import Counter, Greeter

__version__ = "1.0.0"
__all__ = ["Hello", "Shouter"]

class Hello(provide.Provider, Greeter, Counter, display_name="Hello, in Python"):
    def greet(self, name: str) -> Dict[str, str]:
        if not name:
            raise BadValue("nobody to greet")
        return {"greeting": f"hello, {name}"}
    def count(self) -> int: ...

@dataclass(frozen=True)
class ShouterConfig:
    prefix: str

class Shouter(provide.Provider, Greeter):
    def __init__(self, config: ShouterConfig) -> None:
        self.prefix = config.prefix
    def greet(self, name: str) -> Dict[str, str]:
        return {"greeting": f"{self.prefix} {name.upper()}"}

reg.register_library(greeters)    # files greeters_hello, greeters_shouter
```

**`class P(provide.Provider, K1, K2, ...)`** serves every kind class it
inherits (provider kinds, not object kinds), through the methods it
defines; a method a kind requires and the class lacks is a `TypeError`
when the class is created, naming both. Class keywords: `named` (default
the class name in snake_case), `id`, `display_name`, `version` (empty:
the library's), `meta`, `default`, `config_schema`.

**Configuration**: an `__init__` taking nothing makes the provider its
one instance, built with the library. An `__init__` taking one `config`
builds an instance per configuration the host checked first; its schema
is read from the annotation, a dataclass or a `TypedDict` whose fields are
`str`, `int`, `float`, `bool`, `Literal[...]`, `Optional[T]`, `list[T]`,
`dict[str, T]`, nested dataclasses, with defaults (not required),
`NotRequired` and `Annotated[T, {"minimum": 0}]` keywords. The instance
receives the dataclass (or the dict, for a `TypedDict`). `config_schema=`
says a schema the types cannot, and the instance then receives plain
data. `default=True` also offers `cls()` when the configuration is
optional.

**`available()`**, a classmethod to override: `None` when the provider
can run here, else why not; asked every time a host asks, the reason
kept for the process.

**Meta**: the library's `meta` map merges, later winning, the installed
distribution's metadata (`summary`, `license`, `authors`, `urls`, and each
licence file as a `notices` entry, the convention every host shows), the
module's `__doc__` first paragraph (`description`), `__author__`,
`__license__` and `__copyright__`, and a module-level `_meta_` mapping of
plain data (anything else is a `TypeError`). A module not installed
contributes only the last two.

`provide.library_of(module) -> Library` builds a module's library, once
per module object. `provide.library(id, version, *, providers,
meta=None)` is the same without a module: for a test, a library made at
run time, or meta of its own. `Library`: `.entry` (a
`guatiao_library_entry`), `.info_address`, `.id`, `.version`, `.kinds`,
`.providers`, `.live_instances()` (built by `create` and not destroyed),
`.close()` (lets go of the providers' one instances; the entry answers
null from then on). Its `unload` slot answers `GUATIAO_ERR_BUSY` while an
instance is alive; objects its methods hand out are not counted.

`Registry.register_library(module_or_library)` files it under `<id>`,
keeps it alive with the registry, and is linked, not mapped: `unload`
answers `WrongKind`, `retire` takes it out.

`guatiao.kinds.table(table_ptr, size, struct_type, floor_hash=...)`
casts a `provider_table()` answer to a hand-written struct after
checking `size >= sizeof(struct_type)` and the `floor_hash`
(`kinds.FloorMismatch` otherwise), for calling slots with raw ctypes.

## host: a library asks its host for providers

```python
from guatiao import host
from greeter_kind import Greeter

for view in host.providers(Greeter):    # list of views: every provider claiming the kind, in the host's order
    if view.available():                # unavailable ones are listed too; ask each, choose
        with host.bind(view, Greeter).greet("ana") as answer: ...
        break
view = host.get("acme_hello")           # by key; guatiao.NotFound when none
view.key; view.kinds; view.display_name; view.version
view.serves(Greeter)                    # has a table for the kind (a name or a kind class)
view.available(); view.why_not()        # asked of the provider each time; why_not() is None when it can run
```

`providers(kind)` takes a name or a kind class, none for every provider, and
answers `[]` when no provider serves it. `bind(view, KindClass)` is the
proxy `Registry.bind` answers (`kinds.Remote`), over the provider's table
and `ctx`; `guatiao.NotFound` when it serves no table of the kind and
`kinds.FloorMismatch` when the table is not the kind's. A view holds the
host's pin on its provider's library (`get_pinned`/`list_pinned`), and so
does a bound table, until the Python object is dropped; the host's `unload`
answers `Busy` meanwhile.

`host.HostServices(address)` is the same over a `guatiao_host_info *` in
hand (`Registry.host()`; its `get(key)`, `list(kind)` and `bind(view,
kind)`), for code that is not a library's: `NullArgument` when the host
offers no services, `Gone` once its registry is dropped. A host may scope
what its libraries see (`Registry::host_scoped`, `scope_source` in Rust and
the C ABI; this binding's `Registry` does not expose them): a provider
outside the scope is absent, `NotFound` from `get` and left out of
`providers`. For libraries running in the in-process interpreter the scope
is advisory: they share one interpreter, so a library can reach another's
host and the process itself. The module keeps its list of hosts out of
module attributes, which is not a security boundary. Isolate an untrusted
library by running it out of process (`guatiao-source-remote`).

The module-level functions answer for **the host that loaded the library
whose code is running**: `guatiao-source-py` tells the module which modules
a host opened (each open gets modules of its own), and a library registered
with `Registry.register_library` is attached when the registry reads its
entry point (a module registered with two registries answers for the one
that registered it last). The calling frame's module picks the host; from
code no host loaded as a library they raise `RuntimeError`. **A lookup
while the module is imported sees only the libraries registered before it**
(the host's `describe` rule): look a peer up from a slot, on every call.

## time: dates, times, instants, spans, exact lengths

The forms are text in a value (an exact length is `[seconds,
nanoseconds]`), fixed at <https://boriken-dev.github.io/guatiao/encodings/>.
Every text is read and written by the library's own functions.

```python
from guatiao import time as gt     # the module, not the standard library's

gt.parse_date("2026-10-21")                 # datetime.date
gt.format_date(date)                        # "2026-10-21"; a datetime is TypeError
gt.parse_time("13:45:00.5")                 # datetime.time, no tzinfo
gt.format_time(time)                        # a tzinfo is ValueError
gt.parse_datetime("2026-10-21T13:45:00.5")  # naive datetime.datetime
gt.format_datetime(naive)                   # an aware one is ValueError
gt.parse_timestamp("2026-10-21T19:15:00+05:30")   # aware, UTC: 13:45:00+00:00
gt.format_timestamp(aware)                  # "...Z"; a naive one is ValueError
gt.normalize(form, text)                    # canonical text, every nanosecond kept;
                                            # form: date|time|datetime|timestamp|span
gt.to_timedelta(v)                          # [s, ns], seconds (int/Decimal/float),
                                            # {"secs", "nanos"}; a Value, Ref or plain data
gt.from_timedelta(delta)                    # [seconds, nanoseconds]; negative is ValueError

span = gt.Span(days=1, hours=2)             # keyword units, one sign: Span(days=-1, hours=-2)
gt.Span.parse("1h 30m"); gt.Span.parse("P1DT2H")
str(span)                                   # "P1DT2H", canonical ISO 8601
span.years .. span.nanoseconds              # ints carrying the sign
span.is_zero(); span.is_negative(); -span   # immutable, hashable, == unit by unit
span.add_to(date_or_naive_datetime)         # same type back
```

- **Text the grammar refuses raises `guatiao.Unparsed`** (a `BadValue`
  and a `ValueError`) with `.form`, `.at` (the byte offset in the UTF-8
  text) and `.expected`; it never quotes the text.
- **Below a microsecond is dropped**, toward the past, reading into a
  `datetime`, `time` or `timedelta`; writing one is exact. `normalize` and
  `Span` keep nanoseconds.
- **Year 0000** is valid text but no `datetime` holds it: `parse_date`,
  `parse_datetime` and `parse_timestamp` raise `ValueError` for it.
- **`to_timedelta`** raises `BadValue` for anything not an exact length
  and `OverflowError` past 999999999 days.
- **`Span(...)`** raises `BadValue` for fields of both signs, a field past
  a signed 64-bit integer or `nanoseconds` of a second or more, and
  `TypeError` for a non-`int`. `Span(days=1) != Span(hours=24)`.
- **`add_to`**: years and months first (a day past the month's end
  becomes its last day), then weeks and days, then hours to nanoseconds
  on a `datetime`, carried across midnight. `BadValue` for time units on
  a `date` or a result outside the years 1 to 9999; `ValueError` for an
  aware `datetime`.

## A value's display text

`str(ref)` (any `Ref`) is the node as one line of text for a report or a log.
**Its form is not a contract and may change**; today it is JSON form: no
spaces, a number as its text, bytes as a `"data:;base64,..."` string, a map in
its order. Never parse it. A node in the wiping allocator prints `[sensitive]`,
an absent one `absent`, a node 128 levels down `...`; none raises. A closed
value gives its `repr`. The text is in `docs/encodings.md` and pinned by
`tests/vectors/display.json`; `repr` is unchanged.

## wire: values as bytes, and channels

`value.to_wire() -> bytes` (any `Ref`) and `Value.from_wire(data, *,
alloc=None) -> Value` are the wire encoding: a tag byte per node, LEB128
lengths, a number as its own text, bytes as bytes, a map in its order,
the same bytes in every language. `from_wire` raises `BadValue` for bytes
that are not exactly one value.

A channel announces a schema before its values, and a receiver checks
every value against it. A frame is `kind:u8 channel:LEB128 payload`; the
transport says where one ends.

```python
from guatiao import wire

frames = [wire.announce(1, schema), wire.send(1, {"greeting": "hi"}), wire.close(1)]
with wire.Receiver() as receiver:
    for frame in frames:
        event = receiver.accept(frame)   # Event(kind, channel, value)
        if event.value is not None:
            with event.value as value:   # the schema's copy, or the checked value
                ...
```

- `announce(channel, schema) -> bytes`, `send(channel, value) -> bytes`
  (a `Value`, a `Ref` or what `Value(...)` takes), `close(channel) ->
  bytes`. `channel` is 0 to 2**64-1.
- `Receiver()`; `accept(frame) -> Event`; `close()`, a context manager.
  Calls on one receiver are serialised by a lock. `Event` is a
  `NamedTuple`: `kind` a `Frame` (`SCHEMA`, `VALUE`, `CLOSE`, the
  `GUATIAO_FRAME_*` bytes), `channel` an `int`, `value` a `Value` the
  caller closes, or `None` for a close.
- A refusal raises a `wire.Refused` (`.channel`, `.kind`, `.message`)
  that is also the status's class: `Malformed` (`BadValue`, `.at` the
  byte of the frame), `NoSchema` (`NotFound`), `NotASchema`
  (`WrongKind`), `Invalid` (`BadValue`; `.key` the field, `.expected` or
  `.known`, and `.keyword` and `.limit`: the JSON Schema keyword that
  refused and its value in the schema, `None` where it has none). It changes nothing the receiver keeps and quotes nothing it
  was given.

## Secrets

A secret crosses as the value it holds; its schema marks it with
`writeOnly: true` and `x-sensitive: true`.

```python
from guatiao import destinations_changed, redact, unredact

shown = redact(schema, value, placeholder="[redacted]")   # a new Value; close it
```

`schema` and `value` are `Value`s, `Ref`s or plain data. Every field a
schema marks (`x-sensitive` or `writeOnly`) is replaced at any depth, and
whatever the schema does not describe, an undeclared key say, is hidden
too. Local `$ref`s are followed. `WrongKind` for a schema that is not a
map.

**Putting secrets back.** `unredact(schema, submitted, stored,
placeholder="[redacted]")` is the other half: `submitted` is what a form
returned from a `redact`ed `stored`, and the copy has every secret position
holding `placeholder` replaced by the value at the same position in `stored`;
a secret the person retyped is kept, and a value not at a secret position is
kept as submitted. Redacting then unredacting an unchanged form returns
`stored`. Positions pair by key and the arm a variant selects, and a list's
elements by the field marked `x-identity`. With no such field they pair by
content: an element as redaction shows it, so no secret counts, an undeclared
key not counting, and a declared key left out, null or empty, or holding its
default being one and the same. A content one element of each list has pairs
them wherever they stand; one several have pairs each with its own place, only
when those places are the same in both lists, not counting an added one that
holds no placeholder; then one element left over on each side, at one place,
pairs. Anything else pairs with nothing and is refused: two entries edited in
one call, or one moved and edited. `WrongKind` for a schema that is not a map.
A new `Value`; close it.

**A schema with no `x-destination` protects nothing**: whoever may submit
the form changes the host beside a password and receives it. Mark what
decides who receives a secret, in the keywords of the field
(`Annotated[str, {"x-destination": True}]` in a configuration class):

| keyword | on |
| --- | --- |
| `"x-destination": True` | a host, port, address or certificate authority: any change counts |
| `"x-destination": "origin"` | a `format: "uri"` field: only a change of scheme, user, host or port counts |
| `"x-identity": True` | the field of a list's element that names it |
| `"x-secret-name": True` | the name of a secret kept elsewhere |

`unredact` raises `SecretsRefused` (a `BadValue`) for a placeholder bound by
a destination that changed, appeared or was taken out, and for one nothing is
stored for. Its `refused` lists **every** secret to type again, in the
document's order, as `Bound(key, by)`: `("relays[0].key", "relays[0].url")`,
`by` `None` where nothing is stored. No value is in it or in its message.

`destinations_changed(schema, submitted, stored, placeholder="[redacted]")`
answers the same `list[Bound]` and refuses nothing: every secret a changed
destination binds, typed new or left alone, each `x-secret-name` bound or
changed, and each placeholder nothing is stored for. Ask it when some people
may keep a secret on a change, or when secrets are kept apart from the
settings. When a form can change the provider its settings belong to, refuse
every placeholder yourself. The rule: `docs/encodings.md`.

**Where the secrets stand.** `secret_places(schema, value)` answers the places
`redact` replaces, in the document's order, as `list[SecretPlace]`:
`SecretPlace(key, declared)`, a `NamedTuple`. `key` is the path
(`relays[0].key`, empty for the whole value); `declared` is `True` where the
schema marks a secret there and `False` where nothing describes the value (an
undeclared key, a value no arm takes, a container where a scalar is named),
which the host may decide by a rule of its own. A null is a place, and a
secret holding a map or a list is one. No value is in it. For a host that keeps
secrets apart from its settings, taking each out when they are saved.
`WrongKind` for a schema that is not a map. Local `$ref`s are followed.

**Where a value differs.** `differences(schema, value, baseline=None,
placeholder="***")` lists where `value` departs from `baseline`, or from the
schema's defaults when there is none. A new `Value` to close: a list of maps
`{"path": [segments], "key": "tls.ca", "value": .., "default": ..}`, `value`
and `default` left out where that side has nothing. Declared fields, an open
map's keys and a variant's fields (the same arm on both sides) are places of
their own; a list, a tuple (a duration), an enumeration and a variant that
changed arm are one place each, compared whole. A field a side leaves out
reads as its schema default; a secret that differs is listed as the
placeholder on each side. `WrongKind` for a schema that is not a map.

**Where a secret lives.** `wiping_alloc()` is the library's wiping
allocator: every block freed through it is overwritten with zeros first,
the one a growing string or list leaves included. A wiping allocator is
recognised by the `ALLOC_WIPES` bit (`GUATIAO_ALLOC_WIPES`, 1) of its
`flags` field, which every copy of the library reads: `guatiao._abi.Alloc`
has the field, and an allocator of your own that overwrites every block in
its `free` sets the bit so the trees built in it are sensitive everywhere.

```python
secret = Value({"token": "t0ken"}, alloc=wiping_alloc())
secret.is_sensitive                      # True: some part lives there
repr(secret)                             # '<guatiao.Value [sensitive]>'
with secret.as_map()["token"].reveal() as view:   # read-only memoryview, no copy
    ...
secret.close()                           # overwritten, then freed
other.wipe()                             # any Value: overwritten, freed, left null
```

- `Ref.reveal()`: a context manager answering a read-only `memoryview`
  over a string's, number's or bytes' own memory, released when the block
  ends; `TypeError` for any other node. The view and every slice of it
  hold the value alive, and while any lives `close()`, `wipe()`, handing
  the value to a slot, lending it and every change to it raise
  `BufferError`. Each of those claims the value under its lock for as long
  as it runs (a lend for the whole call), and while one holds it a
  `reveal()`, a read, a close, a wipe and any other claim raise
  `BufferError`, from any thread: a provider holding a value its caller
  lent can neither reveal, read nor change it. Of two threads closing one
  value, one frees it and the other's `close()` raises `BufferError`; a
  closed value's `close()` does nothing. Of a node a call lends or
  borrows (a provider's argument), the view is over a copy in the wiping
  allocator, wiped when its last view and slice go. A slice in a
  reference cycle holds the value until the cycle is collected; one alive
  at interpreter exit leaves its tree unfreed and unwiped.
- `Ref.is_sensitive`; `repr` of a `Value` or `Ref` holding anything in
  the wiping allocator is `[sensitive]`. `Value.wipe()` overwrites every
  byte a tree holds, in any allocator, and frees it.
- **A slot marked `@sensitive`** (`kinds.sensitive`; `"sensitive": true`
  in a description; not part of the floor hash): a caller's carrier names
  the wiping allocator and the answer is a `Value` kept there, a text
  answer included (annotated `kinds.SensitiveText`, a `str` or a `Value`
  on the provider's side), never a `str`. A Python provider's answer is
  built there. The caller builds converted arguments there and passes
  existing values as they are. Python providers build sensitive refusal
  messages there and log `[sensitive]` for a failure on an infallible
  slot. The caller wipes unread answers and refusal messages and raises
  the original status with the message `[sensitive]`.
- **What cannot be wiped**: a `str` or `bytes` (`to_python()`,
  `bytes(view)`, `str(...)` make one), which Python keeps until it
  collects it, and a provider's own `str`.

## ffi: for a package over another guatiao library

`guatiao.ffi` is what `guatiao-serde` and `guatiao-intake` build on, and
what any package binding a C library that takes and answers guatiao
values may use. Supported API, versioned with this package.

```python
import ctypes
from guatiao import Value, ffi

lib = ffi.Library(
    ffi.find_library("mylib", variable="MYLIB_LIBRARY", symbol="mylib_parse"),
    {"mylib_parse": ([ffi.Str, ctypes.POINTER(ffi.Alloc), ctypes.POINTER(ffi.Node)],
                     ctypes.c_uint32, None),
     "guatiao_alloc_default": ([ctypes.POINTER(ffi.Alloc)], ctypes.c_uint32, None)},
)
view, keep = ffi.text("a=1")
out = ffi.Node()
ffi.check(lib.mylib_parse(view, ctypes.byref(lib.alloc), ctypes.byref(out)))
value = ffi.adopt(out, lib.alloc)          # a guatiao.Value; it frees the tree
```

- `find_library(basename, *, variable="GUATIAO_LIBRARY", symbol=None,
  chosen=None) -> Path`: `chosen` (a file, or a directory holding the
  platform filename of `basename`), then the variable `variable` (the
  same), then `GUATIAO_LIBRARY` (a directory; or a file, taken when it
  exports `symbol` or `symbol` is `None`, else its sibling), then
  `ctypes.util.find_library(basename)`. `LibraryNotFound` names every
  place tried (`.looked`).
- `Library(path, exports)`: loads `path` and declares each export,
  `name -> (argtypes, restype, feature)`; a name the library lacks becomes
  a function raising `MissingSymbol(path, name, feature)`. `.path`,
  `.symbols_missing()`, `.alloc` (its `guatiao_alloc_default`, declared in
  `exports`, filled once). `dll_filename(basename)` is the platform's file
  name.
- The C structs: `Node` (`guatiao_value`, a node, not an owning handle),
  `Alloc`, `Str`, `Bytes`; the enums `Status`, `Tag`.
- `text(str | bytes) -> (Str, keep)`: a `guatiao_str` and the buffer to
  keep referenced until the call returns. `text_of(node) -> str`: a string
  node's text, `""` for any other kind.
- `adopt(node, alloc) -> Value`: a `Value` owning the root a call wrote in
  `alloc`. `free(node)`: frees a node no `Value` adopted (through the
  `guatiao` library). `node_of(ref) -> Node`: the node a `Value` or `Ref`
  names now, to pass by `ctypes.byref` while nothing changes its tree;
  it takes no claim, so a close or change on another thread is not
  refused meanwhile.
  `borrow(keep, find) -> Ref | None`: a read-only view of the node `find()`
  answers, asked again on every access, keeping `keep` alive.
- `check(status, message="")`: raises the status's `GuatiaoError`.
- `to_python(data, numbers="auto") -> Any`: the plain objects wire bytes
  hold, read in Python with no tree built; what
  `Value.from_wire(data).to_python(numbers)` answers. For bytes a library
  just wrote (a call answering a whole document as wire bytes): it checks
  only that each body is whole (`BadValue` otherwise), so bytes from
  anywhere else go through `Value.from_wire`. `from_python(obj) -> bytes`:
  the wire bytes of what `Value.from_python(obj)` would build, the same
  objects and errors, for a call taking wire bytes. One crossing per
  document, where reading a tree costs one per node.

**A tree crosses libraries as its root node**: built by one library, it is
read and freed by any other, since a value records its own allocator. The
library that built it stays loaded while the tree lives (nothing here
unloads one).

## Errors

Every failing `guatiao_status` raises `guatiao.GuatiaoError` (`.status`
the raw code, `.message` a provider's own words when there were any), as
one of its subclasses: `BadValue`, `AllocFailed`, `WrongKind`,
`NotFound`, `NullArgument`, `Gone`, `Unsupported`, `Busy`, `CheckRefused` (a
host's check refused a file a library asked it to read), `Internal`.
Each takes `(status, message)`, or a message alone and its own status
(`BadValue("why")`).
They pickle, `Unparsed` included. A refusal the library words itself
(a `WrongKind` from a library's own refusal, say) carries those words in `.message`.

## Threading

A `Registry` is used from one thread at a time, like the C handle
it wraps. A `Value` is read by any number of threads at once: every
read of a `Value`, `Ref`, `Map` or `List` (`to_python`, `clone`, `len`,
`[]`, `in`, `keys`, `get`, `to_wire`, `tag`, the `*_or` readers, and
`wire`, `time` and `redact` given one) shares it while it runs, and a
call borrowing it reads it for the whole call. A change, `close()`,
`wipe()`, a lend or a hand-over then raises `BufferError`, and a read
raises it while one of those runs; nothing waits, so nothing deadlocks.
So one call never has a value lent and borrowed, or lent twice
(`remote.f(v, v)` for a slot `f(&mut Map, &Map)` raises before the
call), and a call's views are held the same way. A claim holds the whole
value: lending `v["a"]` and borrowing `v["b"]` in one call is refused
too (`clone()` one first). A view `ffi.borrow(v, ...)` answers (what
`guatiao_intake.at` gives) counts as `v`, for reads and for calls. `ffi.node_of` takes no
claim: a package reading through it reads unclaimed. Where two threads
must both succeed, share a value under a lock of your own.
