# Changelog

All notable changes to this package will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- **`dart run guatiao_intake:web`** builds the WebAssembly module a page
  loads and writes it to the application's `web/` folder, or says in one
  sentence what is missing: Rust, its target, the folder. `-o`, `--crate`,
  `--source` and `--offline`.
- **`validateTexts(schema, flat)`**: `null` when `unflatten` would read
  every entry of a flat store and each passes its field's constraints, else
  the error map (`key` the store key, `known` or `expected`, `message`).
- **The form a provider is shown with**: `providerForm(schema, meta)`
  answers its own form under `meta['form']`, else the one its schema
  implies, else `null`, skipping what is malformed; it takes the `config`
  and `meta` of a `Registry.catalog()` entry as they are.
- **A build hook that builds the library from source**: the crate
  `guatiao-intake`, with cargo, for the target being built, bundled with the
  app; nothing when package:guatiao's hook builds the application's own
  crate or nothing. Dart 3.10 or newer.
- **The web**: every function through the module the page loaded
  (`guatiao_intake.wasm`, or an application's own build).
- The package, taken out of package:guatiao, where it was
  `package:guatiao/intake.dart`: the same functions, over the
  `guatiao_intake` library, which it finds through
  `GUATIAO_INTAKE_LIBRARY`, then `GUATIAO_LIBRARY` (a directory,
  or a file exporting its functions, else the file beside it).

### Changed

- **`check` and `validateTexts` name the keyword that refused and its
  limit**: `keyword` and `limit` after `expected` in a refusal's map.
- **The flat store holds every value**: `unflatten` reads each leaf typed
  by its field (a number, a bool, bytes from base64, an open value from
  JSON), `flatten` writes bytes as base64 and an open value as compact
  JSON, an empty list or object is `[]` or `{}` at its key, and a union
  keeps the shape of its arm.
