# R: host and provider

R plays both parts. As a **host** it loads libraries written in any
language and calls their providers; as a **provider** it writes a
library, S4 or Reference classes with methods of a kind's generics, that
a host in the same R session calls, whatever language the host is written
in. Both use the package `guatiao`: a source package whose small C glue,
compiled when it installs, opens the guatiao library at run time and calls
it, for R 4.2 and later, with no dependency outside base R.

```r
remotes::install_github("Boriken-Dev/guatiao", subdir = "bindings/r/guatiao")
```

Installing needs R's compiler setup (Rtools on Windows) and libffi
(`libffi-dev` on Debian and Ubuntu, `libffi-devel` on Fedora; macOS and
Rtools carry their own). The package loads the guatiao library on its
first native call: the one `use_library(path)` named, else
`GUATIAO_LIBRARY` (a file or a directory), else, when none was named,
the platform's library search. A named library that cannot be loaded is
reported with its path and why, and nothing else is tried. The library must be built for the R process's architecture; CRAN's
R for Windows is x64, so on Windows ARM64 it needs an x64 build.

## A kind, declared once

A kind is the table its C header declares. In R it is a virtual S4 class
and a generic per slot, declared with `kind()` from the header: the slots
in the header's order, what each takes and answers, and the floor hash
the header defines.

```r
Listener <- kind("listener", floor_hash = 1867921573, object = TRUE,
  heard = method(what = "string", required = TRUE))

Greeter <- kind("greeter", floor_hash = 2032737757,
  greet = method(name = "string", returns = "map", required = TRUE, fallible = TRUE),
  shout = method(name = "string", returns = "string"),
  start = method(listener = taken(Listener), returns = Conversation, fallible = TRUE),
  greet_into = method(name = "string", listener = lent(Listener), fallible = TRUE),
  greet_from = method(config = taken("map"), returns = "map", fallible = TRUE),
  check = method(config = lent("map"), returns = "bool", fallible = TRUE))
```

`kind()` defines, where it is called (a package's namespace as it
installs): the class `Greeter`, a generic per slot (`greet(self, name)`,
dispatching on `self`), and `GreeterRemote`, a class extending `Greeter`
whose method of each generic calls the slot. A map, list or value is
borrowed by default; `lent()` makes it the caller's tree for the call,
changed in place; `taken()` hands it over, as Rust's arguments by value
do. An object kind (`object = TRUE`) is passed `lent()` or `taken()`, and
its own end is `destroy()` on the remote, and a slot of any other name, `close` among them, is an ordinary one. The declarations of the example kinds
are `examples/greeter_kind/r/greeterkind`.

A kind that has a description (the `<crate>.kinds.json` a kind crate
commits beside its header) can be declared from it at run time:
`kinds_of(paste(readLines("greeter_kind.kinds.json"), collapse = "\n"))`
declares every kind as `kind()` would, in an environment of its own, and
answers them by name; the library reads the JSON, so no JSON package is
needed. A library built with `#[derive(Provider)]` carries the document
itself, `reg$kind_descriptions("derived_greeter_hello")`.

