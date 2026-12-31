# C++: host and provider

C++ plays both parts. As a **host** it loads libraries written in any
language and calls their providers; as a **provider** it serves a kind
from an ordinary class, in a library a host in the same program registers
or a library file any host's scan finds. Three header-only packages, one
per crate: `bindings/cpp/guatiao` (`guatiao::guatiao`),
`bindings/cpp/guatiao-serde` (`guatiao::serde`) and
`bindings/cpp/guatiao-intake` (`guatiao::intake`). C++17 or later, tested
with MSVC, clang and g++, over the committed C headers: a C++ program
links the guatiao libraries like any C consumer.

## The CMake packages

```cmake
find_package(guatiao CONFIG REQUIRED)          # -Dguatiao_DIR=<repo>/bindings/cpp/guatiao
find_package(guatiao-serde CONFIG REQUIRED)    # -Dguatiao-serde_DIR=<repo>/bindings/cpp/guatiao-serde
target_link_libraries(app PRIVATE guatiao::guatiao guatiao::serde)
guatiao_copy_runtime(app)                      # Windows: the DLLs beside the program
```

`add_subdirectory` and `FetchContent` (with `SOURCE_SUBDIR
bindings/cpp/guatiao`) work too. Each package finds the library it links
in this order: its own variable (`GUATIAO_LIBRARY`,
`GUATIAO_SERDE_LIBRARY`, `GUATIAO_INTAKE_LIBRARY`) naming a file or a
directory; then `GUATIAO_LIBRARY` (a directory, or a file: an
application's own library carrying every surface, see
[One library for your application](app-library.md)); otherwise it builds
the library with cargo from the repository's sources when CMake
configures, so Rust is the only prerequisite. No prebuilt library is
distributed. `GUATIAO_SERDE_FEATURES` (default `toml;yaml`) says which
formats the serde library carries.

## Values

```cpp
#include <guatiao/guatiao.hpp>

guatiao::value v = guatiao::make(guatiao::item::map({{"host", "10.0.0.1"}, {"port", 5900},
                                                     {"tags", guatiao::item::list({"a"})}}));
v.set("port", 5901);
v["tags"].push("b");
std::int64_t port = v["port"].int_or(22);
for (guatiao::entry e : v.as_map()) { /* e.key, e.value */ }
```

`value` owns a tree and frees it in its destructor; it moves, and
`clone()` copies. `map` and `list` are owned values of one kind; `view`,
`map_view` and `list_view` borrow read-only; `node`, `map_ref` and
`list_ref` are writable places inside a tree, valid until their parent
container changes, as an iterator is. `item` describes a tree to build.
Numbers keep their exact text: `as<std::int64_t>()` answers only a value
that fits, never a truncation, and a double is written as the shortest
text that reads back the same.

