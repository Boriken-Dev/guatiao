# guatiao-guamo

guatiao's side of [guamo](https://github.com/Boriken-Dev/guamo): **the options of a
connection string by a guatiao schema**. The schema says which options there are, which are
secret and what each takes: a misspelled one is refused by name, and the rest is a typed value.

> **Status: alpha, not published.** guamo is a git dependency until it is released, and a
> crate with one cannot be published.

## Features

- **Secrets declared once** — an option the schema marks `x-sensitive` or `writeOnly` is hidden
  in everything a `ConnectionString` shows and saves, and one it declares plain is shown.
- **A typed value** — `read` gives a map of the options written, each typed by its field and
  within its limits: lists, nested fields and choices between shapes included.
- **Refusals by name** — an unknown, repeated or out-of-range option is named, with the keyword
  and the limit, and its text is never quoted.
- **The kind's own form stays** — `SchemaDialect` answers only about options; hosts, key case
  and every other rule are the base dialect's.

## Installation

guamo and guatiao are types of this crate's API, so take both from the same sources it does,
with the revision of guamo its `Cargo.toml` names:

```toml
[dependencies]
guatiao-guamo = { git = "https://github.com/Boriken-Dev/guatiao" }
guatiao = { git = "https://github.com/Boriken-Dev/guatiao" }
guamo = { git = "https://github.com/Boriken-Dev/guamo", rev = "<the same revision>" }
```

## Quick start

A schema declares the options:

```rust
use guamo::ConnectionString;
use guatiao::schema::{FieldBuilder, KindBuilder, SchemaBuilder, SchemaRef};
use guatiao_guamo::{SchemaDialect, read};

let schema = SchemaBuilder::new()
    .field(FieldBuilder::new("quality", KindBuilder::int_range(0, 9)))
    .field(FieldBuilder::new("view-only", KindBuilder::bool()))
    .field(FieldBuilder::new("api-key", KindBuilder::string()).sensitive())
    .finish()
    .unwrap();
let schema = SchemaRef::new(&schema).unwrap();
let dialect = SchemaDialect::new(schema);

let target = ConnectionString::parse("vnc://host?quality=3&view-only&api-key=k", &dialect).unwrap();
assert_eq!(target.to_string(), "vnc://host?quality=3&view-only&api-key=***");
let mut expected = guatiao::Map::new();
expected.set("quality", 3i64);
expected.set("view-only", true);
expected.set("api-key", "k");
assert_eq!(read(target.options(), schema).unwrap(), guatiao::Value::from(expected));

let target = ConnectionString::parse("vnc://host?quality=10", &dialect).unwrap();
let why = read(target.options(), schema).unwrap_err().to_string();
assert!(why.contains("quality") && why.contains('9'));
```

## API overview

| Item | Purpose |
| --- | --- |
| `SchemaDialect` | a guamo dialect whose options a schema declares |
| `read`, `read_in` | the options as a typed guatiao value |
| `OptionError` | why the options are not a value of the schema |

The shipped `AGENTS.md` is the header of every public item.

## License

MPL 2.0.
