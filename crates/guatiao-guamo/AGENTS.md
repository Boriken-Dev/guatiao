# `guatiao-guamo` — API header

guatiao's side of [guamo](https://github.com/Boriken-Dev/guamo), which reads addresses: a
dialect whose options a guatiao schema declares, and the typed value the options of a
connection string say.

| Dependency | Why |
| --- | --- |
| `guatiao` | the schema, the value and the allocator |
| `guatiao-intake` | the keys of a flat store, the paths of nested fields, and checking a text |
| `guamo` (git, until it is released) | `ConnectionString`, `Dialect` and `Pair` |

`publish = false` until guamo is on crates.io. `#![forbid(unsafe_code)]`, no `static`, no
process-global state, no I/O.

`SchemaRef`, `Value`, `Alloc` and `ValidationError` are guatiao's and `Dialect`, `Pair`,
`Standard` and the dialect's answers are guamo's: a program needs the same guatiao and guamo
as this crate, the same git source and, for guamo, the same `rev`.

## The dialect

```rust
pub struct SchemaDialect<'a, D = Standard>;   // Clone, Copy; Debug shows the base only
impl<'a> SchemaDialect<'a> { pub fn new(schema: SchemaRef<'a>) -> Self; }          // over Standard
impl<'a, D: Dialect> SchemaDialect<'a, D> { pub fn over(schema: SchemaRef<'a>, base: D) -> Self; }
impl<D: Dialect> Dialect for SchemaDialect<'_, D>;
```

It answers `option` by the schema: `Secret` for a field marked `x-sensitive` or `writeOnly`, or
under one that is, `Plain` for any other it declares. What the schema does not declare, and
everything else, is the base's answer: a program's own options (a pin it keeps in the address)
are declared there.

An option is the key of a guatiao-intake flat store: `quality`, `tls.ca`, `env[PATH]`.

## The value

```rust
pub fn read<'p>(options: impl IntoIterator<Item = Pair<'p>>, schema: SchemaRef<'_>)
    -> Result<Value, OptionError>;
pub fn read_in<'p>(options: impl IntoIterator<Item = Pair<'p>>, schema: SchemaRef<'_>, alloc: Alloc)
    -> Result<Value, OptionError>;             // Alloc::wiping() for options that hold a secret
```

`options` is `ConnectionString::options()`, filtered of the program's own keys
(`whole.options().filter(|pair| …)`): an undeclared option is refused with the ones there are.

`read` gives a map of the options that are written, each typed and within its limits:

| written | read |
| --- | --- |
| `key` with no `=` | `true` |
| `tag=a&tag=b` | a list, in order |
| `tag[0]=a` | a list, by position |
| `tag=[]` | the empty list |
| `tls.ca=…`, `env[PATH]=…` | a nested field, by its path in guatiao-intake's grammar |
| `auth=userpass&auth.username=…` | a choice between shapes, its arm named first |
| bytes | base64 |

Anything else written twice is `Repeated`. A field left out is left out of the value, its
default and `required` not looked at: the host and the caller's own settings are put in after,
and the whole is judged by `guatiao::schema::validate` or by the provider it is given to.

`read_in` builds the value through `alloc`. The texts read on the way are overwritten either
way; the connection string itself is not.

## Errors

```rust
pub enum OptionError {                         // non_exhaustive; Clone, PartialEq, core::error::Error
    Repeated { key: String },
    Refused(guatiao::schema::ValidationError), // names the option, the keyword and its limit
    Memory,
}
```

An error names the option and never the text it was given.

## Gotchas

- `SchemaDialect` marks what is secret while parsing: a string parsed by another dialect keeps
  that dialect's answers.
- `read` does not look at `required` or `default`; validate the whole afterwards.
- Under a base dialect whose `undeclared` is `Refuse`, parsing already refuses an option the
  schema and the base leave undeclared.
