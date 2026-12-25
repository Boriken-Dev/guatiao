# Fortran: host and provider

Fortran plays both parts. As a **host** it loads libraries written in any
language and calls their providers; as a **provider** it writes a library,
types extending a kind's abstract type, that a host in the same program
calls, or that it builds as a library file any host's scan finds. Both
use the package `guatiao` in `bindings/fortran/guatiao`: pure Fortran 2008 over
`iso_c_binding`, tested with gfortran, LLVM flang and Intel ifx, opening
the guatiao library at run time and shipping no native code of its own.

With fpm, as a git dependency (fpm reads the repository's root manifest,
which builds `bindings/fortran/guatiao/src`):

```toml
[dependencies]
guatiao = { git = "https://github.com/Boriken-Dev/guatiao", tag = "..." }
```

With CMake, `FetchContent` with `SOURCE_SUBDIR bindings/fortran/guatiao` and
`target_link_libraries(app PRIVATE guatiao::fortran)`. A program links
nothing of guatiao: the binding opens it on its first native call, the one
`guatiao_use_library(path)` named, else `GUATIAO_LIBRARY` (a file or a
directory), else the platform's library search.

Every call of the binding takes an optional `stat` and `errmsg` last, the
standard library's way: without `stat`, a failure stops the program.

## Values

A `guatiao_value` is a handle on a tree and a place in it. Copies share
the tree, which is freed when the last copy goes or on `close()`; the
place is walked again on every access.

```fortran
use guatiao
type(guatiao_value) :: v, tags
v = guatiao_map()
call v%set('host', '10.0.0.1')
call v%set('port', 5900)
call v%set('tags', guatiao_list())
tags = v%key('tags')
call tags%push('a')
```

`set`, `push` and `get` are generic over Fortran's types; numbers keep
their exact text (`guatiao_number('1.10')`), and a real is written as the
shortest text that reads back the same. Fortran allows no `%` after a
function reference, so a place is assigned to a handle before it is used.

## A kind, as an abstract type

A kind is the table its C header declares. In Fortran it is an abstract
type extending `guatiao_impl`, with a deferred procedure for every slot
the table must have and an ordinary one, answering
`GUATIAO_ERR_UNSUPPORTED`, for each optional slot, in a module of
its own with a remote type calling another side's table and a `bind(c)`
procedure per slot serving one. That module is written, not declared:
`guatiao-kind` writes it from the kinds' description (the
`<crate>.kinds.json` a kind crate commits beside its header, or one
another language wrote):

```sh
cd bindings/fortran/guatiao          # or after fpm install, anywhere
fpm run guatiao-kind -- ../../../examples/greeter_kind/include/greeter_kind.kinds.json \
  -o ../../../examples/greeter_kind/fortran/src/greeter_kinds.F90
```

`--check` writes nothing and fails when the module is not what it would
write; `-m` names the module (by default the document's name without
`.kinds.json`, plus `s`). The description is read by the guatiao library
itself, found as any program finds it. `examples/greeter_kind/fortran` is
its output:

```fortran
type, abstract, extends(guatiao_impl) :: greeter
contains
  procedure(greeter_greet), deferred :: greet
  procedure :: shout => greeter_shout          ! optional
end type

abstract interface
  subroutine greeter_greet(self, name, answer, error)
    import :: greeter, guatiao_value, guatiao_error
    class(greeter), intent(inout) :: self
    character(*), intent(in) :: name
    type(guatiao_value), intent(inout) :: answer        ! an empty map, in the caller's allocator
    type(guatiao_error), allocatable, intent(out) :: error
  end subroutine
end interface
```

A slot method reports through `error`: unallocated is success, and
`guatiao_fail(error, status, message)` refuses with a status and words
that cross to the caller.

The remote's method per slot moves what it keeps home: a tree answer with
`guatiao_settle_home` once the call answered, and a tree it lent with
`guatiao_settle_lent` once the call returns, into the allocator the tree
recorded when `guatiao_lend_tree` lent it. Otherwise a slot that built
in its own allocator leaves blocks of its library in the caller's tree,
freed through code that is gone once the library unloads. A lent map
also loses any key the slot wrote that is not UTF-8. A refused move of
the lent tree, or a removed key (its `stat`, worded by
`guatiao_lent_refusal`), is the call's error when the slot itself
answered, after the remote frees what the slot answered. The binding's
`AGENTS.md` lists every helper a remote uses.

