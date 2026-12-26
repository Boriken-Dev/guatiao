# Kinds in every language

A kind is a function table every language agrees on: Rust declares it as
a trait, the C header lays it out, and its
[description](encodings.md#a-kind-described) says the same as data, beside
the header. Each binding writes a kind and a provider of it the way its
language writes an interface and a class. This page compares them; each
binding's own page has the detail.

| language | a kind is | a provider is | the slots' shapes come from | checked before it runs | an optional slot is |
| --- | --- | --- | --- | --- | --- |
| Rust | `#[guatiao::kind] pub trait Greeter` | a struct with `#[derive(Provider)]` and `#[provider(Greeter)]`, implementing the trait | the trait itself, which writes the header and the description (`kind_document(&[<dyn Greeter as Kind>::describe])` is the document, with every object kind it reaches; a kind crate exports its starting kinds as `pub const KINDS: &[Describe]`, so a consumer writes `kind_document(greeter_kind::KINDS)`; `undescribed_kinds(document, served)` lists the served kinds a document leaves out) | everything: it is the trait | a method with a default body, which the proxy runs when a provider leaves the slot null |
| C | the header's `greeter_vtable` | a `static const greeter_vtable` offered from a `guatiao_provider_info` | the header | the slots' function-pointer types | a null slot |
| C++ | `GUATIAO_KIND(greeter, greeter_vtable, (required, greet, guatiao::map(std::string_view)), ...)` | a class whose methods are the slots, by name, offered by `library::single<P, Kinds...>` or `configured` | the macro's slot list, written from the header | the compiler: a missing required slot, a method that does not fit its slot, and a signature that does not stand for its C field | an `(optional, ...)` slot, which the class may leave out |
| TypeScript | an interface and a value of one name, written by `guatiao-kind` from the description; a kind of its own is written as interfaces (`u32`, `Lent<MapRef>`, `extends ObjectKind`) that `guatiao-kind` reads into one | `class Hello extends Provider implements Greeter`, listed in `static kinds` | the description | `tsc --strict`: a missing or mistyped required method, a mistyped optional one | an optional method of the interface |
| JavaScript | the same module, `guatiao-kind`'s `.js`, or `kindsOf()` over the description; a kind of its own is a class extending `Kind`, which `describeKinds()` writes the description of | the same class, without the types | the description, or `static slots` | with `// @ts-check` and `@implements`, what TypeScript checks; at run time, a missing required method is a `TypeError` naming it | an optional method |
| Dart | an abstract interface class, written by `dart run guatiao:kind` from the description; a kind of its own is declared as abstract interface classes with `package:guatiao/describe.dart`'s marks, which `dart run guatiao:kind describe` writes the description of | `class Hello extends Provider implements Greeter, GreeterShout`, offered in a `Library` | the description | the analyzer: a missing or mistyped method, optional ones included; at run time, an `ArgumentError` naming a missing one | an interface of its own (`GreeterShout`) |
| Python | `class Greeter(KindProtocol, Protocol, kind=..., floor_hash=...)`, written by `python -m guatiao.kinds` from the description or loaded by `kinds_of()`; a kind of its own is such a class with no `floor_hash`, which `describe_kinds()` writes the description of | `class Hello(Provider, Greeter)` | the description, or the class's annotations | mypy and pyright on the methods; at class creation, a missing required one | a method not marked `@required` |
| Go | an interface marked `//guatiao:kind`, its glue written by `guatiao-kind`; a kind of its own is such interfaces with `//guatiao:` directives, which `guatiao-kind -document` writes the description of | any value in `guatiao.Single` or `guatiao.Configured` | the interfaces and the description (or the header) | `var _ Greeter = (*Hello)(nil)`; the generator, a signature that is not the description's | an interface of its own (`Shouter`) |
| Julia | `@kind Greeter floor_hash = N begin ... end`, or `Guatiao.kinds_of()` over the description | `struct Hello <: Greeter`, its methods, and `@provider` | the `@kind` block, written from the header, or the description | at run time, when the library is made | a slot not marked `@required` |
| R | `kind("greeter", floor_hash = N, greet = method(...))`, or `kinds_of()` over the description | a class containing the kind, `setMethod` per slot, and `provider()` | the `method()` list, written from the header, or the description | at run time | `required = FALSE` |
| MATLAB, Octave | `classdef Greeter < guatiao.Kind` with a `guatiao.Kind.describe(...)` constant, written by `guatiao.write_kinds` from the description | `classdef Hello < greeterkind.Greeter` with a `Provider` constant | the description, or a `guatiao.slot` list | at run time, when the library is made | `'Required'` not true |
| Fortran | an abstract type with a deferred procedure per required slot, in a module `guatiao-kind` writes from the description | a type extending it, offered with `lib%single` | the description | the compiler: a missing deferred procedure, a wrong interface | an overridable procedure, named where the provider is served |

**The description is the one source after the header.** TypeScript,
JavaScript, Dart, Python, Go, MATLAB and Fortran read it, so a kind that exists is never
declared in them by hand, and a slot added to the trait reaches them by
regenerating one file (a Fortran object's remote ends with `destroy()`, so `close` may be a slot's name); Julia and R declare it from the description at run
time. A kind that exists nowhere else is declared once, in TypeScript as
interfaces, in JavaScript as a class, in Python as a `KindProtocol`
class, in Dart as abstract interface classes or in Go as interfaces, and
written out as the same description, which the rest read as
they read a trait's. A library built with `#[derive(Provider)]` carries
the description of what it serves, so a host can bind its kinds with no
file at all. C++ checks each slot's signature against the header's when
it compiles, and its declarations against the description in its tests.

**A kind lending records is Rust's and C's.** A slot of an object kind
may take the caller's records, `&mut [Unit]` in Rust and
`guatiao_records_Unit` in C: structs whose fields the two sides follow, at
a layout both compile ([described](encodings.md#a-kind-described)).
No other language lays out such a struct, so every other one refuses the
kind by name, with the reason the description gives ("slot `pull` takes
records (`Unit`), which only Rust and C carry"), and with it every kind
opening an object of it ("`converter` opens a `run`: ..."), reading or
writing the description's other kinds as usual: Python's `kinds_of()` and
Node's `kindsOf()` raise when the kind is reached, and their generators,
Dart's and Fortran's write a comment in its place; Go's `guatiao-kind`
refuses it; Julia, R and MATLAB warn and leave it out; C++'s kind check
fails. Tables built at run time (the Python, JavaScript, Lua, Rhai and
WebAssembly sources) refuse it, and a remote server leaves it out of what
it serves. `examples/record_kind` is such a kind, served by a library in
Rust and one in C, and called by a host in each.

**An answer that may be nothing is a value.** A Rust slot answering
`Result<Option<T>, _>` is described as answering a `value`, and nothing is
a null value: from C, write a node of tag `GUATIAO_NULL` through `out`
before returning `GUATIAO_OK`. `out` left as it was found is no answer, and
the caller refuses it, naming what was needed.

**Where a provider's identity comes from**: Rust's crate name and
version; C++'s `library(id, version)`; TypeScript's and JavaScript's nearest `package.json`; Dart's
`pubspec.yaml`, written into the program by `dart run guatiao:kind
identity`; Python's module and its `__version__`; Go's module path and
build version; Julia's `Project.toml`; R's and MATLAB's `DESCRIPTION`;
Fortran's literals, checked against `fpm.toml` by a test.

**A Rhai provider is a map**, its function members the slots, served by
guatiao-source-rhai from the kinds' descriptions. The same map declares
how it is built and asked: `config` (the configuration's JSON Schema, as
a map), `create` (a function of a configuration answering an instance's
state, `this` in its slots), `instances_only` and `available` (a function
answering `()` or a reason); see [Rhai](rhai.md#built-from-a-configuration-asked-whether-it-runs).

**Nothing, given for a value.** A `value` argument passed borrowed
(`{"type": "value", "pass": "borrowed"}`: `&Value` in Rust, or any type
read from a value, such as `Option<i64>`) is a node the callee reads. A
caller giving its language's nothing for it (`None`, `null`, `nil`,
`nothing`, `NULL`) sends a null value, a node whose tag is null, which an
`Option<T>` reads as `None`. Only an argument described `"nullable": true`
(`Option<&Value>` in Rust) takes no value at all: there the language's
nothing is a null pointer, which reaches the callee as its own nothing,
and a null value is given explicitly, as the binding's null `Value`. A
null pointer for an argument that is not nullable is refused
(`GUATIAO_ERR_NULL`). Each binding's `AGENTS.md` says how it spells a
nullable argument.

## Growing a kind

A kind that is out (a library or a host somebody else built uses it) is
changed only by appending. Its author marks each slot added after the kind
was born with the **generation** it came in, numbered from 1 in the order
of the slots, none left out:

```rust
#[guatiao::kind]
pub trait Shelf: Send + Sync {
    fn count(&self) -> u64;
    fn pack(&self, basket: Object<dyn Basket>) -> Result<u64, ProviderError>;
    /// 0 is no answer: ask `has_slot(ShelfSlot::Capacity)` first.
    #[guatiao(since = 1)]
    fn capacity(&self) -> u64 {
        0
    }
}
```

The table keeps the slots the kind was born with where they were, and its
header's floor hash covers them alone, so it does not change. Each later
generation starts with a word holding a hash of its own, which stands for
every slot up to that generation's last (`shelf_generation_1`, holding
`SHELF_GENERATION_1`, in C). A host and a library built at different
generations work together over the slots both know: an older table is
taken and the slots past it are absent; a newer one is taken and what lies
past the reader's generations is never looked at. A word holding another
hash is refused, naming the kind and the generation: two authors appended
different slots. The layout and the words are stated in
[encodings](encodings.md#a-kind-that-grew); `examples/shelf_kind` is such a
kind, at generation 1 beside its own generation 0 (`born/`), served and
called from Rust and from C at both.

**A slot of a later generation is optional and has a default body.** The
derive refuses one without, saying why: a table built before the slot
existed has no place for it. Called on a table that does not offer it,
Rust's proxy runs that body, which may call the same provider's other
slots (`put_many` putting the items one at a time through `put`); every
other binding says the slot is not there.

**A default that says "I didn't look".** Where a slot's absence is an
answer the caller cannot tell from a real one (a limit of 0, a `None`
read as "anything goes", a check that passes), write the default so it
says it did not look: an error, a value no provider answers, or nothing
the caller acts on. Where a slot is out already and its default cannot be
changed, the caller **asks first**: every kind's trait has `has_slot`,
which takes the slot's name from `<Trait>Slot` (`ShelfSlot::Capacity`) and
answers, through a table, whether the other side fills that slot: no for
a generation it was built before and for any optional slot it leaves
null, of generation 0 too. An implementation in the same program answers
yes; a wrapper passing calls on to another answers what the inner one does
([wrapper kinds](#passing-calls-on-wrapper-kinds)). Across a library's edge only a null slot
says no, so a wrapper served from a library that lacks what its inner
provider lacks refuses the call with `GUATIAO_ERR_UNSUPPORTED` instead.
The same holds for a provider or an object written in Rust: its table fills
every slot its kind has, so one built after the kind grew, whose author wrote
no body for the new slot, offers it and answers with the default. `has_slot`
says yes there, which is one more reason for a default to say it did not look.
`generations()` on an `Offer`, an `Object`, a lent object and a
`Remote` says how many of the kind's generations the other side declares,
so a host can tell "built before this existed" from "chose not to offer
it". In C, a slot of generation `n` is offered when the table's
`struct_size` reaches it, the generation's word holds its hash, and the
slot is not null.

**In the other languages** a later slot is marked where the language marks
an optional one, a slot marked so and required is refused in words, and
every binding reads and serves a table under the same rules, filling each
generation's word:

- **Python**: `@since(n)` on the method, the kind class naming
  `generations=(hash, ...)` (what `python -m guatiao.kinds` writes);
  remotes and objects answer `has(name)` and `generations`.
- **Node**: `since: n` in a `kind()` slot, `slot().since(n)` in a class,
  and `@since n` in the doc comment of an optional interface method
  (`capacity?(): u64`); remotes and object handles answer `has(name)` and
  `generations`.
- **Dart**: `@optional @Since(n)` on the method; generated code carries
  `KindSlot(..., since: n)` and `Kind(..., generations: [...])`; a
  `KindRemote` answers `has(name)` and `generations`.
- **C++**: `(generation, shelf_generation_1, SHELF_GENERATION_1)` where
  the header puts the word, then `optional_since_n` on each slot it
  added; `remote`, `object` and `lent` answer `has_<slot>()` and
  `generations()`.
- **Go**: the slot's method in an optional interface of its own, with
  `//guatiao:since n` on it; `guatiao-kind` writes `Since` and the kind's
  `Generations`, and a remote answers `Has(name)` and `Generations()`.
- **Fortran**: `guatiao-kind` writes the kind from its document, a later
  slot optional as any other and each generation's word in the table
  type; remotes answer `has(name)` and `generations()`.
- **Rhai, Lua, JavaScript (QuickJS) and WebAssembly** scripts declare no
  `since`: a source serves the kind as the host's `*.kinds.json` describes
  it, filling every generation's word and leaving null each slot a script
  does not write. An object a script is handed may be older than that
  description, and a call of a slot it lacks is refused `unsupported` (a
  Rhai `Refusal` with that status, a Lua error whose `status` is
  `"unsupported"`, a JavaScript `Unsupported`); a handle in Lua (the
  source and the module), Rhai and JavaScript answers `has(name)` and
  `generations`. Python served through
  guatiao-source-py marks a later slot `@since(n)`, as above.
- **Julia**: `@since n` before the slot, the kind naming
  `generations = [hash, ...]` (what `Guatiao.kinds_of` declares from a
  description); remotes answer `Guatiao.has(r, :slot)` and
  `Guatiao.generations(r)`, and a Julia provider served through
  guatiao-source-julia fills every generation's word.
- **R and MATLAB** declare no kind that grew: R's `kinds_of` and MATLAB's
  `guatiao.write_kinds` stop on a description giving `since` or
  `generations`, naming the kind, before anything is made.
- **Across a link** an object crosses with how many generations its table
  declares, and the catalog says the same of a table, so a host reads the
  far table's generations; see [remote](remote.md#objects).

The generators write `since` and `generations` only for a kind that grew,
and neither for one that never did.

**C fills a table with designated initialisers** (`.count = count`), so a
word or slot a newer header adds is zero rather than shifting every slot
after it. A table written before the kind grew and built unedited against
the newer header holds 0 in the word and null in the generation's slots:
that generation is not offered, and every reader takes it. A word of 0
beside a filled slot is refused, naming the generation: the author filled
the slots and forgot the word. A C reader checks that a table reaches the
slots it calls, never that it is `sizeof` the header's struct, which a
table built at an older generation is not. A provider need not fill every
slot of a generation it declares.

**What stays a break**: changing, removing or moving a slot; adding one
without `since`; and adding one to a generation that is out already (the
author has said a generation is out by building something others load;
nothing checks that but the hash).

**Fields are not slots.** A hash covers each slot's name and the types it
takes and answers **as they are spelled**, never what is inside them. A type
that crosses as a value (`TileInfo` in `Result<TileInfo, ProviderError>`) is
hashed by its name: gaining a field leaves every hash as it is, and renaming
the type changes it. Generations say nothing about such a field, so the two
sides meet it as they would in any value: give it a default, so a reader
knowing it takes a value without it, and a reader that refuses keys it does
not know still refuses a newer caller's. The exception is a `repr(C)` record
lent as `&mut [R]`, which Rust and C read in place: its layout is part of the
hash, so a field added to it is a break.

## Passing calls on: wrapper kinds

An implementation that passes every call on to another of its kind (a guard
checking what it is asked, a cache, a counter) must answer for slots the kind
gains after it was written. `#[guatiao::kind(wrapper)]` makes its author
choose how. It changes Rust's side alone: the table, its hashes, the C
header and the description are the same without it.

With it, `has_slot` leaves the kind's trait for a supertrait of its own,
`ShelfOffers`, so an implementation of `Shelf` names one more trait, and
writing neither stops the build with words saying what to write:

- **One that answers every slot itself** writes `impl ShelfOffers for Mine {}`
  beside `impl Shelf for Mine`.
- **One that passes calls on** implements `ShelfWrapper` in place of `Shelf`:
  `inner` answers the implementation calls go to (`&*self.0` over an
  `Arc<dyn Shelf>`, a `Box<dyn Shelf>` or an `Instance<dyn Shelf>`, and over
  an `Object<dyn K>` of an object kind; `&self.0` over a generic
  `S: Shelf`), and it writes only the slots it
  changes. A kind with a slot taking `&mut self` adds `inner_mut`.
  `ShelfWrapper` makes the type a `Shelf` and a `ShelfOffers`.

**`KNOWS`, required, is the kind's newest generation the wrapper was written
against**, `u32::MAX` for one that means every slot to come. A slot of a later
generation is not passed on: its method runs the kind's default body over the
wrapper, through the wrapper's own slots, and `has_slot` says no. So a guard
written before `spawn_all` existed still sees every command `spawn_all`
starts, rather than letting the inner one start them unchecked. Write the
number in every wrapper that checks, changes or measures something a call
carries: one that sets a working directory would miss it in a slot it does
not know, with no error to show for it. `u32::MAX` is for one that passes
every call on as it came, such as one that keeps something alive beside it:

```rust
use guatiao::Status;
use guatiao::library::ProviderError;

#[guatiao::kind(wrapper)]
pub trait Spawner: Send + Sync {
    fn spawn(&self, command: &str) -> Result<String, ProviderError>;
    /// Every command, one at a time.
    #[guatiao(since = 1)]
    fn spawn_all(&self, commands: Vec<String>) -> Result<Vec<String>, ProviderError> {
        commands.iter().map(|c| self.spawn(c)).collect()
    }
}

/// Answers every slot itself.
struct Shell;

impl SpawnerOffers for Shell {}

impl Spawner for Shell {
    fn spawn(&self, command: &str) -> Result<String, ProviderError> {
        Ok(format!("ran {command}"))
    }
}

/// Refuses `rm`; written when the kind had `spawn` alone.
struct Guard<S: Spawner>(S);

impl<S: Spawner> SpawnerWrapper for Guard<S> {
    const KNOWS: u32 = 0;
    fn inner(&self) -> &dyn Spawner {
        &self.0
    }
    fn spawn(&self, command: &str) -> Result<String, ProviderError> {
        if command == "rm" {
            return Err(ProviderError::new(Status::GUATIAO_ERR_BAD_VALUE, "not rm"));
        }
        self.inner().spawn(command)
    }
}
```

`Guard(Shell).spawn_all(..)` runs the default body, so `rm` meets the guard,
and `has_slot(SpawnerSlot::SpawnAll)` is false. A wrapper that writes a slot's
method has it called, whatever `KNOWS` says.

**`OWN` names the slots a wrapper answers by itself** (`const OWN:
&'static [ShelfSlot] = &[ShelfSlot::Capacity];`), which `has_slot` offers even
where the inner one lacks them. Otherwise `has_slot` is yes for a slot of a
generation up to `KNOWS` that the inner one offers. It can still be written by
hand.

**A slot answering a tree costs a copy.** A call through a table runs
`<slot>_in`, and a wrapper's `<slot>_in` calls its own `<slot>`, never the
inner one's `<slot>_in`, so a wrapper changing `page` is not bypassed. The
answer is then copied into the caller's allocator; a wrapper that minds the
copy writes `page_in` too.

Through a table, `has_slot` asks whether the table fills the slot, and a
table built for a wrapper fills every one: its later slots run the default
body there too.

**What the compiler does not check**: a wrapper written as `impl Shelf`
beside `impl ShelfOffers for Guard {}` compiles, and passes on nothing it does
not write itself. The attribute makes the author choose; it does not check the
choice.
