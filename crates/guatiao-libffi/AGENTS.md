# guatiao-libffi — shipped API header

libffi as a guatiao `Mechanism`: function pointers for, and calls through,
kind tables built at run time from a kind's description; with the feature
`gate`, a C surface that lets any thread call a function pointer only one
thread may call. Depends on `guatiao` and `libffi` (built from C source).
Features: `gate`, and `c-header` (renders `include/guatiao_gate.h`). Not
on `wasm32`.

## API

```rust
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Libffi;
unsafe impl guatiao::library::kind::Mechanism for Libffi;
```

Pass `&Libffi` where guatiao takes a `&dyn Mechanism`, or
`Arc::new(Libffi)` where it takes an `Arc<dyn Mechanism>`:

```rust
ServedTable::new(kind, implemented, serve, &Libffi)?;   // a table of the kind, every slot a closure
Caller::new(kind, &Libffi)?;                            // calls any table of the kind
BridgeSource::pinned(host, settings, "lua")?.with_mechanism(Arc::new(Libffi)); // guatiao-bridge
```

What it does with each `CSignature`: one libffi call interface, `u32`
back (a status), `uint8_t` (a provider's `available`, a C `bool`) or
`void` (an object kind's or a provider's `destroy`); `CType::Struct`
becomes a libffi struct type, passed by value as the platform's C ABI
passes it. A `CType` it does not know is refused with
`TableError::Mechanism`.

## The gate (`gate`; `include/guatiao_gate.h`)

`extern "C"` functions, in `guatiao_libffi::gate`, which a library that
links this crate exports beside `guatiao`'s own (`use guatiao_libffi as
_;` in a cdylib):

```c
guatiao_gate *guatiao_gate_new(void *(*current)(void), void (*post)(guatiao_gate_call *), uint32_t timeout_ms, uint32_t grace_ms);
void *guatiao_gate_wrap(guatiao_gate *, void *target, guatiao_str signature);
void guatiao_gate_run(guatiao_gate_call *);   // home runs a posted call
void guatiao_gate_enter(guatiao_gate *);      // home calls foreign code ...
void guatiao_gate_leave(guatiao_gate *);      // ... and is back; nests
void guatiao_gate_close(guatiao_gate *);      // home goes
```

A gate's HOME is what `current()` answers when it is made (a Dart
isolate's `Dart_CurrentIsolate`); `current` is called on every call, from
any thread. `guatiao_gate_wrap` answers a function of `signature` that
runs `target` at home: directly on home, else posted through `post` (which
returns at once) and waited for until home runs it with
`guatiao_gate_run`. It refuses (`GUATIAO_ERR_BUSY` for a status, `false`
for a `bool`): once closed; for a function that answers something, once
home has stayed between one `enter` and its `leave` for `grace_ms`, since
home may be waiting for the caller's thread (zero refuses at once); when home has not taken the call within
`timeout_ms`. A call home has taken is waited for to its end. A function
returning nothing cannot refuse: `v(p)` (an object's `destroy`) is posted
and never waited for, busy home or not, and dropped only once the gate is
closed; with more arguments it waits as an answering call does and is
dropped when given up. Every gate, wrapped function and the code behind it
live as long as the process; a posted call home never runs stays
allocated.

`signature`: the return (`u` a `uint32_t` status, `b` a C `bool`, `v`
nothing), then the arguments in brackets: `p` a pointer, `z` `size_t`,
`n` `ptrdiff_t`, `1 2 4 8` a signed integer of so many bytes, `a c e g`
an unsigned one (1, 2, 4, 8), `f` `float`, `d` `double`, `{...}` a struct
by value (nesting up to 8 deep). A slot taking `ctx`, a `guatiao_str` and
an `out` is `u(p{pz}p)`. Anything else, a NULL gate or a NULL target,
answers NULL; nothing panics.

## Gotchas

- **The C build**: libffi builds with MSVC's tools on a Windows MSVC
  target, where a `CC` naming a GNU-style compiler (`clang`) breaks it
  (its build runs `CC` with `cl`'s `/EP`): leave `CC` unset for cargo,
  or set it to `cl` inside a developer shell. Elsewhere it runs
  `configure` and `make`.
- **A closure's status is written widened to a word** (`ffi_arg`), as
  libffi requires of an integer return.
- **The gate's home is an identity, not a thread**: a Dart isolate may
  move between threads, and `current` follows it.
- **`post` must not run the call itself**: it is called with the gate's
  lock held, and `guatiao_gate_run` takes it.
- **Miri cannot run libffi.** Tables can still be tested under Miri in
  guatiao itself, through a mechanism with no foreign code.