**A kind that grew** ([growing a kind](kinds.md#growing-a-kind)) is
written from its document as any other: a slot of a later generation is
optional (an ordinary procedure answering `GUATIAO_ERR_UNSUPPORTED`,
served when `<kind>_serving` names it), the table type holds each later
generation's word (`shelf_generation_1`) before its slots, and the module
gives its hash as `SHELF_GENERATION_1`. What the library refuses in a
description (a later slot marked required among it) is refused before
anything is written, and so are a slot named `generations` and one named
as a generation's word. A remote binds a table of any generation: one
built before a slot existed lacks it (`has('capacity')` is false, a call
answers `GUATIAO_ERR_UNSUPPORTED`), and nothing past this module's last
generation is read; a size ending inside a generation, a word holding
another hash and a word of 0 beside a filled slot are
`GUATIAO_STAT_FLOOR_MISMATCH`, naming the kind and the generation.
`generations()` on a remote, and on an object kind's type, says how many
of the kind's generations the table declares. A table served from Fortran
fills every generation's word. `examples/shelf_kind/fortran` is the shelf
kinds at generation 1, `examples/shelf_kind/born/fortran` at generation 0.

A `value` argument lent or handed over is the node itself where a map or
a list is its arm: a method lent one writes it where it stands (a map
gains a key, a list an element) and it goes back to the caller as the
method left it; one handed over is the method's to keep, moved out of
the caller's allocator into the binding's.

## As a host

```fortran
use guatiao
use greeter_kinds
type(guatiao_registry) :: reg
type(greeter_remote) :: g
type(guatiao_value) :: answer, providers
type(guatiao_error), allocatable :: error

reg = guatiao_open_registry('my-host', '1.0')
call reg%scan_dir('/path/to/plugins', rules=['kind=greeter'])
call reg%providers('greeter', providers)
call greeter_bind(reg, 'acme_hello', g)
call g%greet('ana', answer, error)
```

A remote has the kind's methods, so code written against
`class(greeter)` takes a local provider or a remote alike. The registry's
answers are values in its allocator; `create(key, config, instance)` checks
a configuration against the provider's schema and builds an instance;
`add_source_file`, `watch_dir` and `refresh` keep libraries that come and
go, the guatiao-source-py bridge serving Python modules among them.
A source file may declare the settings it accepts:
`reg%source_file_settings(path, schema)` answers that JSON Schema as a map
without mapping the file (the registry's `import_dirs` property is added),
`add_source_file` refuses a configuration that does not fit it with
`GUATIAO_ERR_BAD_VALUE`, in the schema's words, before running any of the
file's code.

A settings screen lists every provider of every loaded library at once, none
of them built, with `reg%catalog(list)` (a list of maps, best first: what
`providers` holds plus availability, `config`, `meta`, the library's `digest`
or a `digest_error`), and takes the form to show one with
`guatiao_intake_provider_form(config, meta, form)`, where `config` and `meta`
are the entry's `key('config')` and `key('meta')`; `form` is absent when the
entry has nothing to show.

## As a provider

```fortran
type, extends(greeter) :: hello
contains
  procedure :: greet => hello_greet           ! the compiler checks it is there
  procedure :: shout => hello_shout
end type

type, extends(guatiao_config) :: shout_config
  character(:), allocatable :: prefix
contains
  procedure :: describe => shout_describe     ! its schema, field by field
  procedure :: decode => shout_decode         ! the checked value into the type
end type

function my_greeters() result(lib)
  type(guatiao_library) :: lib
  type(hello), pointer :: h
  type(shout_config) :: proto
  allocate(h)
  lib = guatiao_new_library('my_greeters', '1.0.0')          ! as fpm.toml says
  call lib%single('hello', [greeter_serving(h, shout=.true.)])
  call lib%configured('shouter', proto, build_shouter, [greeter_serving()])
end function
```

A provider declares the optional slots it overrides where it is
registered: Fortran cannot ask whether a type overrides a procedure. A
provider of several kinds is one object per kind, sharing state through a
pointer, since a type extends one parent. A configured provider's
configuration is checked against the schema its type describes, decoded
into a copy of the prototype, and built into an instance's objects.

The library's id and version are the ones its `fpm.toml` states, written
once more in the source and checked by the package's test: fpm puts
`{version}` into a preprocessor macro only as a bare token, which
gfortran's preprocessor cannot turn into text.

`guatiao_register_library(reg, lib)` registers it in the host's own
program.

## As a library file

Built as a shared library, the providers are a file any host's scan
finds: Rust, C, Python, Go or Fortran. The entry and the declaration a
scan reads are written in Fortran:

```fortran
character(*), parameter :: DECLARES = 'kind=greeter' // c_null_char // c_null_char
character(kind=c_char), bind(c, name='guatiao_declares') :: guatiao_declares(len(DECLARES)) = &
  transfer(DECLARES, 'a', len(DECLARES))

function guatiao_library_entry(host) bind(c, name='guatiao_library_entry') result(info)
  type(c_ptr), value :: host
  type(c_ptr) :: info
  info = library%answer(host)     ! a module variable holding my_greeters()
end function
```

On Windows a `.def` file names the two for the linker (`EXPORTS`,
`guatiao_library_entry`, `guatiao_declares DATA`); elsewhere they are
exported as any global symbol is. CMake builds the file with the binding
and the kinds linked in (`examples/fortran_greeter/CMakeLists.txt`). The
library opens its own guatiao as any program using the binding does, and
it is never unmapped: its `unload` refuses, since a Fortran runtime linked
into it keeps state no host can see.

## Secrets

A secret built in the wiping allocator (`guatiao_wiping_alloc()`) is
overwritten with zeros when guatiao frees it, and copies stay in the
wiping allocator even if `clone` names another allocator:

```fortran
type(guatiao_allocator) :: wipe
type(guatiao_value) :: token

wipe = guatiao_wiping_alloc()
token = guatiao_map(alloc=wipe)
! ...
call token%close()  ! overwritten, then freed
```

- `v%is_sensitive()` reports whether `v` lives in the wiping allocator.
  `call v%wipe(stat, errmsg)` overwrites and frees a tree in any allocator,
  turning the handle null (`GUATIAO_STAT_CLOSED` on a closed handle,
  `GUATIAO_STAT_READ_ONLY` on a borrowed view).
- `call v%reveal(proc, stat, errmsg)` is the way to read a secret: it
  calls `proc(bytes)`, a module procedure with `character(len=*),
  intent(in) :: bytes`, over the node's own bytes (a string, a number or
  bytes), valid only during the call and never copied. While `proc` runs
  the tree refuses a change, a wipe and a hand-over, and so does a tree
  lent to a call, with `GUATIAO_ERR_BUSY`; `GUATIAO_STAT_CLOSED` on a
  closed value. Pass a module procedure: under flang on Windows ARM64 an
  internal procedure as an actual argument crashes.
- `v%get(s)` and `v%string_or('')` copy the text into a `character`
  variable the compiler owns. `s` is freed by the compiler without being
  overwritten when it is reassigned or goes out of scope, and the
  function result of `string_or` (a temporary) is freed that way too, so
  use them for text that is not secret. `v%raw()` is the node's address
  with no scope: it can be written, and it is not a way to read a secret.
- What stays out of reach of the wiping allocator: a text argument a
  served slot receives, which `guatiao_text_in` copies into a
  `character(:), allocatable` variable; the text and bytes a remote passes
  to a slot that is not sensitive; the
  compiler's temporaries for allocatable function results; and a sensitive
  answer shared with another handle (kept by the provider, say), which is
  copied rather than moved, leaving the provider's own tree to the
  provider.
- A kind slot marked `"sensitive": true` passes `guatiao_wiping_alloc()`
  in its carrier on generated remote calls and falls back to it when an
  uncarried C caller invokes a served slot. A sensitive `text` slot
  answers `type(guatiao_value), intent(inout) :: answer` kept in the
  wiping allocator rather than `character(:), allocatable`. An answer the
  provider replaced (`answer = guatiao_of(...)`) is moved into the wiping
  allocator, overwriting every block it leaves, when that handle is the
  tree's only one; one another handle also holds is copied.
- A sensitive slot's refusal is never read: a remote overwrites and frees
  the callee's message unread, and `error%message` is `[sensitive]` beside
  the status; an answer the slot wrote before refusing is overwritten and
  freed too. A remote passes the text and bytes arguments of a sensitive
  slot from copies in the wiping allocator, overwritten when the call
  returns (trees are `guatiao_value`s the caller already holds, passed as
  they are). A provider's refusal of a sensitive slot is written in the
  wiping allocator, and the Fortran copies of its words are overwritten;
  a sensitive slot that cannot fail and fails anyway reports
  `[sensitive]` on standard error.

## Threads

A slot a Fortran provider or object serves runs on the thread that calls
it, a thread Fortran did not start included: nothing is queued, so a
library's own threads call Fortran at once, and a provider guards what it
shares. A value, a registry and a remote holding an object are not safe
to use from two threads at once. gfortran 14 and older keep the length of
a function's deferred-length text result in static storage, so functions
such as `string_or` are not safe from two threads at once there; the
subroutine forms (`get`, `get_key`) are. Intel ifx keeps the
derived-type and pointer locals of a procedure that is not `recursive`
in static storage: the binding marks every procedure `recursive`, and a
provider's procedures that a slot reaches need the same (or ifx's
`-assume recursion`).

## What Fortran does not do that C does

- **Pass every struct by value.** LLVM flang 22 gets a struct of more
  than 16 bytes passed by value wrong in a `bind(c)` procedure and in a
  call through a procedure pointer on AArch64 and Windows. The one such
  argument a kind can have, a `guatiao_object` handed over, crosses there
  as the address of the caller's copy, which is what those ABIs pass; a
  kind module says so with the preprocessor. On x86-64, flang 22 calling
  through a procedure pointer puts a 16-byte struct (a `guatiao_str`) on
  the stack when it lands in the last two argument registers; such a call
  passes the struct's two words instead.
- **Pass a `logical` to C.** Intel ifx stores a `logical(c_bool)`
  .true. as -1, which no C or Rust reader accepts; a C `bool` crosses as
  `integer(c_int8_t)`, `GUATIAO_C_TRUE` or `GUATIAO_C_FALSE`.
- **Make a function pointer at run time.** A served slot is a `bind(c)`
  module procedure written in the kind's module; the descriptor slots that
  name no provider (a configured provider's `create`, the entry of a
  library registered in process) come from fixed pools: 64 and 16.
- **Ask a type what it overrides**, or extend two types: optional slots
  are declared at registration, and a provider of two kinds is two
  objects.
- **Hold an object by reference.** An object handed to another side is
  moved into what serves it, never copied; state that must be seen from
  outside lives behind a pointer component. An object ends with `destroy()`,
  on the remote holding it and as the hook a provider's type overrides,
  which leaves `close` to a slot of the kind's own.
- **Run a kind's default body** for a slot a provider leaves out, as a
  Rust caller does: a remote answers `GUATIAO_ERR_UNSUPPORTED`.
- **Be unloaded.** A Fortran library file stays mapped once loaded.
- **Version a pre-release in fpm.** fpm takes three numbers: a
  pre-release `0.0.0-alpha.N` is `0.0.0` in `fpm.toml`, and the tag names
  the build.

## The examples

- `examples/fortran_host/` scans for greeters in any language, registers
  the Fortran library, optionally adds the guatiao-source-py bridge, and calls
  every slot of the kind; its tests call the Rust, C, Python, Go and
  Fortran greeters both ways and the Fortran one from native threads.
- `examples/fortran_greeter/` is the library above, its test checking
  its identity against its `fpm.toml`, and its CMake project the same
  library as a file.
- `examples/greeter_kind/fortran/` holds the greeter kinds as abstract
  types, with their remotes and glue, written by `guatiao-kind` from
  their description.
- `examples/shelf_kind/fortran/` and `examples/shelf_kind/born/fortran/`
  hold the shelf kinds after they grew and as they were born; their tests
  call the Rust shelves at both generations from a Fortran host at both,
  hand them baskets written in Fortran, and have Rust read Fortran shelves
  of both through `shelf_caller`.

## Checking what is loaded

A host that must know what it runs sets a check on its registry. Every file
the registry opens afterwards is read once, hashed, shown to the check and
mapped from those same bytes, so a file replaced while the check runs
changes nothing:

```fortran
subroutine only_pinned(file, context, accept, status, words)
  type(guatiao_checked_file), intent(in) :: file
  class(*), pointer, intent(in) :: context
  logical, intent(out) :: accept
  integer, intent(inout) :: status
  character(:), allocatable, intent(inout) :: words
  accept = is_pinned(file%digest)
  if (.not. accept) words = file%path // ' is not pinned'   ! nothing of it runs
end subroutine

call reg%set_verify(only_pinned, context, placement=GUATIAO_PLACEMENT_COPY, dir='/var/lib/myapp/verified')
call reg%load_file('/opt/myapp/plugins/libgreeters.so', report)
```

`file` carries the `role`, the `path`, the exact `data`, `sha256` and `digest`.
A refusal's report holds `failed` and `digest`; `reg%clear_verify()` stops
checking.

The check may run on any thread, two at once: a script source (Rhai,
JavaScript, Lua) reads its library's files on its engine's own thread and the
check runs there, and a provider call may load on its caller's thread. The
check and its `context` must be safe to share, and `context` must stay valid
until the core releases the setting, which can come after a replacement,
`clear_verify()` or `close()` returned. A check that calls its own registry is
answered `GUATIAO_ERR_BUSY`. What a check does and does not cover is in
[what the check does not cover](index.md#what-the-check-does-not-cover).