R declares no [kind that grew](kinds.md#growing-a-kind): `kinds_of`
stops on a description giving `since` or `generations`, naming the kind
("the kind shelf grew: ..."), before any kind of the document is made.

## As a host

```r
library(guatiao)
library(greeterkind)

reg <- registry("my-host", "1.0")
reg$watch_dir("/opt/plugins", rules = "kind=greeter")
reg$add_source_file("/opt/app/libguatiao_source_py.so", list(dirs = list("/opt/app/py")))
reg$refresh()

g <- reg$bind("py_greeter_hello", Greeter)
answer <- greet(g, "ana")             # a value: list(greeting = "hello, ana")
value_data(answer$greeting)
close(answer)

chat <- start(g, my_listener)         # an S4 object with a method of heard()
say(chat, "hi")
destroy(chat)                         # destroy: the greeter lets the listener go
reg$close()
```

A registry is an R object with methods (`reg$scan_dir`, `reg$providers`,
`reg$bind`, `reg$create`, `reg$retire`, `reg$unload`, `reg$refresh`);
every answer that is data is plain R data. A remote checks its registry
or instance on every call; a refusal signals a `guatiao_error` carrying
the provider's status and words.

A source file may declare the settings it accepts.
`reg$source_file_settings(path)` answers that JSON Schema as R data without
mapping the file (the registry's `import_dirs` property is added), and
`reg$add_source_file()` refuses a configuration that does not fit it with
`BadValue`, in the schema's words, before running any of the file's code.

A settings screen lists every provider of every loaded library at once,
none of them built, with `reg$catalog()` (a list of lists, best first: what
`reg$providers()` holds plus availability, `config`, `meta`, the library's
`digest` or a `digest_error`), and takes the form to show one with
`intake_provider_form(entry[["config"]], entry[["meta"]])` of `guatiao.intake`.

## As a provider

```r
Hello <- setRefClass("Hello", contains = c("Greeter", "Counter"), fields = list(asked = "numeric"),
  methods = list(initialize = function(...) { asked <<- 0; callSuper(...) }))
setMethod("greet", "Hello", function(self, name) {
  if (!nzchar(name)) stop(guatiao_error("BadValue", "nobody to greet"))
  list(greeting = paste0("hello, ", name))
})
setMethod("count", "Hello", function(self) { self$asked <- self$asked + 1; self$asked })
provider(Hello, display_name = "Hello, in R")

ShouterConfig <- config_class("ShouterConfig",
  prefix = field("character", doc = "What every greeting starts with.", minLength = 1))
Shouter <- setClass("Shouter", contains = "Greeter", slots = c(prefix = "character"))
setMethod("greet", "Shouter", function(self, name) list(greeting = paste(self@prefix, toupper(name))))
provider(Shouter, config = ShouterConfig, make = function(config) Shouter(prefix = config@prefix))
```

A provider is an S4 or Reference class containing the kinds it serves:
`setMethod` refuses a method whose arguments are not the generic's, and a
required slot with no method is refused when the library is made. A
configuration is an S4 class whose typed slots give the schema the host
checks before anything is built; `config_class()` adds defaults, docs and
keywords. The package is the library: `library_of("rgreeter")` takes its
id and version from `DESCRIPTION`, its authors, description and licence
too, its licence and notice files as notices, and its providers from the
`provider()` declarations, in order. `reg$register_library(lib)`
registers it, and any host in this session, Rust, C, Python, Go, Julia or
R, calls its providers through the same tables it calls any library's
through.

## 64-bit integers

An R number is a double, which holds whole numbers exactly only to 2^53,
and base R has no 64-bit integer. Nothing crossing a 64-bit slot is
rounded for it:

```r
Wide <- kind("wide", floor_hash = 3673689684,
  echo_i64 = method(x = "int64", returns = "int64", required = TRUE, fallible = TRUE),
  echo_u64 = method(x = "uint64", returns = "uint64", required = TRUE, fallible = TRUE))

w <- reg$bind("derived_greeter_hello", Wide)
echo_i64(w, "9223372036854775807")           # <number 9223372036854775807>
echo_i64(w, number("9007199254740993"))      # <number 9007199254740993>
echo_i64(w, 5)                               # 5L
echo_u64(w, -1)                              # error: wide.echo_u64(x): out of range for uint64
call_slot(w, 1L, list(5L), int64 = "number") # <number 5>
```

An integer argument is an R integer, a whole double, a `number()` or a
string spelling an integer (or a `bit64::integer64`, below), read exactly
and checked against the slot's range; anything else is refused before the
call, naming the slot. A 64-bit answer is what `int64` says, on `kind()`
for every remote of the kind or on `call_slot()` for one call: `"auto"`
(the default) an R integer when it fits, a double up to 2^53, else a
`number` with its exact text; `"number"` always a `number`; `"double"` the
nearest double. A provider written in R is handed its 64-bit arguments the
same way, and may answer in any spelling an argument takes.

**bit64.** The package suggests `bit64` and never needs it. An
`integer64` is taken wherever a 64-bit integer is; `int64 = "integer64"`
and `value_data(x, numbers = "integer64")` answer one, and asking for one
without `bit64` installed is an error naming it. `"auto"` never answers an
`integer64`, so no answer's class depends on what is installed. An
`integer64` holds neither `INT64_MIN` (its `NA`) nor an unsigned value past
`INT64_MAX`; those answer a `number`.

The same holds for time: `span()` and `exact_length()` take a unit past
2^53 in any of those spellings and keep its exact text, and
`time_parse("span", ...)` and `read_length()` answer one rather than
refusing it.

## Secrets

```r
secret <- value(list(token = "hunter2"), alloc = wiping_alloc())
is_sensitive(secret)                          # TRUE
secret                                        # <guatiao [sensitive]>
reveal(secret$token, function(view) length(view))  # read-only view over the node's own bytes
wipe(secret)                                  # overwrites and frees in any allocator; leaves null
close(secret)
```

`wiping_alloc()` returns the library's wiping allocator, which
overwrites every block with zeros before releasing it (on `close()`, on
growth and on moves). `is_sensitive(x)` asks whether any buffer of a
node's tree lives there, and `print()`, `format()` and `str()` show
`[sensitive]` without reading it into R. `reveal(ref, f)` calls `f` with a
read-only `guatiao_revealed` view of a string, number or bytes node
(`length`, `[`, `[[`, `as.raw`); the view expires when `reveal()`
returns. Only `length` copies nothing: every element read (`[`, `[[`,
`as.raw`) answers a new R raw vector, which R frees without wiping. While
`reveal()` runs, and while a call reads the value as a borrowed argument,
`close()`, `wipe()`, writes, handing over and lending refuse `Busy`;
`reveal()` itself refuses while the value is lent to a call. Passing one
value both borrowed and lent in a single call is refused. `wipe(v)` overwrites every byte a
`guatiao_value` owns in any allocator, frees it and leaves it null.

`method(..., sensitive = TRUE)` (and `"sensitive": true` in a kind
description `kinds_of()` reads, not part of the floor hash) marks a
slot whose answer is a secret: the caller names `wiping_alloc()` in its
carrier and gets the answer back as a `guatiao_value` kept there, a
`"string"` answer included (never an R character string), and an R
provider's answer is built there. A refusal of a sensitive slot is
wiped unread, with any answer it wrote, and signals a `guatiao_error`
whose message is `[sensitive]` (the status is kept); an R provider's
refusal is built in the wiping allocator, and a sensitive slot that
cannot fail logs `[sensitive]`, never the words. Text, bytes, map, list
and value arguments built from R data for a sensitive slot are made in
the wiping allocator; a value you hold is passed as it is.

What R cannot wipe: any character string read into R (R interns every
string in its global `CHARSXP` cache, shared and kept), copies made by
`value_data()`, `as.raw()` or any element read of a revealed view, and whatever a provider keeps of its own.
`redact(schema, value)` replaces every field a schema marks
(`x-sensitive` or `writeOnly`) at any depth; `unredact(schema, submitted,
stored)` puts the untouched ones back into a form that came from it. Mark
each host, port and address of the schema `x-destination`: `unredact` then
signals `guatiao_secrets_refused`, whose `refused` lists every secret to type
again, under one that changed. A schema that marks none protects nothing.

## Threads

R code runs only on R's main thread. A slot an R provider or object
serves runs when a host calls it on that thread: an R host's own call, or
a library calling back during one. **Called from any other thread it
does not run**: it answers `Unsupported` at once, with "R code runs only
on R's main thread", touching no R object; a provider's `available`
answers false with that reason; a destroy asked for there is queued and
done on R's thread at the package's next call. Nothing waits for R's
thread, so nothing deadlocks; a library that calls providers from worker
threads of its own needs providers written in another language.

A method runs inside `R_ToplevelExec`, so an R error, an interrupt or any
condition nobody handles ends there and never unwinds through the C or
Rust frames between the library and R; it crosses as a status
(`Internal` with its message, or the status of a `guatiao_error`).

## What R does not do that Python does

- **Run a provider on a library's own thread.** Python takes the GIL on
  any thread; R has no such lock, and its interpreter belongs to its main
  thread, so a call from another thread is refused.
- **Serve another process.** guatiao-source-py serves Python modules to any
  host; nothing serves R packages to a host that is not running R, which
  would need R embedded in a bridge.
- **Hold a 64-bit integer as a number.** A 64-bit answer past 2^53 is a
  `number`, its exact text, or a `bit64::integer64` when asked for, rather
  than an integer arithmetic works on.
- **Run on Windows ARM64 as released.** CRAN builds only an experimental
  R-devel for it; the x64 R runs under emulation, against an x64 build of
  the library.
- **Run a kind's default body** for a slot a provider leaves out, as a
  Rust caller does: a remote answers `Unsupported`, as in Python, Node,
  Go and Julia.

## The examples

- `examples/r_host/host.R` scans for greeters in any language, registers
  the R library, optionally adds the guatiao-source-py bridge, and calls every
  slot of the kind; its README has the commands.
- `examples/r_provider/rgreeter/` is the library above.
- `examples/greeter_kind/r/greeterkind/` declares the greeter kinds.

## Checking what is loaded

A host that must know what it runs sets a check on its registry. Every file
the registry opens afterwards is read once, hashed, shown to the check and
mapped from those same bytes, so a file replaced while the check runs
changes nothing:

```r
reg$set_verify(function(file) {
  if (!(file$digest %in% pinned)) stop(file$path, " is not pinned")  # nothing of it runs
}, placement = "copy", dir = "/var/lib/myapp/verified")
report <- reg$load_file("/opt/myapp/plugins/libgreeters.so")
report$loaded$verified   # digest, allowances, copy
```

`file` is a list of `role`, `path`, the exact `data` (raw), `sha256` (raw) and
`digest`. Only returning exactly `TRUE` accepts; `stop()`, or any other answer (`NULL`,
`FALSE`, `1`), refuses, and the refusal names the answer. A refusal's report
is `list(failed, digest)`; `reg$set_verify(NULL)` stops checking.

The check is bound to R's thread: it is called only on the thread of your
latest call into the registry, and a file read on any other thread is refused
("own thread") before the check sees it. A library written in JavaScript, Lua
or Rhai is read on its source's own thread, so it cannot load under a check
in R. A call the check makes on its own registry is answered `Busy`. What the
check does not cover is in [the overview](index.md#what-the-check-does-not-cover).