Every call that can fail has two forms: `x(...)` throws `guatiao::error`
(a status, the other side's words, and for some calls a detail map), and
`try_x(...)` answers `guatiao::result<T>`. Built with exceptions off, only
the `try_` forms exist, so `-fno-exceptions` code uses the same headers.

The text forms ([Encodings](encodings.md)) are `date`, `time_of_day`,
`date_time`, `timestamp`, `span` and `length`, each read and written by
the library's own functions; `to_wire`/`from_wire` and a `receiver` carry
values and channels; `validate`, `redact`, `unredact`,
`destinations_changed`, `secret_places` and `merge` act on schemas.
`guatiao::serde::parse`/`emit` read and write JSON, TOML and YAML;
`guatiao::intake` checks forms, lays them out and stores values flat.

## A host

```cpp
guatiao::registry reg("my-host", "1.0");
reg.watch_dir("/opt/plugins", guatiao::rules({"kind=greeter"}));
reg.set_import_search(guatiao::import_search::path);  // Windows: the bridge's python3.dll is on PATH
reg.add_source_file(bridge, guatiao::make(guatiao::item::map({{"dirs", guatiao::item::list({"py"})}})));
guatiao::value settings = reg.source_file_settings(bridge);  // what the file accepts, unmapped
guatiao::value changed = reg.refresh();       // {"loaded", "retired", "skipped", "refused"}

auto g = greeter_kind::greeter::bind(reg, "derived_greeter_hello");
guatiao::map answer = g.greet("ana");

guatiao::instance inst = reg.create("derived_greeter_shouter", guatiao::make(guatiao::item::map({{"prefix", "hey"}})));
auto shouter = greeter_kind::greeter::bind(inst);
```

The registry loads files, scans directories by what a library declares,
keeps sources (watched directories, a bridge to another language) for
`refresh()`, ranks providers, builds instances from a configuration it
checks against the provider's schema, and retires and unloads libraries.

A settings screen lists every provider of every loaded library at once, none
of them built, with `reg.catalog()` (a list of maps, best first: what
`providers()` holds plus availability, `config`, `meta`, the library's
`digest` or a `digest_error`), and takes the form to show one with
`guatiao::intake::provider_form(entry["config"], entry["meta"])` of
`guatiao-intake`, ABSENT when the entry has nothing to show.

## A kind

A kind is the table its C header declares. In C++ it is declared once,
over that table, by the kind's author, beside the header
(`examples/greeter_kind/cpp/greeter_kind.hpp`):

```cpp
GUATIAO_OBJECT_KIND(listener, listener_vtable,
    (required, heard, void(std::string_view)));

GUATIAO_KIND(greeter, greeter_vtable,
    (required, greet, guatiao::map(std::string_view)),
    (optional, shout, std::string(std::string_view)),
    (optional, start, guatiao::object<conversation>(guatiao::object<listener>)),
    (optional, greet_into, void(std::string_view, guatiao::lent<listener>)),
    (optional, greet_from, guatiao::map(guatiao::map)),
    (optional, check, bool(guatiao::map_ref)));
```

Each line is a slot: whether a table must carry it (and whether its
answer is sensitive: `required_sensitive`, `optional_sensitive`), its C
field, and its C++ signature. **A signature that does not stand for its
C field does not compile.** A `std::string_view` is a `guatiao_str`; `view`,
`map_view` and `list_view` are trees borrowed read-only; `map_ref`,
`list_ref` and `node` are trees **lent** for the call and changed in
place; `map`, `list` and `value` are trees **handed over**, the callee's
from then on; `object<K>` is an object handed over and `lent<K>` one lent
for the call. Lent and handed over are the same C pointer: the
declaration says which, as the C header's slot comment does, and a test
checks it against the kind's description:

```cmake
find_package(guatiao CONFIG REQUIRED)
guatiao_check_kinds(greeter_kind_cpp_agrees
  HEADER ${CMAKE_CURRENT_SOURCE_DIR}/cpp/greeter_kind.hpp
  DESCRIPTION ${CMAKE_CURRENT_SOURCE_DIR}/include/greeter_kind.kinds.json)
```

It fails, naming each, on a slot declared `map` that the description
says is lent (`map_ref`), a required slot declared optional, a slot left
out, or any signature other than the one the description spells.
[Kinds in every language](kinds.md) sets this beside the other
languages' declarations.

`remote<K>` (a provider's table), `object<K>` and `lent<K>` call any
table of the kind, whatever language wrote it, with a method per slot:
`g.greet("ana")`, `g.try_greet("ana")`, `g.has_shout()`. A slot the table
does not carry answers UNSUPPORTED. What is handed over is moved in; an
answer arrives in the host's allocator. A provider's table may be called
from any thread; an object's slots, from one holder at a time.

**A kind that grew** ([growing a kind](kinds.md#growing-a-kind)) lists
each later generation's word where its C header declares it, and marks
each slot added later with its generation beside `optional`
(`examples/shelf_kind/cpp/shelf_kind.hpp`):

```cpp
GUATIAO_KIND(shelf, shelf_vtable,
    (required, count, std::uint64_t()),
    (required, pack, std::uint64_t(guatiao::object<basket>)),
    (generation, shelf_generation_1, SHELF_GENERATION_1),
    (optional_since_1, capacity, std::uint64_t()));
```

`optional_sensitive_since_<n>` marks a sensitive one, up to generation 8.
A later slot marked `required_since_<n>`, a `since` that is not the
generation of the slot's place in the table, and a word no slot follows
are compile errors saying why. A table of the kind is read at any
generation: an older one is taken and its missing slots answer no to
`has_<slot>()` and UNSUPPORTED to a call; a newer one is taken and
nothing past this declaration is read. A word holding another hash, a
word of 0 beside a filled slot and a size ending inside a generation are
WRONG_KIND, naming the kind and the generation. `generations()` on a
`remote`, `object` or `lent` says how many generations the table
declares. A table served from C++ fills every generation's word, and a
slot its class does not write stays null. `guatiao_check_kinds` reads
`since` and `generations` from the description and checks them too.

## A provider

A provider is a class whose methods are the slots of the kinds it
serves. No base class: the compiler checks each method against its slot,
and **a method that does not fit, or a required slot left out, does not
compile**.

```cpp
class hello {
 public:
  guatiao::map greet(std::string_view name) {
    if (name.empty()) throw guatiao::error(guatiao::status::bad_value, "nobody to greet");
    return guatiao::map{{"greeting", "hello, " + std::string(name)}};
  }
  std::string shout(std::string_view name);
  guatiao::object<conversation> start(guatiao::object<listener> listener);   // keeps the listener
  void greet_into(std::string_view name, guatiao::lent<listener> listener);   // lent for this call
  bool check(guatiao::map_ref config);                                         // the caller's map
  std::int64_t count();
};

class shouter {   // built from a configuration
 public:
  explicit shouter(guatiao::view config);
  static guatiao::item schema();
  guatiao::map greet(std::string_view name);
};

guatiao::library greeters() {
  guatiao::library lib("cpp_greeter", "1.0.0");
  lib.single<hello, greeter, counter>("hello").display_name("Hello, in C++");
  lib.configured<shouter, greeter>("shouter");
  return lib;
}

GUATIAO_LIBRARY(greeters, greeter, counter)
```

A method refuses by throwing: a `guatiao::error` crosses as its status
and words, `std::bad_alloc` as ALLOC, anything else as INTERNAL with its
`what()`; nothing unwinds into the caller. Without exceptions a method
answers a `guatiao::result`. A tree the method answers is moved into the
allocator the caller named; a lent map is written back whatever happens.

`GUATIAO_LIBRARY(f, kinds...)` makes the shared library a guatiao library:
it exports `guatiao_library_entry` and the `guatiao_declares` a scan reads
before mapping the file, and the library agrees to be unmapped once
nothing it served is alive. Build it with `guatiao_library_target(<target>)`
in CMake, which exports those two symbols and nothing else, so no table
or inline function is merged with the host's or another library's.
`examples/cpp_greeter` is the example; the Rust and Python example hosts
scan it and call it. A host carrying the library itself calls
`reg.register_library<greeters>("name")` instead. On Windows the library
imports `guatiao.dll`, found already loaded in the process, beside the
library itself, beside the host's executable or in the system directory,
and on `PATH` only when the host sets `import_search::path`
([where a library's imports are found](index.md#where-a-librarys-imports-are-found)).

## Secrets

A secret lives in `guatiao::wiping_alloc()`, which overwrites every
block with zeros before releasing it, growth and moves included:

```cpp
guatiao::value token = guatiao::make(
    guatiao::item::map({{"user", "alice"}, {"token", "t0ken"}}),
    guatiao::wiping_alloc());
std::ostringstream out;
out << token;                                // "[sensitive]"
token["token"].reveal([](const guatiao::revealed& secret) {   // read-only span, no copy
  use(secret.data(), secret.size());
});
```

- `is_sensitive()` says whether any part of a tree lives in the wiping
  allocator; `operator<<` prints `[sensitive]` for every node or map key
  there. `wipe()` on `value`, `map` or `list` overwrites every owned
  byte in any allocator and frees the tree.
- `reveal(f)` / `try_reveal(f)` calls `f` with a `revealed` span over a
  string's, number's or bytes' own bytes without copying, and answers what
  `f` answers (`WRONG_KIND` for containers, booleans, null and absent, and
  `f` is not called). The span can be neither copied, moved nor returned,
  and `f` may not answer a `string_view`, pointer or reference into it
  (a compile error). While `f` runs, on that thread, `wipe()` answers false
  and every write to a tree, `assign` and a call handing a tree to a slot
  answer `busy`; destroying the owner, or moving another value over it,
  inside `f` is undefined, as it is for any `std::string_view`.
  `try_reveal` is `noexcept` when `f` is, and allocates nothing.
- `string()` reads a secret too, but as an unscoped `std::string_view`:
  it dangles as soon as the tree is changed or freed. Use `reveal`.
- An `item` holding text or bytes (`item("t0ken")`, `item::map({{"token",
  s}})`) zeroes its buffers, whole capacity included, when it is destroyed,
  assigned over or moved from, so building a secret leaves no unwiped
  copy of the item's own.
- A slot declared `required_sensitive` or `optional_sensitive` (matching
  `"sensitive": true` in `guatiao_check_kinds`) names `wiping_alloc()`
  in its carrier and keeps tree answers there; a sensitive `std::string`
  slot returns a `guatiao::value` kept there instead of a `std::string`.
  A C++ provider serving a sensitive `std::string` slot may return a
  `guatiao::value` holding a string built in `wiping_alloc()` directly, or
  a `std::string` (which the wrapper copies into `wiping_alloc()` and
  overwrites).
- The words of a refusal of a sensitive slot are written in
  `wiping_alloc()` by a C++ provider. A caller never reads them: they are
  overwritten and freed unread whatever allocator built them, and the
  `error` (and the exception's `what()`) carries `[sensitive]`. Refused
  answers (text, tree, map, list) are wiped the same way, and text and bytes
  lent to a sensitive slot are copied into `wiping_alloc()` for the call.
- **What C++ cannot wipe**: a `std::string`, a `std::vector<uint8_t>`,
  copies made out of `revealed` (`std::string(secret.string_view())`,
  `secret.bytes().to_vector()`), the secret the caller passes to `item`
  (its own `std::string` or buffer), copies on the stack or in registers
  (a few bytes of an integer's text while it is built), the caller's copy
  of text or bytes lent to a sensitive slot (the original stays the caller's), and a provider's own `std::string` temporaries before the slot returns.
  Keep a secret in a `guatiao::value` and read it through `reveal`.

## What C++ cannot do that Rust can

- Run a kind's default body for a slot a provider leaves empty: such a
  call answers UNSUPPORTED.
- Tell a lent tree from one handed over by its C type: the kind's
  declaration says which, and `guatiao_check_kinds` holds it to the
  kind's description.
- Hold a lease: a `remote` is valid while the provider's library is open,
  as a raw table is in C.

## Tests

```bash
cargo build --workspace --all-features
cd bindings/cpp/guatiao
GUATIAO_LIBRARY=../../../target/debug cmake -B build && cmake --build build && ctest --test-dir build
```

Each suite builds twice, with exceptions on and off, with warnings as
errors; files that must not compile (a misdeclared method, a view of a
temporary) are tests too. `examples/cpp_host` calls the greeters written
in Rust, C, Python, Go and C++ through one description of the kind.

## Checking what is loaded

A host that must know what it runs sets a check on its registry. Every file
the registry opens afterwards is read once, hashed, shown to the check and
mapped from those same bytes, so a file replaced while the check runs
changes nothing:

```cpp
guatiao::verify_options options;
options.placement = guatiao::verify_placement::copy;
options.dir = "/var/lib/myapp/verified";
reg.set_verify(
    [&](const guatiao::checked_file& file) -> guatiao::result<void> {
      if (!pinned.count(file.digest()))
        return guatiao::error(guatiao::status::refused, std::string(file.path) + " is not pinned");  // nothing of it runs
      return {};
    },
    options);
guatiao::value report = reg.load_file("/opt/myapp/plugins/libgreeters.so");
// report["loaded"]["verified"]: digest, allowances, copy
```

`checked_file` carries the `role`, the `path`, the exact `data`/`size` and
`sha256`. A refusal's report is `{"failed", "digest"}`; `reg.clear_verify()`
stops checking.

The check may run on any thread, two at once: a script source (Rhai,
JavaScript, Lua) reads its library's files on its engine's own thread and
the check runs there, and a provider call may load on its caller's thread.
What the check captures must be safe to share and must outlive the call
until the core releases the setting, which can come after a replacement,
`clear_verify()` or the registry's destructor returned; the
`std::function` is destroyed then and not before. A check that calls its own
registry is answered `status::busy`. What a check does and does not cover
is in [what the check does not cover](index.md#what-the-check-does-not-cover).
