# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/).

## [Unreleased]

Moving from `0.0.0-alpha.0`: the docs site's
[migration page](https://boriken-dev.github.io/guatiao/migrating/) gathers
every change since then that asks something of code using it, with what to
write now.

### Added

- **A link over a WebSocket the program accepted itself.**
  `guatiao_source_remote::transport::ws::from_channel` makes a
  `Connection` of an open channel, such as one over a socket an HTTP server
  gave up to coqui-transport-web's `Answer`, so a web page and its
  WebSocket share a port; `ws::limits()` are the bounds to make the channel
  with.
- **A registry for each link.**
  `guatiao_source_remote::Server::for_each_link` answers a `PerLinkServer`,
  whose registry a function of the program's makes for each link once its
  peer has passed the handshake, and which is dropped when the link has
  ended and no call of it runs. A registry that cannot be made ends the
  link, `serve` answering the new `LinkError::Registry`.
- **A link tells the program it has ended.** `Link::on_end` runs a closure
  once when the link ends, also while a call of the peer's still runs in a
  provider, so a registry that call keeps can be woken. One given after the
  link ended runs at once.
- **A Rust instance registered by type.** `ProviderPartsBuilder::instance`
  keeps an `Arc` the program already holds and, for each kind the closure
  names, adds that kind's name, its table for the instance's type and its
  description. A type that does not implement the trait does not compile,
  and neither does an object kind.
- **`guatiao_flutter`: form drawing chosen per field.**
  `IntakeFormView(framed:)` says which fields `frame` draws around, and
  `unsetChoice` is now a function of the field's slot in place of a `bool`
  (`true` becomes `(_) => true`). An empty box with a default or a placeholder
  shows it without the focus.
- **A hint by name in `#[form(..)]`.** `option("rowTitle", "name")` on a
  field, repeated for several, writes what `Hints::option` does; `widget`,
  `placeholder`, `unit`, `visible_when` and `form` keep their own spelling.
- **`guatiao_flutter`: entry paths and add notifications.**
  `IntakeFormView(onAdded:)` reports the entry path and a required `pressed`
  flag, true for explicit adds and false for adds on leaving a box.
  `FormModel.placesTo(path)` answers the pages that lead to a path, and
  `FormWords.entryOf` names an entry in the app's words. Also
  `FormModel.fieldPath` and `isClosed`, and `FormModel.addToList` answers the
  path of the entry it added (an override of it answers a `String` too).
- **`guatiao_flutter`: the words are given to the form view.**
  `IntakeFormView(words:)` draws one view in words of its own, others given
  on a rebuild appearing in that frame, open dialogs and menus included; two
  views of one model may be in two languages at once, and what the model
  answers itself uses `FormModel.words` by default. `FormModel.fields(words:)`
  can give its titles, help and issues other words for one call.
- Rust's `Instance::sibling` calls another kind on the same built provider instance, with destruction shared by its handles.
- **`guatiao_flutter`: a form view of what is under one path.**
  `IntakeFormView(at: 'sources[3]')` draws a group's or an entry's members, a
  list or a map with its add box, or one field, on a route of its own or beside
  the full view of the same model, and `FormModel.problemsIn(path, problems)`
  answers the problems there. What is mended of a `problems` map is judged once
  for the model and the map, so every view given it agrees.
- `guatiao`'s feature `registry`, which pulls in no dependency: a `Registry`
  of linked providers, on `wasm32-unknown-unknown` too. `loader` turns it on.
- The crate `guatiao-guamo`: the options of a connection string by a guatiao
  schema, as a [guamo](https://github.com/Boriken-Dev/guamo) dialect
  (`SchemaDialect`) and as a typed value (`read`, `read_in`, `OptionError`).
  It takes the place of guamo's feature `guatiao` and its module
  `guamo::schema`, with the same items at the crate's root. Not published:
  guamo is a git dependency.
- `guatiao-intake` names four ways a text is asked for, as widgets
  (`vocab::widget::{NEW_PASSWORD, FILE, NEW_FILE, FOLDER}`) and as a schema's
  `format` (`vocab::format`: `new-password`, `file-path`, `new-file-path`,
  `folder-path`), which a form made from the schema reads. `guatiao_flutter`
  asks for a new password twice and gives a path a button to choose it.
- Dart's `Registry.registerCore()` registers providers from the native library
  the binding already uses, including a library mapped from an Android APK.
- `#[map(none = null)]` on an `Option` field writes `None` as null instead of
  leaving the key out. The schema requires the member and lets it be null,
  and reading refuses a value without it. Beside `default`
  (`#[map(none = null, default)]`) the member is written the same way and may
  be missing: it reads as `None`, and the schema does not require it.
- The npm package `guatiao` ships the wire encoding's reader and writer as
  a plain ES module a page loads with no build step and no native library,
  `guatiao/web/wire.mjs`, with its types.
- `guatiao_flutter`'s `FormModel.isChanged` says whether the value differs
  from what the model began with, and `FormModel.settle` makes what is held
  now the beginning.
- `guatiao_flutter`'s `FormModel.pendingEntries` names the add boxes still
  holding text, without adding it.
- `guatiao_flutter` asks the app for every text of a form, the schema's
  too: a section's title and help, a choice's label and detail, a variant's
  arm (`FormWords.sectionOf`, `choiceOf`, `armOf`), each given the field's
  path also without list positions and map keys. `FormWords.textOf` takes
  that second path, and `FormModel.words` may be set on an open form. Its
  suggestions are listed by their labels when none has a detail.
- `guatiao_flutter`'s `IntakeFormView(copySecret:)` lets the application say
  how a revealed secret is copied: every copy and cut of a secret's box goes
  to it in place of the clipboard.
- `guatiao_flutter` offers the names of a map with a fixed set of them
  (`propertyNames`), those not used yet, in place of a box to type one in.
- `guatiao_flutter` shows a `deprecated` field only while it holds something,
  and marks it.
- A Flutter form opens at a field (`IntakeFormView(initialFocusPath:)`) or
  goes to one later (`FormFocusController.focusField`), opening what is
  folded around it.
- A Flutter form goes to where a problem is shown
  (`FormFocusController.focusProblem`): its control, the field above that says
  it, the top of the form, or an add box that refused what was typed.
- `guatiao_flutter`'s `FormModel.fields()` lists every field that shows now, at
  any depth, in the order a view draws them.
- `guatiao_flutter`'s `FormModel.openValue()` gives the value without its
  secrets: only what is known to be open, in the shape `value()` gives.
- `guatiao_flutter`'s `FormModel.placeOf` names where a field is while entries
  before it come and go, and `ownerPath` (exported) what holds it.
- `guatiao_flutter`'s `FormFieldSlot.pathKind` says the kind of path a
  field's box offers to choose.
- `guatiao_flutter`'s `FormModel.fieldNamedIn` names a field inside an entry
  of a list or a map, or the entry itself, where a refusal says one; it
  answered nothing for them. An index or a key that nothing holds names the
  list or the map.
- `guatiao_flutter`'s `FormWords` has a new member, `defaultChoice`, the words
  of the radio button that is a field's default. An app whose words replace
  every text overrides it too.
- **A stored secret does not follow a changed destination.** A field marked
  `x-destination` (`#[schema(destination)]`, or `destination = "origin"` for
  a URL whose path may change; `FieldBuilder::destination`,
  `destination_origin`, `FieldRef::destination`) decides who receives its
  entry's secrets, and `unredact` refuses to put one back when it changed,
  naming every secret to type again and the destination that caused it.
  `x-identity` (`#[schema(identity)]`) names a list's element, and
  `unredact` then pairs the list by it and not by content. `x-secret-name`
  (`#[schema(secret_name)]`) marks the name of a secret kept elsewhere.
  `schema::destinations_changed` (C `guatiao_schema_destinations_changed`)
  is the comparison alone. A marked record or list is compared by its content
  with the secrets in it set aside: a secret typed new or taken out, or a
  default written back, is no change of it, and a key the schema does not
  declare is one. The rule is in `docs/encodings.md`, its vectors
  in `crates/guatiao/tests/vectors/destinations.json`. A schema with none of
  the marks behaves as before. Each language raises a refusal as an error of
  its own holding the whole list (`SecretsRefused` in Python, Node, Dart, Go
  and Julia, `guatiao_secrets_refused` in R, `secrets_refused` in C++,
  `guatiao:BadValue:secrets` in MATLAB and Octave, `refused` in Fortran) and
  has `destinations_changed` spelled its own way.
  `guatiao-source-remote`'s settings mark what decides who receives their
  `key` and `token`.
  `guatiao-builder` carries the same marks into schemas from coqui-builder descriptions.
- `schema::secret_places` (C `guatiao_schema_secret_places`): where the secrets
  of a value stand, each place `redact` replaces with its path and whether the
  schema marks it or nothing describes it, for a host that keeps secrets apart
  from its settings. Every binding that has `destinations_changed` has it too,
  spelled its own way: Python, Dart (on the VM and the web), Node, Go, Julia,
  R, MATLAB and Octave, Fortran and C++. The encoding is in
  `docs/encodings.md`, its vectors in
  `crates/guatiao/tests/vectors/secret_places.json`.
- `dart run guatiao_intake:web` builds the WebAssembly module a page draws
  forms with into the application's `web/` folder, or says what is missing.
- `Value::same_pairs` and `Map::same_pairs`: whether two hold the same pairs
  whatever order the keys come in, at every depth. `==` counts the order, and
  a trip through JSON, a page or a language with sorted maps may change it.
- **Wrapper kinds, `#[guatiao::kind(wrapper)]`.** `has_slot` moves to a
  supertrait, `<Kind>Offers`: an implementation answering every slot
  itself writes `impl <Kind>Offers for Mine {}`, and one passing calls on
  to another implements `<Kind>Wrapper` in place of the kind, naming
  `inner` and `KNOWS`, the kind's newest generation it was written
  against. A slot of a later generation runs the kind's default body over
  the wrapper rather than reaching the inner one unchecked, and
  `has_slot` says no; `OWN` names the slots it answers by itself. Writing
  neither trait stops the build with words saying which. The table,
  hashes, C header and description do not change. The grown kinds of
  `examples/shelf_kind` are wrapper kinds.
- **`guatiao_intake::validate_given_texts`**: a store holding a part of
  what a schema declares (the options of an address, a command line's
  flags), judged entry by entry with no required field asked for.
- **`FieldRef::is_secret`**: whether `redact` hides the field's value
  whole, the question to ask before showing it.
- **`wire::to_bytes_exact` and `wire::encoded_len`** are public: a value's
  wire bytes in a vector allocated once at their size, so a secret encoded
  for storage and then wiped leaves no earlier block behind.
- **A kind grows by appending generations.** A slot added to a kind that
  is out is marked `#[guatiao(since = N)]`, generations numbered from 1 in
  the order of the slots, and has a default body (the derive refuses one
  without, saying why). Its table keeps generation 0 where it was, under the
  same floor hash, and starts each later generation with a word holding its
  own hash (`uintptr_t <kind>_generation_<n>`, set to `<KIND>_GENERATION_<n>`
  in C). A host and a library built at different generations work together
  over the slots both know: a table is taken whether older or newer, a slot
  past it is absent (the proxy runs its default body), a word of 0 with its
  slots null is a generation not offered (what an unedited C table rebuilt
  against a newer header holds), and a word holding another hash, a word of
  0 beside a filled slot, or a size ending inside a generation is refused,
  named (`KindMismatch::GenerationHash`, `GenerationUnstated`,
  `GenerationSize`). A kind that never grew keeps its table, hash, header
  and description byte for byte. The description says `since` on a later
  slot and `generations` on the kind; `guatiao_kind_generation_hash`
  computes a generation's hash from a kind as JSON; tables built at run
  time follow the same rules serving and calling. `Kind::SIZE` and
  `Kind::GENERATIONS` join `Kind::FLOOR`, which is now generation 0's size.
  `examples/shelf_kind` is such a kind beside its generation 0, served and
  called from Rust and C at both. `docs/kinds.md` says how to grow a kind.
- **Asking whether the other side offers a slot.** Every kind's trait gains
  `has_slot(&self, slot: <Trait>Slot) -> bool`, and the enum `<Trait>Slot`
  names its slots: through a table it answers whether the other side fills
  the slot (no for a generation it was built before, and for an optional
  slot left null); an implementation answers yes and may override it.
  `generations()` on `Remote`, `Offer`, `Object`, `Borrowed`, `BorrowedMut`
  and `DescribedRemote` says how many of the kind's generations the other
  side declares.
- **Kinds that grew, in the bindings.** Python marks a later slot
  `@since(n)` and names the kind's `generations=`; its remotes and objects
  read a table at any generation under the same rules as Rust, answer
  `has(name)` false for a slot the table does not reach, and say how many
  generations it declares (`generations`); `kinds_of`, `describe_kinds` and
  `python -m guatiao.kinds` read and write `since` and `generations`.
  Node says `since` in `kind()` and descriptions, `slot().since(n)` in a
  class and `@since n` on an optional interface method, `generations` on
  the kind; its remotes and object handles read a table at any generation
  the same way, with `has(name)` and `generations`; `describeInterfaces`
  hashes the generations (`generationHashesOf`), and `guatiao-kind`
  writes them.
  Dart declares a later slot `@optional @Since(n)`; `dart run guatiao:kind`
  writes `KindSlot(since:)` and `Kind(generations:)` for a kind that grew,
  tables are read and served under the same rules on the VM and the web,
  and a `KindRemote` answers `generations` and `has`.
  C++ lists each later generation's word in `GUATIAO_KIND` as its header
  declares it and marks each slot added later `optional_since_<n>`; its
  `remote`, `object` and `lent` read a table at any generation, answering
  `has_<slot>()` and `generations()`, and `guatiao_check_kinds` checks
  `since` and `generations` against the description.
  Go puts a later slot's method in an optional interface with
  `//guatiao:since n`; `guatiao-kind` reads and writes `since` and
  `generations` (hashed by `guatiao.KindGenerationHash`) and writes
  `KindSpec.Since` and `Generations`; a remote reads a table at any
  generation and answers `Has` and `Generations()`.
  Fortran's `guatiao-kind` writes a kind that grew from its document
  (`<KIND>_GENERATION_<n>`, the word `<kind>_generation_<n>` in the table
  type, each later slot optional); `guatiao_bind_table` reads a table at
  any generation, and remotes and object kinds' types answer
  `generations()`.
  Julia marks a later slot `@since n` in `@kind` and names the kind's
  `generations = [...]` (hashed by `Guatiao.kind_generation_hash`);
  `kinds_of` and `kind_declarations` read `since` and `generations`; a
  remote reads a table at any generation and answers `Guatiao.has` and
  `Guatiao.generations`, and a table served from Julia, directly or
  through guatiao-source-julia, fills every generation's word.
  R's `kinds_of` and MATLAB's `guatiao.write_kinds` refuse a description
  of a kind that grew, naming the kind, rather than lay its table out as
  it was born.
  A handle in the Lua module and the Lua, Rhai and JavaScript sources
  answers `has(name)` and `generations`, and a Lua kind gives its
  `floor_hash` and `generations`; `RawObject`, `LentObject` and
  `LentHandle` gain `implements`, and guatiao-bridge's `Held` gains
  `generations` and `implements`.
  `examples/shelf_caller` has Rust call a shelf written in any language,
  at both generations.
  The Python, Rhai, Lua, JavaScript and WebAssembly sources serve a kind
  that grew from the description the host gives them: every generation's
  word filled, a slot the script does not write left null, a slot the
  description lacks passed over; a script calling a slot an older object
  it was handed lacks is refused `unsupported` and may go on without it.
- **The two ends of a link compare their wire at the handshake.** HELLO
  and WELCOME state a hash of the shared vectors as the option `wire`
  (`protocol::WIRE_HASH`; the TypeScript and Dart clients state it too),
  and an end stating another, or none, is refused there with both hashes
  named (`ProtocolError::OtherWire`), not by a call that cannot be read.
  A client or server of your own states it as well.
- **Kinds that grew, across a link.** An object of the sender's crosses
  with how many of its kind's generations its table declares (one uint
  after its id; `ObjectRef::Senders { id, generations }`), and a catalog's
  table of a kind that grew says the same (`TableEntry::generations`): the
  receiver's handle, or the host's table, is built as the kind was at that
  generation, so a slot the far table lacks is absent and the kind's
  default runs. A server takes a provider's description of the kind at
  another generation when the shorter is where the longer begins. The
  TypeScript and Dart clients read and write the count, with
  `generations` and `has(slot)` on tables and objects.
  `RawObject::generations` and `LentObject::generations` count the
  generations an object's table declares.
- **`guatiao-source-julia`: Julia packages served to a host in any
  language.** A source file (`crates/guatiao-source-julia`, not published)
  that opens libjulia at run time and serves packages written with the Julia
  binding's `@provider`, described by `*.guatiao` manifests of type `julia`.
  Julia starts at the first library opened, runs once per process on a
  thread of its own, and a provider's slots are called from any host thread;
  a second Julia, a process already running Julia, no Julia found and a
  Julia built for another architecture are refused in words, and a package
  changed after it was loaded is refused with a note that its new version
  needs a new process. `julia` joins `guatiao_bridge::manifest::TYPES`, so
  the other sources pass over its manifests.
  `examples/julia_provider/jl_greeter.guatiao` serves the example package.
- **Code in a form's texts is drawn as code**: what stands between backticks
  in a help, a note or a reason in `guatiao_flutter`, told to a screen
  reader without them; `IntakeFormView(prose:)` for an app's own drawing.
- **`guatiao_flutter`'s forms for a product to put in place of its own.**
  `FormModel.check()` answers whether the value may be saved, field by
  field; `shownValue()` leaves hidden fields out; a held secret can be
  cleared and kept again; an entry of a list of groups moves up and down.
  Every text comes from a `FormWords` the app may replace. The view takes
  a `fieldBuilder` and a `frame` over a `FormFieldSlot` (the control still
  tells a screen reader its texts), `notes`, `unsetChoice`, `onSubmitted` and
  choices with `details`; `choicesFor` takes the slot in place of a
  format.
- **`guatiao_flutter`'s forms take parts whose schema depends on another
  field.** `FormModel(partFor:)` asks the app, for each shown field, for
  the part drawn there: a provider's settings by the provider chosen, ready
  with its schema (as the field's value, or `beside` it in its holder),
  being asked for (no input; `check()` reports it) or not to be had (no
  input; written back untouched). What a field holds belongs to the part's
  `id`: another `id` shows empty or as left earlier, and nothing, a secret
  least of all, passes between them; parts per entry of lists and maps of
  groups, and a part in a part. `FormModel(held:)` names values a host
  keeps and the form may not show, which `value(placeholder:)` writes as
  the placeholder `unredact` puts back. `FormFieldSlot.holder` is the
  record for a member of the record.
- **`guatiao_flutter`'s forms let the app draw an entry and begin it.**
  `IntakeFormView(entryBuilder:)` draws each entry of a list or a map of
  groups from a `FormEntrySlot` (its members' controls by key, the folded
  ones apart, its reason and lock, its move and remove callbacks and the
  form's own buttons), and an entry keeps its controls' state and focus
  when it moves or one before it is removed; `newEntry` answers what an
  added entry begins with. `FieldText.unset` names a field holding nothing
  wherever the form says so, in place of its default's text too. A widget
  key naming a path is found by `find.byKey` but is no longer a `ValueKey`.
- **`guatiao_flutter` draws one-or-many `anyOf` fields as a list control,
  masks secret list entries, and protects held lists in unhandled unions.**
  `FieldSchema.oneOrManyArm` recognizes an `anyOf` of one single-value arm
  and one `array` arm (null aside, in either order, with `minItems` at most
  1) whose `items` accept that kind; `IntakeFormView` draws it as the list
  control over `items` (for texts, numbers, `enum`, `format`, `pattern`, and
  widget hints). Opening an untouched `["a"]` writes nothing, an edited
  one-entry list becomes the value itself, two or more become a list, and an
  emptied list writes `[]`. Sensitive lists mask every entry; any other
  `anyOf` with an array arm that no control fits keeps a held list
  read-only rather than drawing a text field over it.
- **Dart's core package exposes `validate(schema, value)`** on the VM and
  the web, returning `null` when the schema accepts the value or the
  library's refusal map (`key`, `known` or `expected`, `message`) without
  quoting the refused value.
- **Dart writes a kind whose slot is named like a remote's own member or a
  keyword**: `size` is `size_` in the class, `size` in the table. The
  Dart package also exports `wireToDartStrict`.
- **A slot of an object kind may lend records: `&mut [R]`.** `#[derive(RecordLayout)]`
  on a `repr(C)` struct of fixed-size integers, `usize`, `isize`, floats,
  raw pointers, `Option` of an `extern "C"` function, arrays and other
  records (or a `repr(transparent)` wrapper over one) states its shape and
  computes `RecordLayout::LAYOUT`; `unsafe impl Record` promises every value
  safe code makes may cross. `#[guatiao::kind(object, records(R = 0x...))]`
  writes the layout into the kind, checked at compile time against the
  derived one (the error names the right number), and the floor hash
  spells the slot `&mut[R#xxxxxxxx]`. C passes `guatiao_records_<R> { ptr,
  len }`, checked for alignment and length on entry; nothing is allocated
  or copied per record. A kind's description writes the argument as
  `{"type": "records", "record": "R", "layout": N}`.
  `examples/record_kind` declares one, `examples/record_words` and
  `record_kind/c/record_words.c` serve it, and `examples/record_host`
  calls them from Rust and from C.
- **Only Rust and C carry a kind lending records, and every other side
  says so by name.** `KindDescription::only_rust_and_c()` is the sentence
  ("slot `pull` takes records (`Unit`), which only Rust and C carry"; a
  kind opening an object of one: "`converter` opens a `run`: ..."), and
  `KindDescription::carry_refusals` marks the openers among kinds read one
  by one, as `document` does. Tables built at run time refuse such a kind
  (`TableError::OnlyRustAndC`), so do guatiao-bridge's `Kinds`, and a
  remote server leaves it out of its catalog. Python's `kinds_of()` and
  Node's `kindsOf()` raise on reaching one, and their generators, Dart's
  and Fortran's write a comment in its place; Go's `guatiao-kind` refuses
  it; Julia's, R's and MATLAB's readers warn and leave it out; C++'s kind
  check fails. The description's other kinds are read as before.
- **guatiao-libffi's `gate`: a served function any thread may call.**
  `guatiao_gate.h` (`guatiao_gate_new`, `_wrap`, `_run`, `_enter`,
  `_leave`, `_close`) puts a function in front of one only a home may run
  (a Dart isolate): on the home it calls straight through; from another
  thread it posts the call home and waits for its answer, up to a timeout
  for the home to take it; once the home has stayed inside one call out
  for the gate's grace, or the gate is closed, it refuses with `BUSY` (false for a bool),
  except a `void(ctx)` destroy, which is posted and runs once home is
  free. A signature is written in letters (`u(p{pz}p)`); a malformed one
  is refused with NULL. `myapp` carries it with its `gate` feature.
- **`#[map(rest)]`: one field takes the keys no other field declares.** On a
  struct's or an enum variant's field of a string-keyed map type
  (`guatiao::Map`, `BTreeMap<String, T>`), the derives read it from the keys
  left once every declared key, every `flatten` member's keys and the enum's
  tag are taken out (a `Map` keeps their order), write its keys after the
  declared ones (a clash is `ValueError::DuplicateKey`), and make the
  struct's or the arm's `additionalProperties` the map's value kind; an error
  inside one of its entries names the key itself. Refused beside
  `deny_unknown_fields`, `rename`, `default`, `skip`, `with`, `flatten`,
  `as_text`, `none` and `skip_serializing_if`, on an `Option`, a tuple or a
  `transparent` struct, and twice in one struct or variant.
- **Fortran kind modules carry a `value` lent or handed over.**
  `guatiao-kind` no longer refuses a slot taking a whole `guatiao_value *`
  that is lent (`"pass": "lent"`) or handed over (`"pass": "taken"`): a
  served method receives a writable `guatiao_value` over the node, written
  back with `guatiao_end_lent_value`, or one it owns, moved in by
  `guatiao_taken_value`; a remote lends the node through
  `guatiao_lend_tree` and hands it over through `guatiao_hand_over`, both
  with `GUATIAO_TAG_ABSENT`, which now means a value of any kind.
- **Lua: a table handed to a provider is called from the provider's own
  thread.** A Lua host (the `guatiao` module, or Lua inside
  `guatiao-source-lua`) that hands a slot a table of an object kind's
  methods had it refused `GUATIAO_ERR_INTERNAL` when the provider called it
  from a thread of its own, such as a Lua library behind the source. While
  the host's thread is inside a call to a provider, the thread the provider
  calls from now runs the table and hands the interpreter back; a call made
  when the host's thread is in no call is refused `GUATIAO_ERR_BUSY` at
  once, naming why, and a call that waits more than five seconds for
  another thread's call is too. A handle may be called again from inside
  a table it is serving.
- **Dart: typed clients over a remote link.** `dart run guatiao:kind
  DOCUMENT -o FILE --remote FILE` also writes a `<Kind>Client` per kind
  (a method per slot, each a `Future`) over `package:guatiao/remote.dart`,
  with no `dart:ffi`, for a page or any program calling a server's
  providers; `KindClient` and `ObjectClient` are exported there.
- **A registry load keeps the foreign loader's typed error.** On a
  statically linked Linux host, a start the foreign loader refuses (it runs
  with other settings, the file named as `ld.so` is no dynamic linker) is
  `LoadError::Foreign { path, error: foreign::Error }`, the error also its
  `source()`, where it was a `LoadError::Open` holding the loader's text. A
  caller matches `Error::AlreadyStarted` or `Error::NotALinker` instead of
  the wording, which is as it was. `LoadError` is `#[non_exhaustive]`, and
  the variant exists only where `library::foreign` does.
- **`ProviderError` has a constructor and a predicate per status.**
  `ProviderError::unsupported(msg)`, `not_found`, `bad_value`, `busy`,
  `gone`, `refused` and `internal` build one, and `is_unsupported()` and
  the other six read the status back.
- **A `Timestamp` converts to and from a `DateTime` and a `Date`, read as
  UTC.** `Timestamp::to_utc()` and `date_utc()`, `DateTime::to_timestamp()`
  and `Date::to_timestamp()` (midnight), with `From<Timestamp> for
  DateTime` and `From<DateTime> for Timestamp`; every one is total, the
  two cover the same years.
- **Dart: value classes from a schema.** `dart run guatiao:kind types
  SCHEMA -o FILE` writes, from the JSON Schema a type's `Schema` derive
  renders, a class per object, an enum per choice of texts and a sealed
  class per variant, each reading itself from a `Value` (`fromValue`,
  strict, refusing a missing field or a wrong kind with its path) and
  writing itself back (`toValue`), with `==` and `hashCode`. A record or a
  variant's arm that leaves its keys open (`additionalProperties` `true` or
  a schema beside `properties`) keeps them in a map, `openKeys`, read and
  written back; writing one that names the tag or a declared key is refused.
  An IP address is its text, and an untagged choice of several kinds is
  `Object?`, read and written as it is, unless every choice makes one Dart
  type. `toString` prints nothing marked secret, in a list or a map either.
  A construct with no Dart type (a tuple) is refused naming where. Files
  written before stay valid. Plain Dart, on the web too.
- **`schema::unredact`, the write-back half of `redact`.** A form that
  showed a value through `redact` returns the placeholder wherever the
  person left a secret alone; `unredact(schema, &submitted, &stored,
  placeholder)` (and `unredact_in`) answers `submitted` with each secret
  position holding the placeholder replaced by the value at the same
  position in `stored`, paired by object key, list index and a variant's
  selected arm. A retyped secret is kept; a placeholder with nothing
  stored under it is the new `ValueError::Unpaired`. From C,
  `guatiao_schema_unredact`; every binding that has `redact` has
  `unredact` beside it (`guatiao.unredact` in Python and MATLAB, `unredact`
  in Node, Dart, Julia and R, `Unredact` in Go, `guatiao::unredact` in C++,
  `guatiao_unredact` in Fortran).
- **guatiao-serde's `anycfg` feature registers its formats into your
  anycfg.** `guatiao_serde::anycfg::register(&mut formats, Presentation::new())`
  adds `toml`, `json` and `yaml` (`yml` too), each only when the build has
  it, as readers and writers over a value, into an `anycfg::Formats<Value>`
  you own; the extensions beyond those, a `.cfg` first line, a marker, the
  default format and the limits stay yours. A refusal carries the parser's
  line and column and its words, never an excerpt of the document, and a
  repeated key reads `duplicate key` in every format. guatiao-bridge, the
  remote server and the greeter host read their files this way.
- **`Registry::remove_peer(&other)` takes a peer back.** It answers whether
  `other` was a peer; from the next lookup, every host the registry handed
  out, scoped ones included, stops finding the peer's providers and a key it
  shadowed falls through to the next peer. Answers already pinned and calls
  in flight are untouched, and the peer keeps answering for any registry
  that still holds it.
- **Node, Go, Julia, R, MATLAB and Octave, Fortran and C++ keep secrets in
  the wiping allocator and honour a slot's `"sensitive": true`.** Each
  binding builds a secret in the library's wiping allocator, tells whether
  a tree lives there, prints it as `[sensitive]`, reads it through a
  read-only view of its own bytes, overwrites a tree on demand, and names
  the wiping allocator in the carrier of a sensitive slot, answering a
  value kept there (a text answer included, never a language string) and
  building a provider's answer there. The mark is not hashed.
  - Node: `wipingAlloc()`, `Ref.isSensitive`, `util.inspect` and
    `toString()` showing `[sensitive]`, `Ref.reveal(fn)` (a `RevealedBytes`;
    changes, closes, wipes, hand-overs and lends are refused while it runs,
    and it is refused while the value is lent) and `Value.wipe()`; a slot is
    marked with `slot().sensitive()`, `@sensitive` or `SensitiveText` in an
    interface, or `sensitive: true` in `kind()` and descriptions, and its
    answer is a `Value` (`SensitiveText` on the interface).
  - Go: `WipingAlloc()`, `IsSensitive()`, `String()` and Go-syntax
    formatting showing `[sensitive]`, `Value.Reveal(func(*RevealedBytes))`
    (valid only inside the callback) and `Wipe()`; a slot is marked with
    `//guatiao:sensitive` and its answer is a `*Value`. `Close()` and
    `Wipe()` return `ErrBusy` while a value is revealed or in use by a
    call, and one value cannot be lent twice, or lent and borrowed, in one
    call.
  - Julia: `wiping_alloc()`, `is_sensitive`, `show` printing `[sensitive]`,
    `reveal(f, n)`, `wipe!` and `@sensitive` on a `@kind` slot.
  - R: `wiping_alloc()`, `is_sensitive()`, `print`, `format` and `str`
    showing `[sensitive]`, `reveal(x, f)` (a read-only `guatiao_revealed`;
    every element read answers an unwiped R raw vector; `close`, `wipe`,
    changes, hand-overs and lends refuse `Busy` while it runs and while a
    call borrows the value), `wipe()` and `sensitive = TRUE` on `method()`
    (`"sensitive": true` in `kinds_of()`).
  - MATLAB and Octave: `guatiao.wiping_alloc()`, `Tree.is_sensitive()`,
    `disp` showing `[sensitive]`, `Tree.reveal(fn)` with
    `guatiao.RevealedBytes` (`length()` and `at(idx)` copy none or one
    byte), `Value.wipe()`, `guatiao.slot(..., 'Sensitive', true)` (kept by
    `guatiao.write_kinds`) and `guatiao.Allocator.counting().zeroed()`.
  - Fortran: `guatiao_wiping_alloc()`, `is_sensitive()`, `wipe()` and
    `reveal(proc)` on `guatiao_value`, and `"sensitive": true` in
    `guatiao-kind` (the wiping allocator in carriers, and a sensitive `text`
    answered as a `guatiao_value`). A sensitive answer a provider replaced
    is moved into the wiping allocator when nothing else holds it.
  - C++: `guatiao::wiping_alloc()`, `is_sensitive()`, `operator<<` printing
    `[sensitive]`, `reveal(f)` and `try_reveal(f)` (a `revealed` span that
    cannot be copied, moved or returned; on its thread every write, `wipe()`
    and hand-over to a slot is refused while `f` runs), `wipe()` on
    `value`, `map` and `list`, an `item` that zeroes its buffers when
    destroyed, assigned over or moved from, and `required_sensitive` and
    `optional_sensitive` in `GUATIAO_KIND`, `GUATIAO_OBJECT_KIND` and
    `guatiao_check_kinds` (a `std::string` slot answers as
    `guatiao::value`; the caller's copy of a refusal's words is a plain
    `std::string`).
- **`undescribed_kinds(document, served)` names the kinds a provider serves
  that a kind description document leaves out.** `served` is a provider
  type's `ProviderDecl::KINDS` or a loaded provider's `kinds()`; a test of a
  crate that commits a document asserts the answer is empty.
- **A kind crate exports its starting kinds as `pub const KINDS: &[Describe]`.**
  `greeter_kind`, `guatiao-channel` and `channel_echo_kind` do, beside their
  traits; a consumer writes `kind_document(my_kinds::KINDS)`, and a document
  across crates passes each crate's `KINDS`. `guatiao_channel::KINDS` is new
  public API.
- **`Kind::describe` is public and documented as the way to write a kind
  description document.** `kind_document(&[<dyn K as Kind>::describe, ..])`
  lists a crate's own kinds and adds every object kind they reach, from any
  crate, each once; a hand list of foreign kinds is not needed.
- **The Python, Node, Dart, C++ and Lua bindings read a source file's
  settings schema.** `Registry.source_file_settings(path)` (Python),
  `sourceFileSettings(path)` (Node, Dart), `source_file_settings(path)`
  (C++, Lua) answer the schema a source file declares, with the registry's
  `import_dirs`, without mapping the file; a refusal maps as the binding
  maps the status.
- **Go, Julia, R, MATLAB and Octave, and Fortran answer a source file's
  settings schema.** `Registry.SourceFileSettings` (Go),
  `source_file_settings` (Julia, R, MATLAB and Octave, Fortran) answer the
  schema of a source file without mapping it, refusing as the C call does.
- **A source file declares the settings it accepts, readable before it is
  mapped.** A source file exports the data symbol
  `guatiao_source_settings`: its settings as a JSON Schema, UTF-8 text ended
  by a NUL, at most 64 KiB. `Registry::source_file_settings` and
  `guatiao_registry_source_file_settings` answer it as a schema value, with
  the registry's own `import_dirs` added (a schema declaring `import_dirs`
  is refused: the key is the registry's), reading the file as data (from
  the bytes the check saw under a `Verify`) and running nothing.
  `add_source_file` checks its configuration against it **before it maps
  the file**, so a configuration that does not fit runs none of the
  file's code (`SourceError::Invalid`, `GUATIAO_ERR_BAD_VALUE`; a
  declaration that cannot be used is `SourceError::Settings`), and each
  setting the configuration gives at other than its schema default is
  told as a note with the source's first refresh: `<path> = <value>
  (default: <default>)`, with `{"setting", "value", "default"}` as its
  detail (a secret's value is `[secret]`). A file with no such symbol
  is refused (`SourceError::Settings`, "declares no settings"). The C
  test sources declare their settings.
- **`guatiao::source!` takes the settings as a type.**
  `source!(serves = "..", settings = T, make = f)` (`T`: `Schema` and
  `FromValue`) exports `T`'s schema as `guatiao_source_settings`, built in
  from the committed `include/<serves>.settings.json` (start it as `{}`),
  checks the configuration against it again in the entry and hands `f` a `T`.
  The macro writes a test that fails when the committed file is not `T`'s
  schema; `GUATIAO_WRITE_HEADER=1` writes it. `examples/source_library`
  declares `ShelfSettings`.
- **Each bridge source declares its settings.** The JavaScript, Lua, Rhai,
  WebAssembly and Python sources export their settings as a schema a host
  reads before it maps the file (`include/<serves>.settings.json`, each
  with a test that it is current): `dirs`, `manifests`, `kinds` and
  `limits`, and for Python `paths`, `isolation` and `home`. Where a setting
  states what it does in its description (what is found under `dirs`,
  `manifests`, and Python's `paths` and `home` runs as code in the
  source); the registry tells a host that gives a setting at other than
  its default. `guatiao-bridge` gains `BridgeSettings<S>`
  (the shared keys with the engine's own `S` beside them), `LimitsSettings`,
  `NoSettings` and `BridgeSettings::from_map`.
- **The remote source declares its settings.** `RemoteSettings` is the
  schema committed as `crates/guatiao-source-remote/include/remote.settings.json`:
  `security` a choice, `key` and `token` sensitive, `pins` fingerprints,
  `policy` an open map, the numbers with their defaults, each field saying
  what it does, so a host tells them before it runs the source.
- **A provider served over a remote link is built from a configuration.**
  The remote protocol gains INSTANTIATE (`0x07`: a call number, a table of
  the provider and a configuration), answered by the objects the new
  instance is held as, one for each kind the provider serves. The server
  checks the configuration against the provider's schema, builds one
  instance, and destroys it, once, when its last object is released or the
  link ends; the catalog says whether a provider builds instances (`create`,
  `config`, `only_instances`). On the host, a `RemoteSource` offer of such a
  provider answers `builds_instances()` truly and `Offer::instantiate` sends
  the frame (a `Link` also offers `instantiate` and `release` by number).
  A configuration that carries a secret is encoded in one block and
  overwritten once written, decoded on the server into the wiping allocator
  with its frame overwritten, and a refusal quoting it is sent as a secret.
  The Rust, C test, Dart and TypeScript codecs encode and decode the frame
  against shared vectors; the Dart and TypeScript clients do not build
  instances yet. The protocol's version byte stays 1: nothing has been
  published that speaks the earlier one. `DescribedRemote::sibling` serves
  another kind of an instance a provider built, and
  `ProviderView::has_default_instance` is public.
- **A secret written to a document, or read from one, leaves no unwiped
  copy of its own.** `guatiao-serde`'s `text::{json,toml,yaml}::to_text`
  (and `to_text_of`, `to_text_pretty*` for JSON) write a document into a
  `Text` through an allocator; into `Alloc::wiping()`, or under the new
  `Presentation::wiping()` (`wipes()` reads it back), it is written into a
  block of exactly its length that is overwritten once the `Text` holds it.
  JSON is written by `serde_json` that way; TOML and YAML by this crate, since
  their format crates keep intermediate strings it cannot reach, so such a
  TOML document is `key = value` lines holding inline tables and such a YAML
  one is flow style, and each reads back as the same value. The C emit, wire
  and walker writers do it for a wiping allocator and for a tree that
  `is_sensitive()`. Readers building through the wiping allocator overwrite the
  owned strings, keys and decoded bytes they hold, the keys they track to
  refuse a repeat, and `TreeSink`'s pending map key. A string with an escape in
  it is still unescaped in a buffer the format crate frees unwiped. New
  `Error::Alloc` for an allocator that refused the document.
- **`SchemaDoc` types `anyOf`, and tells an empty `properties` from none.**
  `any_of`, `any_of_mut`, `set_any_of` and `remove_any_of` read and edit a
  union's arms as schemas (an `anyOf` that is not a list of schemas is carried
  as it was), and `declares_properties` says whether the document has a
  `properties` keyword, which `properties()` cannot tell from `{}`.

- **`FieldRef::format` and `FieldRef::declared_type`.** `format` reads the
  keyword on any field (an integer, a real or an object, not only a string),
  and `declared_type` names the one non-null type a field's `type` declares,
  so `{"enum": [..]}` is told from `{"type": "string", "enum": [..]}`.

- **One text spelling per kind, and a check for a whole flat store.**
  `schema::validate::text_for` writes a value as the text its field spells it
  as (a number as written, bytes as padded standard base64, an open value as
  compact JSON) and `schema::validate::read_text` reads a text by its field's
  kind, so the writer, the reader and `validate_text` cannot drift. The C
  function `guatiao_intake_validate_texts` checks a store of text the way
  `unflatten` reads it and answers the error map `guatiao_schema_validate`
  does, keyed by the store key (`agent[1].port`); Python gains
  `validate_texts` and Dart `validateTexts`. `docs/encodings.md` ("A value as
  text", "A value in a flat store") states the grammar, and
  `crates/guatiao-intake/tests/vectors/flat.json` holds the vectors the Rust
  crate, Python and Dart read.

- **`#[map(default)]` on a struct.** Each field that names no default of its
  own is read from the struct's `Default` when its key is absent, and the
  schema's `default` for it is the same value, so a hand-written `Default` is
  the one home of a struct's defaults. A field's own `default` wins; an
  `Option<T>`, a `skip` and a `flatten` field are left as they were.
- **Verified loading: a host's own check over exactly the bytes mapped.**
  `Registry::set_verify(Some(Verify::new(Placement::Held, check)))` reads
  every file the registry opens once, hashes it with SHA-256, shows it to
  `check` as `Checked { path, bytes, sha256, role }`, and maps those same
  bytes, never reopening the path: on Windows the file is held open,
  writable, deletable and renamable by no one, until its library is
  unloaded; on Linux the bytes go into a sealed anonymous file mapped
  through `/proc/self/fd`. A refusal is `LoadError::Refused` with the
  digest, and nothing of the file is mapped or run. `load_file`, scans,
  watched directories and `add_source_file` (as `Role::Source`, refused as
  `SourceError::CheckRefused`) all go through it; `Loaded::verified()`
  reports the digest and the allowances that applied, and `Loaded::digest()`
  answers it without opening the file again. Every check is on by default; a
  host accepts a case with `Verify::allow(Allowance::Unheld)` (a file that
  cannot be held) or `Allowance::ChangedDeclaration` (a scanned file whose
  bytes declare otherwise than its probe showed), and what could not be
  verified is `LoadError::Unverifiable` naming the allowance that would
  accept it;
  so is a Windows file whose path a module of another file already answers
  for (one loaded from that path earlier and replaced since).
  Off by default: a registry without a `Verify` reads and hashes nothing.
  From C, `guatiao_registry_set_verify` with a `guatiao_verify` (placement,
  `allow` bits, `ctx`, `check`, `release`); a load report gains `"verified"`,
  and a refusal `"digest"`. A held file outside Windows and Linux is
  answered `Unsupported`; `Placement::Copy(dir)` is offered everywhere: the
  bytes read are kept at `<dir>/<hex>/<name>`, named by their SHA-256,
  reused by a later load of the same bytes in any process
  (`Verified::reused`) and replaced when they do not match their name, and
  removed only by the host through `library::verified::copies`,
  `remove_copies` and `remove_unfinished` (what a writer that died left
  half written; C `guatiao_verified_copies`, `guatiao_verified_remove`,
  `guatiao_verified_remove_unfinished`), none of which follows a link or a
  junction. The copy directory is strictly one only the host's account can
  change, on unix with every directory above it, on Windows by its owner
  and access list, and never a link or a junction where a digest directory
  goes; `Allowance::SharedCopyDir` admits another, and `CopyByPath` a copy
  mapped by its path. A reused copy another account may write is replaced.
  On Windows the
  libraries a file imports that the registry maps first, from a source
  file's `import_dirs` or from `PATH` under the import search `path`, are
  held, shown to the check as `Role::Import` (C `GUATIAO_ROLE_IMPORT`) and
  mapped where they lie; every one is checked before the first is mapped,
  and a refused one is `LoadError::Refused` naming it. The check runs on
  whichever thread reads a file, two at once, and a source's own file may
  be read after the load returned, on the source's thread, so the last
  copy of the setting (C: `release`) may go there, after `set_verify`
  returned. `Verify::on_this_thread()` (C `GUATIAO_VERIFY_SAME_THREAD` in
  the appended `guatiao_verify.flags`) refuses a read on any other thread
  without calling the check. A file that is not a regular file is refused
  unread, and relative paths are made absolute before they are shown or
  kept. `docs/index.md` lists what the check does not cover.
- **A library's own files read through its host.** `Host::read_file` (the
  `read_file` slot appended to `guatiao_host_services`) reads a file whole;
  under the registry's `Verify` the bytes are shown to the check as
  `Role::File` (C `GUATIAO_ROLE_FILE`) first, and a refusal is the new
  status `GUATIAO_ERR_REFUSED` (15) with the check's words;
  `Host::checks_files()` (the slot with a null `out`) asks whether the host
  checks. guatiao-source-py
  does the same for a library written in Python: a finder first on `sys.meta_path`
  serves the modules found under the library's own `paths` (by where they
  were found, a link included) from the bytes the host's `read_file`
  answers, compiled from them or, for a sourceless `.pyc`, unmarshalled (no
  `.pyc` written), so a refused module never executes, and refuses a
  compiled extension module or a zip there while the host checks; the
  standard library, site-packages and the source's own
  `paths` are not covered (`docs/python.md`). guatiao-bridge's
  sources read every manifest and kind document this way, and the Rhai,
  JavaScript, Lua and WebAssembly sources every script, imported module
  and module file (`Manifest::read_file`), so the bytes checked are the
  bytes run; a refused file leaves its library unloaded, the refresh
  reporting the check's words (`BridgeError::Refused`). Every binding names
  the new status (`CheckRefused`; C++ `status::refused`).
- **Every binding takes a registry's check.** Python `Registry.set_verify`,
  Dart `setVerify`, Node `setVerify`, Go `SetVerify`, C++ `set_verify`, Julia
  `set_verify!`, R `set_verify`, MATLAB and Octave `set_verify`, Fortran
  `set_verify` and Lua `set_verify` show every file the registry opens to a
  function of the host's language as its role, path, exact bytes and SHA-256
  (a `Checked`, a struct, a list or a table, by idiom); accepting maps it and
  refusing maps and runs nothing. Each takes the placement (held or a copy
  in a directory) and the allowances it gives, and a load's report names the
  digest and `allowances`. A check accepts only by its language's `true`
  where the language is dynamic (Python, Node, Julia, R, MATLAB, Octave,
  Lua): any other answer refuses, saying what it was. Dart, Node, R,
  MATLAB, Octave and Lua bind their check to the host's thread, so a file
  a script source reads on its own thread is refused there in words; the
  others' checks run on the reading thread. The binding's callback state
  lives until the core releases it. The Python binding's `Registry`,
  `Placement`, `Allowance`, `Role` and `Checked`, and the other bindings'
  equivalents, are documented in each binding's `AGENTS.md` and language page.

- **Registries that answer for each other.** `Registry::add_peer(&other)`
  makes the hosts a registry hands to its libraries answer from `other`'s
  providers too, after its own, under the host's scope, so a script library
  one registry loaded reaches the providers another holds. Nothing is
  copied; a peer that is gone answers nothing.

- **A walk over a value's string leaves with their paths.**
  `guatiao_intake::path::visit_texts` calls a closure with each string and
  the path that names it, and `path::map_texts` replaces the ones the closure
  answers for, in place, for masking a secret wherever it sits or scanning
  text for hidden characters. The path is written in the path grammar, so it
  parses with `path::parse` and reaches the leaf again through `path::get`;
  the walk is iterative.

- **An owned, editable schema, and `x-` keys on a derived field.**
  `guatiao::schema::SchemaDoc` holds a schema as a tree of its own, read from
  a derived type (`SchemaDoc::of::<T>()`), a kind builder or a `SchemaRef`:
  remove or add a property, set or clear `required`, set `writeOnly`,
  `readOnly`, `deprecated` or `x-sensitive`, add an `x-` annotation, reach a
  nested property or a list's `items`, and write it back as a value. Every
  keyword it has no typed view of passes through as a named extra, in order,
  so reading and writing an unedited schema changes nothing. `KindBuilder`
  now implements `Extras` and has `option(key, value)` and `write_only()`
  (`FieldBuilder` has `write_only()`), and `#[derive(Schema)]` takes
  `#[schema(write_only)]` and `#[schema(annotate("x-key", <expr>))]`, so a
  consumer no longer edits a schema value by hand to add `x-provides`.

- **A guatiao value inside a serde type.** `guatiao_serde::SerdeValue`
  wraps a `Value` and implements `Serialize` and `Deserialize`, so a
  `#[derive(Serialize, Deserialize)]` type can hold a setting whose shape
  only a provider knows, and read it into the provider's struct with
  `SerdeValue::read::<T: FromValue>()`, an error naming the failing member.
  It is a wrapper in `guatiao-serde` rather than an impl on `Value` because
  the core takes no serde dependency and a writer's policy and an allocator
  live here. Integers stay integers, floats floats, bytes survive in every
  format (native in MessagePack, a data URI in text formats), and a map keeps
  its key order; a number wider than `i64`/`u64` goes through an `f64`.

- **A library written in Python, JavaScript or TypeScript asks its host for
  providers.** The core already let a library list the providers its host
  has loaded, find one by key and call it (`Host::list`, `Host::get`, pinned
  through the host's services); the script sources and bindings now carry that
  to script code. Python: `guatiao.host` with `providers(kind)`, `get(key)`
  and `bind(view, KindClass)`; JavaScript: `guatiao/host` with
  `providers(kind)`, `get(key)` and `bind(view, kind)` in `guatiao-source-js`
  and in the Node binding; a view holds the host's pin on its provider's
  library until it is dropped. `guatiao-bridge`'s `Engine` has a `host`
  method, told the host just before each library opens. As in the core, a
  lookup while a library loads sees only the libraries registered before it.

- **A host scoped to the kinds a library may reach.** `Registry::host()`
  answers from every provider the registry holds, which suits a host that
  trusts every library. `Registry::host_scoped(&[kinds])` (C:
  `guatiao_registry_host_scoped`) is a host that sees only the providers all
  of whose kinds are listed: `get` of any other key answers `NOT_FOUND` as an
  unknown key does, and `list` of any other kind is empty.
  `Registry::scope_source(name, &[kinds])` (C: `guatiao_registry_scope_source`)
  opens every library of a source with such a host, for the library's whole
  life. The application names the kinds; nothing is read from a manifest. A
  source with no scope is as before. `SourceError` has a new `Unknown`
  variant. Fixed with it: `guatiao-source-js` answered every library's
  `guatiao/host` from the host of the library opened last; each library now
  keeps its own.

- **A source and an offline override for the Dart packages' build hook.** The
  `source` user define names a guatiao checkout to build the native crate
  from, and `offline: true` runs cargo with `--offline`, so a machine that
  cannot reach the registry (or lags it) builds the Flutter and Dart packages.

- **A reveal toggle on the writable secret box.** A sensitive writable text
  field (and a sensitive map entry) in `guatiao_flutter`'s form has the eye the
  read-only secret view has; it shows only what is typed in the box, never a
  held secret.


- **A library that registers nothing is an error.** A library that loaded but
  listed no providers (a crate that never called `providers!`) was
  indistinguishable from a healthy one; `load_file`, `register_entry` and the
  scans now refuse it as `LoadError::Empty`, and the C `load` answers
  `{"failed": ..}`.

- **`providers!(no_entry; ..)`: two provider crates link into one binary.**
  The entry symbol and the declaration `providers!` writes are exported
  under fixed names, so an executable (or a test binary) that linked two crates
  calling it failed to link (`LNK2005` on MSVC, a duplicate symbol under lld).
  `no_entry;` first writes the same items unexported; a crate that is both a
  `cdylib` and an `rlib` chooses it with a feature of its own.

- **`static-dlopen`: a statically linked Linux host loads native libraries.**
  A static host (a musl build) has no dynamic linker. With this feature, which
  `load` turns on, the registry loads through the system's own instead:
  `Registry::load_file`, the scans and a watched directory map the system
  `ld.so`, hand it a program written in memory (headers and tables, no code)
  naming the system C library, and open libraries and run their code on
  threads that C library made, so neither C library ever runs on the other's
  thread state. A static host does this by itself; `Registry::set_dlopen`
  (`Dlopen::{Auto, System, Foreign}`) forces either loader, and
  `Registry::set_foreign_settings` sets how the foreign one starts. Calls into
  a library hop to a foreign worker through a stub; calls a library makes into
  the host (a kind's or an object's slots, the allocators, the host's
  services) come back to the host thread waiting on it, or, from a thread the
  library started, to a host thread kept for that. `library::foreign` holds the
  loader itself (`Foreign`, `Library`, `Settings`): workers block asynchronous
  signals, the program break is fenced, every bound is a setting and every
  check a default the host may change. No C compiler or linker is involved;
  the program asks for GLIBC_2.2.5 (2.3.3 for `dladdr1`) on x86_64 and
  GLIBC_2.17 on aarch64. Linux on x86_64 and aarch64; elsewhere the feature
  compiles to nothing. A host that wants the platform's loader alone names
  the new `loader` feature instead of `load`.

- **`guatiao_bridge::yield_calls()` and `yieldCalls()` in JavaScript.** A call
  into a pinned engine (QuickJS, Lua, Rhai) holds the engine's one thread, so a
  script that waits for long, a loop looking at a program until it ends, held
  every other call, a `cancel` of what it waited for among them. A call that
  calls `yield_calls()` between looks runs the calls queued behind it now, each
  inside it and to its end, and learns how many ran; guatiao-source-js hands it
  to scripts as `yieldCalls` from `guatiao`. Opening and closing libraries still
  wait for no call to be open. A script that never calls it runs as before.
  The Python source needed no change: a call waiting on its host has let the GIL
  go, which `crates/guatiao-source-py/tests/waiting.rs` holds.

- **`KindBuilder::nullable` and `KindBuilder::sensitive`.** A kind built by hand
  can accept null as well, as an `Option` does, and can be marked a secret
  (`writeOnly` and `x-sensitive`) when it is not a field's own: a list's items,
  a map's values, a type that is a secret by itself.
- **`guatiao-builder`, guatiao's side of coqui-builder.** A schema, a value, a
  filled `Partial` and a checked profile made from the description of a struct
  built field by field: `schema`, `kind_in`, `to_value`, `from_value`,
  `ValueSource` and `ValueView` for coqui-builder's `Source` and `Inspect`,
  `form_source` for a form's flat store, `Described<T>` and `with_module!` to hold
  such a type as a guatiao value, schema and field. A duration is a number of
  seconds or its text, and an untagged enum's text side is a string. Not
  published until coqui-builder is.
- **`#[map(default = <expr>, none = "text")]` and `#[map(as_text)]` per item.**
  An `Option<T>` field can write its `None` as a text (`"never"`) that reads
  back as `None`, with any other value read as `T`'s: the schema is `anyOf` the
  text and `T`'s kind, and `default` is the inner value. `#[map(as_text)]` on a
  `Vec<T>` or `Option<Vec<T>>` is a list of `Display` texts read with `FromStr`,
  a refusal naming the item's index. Both are new spellings; nothing written
  before changes. `crates/guatiao-derive/tests/vectors/attributes.json` holds
  the spellings and their meaning, and `tests/derive_meaning.rs` is rendered
  from it.
- **A value as one line of text, with no format library.** `Display` for
  `Value` in Rust, `guatiao_value_display` in C, `str(ref)` in Python and
  `ref.toString()` in Dart write a value as one line of text for a report or a
  log. Its form is not a contract and may change; today it is compact JSON
  form: bytes as a `data:;base64,` string, numbers as their own
  text, a map in its order, no spaces. It is what `guatiao-serde`'s JSON writer
  prints for the same value, which a test checks on the shared vectors in
  `tests/vectors/display.json`. Never parsed: a node in the wiping
  allocator prints `[sensitive]`, an absent node `absent`, an unknown tag
  `<unknown tag N>`, text, a number or a map key that is not UTF-8
  `<not utf-8>`, a number outside JSON's grammar `<not a number>`, and a node
  `GUATIAO_MAX_DEPTH` levels down `...`, all bare and never quoted, so the line is
  valid JSON exactly when no placeholder appears. The text is in
  `docs/encodings.md`.
- **`schema::differences`: where a value differs from its schema's
  defaults, or from a baseline.** A walk over a value with its schema (the
  one `redact` makes) lists the key paths whose value differs, with the
  value and the default there: `waiting.per_source`. A list, a tuple (a
  duration) and a variant that changed arm are each one place, never
  `x[0]`; a field left out reads as its default; a changed secret is
  listed and shown only as the placeholder. `differences_value` answers it
  as a list of maps `{path, key, value, default}`, which is what
  `guatiao_schema_differences` in C, `guatiao.differences` in Python and
  `differences` in Dart return, run against the shared vectors in
  `tests/vectors/differences.json`. The shape is in `docs/encodings.md`.
- **`guatiao-channel`, a two-way stream of bytes as two object kinds.**
  `channel` (`send`, `close`) is what a host writes on and `channel_sink`
  (`receive`, `closed`) what the provider writes back on, handed in by the
  host; a provider kind of one's own starts a channel from a sink. Messages
  are bytes lent for the call. The rules are stated once, in the crate's
  `AGENTS.md` and header: back-pressure blocks, order is kept per
  direction, each side closes once with a `guatiao_status`, a `send` waiting
  when the host closes answers `GUATIAO_ERR_GONE`, and a provider's library
  stays mapped while a thread of its own is inside the sink. The header
  and the kinds' description are committed;
  `examples/channel_echo` is a provider keeping every rule, with the suite
  that checks them (and faults planted to show each test fails when its
  rule breaks), a C host, and echoes in Python, JavaScript (QuickJS and
  Node) and Lua.
- **`guatiao_flutter`, Flutter widgets for guatiao values**, at
  `bindings/dart/guatiao_flutter`: its first content is `IntakeFormView`,
  a form renderer over a schema and the guatiao_intake form it is shown
  with, with secrets masked, bytes through callbacks the app supplies, and
  fields or choices the person lacks greyed with a reason.
- **A kind slot takes a list borrowed, as it takes a map.**
  `#[guatiao::kind]` accepts a `&List` argument, a `const guatiao_list *`
  the callee reads for the call (null refused), its floor hash spelling it
  `&List`; a description says `"type": "list", "pass": "borrowed"`, which
  the library's reader and every binding take: Python's `LIST` and a
  `List` annotation, Node's `t.list` and `ListRef`, Dart's `ListRef`
  (`dart run guatiao:kind` writes it), Go's `ListRef` or a slice not
  marked `taken` (and `-header` on `const guatiao_list *`), Julia's
  `ListRef`, R's and MATLAB's `"list"`, the Fortran writer's
  `guatiao_borrowed_list`, C++'s `list_view`. The shared floor-hash
  vectors list it (`provider;sum(&List)->i64`, 2920396019); no existing
  kind's hash changes.
- **Lua providers built from a configuration, and asked whether they
  run; Lua hosts build them.** A provider table with a `config` (a JSON
  Schema as a table) and a `new` is built by any host's `instantiate`:
  `provider:new(config)` answers the instance table, whose functions
  serve the slots with it as `self`; `instances_only = true` offers no
  default instance; an `available` function answers `nil` or the reason
  it cannot run, each time a host asks. A Lua host gains
  `reg:create(key, kind, config)` (a handle over a new instance, or
  `nil, err`) and `reg:available(key)`. In Rust,
  `DescribedRemote::instantiate(view, caller, &config)` builds an
  instance of a provider for a kind bound at run time, released when the
  remote drops.
- **A JavaScript provider is built from a configuration under
  guatiao-source-js as under Node.** `static config` (an `s` schema, which
  `guatiao/provide` now gives) or `static configSchema` offers the
  provider with that schema; a host's instance is `new Class(config)`,
  its slots called on it and its `[Symbol.dispose]()` run when the host
  drops it, and the class is callable as itself only with `static
  default = true`.
- **A Rhai provider is built from a configuration and asked whether it
  runs.** A provider's map may declare `config` (a JSON Schema as a map),
  `create` (a function of the configuration answering the instance's
  state, `this` in its slots), `instances_only` and `available` (`()` or
  a reason); guatiao-source-rhai serves them as the provider's `create`,
  `destroy` and `available` slots, running `create` and `available` under
  the source's limits.
- **A source tells its host what is worth showing.** A note is neither a
  refusal nor a skip: `{"subject", "text", "detail"}`, words for a person
  and a map a program reads ([the encoding](https://boriken-dev.github.io/guatiao/encodings/#a-sources-note)).
  A source answers its notes after every listing (`Source::notes` in
  Rust, the `notes` slot of `guatiao_source_info` in C), and a refresh
  reports each the first time it appears: `Refreshed::notes` and `notes`
  in `guatiao_registry_refresh`'s answer, which every binding's
  `refresh` hands over as data. guatiao-bridge's `Engine::notes` is what a
  language bridge tells. guatiao-source-remote tells each TLS setting its
  policy has that differs from modern (what `RemoteSource::tls_differences()`
  lists),
  and `guatiao-remote-server` prints its sources' notes;
  guatiao-source-py tells when the environment reaches its interpreter
  (`isolation = "inherit"`, or a running interpreter it joined) and when
  `home` was not applied.
- **Every provider a host loaded, listed for a settings screen with none
  built.** `guatiao_registry_catalog(reg, alloc, &out)` lists each
  provider of every loaded library, best first, with what
  `guatiao_registry_providers` says plus `available` (asked now) and its
  `reason`, copies of its `config` schema and `meta`, `library_key`,
  `library_version` and the library file's `digest` (`sha256:` and hex)
  or a `digest_error` saying why there is none; no `create` slot is
  called, and the first call reads each library file in full on the
  calling thread. In Rust, `Registry::library_of(&provider)` names a
  provider's library and `Loaded::digest()` reads the SHA-256 of the
  file it was mapped from, answered only while the file at its path is
  still the one loaded, unchanged (its identity is recorded just before
  and after the mapping and checked before and after hashing; otherwise
  "the file changed since it was loaded"); `None` for a library from no
  file. guatiao-intake's `provider_form(schema, meta, alloc)` and
  `guatiao_intake_provider_form` answer the form a provider is shown
  with: its own under `meta["form"]`, else the one its schema implies,
  else nothing, skipping what is malformed. Python: `Registry.catalog()`
  and `guatiao_intake.provider_form`; Dart: `Registry.catalog()` and
  `providerForm`; Node: `Registry.catalog()` and `providerForm`; Go:
  `Registry.Catalog()` and `intake.ProviderForm`; Julia: `Guatiao.catalog`
  and `GuatiaoIntake.provider_form`; R: `reg$catalog()` and
  `intake_provider_form`; MATLAB and Octave: `Registry.catalog()` and
  `guatiao.intake.provider_form`; Fortran: `reg%catalog` and
  `guatiao_intake_provider_form`; C++: `registry::catalog()` and
  `intake::provider_form`. The `load` feature now pulls `sha2`, and
  `winapi-util` on Windows.
- **A source file's `import_dirs`.** The configuration given to
  `add_source_file` may hold `import_dirs`, a list of directories the
  registry takes for itself: on Windows, a library the file imports
  itself and the import search does not find beside it, beside the host
  or in the system directory is mapped from the first of them holding it,
  with what it forwards to beside it, under either import search. A
  non-Python host names the Python installation there, and the bridge's
  `python3.dll` and the `python3XX.dll` it forwards to load without
  `PATH`. A relative directory is the source file's. Anything but a list
  of text is `SourceError::Config` (`GUATIAO_ERR_BAD_VALUE`). A library
  mapped this way is the process's while the file is: a library loaded
  meanwhile that imports the same name binds to it. Ignored elsewhere.
- **guatiao-source-py: `isolation` and `home`.** How much the interpreter
  the bridge starts takes from outside its configuration: `shipped` (the
  default), `inherit` or `isolated`, and the installation it runs from
  (relative to the bridge file); see Changed for what the default now
  leaves out. `isolated` sets the module search path to exactly the
  installation's standard library and runs no `site`, so nothing beside
  the host's executable is imported; `shipped` keeps that directory, which
  CPython puts on `sys.path` on Windows, as shipped with the program. A
  start that failed refuses every later source with its words; an
  interpreter already running is refused for `isolated`, or a named
  `shipped`, when its flags do not hold to it; a Python older than 3.9 is
  refused.
- **Python: a kind's slot may be named `close`.** `python -m
  guatiao.kinds` writes it and `Kind` takes it, no longer refusing it as
  a remote's own; on a `kinds.Object` whose kind has one, `close()` calls
  the slot. `kinds.Object.destroy()` ends an object whatever its kind,
  as leaving a `with` block does.
- **A secret is wiped where guatiao keeps it.** The wiping allocator
  (`guatiao_alloc_wiping`, Rust `Alloc::wiping()` and `wiping_alloc()`)
  overwrites every block with zeros before it releases it: a tree freed,
  the block a growing string or list leaves behind, the source of a move
  into it. A tree that lives there clones into it, and `Dump` prints
  `[sensitive]` for it; `guatiao_value_is_sensitive` (Rust
  `Value::is_sensitive`) asks whether any part of a tree lives there,
  `guatiao_alloc_is_wiping` whether an allocator is it, and
  `guatiao_value_wipe` (Rust `Wipe`) overwrites a tree in any allocator
  and frees it. The C wire exports encode into the wiping allocator
  without leaving a copy of the bytes behind.
- **A kind's slot can be marked sensitive.** `#[sensitive]` on a method of
  `#[guatiao::kind]`, `"sensitive": true` in its description: a caller
  names the wiping allocator for the answer (Rust's proxy, the run-time
  tables, Python and Dart), and a Python or Dart caller gets a text answer
  as a `Value` rather than a string. Not part of the floor hash: marking a
  slot keeps the kind's hash. Python gains `kinds.sensitive`,
  `kinds.SensitiveText`, `wiping_alloc()`, `Ref.is_sensitive`,
  `Ref.reveal()` (a read-only `memoryview` over the tree's bytes, or over
  a copy in the wiping allocator for an argument a call lends or borrows;
  closing, wiping, handing over or lending the value is refused while one
  lives) and
  `Value.wipe()`, and `repr` hides a value in the wiping allocator; Dart
  gains `@sensitive` (`describe.dart`), `Value.sensitive`,
  `Ref.isSensitive`, `Ref.reveal` (`RevealedBytes` over the native or
  module memory, readable during the callback only) and `Value.wipe`,
  and `toString` hides one. A move between allocators overwrites the
  block it leaves, whatever the target, and a node in the wiping allocator
  stays there through `into_local`, `into_alloc`, `make_local_in` and the
  settle after a lent call; a copy of a node that lives in
  the wiping allocator is made there; tables built at run time honour
  the mark; `#[sensitive]` refuses a method answering anything but a
  `Secret<_>`, a `Value`, `Map`, `List` or `Text`, a scalar or nothing,
  checked by type as well as by spelling. A value lent to a call is not
  revealed or changed until the call returns, in Python and Dart.
- **The library computes a kind's floor hash.**
  `guatiao_kind_floor_hash(kind, alloc, &hash, &why)` answers the floor
  hash of one kind's description, given as JSON text (its `object` and
  `slots`), refused as `guatiao_kind_document_read` refuses what is not a
  description. Python's `KindProtocol` classes, Node's
  `describeInterfaces`, Go's `guatiao-kind -document` and Dart's `dart run
  guatiao:kind describe` call it instead of hashing the slots themselves,
  so describing a kind born in one of them loads the library; Go gains
  `guatiao.KindFloorHash`.
- **guatiao-source-remote: a token from a file, in a peer manifest and
  a source's configuration.** `token_file` names a file whose text is
  the token a client presents, read as `guatiao-remote-server
  --token-file` reads its own (a byte order mark and one last line end
  left out, an empty or white-space token refused): beside the manifest
  in a peer manifest, which still never holds `token`; in a source's
  configuration, the token of every peer whose manifest names none, and
  refused beside `token`. An edited token file is a new peer, as an
  edited key file is. `config::token_in` reads one in Rust.
- **A page's WebTransport datagrams, in TypeScript and Dart.**
  `link.datagrams` sends and receives the session's datagrams beside the
  calls, the payload alone as a Rust server's `Link::datagrams()` reads
  them: `send`, `maxSize` and `receive()` (TypeScript) or `received`
  (Dart); `undefined` or `null` over a WebSocket. guatiao-source-remote's
  `datagram_echo` example is a server that sends each one back.
- **guatiao-source-remote: a host sees the TLS settings its own
  configuration differs from modern in.** `RemoteSource::tls_differences()`
  (feature `tls`) lists every setting that differs from modern in the `policy` a source file's
  configuration or a peer manifest names, by peer, as
  `guatiao-remote-server` prints its own when it starts; a library prints
  nothing, so showing or logging them is the host's.
- **guatiao-source-remote: a client verifies its server by the web PKI.**
  `roots` beside `pins` in a source file's configuration and a peer
  manifest: `"platform"` (the operating system's certificate authorities
  and verifier, feature `platform-roots`, off by default) or a CA
  bundle's path; `TlsConfig::roots(Roots)` in Rust. A certificate one of
  them issued for the host dialled, within its dates, is trusted with
  nothing pinned; with pins as well, a pinned certificate is still taken
  under any name. A refusal names the name dialled or the missing
  authority. `docs/remote.md` has "A server by its authority".
- **A page's remote link over WebTransport, in Dart and TypeScript.**
  `RemoteLink.connect('https://...')` opens the browser's WebTransport,
  the server's certificate pinned by hash (`pins` in TypeScript,
  `RemoteTls(pins: ...)` in Dart, the browser's
  `serverCertificateHashes`), at no security or server TLS (mutual TLS
  needs a client certificate the browser presents). One stream carries
  the frames behind their length. The Dart VM and Node have no
  WebTransport: `Unsupported` there. Tested in Chrome.
- **guatiao-source-remote: WebTransport** (feature `webtransport`, off by
  default). `https://host:port/path` is an HTTP/3 session over QUIC, what
  a browser opens with `new WebTransport(url)`: `quic://`'s TLS, trust,
  policy, access control list and Retry under ALPN `h3`, at any of the
  three securities, one stream per link carrying the frames, the
  session's datagrams through `Link::datagrams()`. A listener
  `rotating(every)` presents certificates it makes, each valid for at
  most 14 days, which a page pins by hash (`serverCertificateHashes`),
  and `certificate_hashes()` names the one presented and the next.
  `transport::webtransport::{WtConnect, WtListen}` in Rust; `connect =
  "https://..."` in a source file's configuration and a peer manifest;
  `guatiao-remote-server --listen https://`, which rotates its
  certificates unless `--identity` or `--state-dir` names one, says the hashes, and
  writes them to `--hashes-file`. wtransport drives HTTP/3 over the
  transport's own quinn. The protocol is unchanged. `docs/remote.md` has
  "Over WebTransport".
- **guatiao's remote links: one security choice, the same on every
  transport and client.** `security` is `none` (an access control list
  and a pre-shared key proved both ways, no encryption), `server-tls`
  (TLS proves the server by its certificate; the client proves itself by
  the key or a token inside it, with no certificate: what a browser page
  can do) or `mutual-tls` (both sides by certificate), in a source file's
  configuration, a peer manifest, `guatiao-remote-server --security` and
  the page clients' `security` option; it replaces `trust`, which is now
  refused with what to write instead (`trusted` is `none`, `secure` is
  `mutual-tls`). The default is `none` on a child, `local://` and
  `shm://` and `mutual-tls` on every network transport, so a network link
  without TLS is one somebody named; a source's `security` is every
  manifest's default. Every network transport runs every security that
  applies: `tcp://` (`tls://` names TLS), `quic://` (at `none` its TLS
  checks no certificate and the key decides), `ws://` / `wss://` (new:
  WebSocket over TLS, `WsConnect::tls`, `WsListen::bind_tls`), and
  `rdma://` with `none`. The handshake gains trust 3, server TLS, in
  `docs/remote.md` and the shared vectors (C, Dart and TypeScript peers
  pass them); no frame changes shape, and an older peer refuses trust 3
  as a malformed HELLO. In Rust: `config::Security`, `Trust::ServerTls`,
  `TlsConfig::server_tls()` / `without_identity()`,
  `QuicConnect::trusted`, `QuicListen::bind_trusted`,
  `FrameRead::encrypted()`. An identity file may carry its certificate's
  chain (a CA-issued certificate a browser is to trust). The Dart client
  (`RemoteSecurity`, and on the VM `RemoteTls` to pin the server and
  present an identity) and the TypeScript one (`security`) default to
  mutual TLS; a page over `ws://` names `none`. coqui-peer-tls is pinned
  at the commit that serves TLS without client authentication.

- **`guatiao-remote`, guatiao's remote protocol in TypeScript** (npm,
  new package). A browser page, or Node 22 and later, calls the providers
  a `guatiao-remote-server` serves over a WebSocket, as the Dart client
  does: `RemoteLink.connect(url, { security, key })`, `list()`, `open(library)`,
  `table.call(slot, args)`, objects of the server's as `RemoteObject`,
  the page's own as `Served` (called back while a call is open; a call
  made from a handler names it with `{ during: call }`). Calls are typed
  by the catalog's kind descriptions; trees cross as plain data as the
  `guatiao` package maps them, 64-bit integers as a `bigint` past 2^53.
  Plain TypeScript with no Node API and nothing of `guatiao` (no koffi);
  the key proof is HMAC-SHA256 from `@noble/hashes`, which works on a
  plain `http://` page where WebCrypto does not. It passes the shared
  vectors, and its suites run in Node and in headless Chrome against the
  server. `docs/remote.md` has "A page".
- **`guatiao_map_settle_lent(node, home)`: a lent map settled as a kind's
  Rust proxy settles it.** Once a slot it was lent to returns, the map
  moves into the allocator it recorded (as `guatiao_value_make_local`
  moves a tree), and every top-level entry whose key the slot wrote that
  is not UTF-8 is removed and freed: `GUATIAO_ERR_BAD_VALUE`, the call's
  error. Every binding's caller (Python, Dart, Node, Go, Julia, R, MATLAB and
  Octave, Fortran, C++) now settles a lent map through it, so such a key
  no longer stays in the caller's map to fail when read; with a core
  older than the export they only move it. Fortran's
  `guatiao_lent_refusal(stat, slot, arg)` words either refusal for a
  kind module's remote.
- **guatiao-source-remote: a link that has gone quiet lets its large
  buffers go.** Once the side serving a link's calls has had none for 30
  seconds, the buffers the link kept for large calls, and the one its
  reader would read the next into, are freed: a server whose links each
  made a 4 MiB call and went quiet held about 12 MiB a link for as long
  as the link lived (50 links: 610 MB of private memory on Windows,
  8 MB after; local, provisional). A busy link keeps them, its 4 MiB
  round trips as fast as before; a host's link, serving no calls of its
  peer, keeps them until it ends. `FrameRead::read_frame_in` is new: the
  link hands a transport the buffer for a large frame when the frame's
  length is known, so its reader holds none while it waits; a wrapper
  around a reader forwards it.
- **guatiao-source-remote: a link keeps its large buffers.** The frames
  it reads and the replies it writes, 64 KiB and up, are reused for the
  next call (at most 16 MiB a link besides the one parked for the next
  frame, let go when the link ends or goes quiet) instead of being
  freed, which glibc and
  Windows' heap answered by giving the memory back and faulting every
  page of the next buffer in again. A 4 MiB round trip moves 1.3 to 1.6
  times as many bytes a second over a local socket and shared memory, on
  Windows and in WSL (local, provisional; `benchmarks/README.md`).
- **guatiao-remote-server: a token clients present, from a file.**
  `--token-file PATH` makes every client present the file's text (a last
  line end left out) inside the link, at server TLS, where it proves the
  client in place of `--key-file`, and at mutual TLS; refused at no
  security and for an empty token. A token never goes on the command line.
- **guatiao-remote-server: a bound on handshakes in flight.** At most
  `--max-handshakes` connections (64 by default) are in their handshake
  at once; past it a new connection is closed unread. A source the access
  control list denies, or whose handshake fails, is reported at most once
  a minute per address instead of once per connection.
- **guatiao-source-remote: the secure level, mutual TLS 1.3** (feature
  `tls`, off by default). `tls://host:port` runs the `secure` trust
  level through coqui-peer-tls: each side presents a certificate of its
  own and knows the other by its fingerprint, `sha256:<hex>`, answered by
  the new `Link::peer_id()`. A side trusts fixed pins or the peers a
  coqui-peer trust store has accepted; a server with a store records a
  client it does not know as waiting, with the address it came from, once
  the client has proved its key, and `guatiao-remote-server --state-dir
  DIR --waiting` / `--accept FINGERPRINT` pair it. coqui-peer-tls's TLS
  policy, modern (TLS 1.3 only) by default, is part of the
  configuration (`policy`, in its text form), and every setting that differs
  from modern is listed. TLS
  session resumption is off unless the policy's `allow_resumption` keeps
  it, so a peer removed from the store is refused at its next link. A
  refusal names why (a certificate not pinned, not accepted by the trust
  store, or presented with a chain) and answers `GUATIAO_ERR_BAD_VALUE`;
  the waiting caps count an IPv6 source by its /64. `transport::tls::{TlsConfig, TlsConnect, TlsListen}`
  in Rust; `connect: tls://...` with `state_dir` or `identity_file`,
  `pins` and `policy` in a source file's configuration and in a peer
  manifest; `--listen tls://`, `--state-dir`, `--identity`, `--pin`,
  `--policy` on the server; `tls://` in `guatiao-remote-bench`. The
  protocol is unchanged (the HELLO already carried trust 2).
  `docs/remote.md` has "Trust".
- **guatiao-source-remote: the secure level over QUIC, with datagrams**
  (feature `quic`, off by default). `quic://host:port` runs the same
  mutual TLS 1.3 as `tls://`, with the same `TlsConfig` (identity, pins
  or trust store, policy, access control list), refusals and their
  words, and a waiting client recorded with the address it came from;
  resumption stays off unless the policy keeps it. A listener proves a
  client's address with a Retry before its access control list decides,
  and a connection cannot move to another address. A link is one QUIC
  stream carrying the frames. `Link::datagrams()` (and
  `FrameRead::datagrams()`, a provided method answering `None` on every
  other transport) sends and receives datagrams beside the calls: the
  bytes given, one QUIC DATAGRAM frame each, delivered whole or not at
  all; a wire channel's frames are the documented payload, readable from
  C and every binding. `transport::quic::{QuicConnect, QuicListen}` in
  Rust; `connect: quic://...` with the `tls://` keys in a source file's
  configuration and a peer manifest; `--listen quic://` on the server;
  `quic://` in `guatiao-remote-bench`. quinn runs on a small tokio
  runtime inside the transport; the link stays on threads. The protocol
  is unchanged. `docs/remote.md` has "Over QUIC".
- **guatiao-source-remote: network peers admitted by an access control
  list.** The trusted listeners (`tcp`, `ws`, `rdma`) and the TLS one take
  a coqui-net-acl `Acl` (ordered permit and deny rules on the source, the
  local address and port, and at the secure level a peer's fingerprint;
  first match wins, deny by default), re-exported as
  `guatiao_source_remote::acl`. A denied peer is closed unread; nothing
  about where a listener binds is refused. `guatiao-remote-server --acl
  PATH` reads one (TOML or JSON); `--range CIDR` still adds a permit rule.
- **A provider a language bridge declares can be built from a
  configuration and asked whether it can run.** guatiao-bridge's
  `Provided::config(schema)` serves `create` and `destroy` for it
  (`Offer::instantiate` checks the configuration against the schema, then
  reaches the new `Engine::create`; the instance's slots arrive as
  `Target::Instance(id)`, its last drop as `Engine::destroy`),
  `instances_only()` offers no default instance, and
  `may_be_unavailable()` serves `available` (`Engine::available`, asked
  every time a host asks). Core builds the slots: `ServedProvider` makes a
  provider's `create`, `destroy` and `available` over a `Serve` handler,
  which gains `create`, `destroy_instance` and `available` with defaults;
  each distinct reason is kept as long as the provider's slots (64 at
  most). A `CSignature` says what it returns (`returns() -> CReturn`: a
  status, a C `bool`, or nothing) in place of `returns_status()`, and a
  `Mechanism` honours it; `Libffi` does. The Lua, JavaScript, Rhai and
  WebAssembly sources declare both, each in its own terms.
- **Go, R, Octave and Fortran run on 32-bit ARM too.** Each suite passes
  on armv7 under qemu-user (Go's examples and R and Octave with every
  greeter, Octave at its 8.4 floor). What that took: Go's `civil` package
  compiles where an `int` is 32 bits; R and Octave write a served table's
  slots after its 8-byte header, a pointer each, where they wrote them a
  word apart from its start and overwrote the floor hash on 32-bit, and
  size a kind's table in words; Fortran finds a remote table's slots
  after its 8-byte header, where it took the second pointer, and its
  loader no longer takes a 32-bit gfortran for Windows (only a 4-byte
  `long` beside an 8-byte pointer is Windows); the Octave gateway is built with `-fexceptions`,
  without which a MEX error aborts Octave where C gets no unwind tables.
  Julia's mirrors are stated in words as well, run on 64-bit only: no
  supported Julia is built for 32-bit ARM.
- **Python and Node run on 32-bit ARM.** Both bindings state every
  struct size and offset in words, as the header does, where they pinned
  64-bit numbers: a 32-bit ARM CPython imports `guatiao` and Node lays its
  structs out for the platform it runs on (`WORD`, `VIEW` and `setSize`
  in `guatiao/ffi`). Each suite now also compares its layouts with the
  ones the platform's C compiler gives `guatiao.h`, and both pass on
  armv7 under qemu-user. `usize` and `isize` slots are a word wide.
- **Fortran: a document straight into a derived type of your own and
  back.** `guatiao_visit(text, format, visitor)` hands a document's events
  to a `guatiao_visitor` (an abstract type whose `on_key`, `on_number`,
  `on_map_begin` and other events a program overrides), and
  `guatiao_emit_walker(walker, format, text)` writes what a
  `guatiao_walker`'s `walk` hands its `guatiao_sink`, with no value built
  either way; JSON, TOML and YAML. `guatiao_c` mirrors the C tables as
  `gt_visitor` and `gt_walker`, and `guatiao_serde_c` declares the
  `*_visit` and `*_emit_walker` exports.
- **MATLAB and Octave: a document straight to MATLAB data and back.**
  `guatiao.serde.data(text, format, 'ReadDataUris', 'Numbers', 'Maps')`
  answers what `guatiao.serde.parse(text).data()` does with no value
  built, and `guatiao.serde.emit` of MATLAB data (not a value or view)
  now writes it the same way: the document crosses once as wire bytes,
  read and written in the MEX gateway, which walks MATLAB data once for
  a tree or for the bytes. Measured locally in Octave on a structured
  document: 1.1x to 1.2x, and 1.07x for one large string written out.
  The gateway spells a double from 15 significant digits up, as R now
  does.
- **R: a document straight to R data and back.** `guatiao.serde` gains
  `serde_data(text, format, read_data_uris, numbers)`, answering what
  `value_data(serde_parse(text))` does with no value built, and
  `serde_emit` of R data (not a value or view) now writes it the same
  way: the document crosses once as wire bytes, read and written in the
  package's C. `guatiao_r_api` appends `wire_of` and
  `read_wire_and_free`, what they are built on. Measured locally on a
  structured document: 1.06x to 1.5x; within a tenth for one large
  string written out. R spells a double from 15 significant digits up
  where it searched from one, which made writing 10k floats about three
  times faster either way.
- **Julia: a document straight to plain data and back.**
  `GuatiaoSerde.parse(Any, text; format, how)` answers what
  `parse(text)[]` does with no `Value` built: the library hands each event
  of its reading to Julia through `@cfunction` callbacks, which measured
  faster than decoding wire bytes in Julia. `GuatiaoSerde.emit` of plain
  data writes wire bytes in Julia and crosses once instead of building a
  tree. `Guatiao.FFI.read_plain` and `julia_to_wire` are what they are
  built on. Measured locally on a structured document: 1.2x to 1.9x;
  as fast for one large string written out.
- **Node and Go: a document straight to the language's own data and
  back.** Node's `guatiao-serde` gains `parse(text, { format, how,
  numbers, maps })`, answering what `loads(...).toJS()` does, and
  `render(data, { format, pretty, how })`, writing what `dumps` of plain
  data does, with no `Value` built. Go's `serde.Unmarshal(text, format,
  &dst)` reads a document into a struct, a map or `any` as `Parse` then
  `Decode` would, and `serde.Emit` of Go data (not a `Value`) now goes
  the same way. The document crosses once as wire bytes, read and written
  in the binding's own language: Node's `wireToJS`/`jsToWire` in
  `guatiao/ffi`, Go's `guatiao.MarshalWire`/`UnmarshalWire`. Measured
  locally on a structured document: 8x to 25x faster in Node, 1.5x to
  4.5x in Go; for a document that is one large string, 1.5x in Node and
  slower in Go, which copies it once more.
- **Providers a language bridge or a remote peer serves carry their
  kinds' descriptions.** A provider guatiao-bridge builds from an
  engine's declaration (the Lua, Rhai, JavaScript and WebAssembly
  sources), and a peer's provider guatiao-source-remote serves, now fill
  `guatiao_provider_info.kind_descriptions` as `#[derive(Provider)]` does:
  `Provider::kind_descriptions()` (and every binding's reader) answers the
  kinds it serves and every object kind they reach, so a host binds them
  with no `.kinds.json`. Written by guatiao-bridge's new
  `Kinds::document(served)`, over core's new `ToValue for
  KindDescription` (a description written back as the value it reads,
  key for key). Nothing changes on the wire: a peer's catalog already
  describes its kinds.
- **Kind generators import an object kind another document describes,
  and a kind may name itself.** `guatiao-kind DOC --import
  listener=./listener_kind.js` (Node) and `dart run guatiao:kind DOC -o
  FILE --import listener=listener_kind.dart` (Dart) write a module that
  imports the object kinds a separate document describes instead of
  refusing them. Node's `kindsOf` loads an object kind that names itself
  through its slots, or one naming it back, which it refused before.
- **Fortran: a kind module is written from its description.**
  `guatiao-kind DOCUMENT -o FILE.F90` (the Fortran package's executable,
  `fpm run guatiao-kind --`, also built by its CMake project) writes the
  module a kind author wrote by hand before: per kind the abstract type,
  the remote, the description, the serving function and a `bind(c)`
  procedure per slot, with flang's by-value workarounds; `--check` fails
  when a committed module is stale. The document is read by the library
  (`guatiao_kind_document_read`). The greeter kinds' module is now its
  output. `guatiao_kinds` gains the list and value helpers such modules
  call (`guatiao_list_carrier`, `guatiao_settle_list`, `guatiao_lent_list`,
  `guatiao_end_lent_list`, `guatiao_taken_list`, `guatiao_list_out`,
  `guatiao_value_out`, `guatiao_borrow_tree`).
- **MATLAB and Octave write a kind's classes from its description.**
  `guatiao.write_kinds(document, '+pkg')` writes a `guatiao.Kind` class
  per kind of a kinds document into a package folder, the description's
  docs as their help (`'Check', true` raises `guatiao:Stale` when one is
  not current). The greeter kinds' classes are now its output, and the
  tally kinds, which exist only as a document, are written into
  `examples/tally_kind/matlab`.
- **Dart: a kind born in Dart is written as its description.**
  `package:guatiao/describe.dart` holds the marks a kind is declared with
  as abstract interface classes (`U32`, `Lent<MapRef>`, `Taken<Listener>`,
  `MapAnswer`, `implements ObjectKind`, `@fallible`, `@optional`), and
  `dart run guatiao:kind describe FILE.dart -o DOCUMENT` reads them into
  the description document, from which `dart run guatiao:kind` writes the
  classes as from any other. The greeter kinds declared this way describe
  byte for byte as the trait does, and the tally kinds as the TypeScript
  declaration does.
- **Go: a kind born in Go is written as its description.**
  `guatiao-kind -document <file>` reads a package's `//guatiao:kind`
  interfaces, with no description or header behind them, into the
  description document and writes the glue from it. Doc comments carry
  the docs, and `//guatiao:` directives say what a Go type cannot: the
  optional slots' interfaces and where they stand, a slot that cannot
  fail, an argument lent, handed over, nullable or written in place. The floor hash is the one
  `#[guatiao::kind]` gives the same required slots unless
  `//guatiao:floorhash` pins one. `examples/tally_kind/go` describes byte
  for byte as the TypeScript declaration of the same kinds.
- **Python: a kind born in Python is written as its description.** A
  `KindProtocol` class naming its kind but no `floor_hash` gets the floor
  hash `#[guatiao::kind]` would give the same required slots, and
  `kinds.describe_kinds(*kinds)` writes kinds as the description document
  (docstrings as docs), which every other language generates from.
- **Julia and R declare a kind from its description at run time.**
  `Guatiao.kinds_of(document)` (Julia) evaluates the `@kind` declarations
  of a kinds document into a module of its own, and `kinds_of(document)`
  (R) declares each kind as `kind()` would; both take the JSON text of a
  `<crate>.kinds.json` or the document a library carries
  (`Guatiao.kind_descriptions(reg, key)`, `reg$kind_descriptions(key)`).
  The text is read by the library itself:
  `guatiao_kind_document_read(text, alloc, out, why)` answers the checked
  document as a value for any C caller, and names the byte or the place
  where text that is not one goes wrong.
- **A browser page calls remote providers.** guatiao-source-remote's `ws`
  feature (off by default) adds `transport::ws`, WebSocket at the trusted
  level (`WsListen`, admitting peers by range, and `WsConnect`; one
  binary message per frame body, the frames unchanged), `guatiao-remote-server
  --listen ws://ADDR:PORT` and a source file's `connect: ws://...`. The
  Dart package's `package:guatiao/remote.dart` is a client of the
  protocol in plain Dart, over the browser's WebSocket (or `dart:io`'s),
  passing the shared vectors: a page lists a server's catalog, opens a
  library, calls its providers through their kinds' descriptions, and
  serves objects the server calls back. `docs/remote.md` has "A page".
- **Go: `guatiao-kind` reads a kind's description.** `guatiao-kind
  -description <crate>.kinds.json` writes the same glue `-header` writes
  from the C header, so a kind with no header (one written in
  TypeScript) gets Go glue too; the marker's C table name may be left out
  (`//guatiao:kind tally`, `<name>_vtable` by default).
  `examples/greeter_kind/go` is generated from its description now.
  `Registry.KindDescriptions(key)` answers the document a library
  carries.
- **guatiao-source-remote: a peer is a manifest in a search path.** A
  source configured with `dirs` or `manifests` (instead of `connect` or
  `child`) reads every `<name>.guatiao` of `type = "remote"` there
  at each refresh, a peer per manifest: its `name`, `connect`, `trust`,
  `key_file` (beside the manifest; a manifest never holds `key` or
  `token`) and the link's bounds, the rest taken from the source's
  configuration. A peer serves its libraries and providers as
  `<name>/<id>`, so identical devices sit in one registry under the
  default keys. An edited manifest or key file is a new peer; a removed
  one retires its libraries; a manifest describing no peer, and a peer
  that cannot be reached, are reported in words naming the file while the
  others are served. `RemoteSource::from_config` builds either kind of
  source from the same configuration in Rust. guatiao-bridge's
  `manifest::TYPES` gains `remote`, so the other sources pass a peer's
  manifest over, and a format naming no code extensions stamps the
  manifest's content alone. The format is in `docs/encodings.md`.
- **A key can name the source a library came from.** `%source`, in a
  library's and a provider's key template, renders the name of the
  source that served it (the name it was added under, a source file's
  path, a watched directory), empty for a library the host loaded or
  registered itself. `libraries_keyed_by("%source/%id")` and
  `keyed_by("%source/%id")` hold the same library from several sources
  in one registry, such as identical devices each reached through a
  source of its own; `examples/remote_pool` now keeps its three devices
  in one registry that way. `Loaded::source` and `Provider::source()`
  answer it in Rust, and the C library and provider maps carry
  `"source"`, so every binding sees it.
- **Python: a kind read from its description.** `kinds.kinds_of(document)`
  answers each `Kind` of a `<crate>.kinds.json` (its text, its parsed
  object, or what `Registry.kind_descriptions` answers), the same a kind
  class builds, and `python -m guatiao.kinds DOCUMENT -o module.py` writes
  the kinds as typed `Protocol` classes, docs included (`--check` compares;
  `kinds.generate` from code). `examples/greeter_kind/python/greeter_kind.py`
  is now that module, written from the description.
- **A library carries its kinds' descriptions, so a host needs no file
  for them.** `guatiao_provider_info` gains `kind_descriptions`, appended:
  one JSON document (the format of `<crate>.kinds.json`) describing every
  kind the provider serves and every object kind their slots take or
  answer, each once. `#[derive(Provider)]` fills it from the kinds'
  `#[guatiao::kind]` (`kind_document`, `ProviderPartsBuilder::kind_descriptions`
  for a provider built by hand); a C provider may leave it empty, and a
  library built before it reads as carrying none.
  `guatiao_registry_kind_descriptions(reg, key, alloc, out)` answers the
  document as a value (ABSENT for none, `NOT_FOUND` for an unknown key,
  `BAD_VALUE` for text that is not a description), and
  `Provider::kind_descriptions()` the descriptions in Rust
  (`KindDescription::document_json` reads the text). Node's
  `Registry.kindDescriptions(key)` answers what `kindsOf` binds, Python's
  `Registry.kind_descriptions(key)` and Dart's `kindDescriptions(key)` the
  document as plain data. The mirrors of `guatiao_provider_info` in Python,
  Node, Julia and Fortran gain the field.
- **guatiao-source-remote: RDMA, experimental and Linux only** (feature `rdma`,
  off by default). `rdma://host:port` sets a link up over a trusted TCP
  connection, admitted by address range as TCP's is, then carries every
  frame as one-sided RDMA writes into a ring each side registered; the
  TCP connection stays open as the peer's liveness. libibverbs (rdma-core)
  is opened at run time, so building needs none of it; elsewhere than
  Linux the transport answers `Unsupported`. `RdmaConnect`,
  `RdmaListen`, `RdmaPort` and `devices()` in `transport::rdma`;
  `guatiao-remote-server --listen rdma://...` and the source file's
  `connect: rdma://...` take it too. Tested on Soft-RoCE
  (`crates/guatiao-source-remote/rdma-tests`, a workspace of its own, since its
  tests need a device); numbers measured there say nothing about RDMA
  hardware.
- **Node: a kind born in TypeScript or JavaScript is written as a
  description.** In TypeScript a kind can be declared as interfaces, the
  way a Rust trait declares one: `guatiao-kind tally_kind.ts --out ...`
  reads them through the TypeScript 7 compiler (an optional peer
  dependency; `describeInterfaces` in `guatiao/describe` from code) and
  writes the kinds' document beside the module. The types come from
  `guatiao/kinds`: `u32`, `i64` and the other scalars, `Taken<MapRef>`
  and `Lent<MapRef>` for how a tree crosses, `extends ObjectKind` for an
  object kind; a method with `?` is an optional slot, `@throws` marks a
  slot that can refuse, doc comments become the description's, and
  anything a table cannot hold is refused with its file, line and column.
  A floor hash not given is the one the same required slots get from
  `#[guatiao::kind]`. A kind defined in JavaScript as a class is
  described by `describeKinds()`, with no compiler (`slot(...).named()`
  and `.doc()`, `static doc`). Either document is the one `kindsOf()`
  loads and Dart's `dart run guatiao:kind` writes classes from:
  `examples/tally_kind` is a kind that exists only as TypeScript
  interfaces, served from Node and from Dart.
- **`guatiao_value_make_local`: a C caller keeps an answer past the
  unload.** A slot that ignored the carrier answers a tree in its
  library's allocator; this moves it into the caller's where it stands,
  allocating nothing when it is already there. Call it while the library
  is loaded, on a tree answer or a lent tree; a map or list moves inside
  a value tagged `GUATIAO_MAP` or `GUATIAO_LIST` holding it. Every
  binding's kind caller now moves home what it keeps (Python, Dart, Node,
  Go, Julia, R, MATLAB and Octave, and Fortran through this export, C++
  through its own walk): a tree answer on arrival, and a lent tree once
  the call returns, answered or refused, into the allocator the tree
  recorded when it was lent, so a slot that wrote a fresh map over it in
  its own allocator is moved home too. Neither then crashes when freed
  after the unload. In R and MATLAB an answer whose move is refused now
  refuses the call, where it was kept as the slot built it. A refused
  move of a lent tree is the call's error in every binding, as it is
  through a kind's Rust proxy: the slot's own refusal comes first, and
  what the slot answered is freed unread. A Fortran
  kind module's remote calls `guatiao_settle_lent(v, tag, home, stat)`
  right after a slot it lent a tree to, with the `home` that
  `guatiao_lend_tree(v, tag, ptr, stat, home)` answers, and reports a
  non-zero `stat` as the call's error; it reads a
  refused move of an answer from `guatiao_settle_home(answer, stat)`;
  the binding's `AGENTS.md` lists every helper a remote uses.
- **A provider written in another language may keep a tree it was handed.**
  Every binding serving a kind (Python, Dart, Node, Go, Julia, R, MATLAB
  and Octave, Fortran and C++) moves a tree handed over to a method into
  its own allocator before the method sees it, copying what the caller
  built elsewhere (C++ copies the whole tree then), so a provider that
  keeps it no longer frees it
  through a calling library's allocator after that library is unloaded.
  A refused move frees the tree and refuses the call. Fortran's
  `guatiao_taken_map(ptr, stat)` reports it through an optional `stat`,
  which a kind module's serving glue turns into the slot's status.
- **C++: `guatiao_check_kinds` holds a kind's declaration to its
  description.** A CMake function the package defines adds a test that
  reads the `GUATIAO_KIND` and `GUATIAO_OBJECT_KIND` lines of a header
  and the kind's `<crate>.kinds.json`, and fails on a lent tree declared
  handed over (or the reverse), a required slot declared optional, a slot
  left out, or any other signature than the one described: the
  difference the compiler cannot see, since both are the same C pointer.
  The example greeter kinds are checked.
- **`guatiao-source-js`: libraries written in JavaScript, served to any host
  without Node.** A source file (`crates/guatiao-source-js`, built from this
  repository, not published) with QuickJS built in. A library is an ES
  module whose exported classes extend `Provider`, implement the kinds
  they list in `static kinds` and refuse with `BadValue`, the Node
  binding's authoring shape, so the same file runs under Node and here;
  it is described by a `*.guatiao` manifest of type `js`, with its version and
  entry taken from the `package.json` beside it, and its kinds come from
  their `<crate>.kinds.json`. Each library runs in a context of its own,
  and holds only the host objects it was given:
  refresh serves an edited module (or any file it imports) while the old
  build answers its instances. Limits stop runaway code (operations and
  time by QuickJS's interrupt, which a `try` cannot catch, depth by stack
  size, memory; the promise reactions a call queued included, and the
  size of what a script hands back) and the host carries on. 64-bit
  integers cross as
  `bigint`, a decimal a double would change as an `ExactNumber`. See
  `docs/js.md` for what differs from Node.
- **`guatiao-source-wasm`: libraries compiled to WebAssembly, served to any host,
  sandboxed.** A source file (`crates/guatiao-source-wasm`, built from this
  repository, not published) with wasmtime built in: a library is a core
  WebAssembly module speaking guatiao ABI 1 (four exports it needs and
  four it may, five imports, every value as its wire encoding in the
  module's memory), described by a
  `*.guatiao` manifest of type `wasm` and its kinds' `<crate>.kinds.json`.
  Guests in Rust (`guatiao-wasm-guest`) and in Go 1.24 or later (the
  `guest` package, Go's own `wasip1` toolchain), with example greeters in
  both (`examples/wasm_greeter_rust`, `examples/wasm_greeter_go`). A module
  sees its own memory and what a call hands it: no files, network or
  environment. Operations, time and memory limits stop runaway code, and
  count what the host does for a module (copies, randomness, bulk memory
  instructions, decoding) and takes from it; a trap or a limit discards
  the instance, the next call makes it afresh, and the host carries on.
  Calls run on the caller's thread, each library behind a lock of its own.
  A provider a module declares with a `config` schema builds instances
  (`guatiao_guest_create`, its calls named with `object` 2, its drop
  reaching `guatiao_guest_destroy`), `instances_only` or not, and one
  declaring `may_be_unavailable` is asked whether it runs
  (`guatiao_guest_available`): `Provider::config`, `Provider::instances`
  and `.available` in Rust, `Config`, `Build`, `InstancesOnly` and
  `Available` in Go, and a configured greeter in both examples.
- **A provider's meta, and its form, from Go, Julia, R, MATLAB and Octave,
  and Fortran.** `Registry.ProviderMeta` (Go), `Guatiao.provider_meta`
  (Julia), `reg$provider_meta` (R), `reg.provider_meta` (MATLAB and
  Octave) and `reg%provider_meta` (Fortran) answer a copy of what a
  provider declared beyond its schema, or that binding's "none"; the form
  key is `intake.ProviderFormKey`, `GuatiaoIntake.PROVIDER_FORM_KEY`,
  `intake_provider_form_key`, `guatiao.intake.provider_form_key()` and,
  in Fortran, the header's `GUATIAO_INTAKE_PROVIDER_FORM_KEY`. Each suite
  reads `derived_greeter_shouter`'s form and checks it against its
  schema.

- **`guatiao-source-rhai`: libraries written in Rhai, served to any host.** A
  source file (`crates/guatiao-source-rhai`, built from this repository, not
  published) with Rhai built in: a library is a script ending in a map of
  providers, whose function members are the kinds' slots and whose other
  members are their state, described by a `*.guatiao` manifest of type `rhai`
  and the kinds' `<crate>.kinds.json`; its version is the script's
  `const VERSION`, read from the parse. Refresh runs an edited script
  afresh while the old build answers the instances taken from it; limits
  stop runaway code (operations, time, depth, and the size of strings,
  arrays and maps), a `try`/`catch` around it included, and the host
  carries on; every call runs on a stack sized from them, so deep
  recursion and values nested within an `operations` limit stop or finish
  instead of aborting the process (nesting built up over many calls in a
  provider's state, or with no `operations` set, is not bounded). A script
  reaches no file, cannot import, and its `print` does nothing. Values keep
  null apart from absent, an exact number's text and bytes apart from
  text; a map's keys come back in byte order, as a Rhai map keeps them.
- **`guatiao-source-lua`: libraries written in Lua, served to any host.** A
  source file (`crates/guatiao-source-lua`, built from this repository, not
  published) with Lua 5.4 built in (`lua55` and `luau` as features): a
  library is a Lua module returning a table whose `providers` are tables
  of methods named for the kinds' slots, described by a
  `*.guatiao` manifest of type `lua` and its kinds' `<crate>.kinds.json`.
  Refresh runs an edited module afresh while the old build answers the
  instances taken from it; limits stop runaway code (operations, time,
  depth, memory), a `pcall` around it included, and the host carries on.
  Values keep every shape across: an exact number, bytes apart from text,
  null and absent, a list apart from a map, a map's order.
- **Lua as a host: `require "guatiao"`.** A module a stock Lua
  interpreter loads (`bindings/lua/guatiao`, built for Lua 5.4, 5.5 or
  LuaJIT with `luarocks make` or cargo), the guatiao library inside:
  a registry that loads libraries and sources, kinds read from their
  descriptions, providers bound to a kind and called as methods, refusals
  as `nil, err`, and Lua tables handed to providers as objects.
- **`RawObject::lend`**: an object a caller owns, lent to a slot that
  takes a lent one, without `unsafe`.
- **`guatiao-source-remote`: providers called across a process, a machine or a
  network.** A new crate, published with the others. A device runs
  `guatiao-remote-server` (or `Server` over a `Registry`); a host adds a
  `RemoteSource`, or in any language the crate's library file as a
  source, and after `refresh()` calls the device's providers through the
  kinds' own traits and C tables. Every slot shape crosses: borrowed,
  taken and lent trees, buffers, every answer, objects both ways, and a
  callback during a call, which runs on the thread that lent the object.
  A remote object holds its library on the far side until its handle is
  dropped, its call is cancelled or the link is lost; a call past its
  timeout or on a lost link answers `GUATIAO_ERR_GONE` and the host
  carries on: a crash in a server started as the host's child takes down
  the child, and the next refresh starts it again. Transports: that child
  process; a Unix socket or a named pipe (feature `local`); shared memory
  beside one (feature `shm`), a few microseconds a call; and TCP at the
  trusted level (feature `tcp`): the address ranges a listener accepts
  peers from, others closed unread, and a pre-shared key both sides
  prove. The protocol is
  stated for every language in `docs/remote.md`, with shared vectors and a
  C codec, client and server. `benchmarks/remote` measures each transport:
  a call's latency, calls a second, throughput, bytes and CPU per call.
- **`DescribedRemote::implements` and `DescribedRemote::kind`**: whether
  a provider's table fills a slot, read under the table's own size, so a
  caller that lists a table's slots leaves the unfilled ones to its own
  default.
- **`guatiao-bridge`: what every bridge to a language runtime shares.** A
  new crate, `#![forbid(unsafe_code)]`, published with the others. A
  runtime implements `Engine` (start from the host's configuration, open
  the library a manifest describes, answer calls, close) and states its
  `ThreadModel`: called from any thread, behind its own lock, or pinned to
  an engine thread the bridge starts, which queues calls from other
  threads and runs one the engine makes into itself there and then; that
  thread's stack is the one `Engine::stack_size` asks for, reserved and
  used only as deep as the engine goes.
  `BridgeSource` is the engine as a guatiao `Source`, exported with
  `guatiao::source!`: manifests read without running code
  (`ManifestFormat` names the file suffix, the id key and the code a stamp
  follows), stamps that change with the manifest or the newest code file,
  refresh, an old build kept open for the instance taken from it.
  `Opened::Built` is a library whose tables the engine built itself;
  `Opened::Described` declares providers and the slots they implement, and
  their tables are built from the kinds' descriptions (`Kinds`, from
  `<crate>.kinds.json`) by the mechanism the source is given
  (`with_mechanism`; without one such a library is refused), every slot a `Call`
  into the engine with owned arguments, lent ones written back, and
  objects both ways. `Limits` (operations, memory, time, depth) come from
  the configuration and `BridgeError` maps every refusal to a status.
  `Convert` is an engine's values both ways, and `conformance::round_trip`
  checks one against the shared wire vectors. The other way, a script
  calling a host's object or provider: `Held` is what its handle calls,
  `PreparedArg` its arguments (`scalar`, `tree`, `with_args`), each engine
  reading only its own values into them, so every engine refuses alike;
  `PreparedArgs` holds them for the call and gives each object taken out
  of a handle back to the engine's `ObjectHome` unless the callee took it.
  `manifest::content_stamp` is the stamp of a file's bytes.
- **`guatiao-libffi`: libffi as the mechanism for tables built at run
  time.** A new crate, published with the others, depending on `guatiao`
  alone: `Libffi` prepares a slot's signature as a libffi call interface,
  makes each served slot a libffi closure, and calls a table through
  `ffi_call`. A bridge for a runtime with no FFI hands it to its source
  (`with_mechanism(Arc::new(Libffi))`); `guatiao-source-lua` does. It builds
  libffi from C and is not available on wasm32; `guatiao` and
  `guatiao-bridge` build no C.
- **A source written in Rust is a file any host adds.**
  `guatiao::source!(serves = "...", make = start)` exports a type
  implementing `Source` as a source file's `guatiao_source`, declaring
  `source=<serves>` so a scan reports it and never loads it; `start(host,
  config)` builds the source from the host's configuration map or refuses
  it in its own words. The table it answers keeps each descriptor `open`
  hands over until the registry closes it, and turns every panic into a
  status. `Source` and `Candidate` no longer need the `load` feature.
  `examples/source_library` is one, added by a Rust host and a C host in
  the tests.
- **Kind tables built at run time from a description.**
  `KindDescription` reads a kind's description from a value (a kind or a
  `{"format": 1, "kinds": [..]}` document), with no dependency, and
  `ServedTable` builds a kind's table from it, with no feature: each slot a
  closure calling one `Serve` handler
  with the slot and its arguments as `Arg`s, and writing its `Answer` back
  as the kind's C table promises (a tree in the caller's carrier, an error
  through `err`, a panic as `GUATIAO_ERR_INTERNAL`); a slot left out is
  null, so a caller runs the kind's default. `Caller` calls any table of a
  described kind, `RawObject` and `LentObject` an object one was handed,
  and `DescribedRemote` a provider a registry offers. What a bridge to an
  engine with no FFI of its own (Lua, JavaScript, Rhai, wasm) serves and
  calls kinds with. The closures and the calls come from a `Mechanism`
  (`ServedTable::new(.., &mechanism)`, `Caller::new(kind, &mechanism)`):
  the one thing Rust cannot do for a signature it learns at run time, an
  `unsafe` trait of two operations over a slot's `CSignature`. `ProviderPartsBuilder::keep` keeps what a provider's tables
  point into with its parts, and `kinds` and `table` take names that are
  not `'static`.
- **A kind describes itself as data.** `#[guatiao::kind]` adds
  `<Trait>Vtable::description()`: the kind's name, floor hash, whether it
  is an object kind, and every slot in table order with its arguments,
  answer, whether it is required and whether it can refuse, as JSON. A
  kind crate commits the document of its kinds beside its C header
  (`examples/greeter_kind/include/greeter_kind.kinds.json`), written by
  the same `GUATIAO_WRITE_HEADER` switch and compared by a test, so a
  binding loads a kind instead of declaring it again. The format is in
  the docs' encodings page.
- **Node: a kind that exists is loaded, and a kind is a class.**
  `kindsOf(document)` and `kindOf(description)` load kinds from their
  description. The package installs `guatiao-kind`, which writes a module
  from a description: each kind a value in JavaScript and, under the same
  name in its `.d.ts`, an interface (required slots as methods, the
  others optional) and a `<Kind>Remote`, so `class Hello extends Provider
  implements Greeter` is checked by `tsc --strict` with nothing declared
  by hand; `--check` fails on a stale module. A kind defined in
  JavaScript, with no header behind it, is a class extending `Kind` whose
  static fields (`kind`, `floorHash`, `object`, `slots` of `slot(...)`)
  describe it. Plain JavaScript providers run with no build step, and a
  missing required method is a `TypeError` naming it. `kind()` stays as
  the primitive underneath. `examples/node_js` is a library and a host in
  plain JavaScript.
- **Dart: kinds and providers as classes.** `dart run guatiao:kind` writes
  a kind description's Dart: an abstract interface class per kind and per
  optional slot, a `<Kind>Remote`, and the kind as the interface's static
  `kind`, so `reg.bind(key, Greeter.kind)` calls a table through a class
  and `class Hello extends Provider implements Greeter` is checked by the
  analyzer. `Library` and `Offer` serve providers written in Dart to any
  host in the process; `dart run guatiao:kind identity` writes a
  library's id and version from `pubspec.yaml`. It runs under AOT and in
  Flutter, Android included. `examples/dart_host` calls the Rust, C,
  Python and Dart greeters and has the Rust caller call the Dart one;
  `examples/dart_provider` is a library written in Dart.
- **C++ bindings**, a header-only CMake package per crate:
  `bindings/cpp/guatiao` (`guatiao::guatiao`), `bindings/cpp/guatiao-serde`
  (`guatiao::serde`) and `bindings/cpp/guatiao-intake` (`guatiao::intake`),
  C++17 or later, linking the libraries: the one `GUATIAO_LIBRARY` (or the
  package's own variable) names, else built with cargo when CMake
  configures. Values are owners freed by their destructors, views and
  writable places borrowed like iterators, `std::string_view` text; every
  call that can fail throws `guatiao::error` or, in its `try_` form,
  answers `guatiao::result<T>`, so code built without exceptions uses the
  same headers. A kind is declared once over its C table with
  `GUATIAO_KIND`; `remote<K>`, `object<K>` and `lent<K>` call any table of
  it, and any class whose methods fit serves it (a method that does not
  fit, or a required slot left out, is a compile error). A
  `guatiao::library` of such classes becomes a library file any host's
  scan finds with `GUATIAO_LIBRARY(f, kinds...)`; `guatiao::registry` is
  a host with sources and `refresh()`. Examples: `examples/cpp_greeter`
  (called by the Rust and Python example hosts too), `examples/cpp_host`,
  `examples/cpp_consumer`; docs page `cpp.md`.
- **Values as events, with no tree in the middle.** `value::visit` is
  guatiao's own data model as traits, with no dependency: a type that
  `Walk`s hands absent, null, bool, number text, string, bytes, list and
  map events to a `Visitor`, and a type that is `FromWalk` pulls them
  from a `Walker`. A `Sink` is the same events on one type with its own
  stack, and `Flat` makes one a visitor; `TreeSink` builds a value from
  any walk. Both traits are implemented for what `ToValue` and
  `FromValue` cover, writing the same tree's events and refusing with the
  same errors, and `&Value` is a walker. The wire codec streams on them:
  `wire::to_bytes_of`/`encode_of` write any walk as exactly the bytes its
  tree encodes to, `wire::decode_as` reads bytes into any `FromWalk` type,
  and `wire::Encoded` walks bytes into any visitor, each checking what
  `decode` checks. A streaming walk follows at most `MAX_DEPTH`
  containers (`WireError::TooDeep`); a type refusing well-formed bytes is
  `WireError::Refused`; a walker whose own input failed answers the new
  `MapError::Stopped` and keeps its error.
- **Derived types stream.** `#[derive(ToValue)]` also implements `Walk`
  and `#[derive(FromValue)]` also `FromWalk`, so a derived configuration
  goes to wire bytes and back with no tree (about twice as fast and more,
  measured locally: `benchmarks/README.md`). Every `#[map]` attribute
  means what it means in the tree impls, and a field type with only
  `ToValue`/`FromValue` is walked and read through its own tree, so every
  type that derived before still does; enums and a flattened member go
  through the type's tree.
- **serde formats with no tree in the middle.** `guatiao-serde` joins
  serde and the visitor four ways: `Walked` writes anything that walks
  with any serde format; `from_deserializer` reads any `FromWalk` type
  from any serde deserializer; `deserialize_into` hands a document's
  events to any sink (a tree, the wire encoder); and `Serde<T, S>` walks
  and reads through `T`'s own serde impls. Each format gains
  `to_string_of` and `from_str_as` (`text::json`, `toml`, `yaml`): the
  same text and value as the tree forms, a refusal the type makes being
  the new `text::Error::Refused` naming its key. A JSON configuration
  reads into a derived type about twice as fast, and writes about four
  times as fast, measured locally. `Serializable`, `ValueSeed` and the
  `adapt` modules are those bridges now, with the same results.
  `Number::is_number` checks text against the number grammar with nothing
  allocated.
- **Values as events from C.** `guatiao_visitor` is a table of one C
  function per event and `guatiao_walker` a C function that hands its own
  data to one: `guatiao_value_visit` and `guatiao_wire_visit` walk a
  value or wire bytes into a C visitor, and `guatiao_value_from_walker`
  and `guatiao_wire_encode_walker` build a value or write wire bytes from
  a C walker, a callback's status stopping the walk. In `guatiao_serde.h`,
  each format reads a document straight into a C visitor
  (`guatiao_json_visit`), writes one from a C walker
  (`guatiao_json_emit_walker`), and turns a document into wire bytes and
  back (`guatiao_json_to_wire`, `guatiao_json_from_wire`), so a program
  in any language parses into its own objects and writes from them with
  no value in between: through callbacks, or through the wire bytes as a
  tape decoded with one crossing. Rust: `text::*::visit_str` hands a
  document to any sink.
- **Python and Dart: a document straight to plain objects and back.**
  `guatiao_serde.parse(text, format=, how=, numbers=)` answers what
  `loads(...).to_python()` does and `render(obj, format=, pretty=, how=)`
  writes what `dumps(Value.from_python(obj))` does, with no `Value`
  built; Dart's `parse` and `render` likewise, on the VM and the web. The
  document crosses once as wire bytes, read and written in the
  binding's own language by `guatiao.ffi.to_python`/`from_python`
  (Dart: `wireToDart`/`dartToWire` in `ffi.dart` and `wasm.dart`),
  which measured faster than a callback per event in both. Measured
  locally on a structured document: 2.4x to 10x faster in Python and
  1.4x to 5x in Dart than going through a `Value`; about even on one
  large string (`benchmarks/README.md`).
- **A page on configuration files.** Reading a configuration through
  guatiao rather than serde: the TOML text becomes a value, `FromValue`
  makes the type, and the schema and form come from the same derive, so
  one set of attributes describes it; with a table from serde's
  attributes to guatiao's and a worked `#[map(with = ..)]` module.
- **A field that crosses as its text.** `#[map(as_text)]` writes a field
  with `Display`, reads it with `FromStr` (a refusal carries the parse
  error's words under the field's key) and describes it as a string, to
  which `#[schema(format, pattern)]` add: a type with only those two
  traits needs no value impls to sit in a derived struct, as `T` or
  `Option<T>`.
- **Enums told apart by kind.** `#[map(untagged)]` on an enum whose
  variants each write a different kind of value (unit variants a string
  of their name, named fields a map, `Name(T)` whatever `T` reads) stores
  no tag: a reader picks the variant by the value's kind, the same way in
  every language, and the schema is an `anyOf` of the arms. The rule is
  on the encodings page. Two variants reading one kind are a compile
  error naming both. `FromValue::KINDS` and `Kinds` say which kinds a
  reader accepts; `KindBuilder::title` and `description` label a union's
  arms.
- **Any serde type as a field.** `guatiao-serde` converts a type that
  speaks serde (`toml::Table`, `serde_json::Value`, a type of your own)
  to and from a value, so a derived configuration type can hold a table
  it does not describe. On a bare field, `#[map(with =
  guatiao_serde::adapt::object)]` describes it as an open object and
  `adapt::any` as any value; the wrapper `guatiao_serde::Serde<T, S>`
  takes its schema from `S` (any value by default). A module of your own
  reuses `adapt::to_value_in` and `adapt::from_value` beside its own
  `kind`. Reading names the key it failed at and never quotes the value.
  `guatiao` itself depends on no data-format crate, not even optionally.
- **Dart and Flutter build the libraries from source.** Each Dart package
  has a build hook that builds its crate with cargo for the target being
  built (Android, once per ABI; iOS; macOS; Linux; Windows) and bundles
  the library with the app, so `flutter build` is the whole build. The
  one-time setup is rustup and the Rust targets; a missing piece (cargo,
  the Rust target, the Android NDK, Xcode) stops the build with one
  sentence naming it, the `rustup target add` line included. Cargo's
  output is cached in the app's `.dart_tool/`, and a build with nothing
  changed skips the hooks. An application's own crate is built instead,
  one file carrying every surface, with `hooks: user_defines: guatiao:
  crate: <path>` in its `pubspec.yaml`; `build: false` builds nothing.
  The packages find the bundled library through its asset id, after
  `GUATIAO_LIBRARY`. Inside a checkout the hook builds the checkout's
  crates, from pub.dev the crates.io ones at the package's version; no
  binary is downloaded. `package:guatiao/hook.dart` is that build,
  `examples/flutter_app` an app using it, and the docs site's "Dart and
  Flutter" page the setup.
- **Memory from the library's heap.** `guatiao_memory_alloc(size,
  align)` answers zeroed bytes from the library's own heap, and
  `guatiao_memory_free(ptr, size, align)` releases them. A host that
  shares no heap with the library, a page calling the WebAssembly module
  above all, puts what it passes by address there: a view's bytes, an
  out-parameter, a root it keeps.
- **Dart on 32-bit platforms.** `armeabi-v7a` and armhf Linux, whose
  4-byte pointers the package refused: its code reads the layout in
  pointer widths, and its suites run on 32-bit ARM.
- **Dart on the web.** `package:guatiao`, `guatiao_serde` and
  `guatiao_intake` run under dart2js and dart2wasm with the same API, over
  the one WebAssembly module a page loads (`await loadModule(url)`):
  `guatiao_intake.wasm`, built by `cargo build -p guatiao-intake --target
  wasm32-unknown-unknown --release`, or an application's own. Values live
  in the module's memory; what a browser cannot do (the registry, kind
  tables) throws `Unsupported`. The shared vectors run in Chrome under
  both compilers.
- **One library for an application.** A docs page, "One library for your
  application", gives the recipe: a `cdylib` crate of the application's
  that depends on the guatiao crates it wants exports their C surfaces
  beside its own functions, for any target, WebAssembly included.
  `examples/app_library` is that crate and `examples/app_host` a Rust
  program linking it beside the `guatiao` crate. Every binding's suite runs
  against it alone as well as against the crates' own libraries.
- **Channels from C.** `guatiao_wire_announce`, `guatiao_wire_send` and
  `guatiao_wire_close` write a channel frame as a BYTES value;
  `guatiao_wire_receiver_new(alloc)`, `guatiao_wire_receiver_accept(recv,
  frame, out_event)` and `guatiao_wire_receiver_free` keep each channel's
  schema and check every value against it. A `guatiao_wire_event` says
  what the frame was (`kind`, `channel`, and the schema's copy or the
  checked value, the caller's) or why it was refused: `refusal`
  (`GUATIAO_WIRE_MALFORMED`, `_NO_SCHEMA`, `_NOT_A_SCHEMA`, `_INVALID`)
  beside the status, the byte offset, the error's words, and for a value
  its schema refuses, the field and what it accepts. Nothing received is
  quoted. The wasm module exports them too.
- **Values on the wire and channels in every binding.** One value as
  bytes, frames, and a receiver whose accept answers an event or raises
  the refusal as the status's own error: Python `Value.from_wire`,
  `ref.to_wire()` and `guatiao.wire`; Dart `Value.fromWire`, `toWire()`
  and `package:guatiao/wire.dart`; Node `Value.fromWire`, `toWire()` and
  `guatiao/wire`; Go `FromWire`, `ToWire`, `WireAnnounce`/`WireSend`/
  `WireClose` and `NewReceiver`; Julia `from_wire`, `to_wire` and
  `Guatiao.Wire`; R `from_wire`, `to_wire`, `wire_announce`/`wire_send`/
  `wire_close` and `wire_receiver()`; MATLAB and Octave
  `guatiao.Value.from_wire`, `to_wire` and `guatiao.wire`; Fortran
  `guatiao_from_wire`, `guatiao_to_wire`, `guatiao_wire_*` and
  `guatiao_open_receiver`. The encodings page states the frame grammar
  and the refusals beside the value encoding.
- **Shared wire vectors**, `crates/guatiao/tests/vectors/wire.json`:
  values with their bytes, malformed inputs with the byte each is refused
  at, the frames the builders write, and a conversation through one
  receiver with every refusal. The Rust code, a C program and the
  bindings run it.
- **A migration page**, "Migrating from 0.0.0-alpha.0" on the docs site:
  every break since that release, grouped by what a consumer touches
  (values, schema and derives, kinds and providers, the loader and its
  handles, `guatiao-serde`, `guatiao-intake`, the C surface, Python and
  Dart), each with the call before and after; the Rust it shows is
  compiled by the test suite.
- **A provider's `meta` from C, Python, Dart and Node.**
  `guatiao_registry_provider_meta(reg, key, alloc, out)` writes a copy of
  the provider's `meta` map in `alloc`, which outlives the library: ABSENT
  for a provider that declares none, `GUATIAO_ERR_NOT_FOUND` for an
  unknown key. `Registry.provider_meta` (Python) and `providerMeta` (Dart,
  Node) answer it as a `Value` to close, or nothing. Its form is under
  `GUATIAO_INTAKE_PROVIDER_FORM_KEY` in `guatiao_intake.h`,
  `intake.PROVIDER_FORM_KEY` in Python and `providerFormKey` in Dart and
  Node, so a host in any of them reads a provider's form and checks it
  against `provider_config` with `intake.check`, as a Rust host does
  through `Offer::meta`.
- **The example configured greeter carries its form**:
  `derived_greeter_shouter` declares `#[provider(Greeter, config, form =
  Shouter)]`, two sections, a placeholder, a unit and a field shown only
  while `exclaim` is `true` (`exclaim` and `marks` default, so a
  configuration naming only `prefix` still builds it). The greeter host's
  tests read the form back and check it from Rust and from a C program.
- **A documentation page, *A provider's form***: how a provider writes its
  form with `#[provider(.., form = T)]`, and how a host reads it back and
  checks it from Rust, C, Python, Dart and Node, with the example greeter.
- **`into_local()`, `into_alloc(alloc)` and `is_local()` on `Value`,
  `Map`, `List`, `Text` and `Buffer`.** Owning a tree without copying one
  that is already this binary's: `into_local()` hands back a tree whose
  every container and key records `Alloc::rust()` unchanged, allocating
  nothing, and otherwise copies it there and frees the original through
  its own allocators. `into_alloc(alloc)` is the same for a named
  allocator, fallible as `clone_in` is. The proxy's return path for a
  tree is built on them.
- **`make_local_in(alloc)` on `Value`, `Map`, `List`, `Text` and
  `Buffer`**, the in-place counterpart of `into_alloc`: through `&mut`,
  every block another allocator made is moved into one from `alloc` and
  the old one freed through its own, elements moved rather than copied,
  nothing allocated when the tree is already there.
- **A kind method may take a `Value`, `Map` or `List` by value**, and it
  crosses as a move: the slot receives a pointer to the caller's node
  (`guatiao_value *`, `guatiao_map *`, `guatiao_list *`, without
  `const`), the caller forgets it and the callee owns it on every path,
  so nothing is copied. A `Text` or `Buffer` by value stays refused, with
  a message naming `&str`/`&[u8]`.
- **A kind method may take `&mut Map`, `&mut List` or `&mut Value`**:
  the caller's tree, lent for the call, which the callee may change and
  grow in place (`fn check(&self, config: &mut Map) -> Result<bool,
  ProviderError>`). It crosses as `guatiao_map *` (or `guatiao_list *`,
  `guatiao_value *`) to the caller's own node, marked in the C header as
  lent rather than handed over, and hashes apart from `&Map` and `Map`.
  Once the call returns, answered or refused, the proxy moves whatever
  the callee built in another allocator into the one the tree records
  (`make_local_in`), so nothing in the caller's tree needs the library's
  allocator; a callee that builds with the tree's own allocator causes
  no copy. `Option<&mut T>` is refused with a message.
- **`FromValue for Value`**, a copy in this binary's allocator. A
  `ToValue`/`FromValue` field may be a `Value`, `Option<Value>`,
  `Vec<Value>` or `BTreeMap<String, Value>`.
- **`Map`, `List`, `Text`, `Number` and `Buffer` are field types**, under
  all three derives and `#[derive(Form)]`: each writes as the kind it is,
  copied into the target allocator, and reads as a copy in this binary's.
  `Value` describes itself as `{}`, `Map` as an object of any keys and
  values, `List` as an array of anything, `Text` as a string, `Number` as
  a number (its exact text kept), `Buffer` as bytes. `KindBuilder::any()`
  / `any_in` write `{}`.
- **`Box<T>`, `Arc<T>`, `Rc<T>` and `Cow<'_, T>` cross as what they
  hold**, under all three derives; so do `Box<str>`, `Arc<str>`,
  `Rc<str>` and `Box<[T]>`, `Arc<[T]>`, `Rc<[T]>`, as a string and a
  list. A `Cow` reads back owned. `Schema` is implemented for `str`,
  `[T]` and `&T` too.
- **`char` is a field type**: text exactly one character (Unicode code
  point) long, `minLength` and `maxLength` 1 in its schema, read through
  `char::try_from(&value)` as well.
- **Sequences, sets, arrays, tuples and the unit are field types.**
  `VecDeque<T>` is a list; `BTreeSet<T>` and `HashSet<T>` a list with no
  element repeated (`uniqueItems: true`; a repeated element is refused on
  read); `[T; N]` a list of exactly `N` (`minItems` = `maxItems` = `N`);
  a tuple of up to 12 a list by position (`prefixItems`, `items: false`);
  `()` a null.
- **A map may be keyed by something other than text**: `BTreeMap<K, V>`
  and `HashMap<K, V, S>` take any `K: MapKey`, a new public trait
  implemented for the text types, every integer, `char` and `bool`.
  The object is keyed by the key's text and its schema states the key's
  shape in `propertyNames` (`^(0|[1-9][0-9]*)$` for an unsigned
  integer); a key that does not read back, or two that read as one, is
  refused. `HashMap`/`HashSet` take any hasher.
- **The schema reader and validator know `prefixItems`, `uniqueItems`
  and `propertyNames`** (`vocab::PREFIX_ITEMS`, `UNIQUE_ITEMS`,
  `PROPERTY_NAMES`, `GUATIAO_KEY_*` in the header): `Kind::Tuple`, with
  `Kind::positions()`, reads a tuple, and validation enforces each
  position, the length, unique elements and every key's shape.
  `KindBuilder::tuple`, `null`, `.unique_items()` and
  `.property_names(..)` write them. `guatiao-intake` flattens a tuple by
  position (`pair[0]`) and resolves a path into one.
- **Paths, addresses, non-zero integers and `SystemTime` are field
  types.** `PathBuf` (and `Box`/`Arc`/`Rc<Path>`) is its text, a path
  that is not UTF-8 refused on write with `ValueError::NotUtf8`;
  `IpAddr`, `Ipv4Addr`, `Ipv6Addr` and the three socket addresses their
  `Display` text, described with `format: ipv4` / `ipv6` or, for a
  socket address, a `pattern`; every `NonZero*` an integer, `minimum: 1`
  unsigned and `not: {const: 0}` signed; `SystemTime` RFC 3339 in UTC
  (`2026-10-21T13:45:00.5Z`, `format: date-time`), read with any offset
  and refused naming the byte it stopped at. Each of the addresses and
  `PathBuf` is a `MapKey`. The validator enforces `not`
  (`vocab::NOT`, `GUATIAO_KEY_NOT`); `format` stays an annotation.
- **`ValueError::Unrepresentable`**: a value with no spelling in the form
  it is written as, such as a time outside the years 0000 to 9999
  (`GUATIAO_ERR_BAD_VALUE` across the C surface).
- **`std::time::Duration` is a field type**, written as the list
  `[secs, nanos]` (a `u64`, then nanoseconds below 1 000 000 000, the
  order of C's `struct timespec`), described as that tuple. A read also
  takes a number of seconds, exactly from its text (`1.5`, `2e-3`; not
  negative, no finer than a nanosecond), and the `{"secs", "nanos"}` map
  serde writes.
- **`guatiao::Span`**, a length of time in calendar units: years, months,
  weeks, days, hours, minutes, seconds and nanoseconds, one sign for the
  whole span, equal unit by unit (`P1D` is not `PT24H`). Its text is an
  ISO 8601 duration (`P1Y2M3W4DT5H6M7.5S`, `-P1D`, `PT0S`), canonical
  from `Display`; `FromStr` also reads `1y 2mo 3w 4d 5h 6m 7s 500ms 1us
  1ns` (spaces optional, `min` for minutes). Builders `years(n)` ..
  `nanoseconds(n)`, getters `get_years()` .., `is_zero`, `is_negative`,
  `abs`, `negate`, `Neg`, `From<Duration>`, `TryFrom<Span> for Duration`
  (exact units only). A field type written as its text, `format:
  duration`.
- **`ValueError::Unparsed { at, expected }`**: text refused by a grammar,
  naming the byte offset and what was expected there, never the text.
- **`guatiao::{Date, Time, DateTime, Timestamp}`**: a calendar date
  (`2026-10-21`, `format: date`), a time of day (`13:45:00.5`), a civil
  date and time with no offset (`2026-10-21T13:45:00.5`), both described
  with a `pattern` because JSON Schema's formats for them require an
  offset, and an instant (RFC 3339 read with any offset, written in UTC,
  `format: date-time`). No time zones; the years 0000 to 9999; a refusal
  names the byte offset. Each is a field type and a `MapKey`, `Copy`,
  `Ord` and `Hash`. `Date::checked_add` and `DateTime::checked_add` apply
  a `Span`: years and months first with the day clamped to the month's
  end (`2026-01-31` + `P1M` = `2026-02-28`), then weeks and days, then
  the time units, carried across midnight. `SystemTime` reads and writes
  through `Timestamp`, and an offset that moves an instant outside the
  years is now refused when read rather than when written again.
- **Dates, times and spans from C.** `guatiao_{date,time,datetime,
  timestamp,span}_{parse,format,normalize}` read text into a plain struct
  (`guatiao_date`, `guatiao_time`, `guatiao_datetime`, `guatiao_timestamp`,
  `guatiao_span`), write a struct as canonical text and rewrite text
  canonically, with the Rust types' own grammar; a refusal is
  `GUATIAO_ERR_BAD_VALUE` and a `guatiao_text_error` holding the byte
  offset and what was expected there. `guatiao_date_add_span` and
  `guatiao_datetime_add_span` apply a span, and `guatiao_duration_read`
  reads an exact length in any of its three spellings. A C program reads
  every vector of `tests/vectors/time.json` through them in the suite.
- **`guatiao::Secret<T>`**, a value nobody prints: it crosses as `T`, its
  schema is `T`'s with `writeOnly: true` and `x-sensitive: true`, and its
  `Debug` and `Display` print `[redacted]`. `expose()`, `into_inner()`,
  `From<T>`. No constant-time comparison and no wiping on drop, both
  stated.
- **`guatiao_schema_redact`**, redaction from C: a copy of a value with
  every secret replaced by a placeholder, local `$ref`s followed first.
- **`guatiao-intake`: a secret typed as text is masked in a created
  form.** `for_schema` (and `for_field`, `form_for`) give a text field
  marked `x-sensitive` or `writeOnly` the `password` widget.
- **Python: `guatiao.time` and `guatiao.redact`.** Dates, times of day,
  civil date-times and instants as `datetime.date`, `datetime.time`,
  naive and aware `datetime.datetime`, an exact length as `timedelta`, a
  calendar length as `guatiao.time.Span`, all through the C functions and
  checked against the shared vectors; `normalize` keeps every nanosecond.
  `datetime` counts microseconds and starts at year 1, and the docs say
  what that loses. A refused text raises `guatiao.Unparsed`, a
  `ValueError` with the byte offset.
- **Dart: `package:guatiao/time.dart` and `redact`.** `PlainDate`,
  `PlainTime` and `PlainDateTime` for the civil forms (a `DateTime` would
  carry a zone), a UTC `DateTime` for an instant, a `Duration` for an
  exact length, and a `Span` class, all through the C functions and
  checked against the shared vectors. A refused text throws `Unparsed`, a
  `FormatException` with the byte offset.
- **The derives take every struct shape, and generics**, as serde writes
  them: a newtype struct (or one marked `#[map(transparent)]`) is its
  field's value and describes its field's kind; a tuple struct is a list
  by position, described with `prefixItems`; a unit struct is a null. A
  generic type's parameters are each bound by the trait derived;
  lifetimes and const parameters pass through. `#[derive(Form)]` takes
  generics too.
- **A tagged enum's variant may hold one type, `Name(T)`**: the name
  under the tag, then `T`'s map beside it, the arm declaring `T`'s
  fields (serde's internally tagged newtype). A `T` that writes no map
  is refused when written, with `ValueError::WrongKind`.
- **`#[map(flatten)]`, `#[map(with = path)]`,
  `#[map(skip_serializing_if = path)]` and
  `#[map(deny_unknown_fields)]`** mean what serde's do: a flattened
  member's keys are written beside the others and its fields join the
  schema's (two on one key refused with `ValueError::DuplicateKey`); a
  `with` module's `to_value_in`, `from_value` and `kind` convert a field;
  a predicate leaves a key out (with `default` to read it back); and a
  key no field declares is refused on read. `alias` is refused by name: a
  schema refuses every key it does not declare.
- **An "Encodings" page** on the docs site states every form above for
  any language: the value, a JSON example, what a reader accepts, the
  schema, and the exact grammars of the RFC 3339 timestamp and of
  `Span`'s ISO 8601 and friendly forms. The C header and the crate's
  shipped `AGENTS.md` point at it; the latter lists every field type
  with its value and schema.
- **A guide to passing data**: the docs site's "Passing data" page and a
  section of the crate's shipped `AGENTS.md`, on returning trees by value
  and taking them by value when kept, building an answer in the
  allocator a call carries (`<method>_in`), lending a tree to be changed
  in place (`&mut Map`) and building what goes into it with its own
  allocator, moving rather than copying, every way to a tree you own and
  when it copies, and the C conventions.
- **Sources: libraries that come and go while the host runs.** A
  source is kept for the registry's life and serves ordinary libraries
  it lists as data, opens and is told it may close: a Rust `Source`
  trait (`Registry::add_source`), the C table `guatiao_source_info`
  (`add_source_table`, `guatiao_registry_add_source`), and a file
  exporting `guatiao_source` (`add_source_file`,
  `guatiao_registry_add_source_file`), which is never unmapped.
  `watch_dir` keeps a directory in step with disk. `refresh()` (C
  `guatiao_registry_refresh`) re-lists every source and diffs by source,
  id and stamp: new candidates load, a changed one loads before its old
  build is retired, a vanished one is retired, a library the host
  retired stays out until it changes, and every refusal is reported in
  `Refreshed` rather than failing the call. A served library closes
  through `collect`/`unload` once nothing holds it, and its source is
  told once. Nothing runs on its own: no thread, no watcher. A source
  file declares `source=<what it serves>`, and a scan reports it as
  `Skipped::Source` without loading it. Python and Dart:
  `add_source_file`/`addSourceFile`, `watch_dir`/`watchDir`, `refresh`.
- **Python: a kind is a typed `Protocol` class, called and served from
  Python.** `class Greeter(kinds.KindProtocol, Protocol, kind="greeter",
  floor_hash=...)` lists a kind's methods in table order; the shapes are
  read from the annotations (`str`, `bytes`, `bool`, `float`, the width
  aliases `kinds.I8`..`kinds.U64`, `Map`, `Ref`, `kinds.MapAnswer`,
  `Taken[...]`, `Lent[...]`, an object kind class as an answer), with
  `@required` and `@fallible` for the slot's place and `err`, and a
  `TypeError` at class creation names a method no shape fits. It builds
  the table's `ctypes.Structure` or checks one written by hand; mypy and
  pyright check code calling or implementing it. `Registry.bind(key,
  Greeter)` and `Instance.bind(Greeter)` answer a `Remote` whose methods
  take and return Python values: a map lent to a slot is changed where it
  stands, a `Value` handed over is left ABSENT, an answer is built in the
  binding's allocator, an absent slot raises `Unsupported`. A Python
  object, inheriting the kind class or not, is handed or lent to a slot
  as an object of an object kind, through a table this binding builds
  over its class; an object a slot answers is a `kinds.Object` whose
  `close()` calls its `destroy`. A refusal crosses with its status and
  words; an exception in a Python method crosses as
  `GUATIAO_ERR_INTERNAL` naming it. `kinds.Kind` and `kinds.Method`, with
  the shapes of `kinds.shapes`, describe a kind without a class.
- **Python: a module of provider classes is a library.** A provider is a
  class inheriting `guatiao.provide.Provider` and the kind classes it
  serves (`class Hello(provide.Provider, Greeter)`); a method a kind
  requires and the class lacks is a `TypeError` when the class is
  created. Its name defaults to the class name in snake_case; `named`,
  `display_name`, `version`, `meta`, `default` and `config_schema` are
  class keywords; `available` is a classmethod. An `__init__` taking
  nothing makes the provider its one instance; one taking a `config`
  annotated with a dataclass or a `TypedDict` declares the schema hosts
  check against and receives the configuration as that type. A module is
  the library: its `__name__` the id, its `__version__` the version, its
  providers the provider classes in `__all__` or, without it, those it
  defines. Its `meta` merges the installed distribution's metadata
  (summary, licence, authors, project URLs, licence files as `notices`),
  the module's docstring, `__author__`, `__license__` and
  `__copyright__`, and a `_meta_` mapping. `provide.library_of(module)`
  builds it once; `provide.library(id, version, providers=...)` builds
  one without a module; `Registry.register_library` takes either. A host
  in any language calls it as it calls a Rust or C library.
- **Python: `guatiao.use_library(path)`** names the guatiao library to
  load before the first native call, a file or a directory, ahead of
  `GUATIAO_LIBRARY`; naming another once one is loaded raises
  `RuntimeError`. A program that carries the guatiao functions under its
  own name points the binding at itself.
- **Python: the package is typed** (`py.typed`) and checked with
  `mypy --strict`, as are the Python examples; `Map.get(key, default)`
  answers plain data like a `dict`.
- **`guatiao-source-py`, a source of libraries written in Python.** A cdylib
  exporting `guatiao_source` and declaring `source=python`: a host in any
  language adds it with `add_source_file` and a configuration naming
  where Python libraries are described (`dirs`, `manifests`) and what to
  put on `sys.path` first (`paths`). Each library is a manifest,
  `*.guatiao` of type `python`, naming its `module`, the `kinds` it serves, the
  `paths` it imports from, and optionally its `version` (otherwise a
  literal `__version__`, read without importing). Listing imports
  nothing; opening imports the module afresh and refuses one whose name,
  version or kinds differ from the manifest; closing drops the modules it
  imported, so a refresh serves edited code while instances of the old
  build still answer. One interpreter serves the program and is never
  finalised. It builds for CPython's stable ABI from 3.9, is not
  published, and is built by whoever ships it.
- **Python: an error raised with a message alone carries its class's
  status** (`guatiao.BadValue("nobody to greet")`), which is how Python
  code refuses a call.
- **An example host in Python**, `examples/python_host/`: it scans for
  greeter libraries in any language, or adds the `guatiao-source-py` bridge, and
  calls every slot of the kind, objects included. The greeter kinds are
  Python classes beside their C header,
  `examples/greeter_kind/python/greeter_kind.py`, and
  `examples/python_provider/` holds two libraries written in Python.
- **Node.js and TypeScript bindings**, `bindings/node/guatiao/` (npm `guatiao`):
  typed ESM over koffi, for Node 22 and later, shipping no native code.
  `Value`, `Ref`, `MapRef` and `ListRef` over a tree (numbers keep their
  text and read as `number` or `bigint`; absent is `undefined`), `using`
  or `close()` to free; `guatiao/serde` (`loads`, `dumps`, `ParseError`),
  `guatiao/intake`, `guatiao/time` (`PlainDate`, `PlainTime`,
  `PlainDateTime`, `Span`, instants as `Date`, exact lengths as
  `{ seconds, nanoseconds }`), `redact`, and the status errors. The
  library is found through `GUATIAO_LIBRARY` or `useLibrary(path)`.
- **Node: the registry, kinds and providers.** `Registry` (scan, load,
  rank, `create`, `retire`, `collect`, `unload`, `addSourceFile`,
  `watchDir`, `refresh`) and `Instance`; `guatiao/kinds`: a kind is a
  typed value, `kind('greeter', { floorHash, methods: { greet: { args:
  [t.str], answer: t.map, required: true, fallible: true } } })`, whose
  `Implementation` a provider class implements and whose `Remote` a
  caller holds, every slot shape both ways, objects of object kinds
  handed over, lent and answered; `guatiao/provide`: `class Hello extends
  Provider implements Greeter` with `static kinds`, configurations from
  `s` schemas, `library(id, version, { providers })`, and
  `libraryOf(module)`, an ES module of a package as a library named and
  versioned by its `package.json`. A provider's answer is built in the
  allocator the caller's carrier names; a call from a thread Node did
  not start runs on Node's main thread when its event loop turns.
- **`examples/greeter_caller/`**, a cdylib whose C functions,
  `greeter_caller_run(host, key, name, out)` and
  `greeter_caller_wide(host, key, out)`, call every slot of a greeter, or
  of a `wide` provider with 64-bit integers at their limits, through the
  kind's Rust proxy, for a host in another language to have its providers
  called from Rust; and the Node examples,
  `examples/node_host/` (a host in TypeScript) and
  `examples/node_provider/` (a library written in TypeScript), with
  the greeter kinds described in `examples/greeter_kind/node/`.
- **Go bindings**, `bindings/go/guatiao/` (module
  `github.com/Boriken-Dev/guatiao/bindings/go/guatiao`): cgo over the ABI's C
  header, for Go 1.26 and later, loading the library at run time
  (`GUATIAO_LIBRARY` or `UseLibrary(path)`) and shipping no native code.
  `Value`, `Ref`, `MapRef` and `ListRef` over a tree (numbers keep their
  text as `Number`), `Close` to free; Go data converts both ways as
  `encoding/json` does, structs by their `guatiao` or `json` tags,
  `time.Time` as an instant and `time.Duration` as an exact length;
  `SchemaOf[T]()`, the JSON Schema a configuration struct describes;
  `serde` (`Parse`, `Emit`, `ParseError`), `intake`, `civil` (`Date`,
  `Time`, `DateTime`, `Span`, `Length`), `Redact`, and the status errors
  matched with `errors.Is`.
- **Go: the registry, kinds and providers.** `Registry` (scan, load,
  rank, `Create`, `Retire`, `Collect`, `Unload`, `AddSourceFile`,
  `WatchDir`, `Refresh`) and `Instance`. A kind is a Go interface marked
  `//guatiao:kind greeter greeter_vtable`, each optional slot an
  interface of its own; the command `guatiao-kind`, run by `go generate`,
  writes from the kind's C header the descriptor (`GreeterKind`), a
  remote implementing every interface (`GreeterRemote`) and the cgo
  calling and serving each slot. A provider is any Go type implementing
  the interface, named with `Single` or `Configured` (built from a
  configuration struct, its schema from the struct's tags) in a library
  `LibraryOf` names by the providers' package and versions from the build;
  registered in the process, or built with `-buildmode=c-shared` as a file
  any host's scan loads, which is never unmapped. A slot runs on the
  thread that calls it and builds its answer in the allocator the
  caller's carrier names. The Go examples: `examples/greeter_kind/go/`,
  `examples/go_host/` and `examples/go_provider/`, a module of their own.
- **Julia bindings**, `bindings/julia/Guatiao/` (package `Guatiao`): `ccall` over
  the ABI, for Julia 1.10 and later, with nothing to compile and no
  dependency outside the standard library; the library is found through
  `GUATIAO_LIBRARY` or `Guatiao.use_library(path)`. `Value`, `ValueRef`,
  `MapRef` (an `AbstractDict`) and `ListRef` (an `AbstractVector`, from
  1) over a tree, `close` to free; Julia data converts both ways
  (`Dict`s, vectors, `NamedTuple`s, structs, enums), `decode(T, n)`
  reading integers exactly, numbers keeping their text as `NumberText`;
  `Guatiao.schema(T)`, the JSON Schema of a type, and `Guatiao.@config`,
  `@kwdef` that also puts defaults and docstrings in it; `Dates.Date`,
  `Dates.Time`, `Dates.DateTime`, `Timestamp`, `Span` and `Length`;
  `Serde`, `Intake`, `redact`, and `GuatiaoError` with the status table.
- **Julia: the registry, kinds and providers.** `Registry` (scan, load,
  rank, `create`, `retire!`, `collect!`, `unload!`, `add_source_file!`,
  `watch_dir!`, `refresh!`) and `Instance`. `@kind` declares a kind from
  its C header: an abstract type, a generic function per slot, and a
  remote subtype calling the slots. A provider is a struct with methods
  for its kinds' functions, declared with `@provider` (`serves`,
  `config`, `available`, ...), in a library `library_of` reads from a
  package: id from the module, version, authors and licence from its
  `Project.toml`. A slot runs on the thread that calls it, a thread Julia
  did not start included, and builds its answer in the allocator the
  caller's carrier names; every call that can reach a library is made in a
  GC-safe region. The Julia examples: `examples/greeter_kind/julia/`,
  `examples/julia_host/` and `examples/julia_provider/`.
- **R bindings**, `bindings/r/guatiao/` (package `guatiao`, version `0.0.0.1`
  for this alpha: R takes no letters in a version, so `0.0.0-alpha.N` is
  written `0.0.0.N`): a source package for R 4.2 and later whose C glue,
  compiled when it installs, needs libffi and opens the library found
  through `GUATIAO_LIBRARY` or `use_library(path)`. `value()` builds a
  tree from R data (named lists are maps, unnamed lists and vectors are
  lists) and `$`, `[[`, `names`, `length`, `as.list`, `value_data()` read
  it, with `push`, `insert`, `delete`, `clear` and `merge_from` to change
  it; numbers keep their exact text (`number()`) where a double would
  lose it. `schema_of()` writes the JSON Schema of an S4 class and
  `from_value()` reads a value back as one; `config_class()` adds
  defaults and docs. `Date`, `civil_time`, `civil_datetime`, `instant`,
  `span` and `exact_length`; `serde_parse`/`serde_emit`, the `intake_*`
  functions, `redact`, and `guatiao_error` with the status table.
- **R: the registry, kinds and providers.** `registry()` answers an
  object whose methods (`$scan_dir`, `$providers`, `$bind`, `$create`,
  `$retire`, `$collect`, `$unload`, `$add_source_file`, `$watch_dir`,
  `$refresh`) host libraries. `kind()` declares a kind from its C header:
  a virtual S4 class, a generic per slot (`method()`, with `lent()` and
  `taken()` shapes) and a remote class calling the slots. A provider is an
  S4 or Reference class containing its kinds with methods of their
  generics, declared with `provider()`, in a library `library_of()` reads
  from a package: id, version, authors and licence from its `DESCRIPTION`,
  its licence and notice files as notices. A slot an R object serves runs
  on R's main thread only: called from any other thread it answers
  `Unsupported` without running, and a destroy asked for there waits for
  R's thread. The R examples: `examples/greeter_kind/r/`,
  `examples/r_host/` and `examples/r_provider/`.
- **R: 64-bit integers cross exactly.** A kind's integer slots take an R
  integer, a whole double, a `number()`, a string spelling an integer or a
  `bit64::integer64`, read exactly and range-checked, a refusal naming the
  slot (`wide.echo_i64(x): out of range for int64`). A 64-bit answer, and
  a 64-bit argument a provider written in R is handed, is what `int64`
  says on `kind()` or `call_slot()`: `"auto"` an R integer when it fits, a
  double up to 2^53, else a `number` with its exact text; `"number"`;
  `"double"`; or `"integer64"`. `span()` and `exact_length()` keep a unit
  past 2^53 as its exact text, and `time_parse("span")` and
  `read_length()` answer one rather than refusing it. `bit64` is
  suggested, never needed: `value_data(numbers = "integer64")` and
  `int64 = "integer64"` answer an `integer64` and name the package when
  it is not installed, and `"auto"` never answers one.
- **A `wide` example kind**, `examples/greeter_kind/`: one slot taking and
  answering an `int64_t`, one a `uint64_t`, served by the derived Rust
  greeter and the greeter written in C, so a binding can cross 64-bit
  integers at their limits both ways.
- **Every binding crosses 64-bit integers through the `wide` kind.** Go
  (`greeterkind.Wide`, written by `go generate`), Julia, MATLAB and Octave
  and Fortran declare it beside the other example kinds. The suites of
  Python, Node, Dart, Go, Julia, MATLAB and Octave, Fortran and C++ (R's
  already did) send 2^53 + 1, INT64_MIN and INT64_MAX through `echo_i64`
  and 2^53 + 1, INT64_MAX + 1 and UINT64_MAX through `echo_u64` to the
  provider written in Rust, the one in C and one written in the binding,
  exactly; where a suite has Rust call its provider, `greeter_caller_wide`
  reads the same six back. A value that does not fit is refused naming the
  call in Python (`OverflowError`), Node (`RangeError`), Julia
  (`InexactError`) and MATLAB and Octave (`guatiao:BadValue`); Go and C++
  take the slot's own 64-bit types. Dart and Fortran have no unsigned
  64-bit integer: a `uint64` is the signed integer holding its bits,
  negative past 2^63 - 1 (UINT64_MAX is -1; in Dart,
  `BigInt.from(x).toUnsigned(64)` is the number).
- **MATLAB and GNU Octave bindings**, `bindings/matlab/guatiao/`: the `+guatiao`
  package, `classdef` and functions that MATLAB R2024a and later and
  Octave 8.4 and later both run, over one MEX gateway in C built on the
  user's machine (`pkg install` in Octave, `guatiao.build()` in MATLAB)
  that needs libffi and opens the library found through `GUATIAO_LIBRARY`
  or `guatiao.use_library(path)`. `guatiao.Value` builds a tree from
  structs, cell arrays, text, numbers, `uint8` and `containers.Map`, with
  views (`v.at('tags')`) to read and change it in place and `data()` to
  read it back; an integer past 2^53 reads as `int64`/`uint64` and a wider
  number as `guatiao.Number`, its text kept. `guatiao.Config` and
  `guatiao.field` write a configuration's JSON Schema and read one back
  with its defaults. `guatiao.Date`, `TimeOfDay`, `DateTime`, `Timestamp`,
  `Span` and `Duration`, with MATLAB's `datetime` and `duration` written;
  `guatiao.serde.parse`/`emit`, the `guatiao.intake` functions,
  `guatiao.redact` and `guatiao.validate`. Errors carry identifiers
  `guatiao:<Status>`. The Octave package and the MATLAB toolbox are built
  as release assets.
- **MATLAB and Octave: the registry, kinds and providers.**
  `guatiao.Registry` hosts libraries (`scan_dir`, `providers`, `bind`,
  `create`, `retire`, `unload`, `add_source_file`, `watch_dir`,
  `refresh`). A kind is a class inheriting `guatiao.Kind`, described once
  with `guatiao.Kind.describe` and `guatiao.slot` (`guatiao.lent`,
  `guatiao.taken`), with a method per slot; a remote is an instance of it.
  A provider is a handle class inheriting its kinds and overriding their
  methods, marked by a `Provider = guatiao.provider(...)` constant, in a
  library `guatiao.library_of` reads from a folder: id, version, authors
  and licence from its `DESCRIPTION`, its licence and notice files as
  notices. A slot M code serves runs on the interpreter's thread while a
  call into guatiao is in progress (`guatiao.serving` makes one for C code
  of one's own); otherwise it answers `Unsupported` without running, and
  a destroy asked for there waits for the next call. The examples:
  `examples/greeter_kind/matlab/`, `examples/matlab_host/` and
  `examples/matlab_provider/`.
- **Fortran bindings**, `bindings/fortran/guatiao/`: the fpm package `guatiao`
  (a git dependency on the repository, whose root `fpm.toml` builds it)
  and the CMake target `guatiao::fortran`, pure Fortran 2008 over
  `iso_c_binding`, tested with gfortran, LLVM flang and Intel ifx. The
  library is opened at run time (`GUATIAO_LIBRARY` or
  `guatiao_use_library(path)`), so a program links nothing of it. A
  `guatiao_value` is a counted handle on a tree: copies share it, the last
  one going or `close()` frees it, and `set`, `push` and `get` are generic
  over Fortran's types, numbers keeping their exact text and reals written
  as their shortest round-trip text. `guatiao_config` is a configuration
  type that describes its schema field by field and decodes the checked
  value; `guatiao_validate`, `guatiao_redact`, `guatiao_serde`
  (`guatiao_parse`/`guatiao_emit`), `guatiao_intake` and `guatiao_civil`
  (dates, times, instants, spans, exact lengths). Every call takes an
  optional `stat`/`errmsg` pair.
- **Fortran: the registry, kinds and providers.** `guatiao_registry`
  hosts libraries (`scan_dir`, `providers`, `create`, `retire`, `unload`,
  `add_source_file`, `watch_dir`, `refresh`), every answer a value in its
  allocator. A kind is an abstract type extending `guatiao_impl` with a
  deferred procedure per required slot, written once in a kind's module
  with a remote type and `bind(c)` glue; a slot method reports through an
  allocatable `guatiao_error`. A provider is a type extending the kind,
  its optional slots declared where it is registered; a library is
  `guatiao_new_library(id, version)` with `single` and `configured`
  providers, registered in process (`guatiao_register_library`) or built
  as a library file whose entry and `guatiao_declares` are written in
  Fortran. A served slot runs on the thread that calls it; a Fortran
  library is never unmapped. The examples: `examples/greeter_kind/fortran/`,
  `examples/fortran_greeter/` and `examples/fortran_host/`.
- **The C headers are tested as C++.** `guatiao.h`, `guatiao_serde.h` and
  `guatiao_intake.h` compile alone and together as C++11, C++17 and
  C++20 with warnings as errors (C++14 under MSVC's `cl`, its oldest
  mode), and a C++ program calling one function from each links and
  runs. `GUATIAO_CXX` picks the compiler; `cl` and `clang-cl` take MSVC
  flags.

### Changed

- **`guatiao_flutter` draws a list or a map of variants as entries with
  fields**, in place of value chips and JSON boxes. Each entry holds the
  variant's choice and the chosen arm's fields, and the form model answers
  for them at paths such as `steps[0].command`. A new entry is the entries'
  `default` or their only arm, else it holds no arm and `check()` says one is
  needed.
- **A written form lies over the implied one.** `provider_form` and
  `form_for` (and `guatiao_intake_provider_form`, `guatiao_intake_form_for`,
  and every binding's) answer the declared or assigned form laid over the one
  the schema implies, hint by hint, instead of that form alone: it keeps the
  `password` and file widgets without naming them, and the
  schema's sections unless it writes its own.
- A refused number's `expected` leaves out a limit that is only that of its
  integer type, and says "of at least 1" and "of at most 9" where it said "no
  less than 1" and "no greater than 9".
- `unredact` puts a stored secret back only where `redact` hides it in the
  result. A placeholder moved into an arm of an `anyOf` that does not mark it
  is refused, and `destinations_changed` lists it.
- **`guatiao-remote-server` seats waiting handshakes by source address**
  (IPv4 address, IPv6 `/64`, or a source of its own per local or
  shared-memory connection), through cabuya's `places::Lobby`, with
  `--max-handshakes N` (default 64) in all and
  `--max-handshakes-of-an-address N` (default 32, never above the total)
  from one address. A newcomer always gets a seat and ends the oldest
  waiting connection of its address or of a source holding the most,
  reported sparingly, so silent connections from one address cannot shut
  other addresses out.
- `guatiao_flutter`'s `FormModel` throws `ArgumentError` for a schema that as
  a whole is a map, a variant without `properties` or a list, which drew an
  empty page.
- `guatiao_flutter` hides a problem given to a form once what it is about
  changes; another `problems` map shows it again.
- `guatiao_flutter`'s dropdowns show a long label whole, on several lines.
- `guatiao_flutter`'s advanced fields start unfolded where one of them is set.
- `guatiao_flutter`'s forms can be gone through with arrows and OK alone, as
  with a remote: suggestions show on OK, an arrow into a list or a map lands
  in a box or a row and not on a button that adds or removes, Left leaves an
  empty box, and an add box keeps the focus after Done.
- `guatiao_flutter`'s radio buttons say the default in its own choice's row,
  "TCP (default)", which stands chosen while the field holds nothing and empties
  it when chosen. The row "Default: TCP" above the choices is drawn only for a
  default that is not one of them, for a secret, and where the app words the
  field's `unset`.
- **guatiao-source-remote: WebSocket and WebTransport run on
  [coqui-transport-web](https://github.com/Boriken-Dev/coqui-transport-web)**,
  the library the entry further down names, under its new name and at a newer
  revision, and so does `examples/wire_over_webtransport`. The crate's API
  and the remote protocol are unchanged. What differs: an `https://` client
  of a peer on this machine given no local address binds loopback, not every
  interface; a channel holds at most 64 MiB of messages (and one more) ahead
  of its reader, however many messages it may hold; and rustls is held below
  0.23.48, which deprecates the ring provider, so a lock file holding a later
  one moves back.
- **guatiao-source-remote: a `quic://` client of a peer on this machine binds
  loopback**, not every interface, so a firewall has nothing to ask about.
- **`schema::unredact` fails with `UnredactError`**, whose `Refused` lists
  every placeholder that cannot be put back as `Bound { key, by }`;
  `ValueError::Unpaired` is gone. `guatiao_schema_unredact` takes a seventh
  argument, `out_error` (null allowed), for the same list as `[{key, by}]`.
- **A refusal names the keyword that refused and its limit.** The map
  `guatiao_schema_validate` writes holds `keyword` and `limit` after
  `expected`: the JSON Schema keyword as the schema spells it (`minimum`,
  `maxLength`, `pattern`, `enum`, `required`, `x-variant-tag`...) and that
  keyword's own value copied from the schema, its number's exact text kept
  (the missing member's name for `required`, the arms' names for
  `x-variant-tag`; no `limit` for a keyword whose value is a subschema;
  neither key where no keyword refused, as for a tree nested too deep).
  `docs/encodings.md` states it, and `crates/guatiao/tests/vectors/refusals.json`
  is run by the Rust, Python, Dart and Node suites. In Rust,
  `ValidationError::BadValue` carries `refusal: Option<Refusal>`
  (`Refusal::keyword`, `limit`); the wire receiver's invalid detail holds
  both, and so does each binding's type for it (`Invalid` in Python, Node
  and Dart, `Refused` in Go and Julia, the receiver's refusal in R, MATLAB
  and Octave, and Fortran). guatiao-intake's `validate_texts` and
  `guatiao_intake_check` say the same of a store's and a condition's
  refusal (`FormError::ConditionRefused` carries `refusal`).
  `guatiao_flutter`'s `FormWords.invalid(field, refusal)` takes a
  `FormRefusal` with the keyword and limit beside `expected` and `message`.
- **A library through which records crossed stays mapped.** From the
  first record lent through its slots, the `unload` slot `providers!`
  writes answers `GUATIAO_ERR_BUSY` for good, so `unload` and `collect`
  leave it mapped: releasing a record runs the library's code, on any
  thread. A library written in C says the same from its own slot.
- **`unload_unchecked` overrules a slot answering `GUATIAO_ERR_BUSY`**,
  beside a held lease and a missing slot; any other refusal still stands.
  It is the host's word that nothing the library handed out is alive,
  records included (`Registry::unload_unchecked`,
  `guatiao_registry_unload_unchecked`, and each binding's).
- **`guatiao_flutter` draws with `package:material_ui`** in place of
  `package:flutter/material.dart`, which Flutter deprecates in its favour:
  a form follows the theme of an app built on that package, where the two
  kits side by side lost it. An app still on `package:flutter/material.dart`
  moves to `material_ui`, or gives the form a `Theme` and a `Material` of
  that package's. Flutter 3.47 (Dart 3.13) or later.
- **A faster Dart tape writer for text.** `dartToWire` (and `render` in
  `guatiao_serde`, which writes through it) copies ASCII text straight into
  its buffer instead of encoding it into a list of its own first; from the
  first other character the rest is encoded. The bytes written are
  unchanged. Measured locally and provisionally (Windows ARM64, Dart
  3.12.2, medians of alternating runs, the JIT then compiled code): a map
  holding a 1 MiB ASCII string 4.0 ms to 1.3 ms and 2.8 ms to 1.0 ms; the
  same string ending in one non-ASCII character 3.8 ms to 1.3 ms and 2.8 ms
  to 1.0 ms; a map of fifty short strings about 2x faster in both; a 1 MiB
  string of mixed non-ASCII text unchanged within the spread.
- **The Node packages share one set of status errors.** `guatiao`'s
  `src/status.ts` holds the status codes, `GuatiaoError`, the per-status
  classes and `errorFor`, and `guatiao-remote` compiles it in instead of
  keeping a copy; both constructor forms, `(message)` and `(status,
  message)`, work in both.

- **Breaking: `TlsConfig::open` takes the application's storage, not a
  directory.** It takes any `tls::storage::Storage` (coqui-peer's, exported
  as `transport::tls::storage`, with `Memory` and `Folder`), keeps the
  identity in its record `identity.pem` and the trust store beside it, and
  returns the storage's own error unchanged. `Identity::open_or_create` and
  `Identity::read` take a storage and a record's name, `TrustStore::open` a
  storage and returns no `Result`, `TrustStore::remove` the fingerprints it
  removed, and `TrustStore::with_ipv6_prefix` is the builder's
  `ipv6_prefix`. The settings `state_dir` and `identity_file` and the
  server's `--state-dir` and `--identity` still name files, and files already
  written keep working. A program that opened such a directory with
  `TlsConfig::open(dir)` finds its accepted peers under `peers/`:
  `TlsConfig::new(Identity::open_or_create(&Folder::at(dir), IDENTITY_FILE)?)`
  `.store(TrustStore::open(Folder::at(dir.join("peers"))))`.
- `guatiao-remote-server --waiting` and `--accept` work on a state directory
  no client has reached yet: `peers/` is made for the first one.
- **Breaking: a TLS policy's flat waiting caps are the table `waiting`.**
  `waiting_per_source`, `waiting_total` and `waiting_rerecord_secs` in a
  `policy` map, a manifest's `[policy]` table or the server's `--policy` file
  are `waiting = { per_source, total, rerecord }` now, `rerecord` a duration
  (`60`, `30s`, `250ms`), as coqui-peer-tls reads a policy; the old keys are
  unknown keys and refused. `profile` keeps its meaning here.
- **A rotating WebTransport listener's certificates come from
  coqui-peer-tls, keyed on P-256.** Its identity builder makes them, with the
  name and extensions a browser pinning a certificate by its hash needs, and
  the certificate maker of this crate and its `rcgen` dependency are gone.
  The link's TLS configurations and verifiers are built through coqui-peer-tls's
  builders. Until the coqui crates are released, guatiao-source-remote names
  coqui-peer, coqui-peer-tls and coqui-net-acl by git revision; a project
  depending on it needs no patch.
- **The pre-shared key's proofs are computed by coqui-peer-psk.** The
  handshake's frames, order and bytes are unchanged and the shared vectors
  hold; a key is held zeroed on drop, and an empty key is no key (the trusted
  level refuses to start without one) instead of an HMAC over nothing.
- **Breaking: `guatiao_alloc` gains a trailing `flags` word.** A C caller filling a `guatiao_alloc` by hand sets
  `flags` (0 for an allocator that does not wipe; `GUATIAO_ALLOC_WIPES`, 1,
  for one whose `free` overwrites every block before releasing it), and
  `sizeof(guatiao_alloc)` is six words. A `struct_size` below the new struct
  is refused naming both sizes, and so is a `flags` bit the build does not
  know. Rust's `Allocator` has the field and `ALLOC_WIPES`; `wiping_alloc()`
  sets the bit and `rust_alloc()` does not. `GUATIAO_ALLOC_MALLOC` is
  updated. Every binding mirrors the field. A library and a host are rebuilt
  together; see the migration page.
- **Breaking: guatiao-bridge's `json` feature is gone, and JSON manifests are
  always read.** Kind descriptions are JSON, so the reader was always built;
  the feature decided nothing. Naming `json` among the crate's features is an
  error now: take it out, and keep `yaml` where YAML manifests are wanted.
- **Breaking for a build without `--all-features`: guatiao-source-remote's
  library file is built with the `entry` feature, and its rlib exports no C
  symbol, so a Rust program linking it beside its own provider libraries
  links.** Before, the rlib carried `guatiao_declares` and `guatiao_source`,
  and a cdylib written with `guatiao::providers!` that depended on the crate
  failed to link with a multiple definition.
- **Breaking: a sensitive slot's refusal reaches a caller in Python, Dart,
  Node, Go, Julia, R, MATLAB and Octave, Fortran or C++, or a script or
  WebAssembly guest, as its status and `[sensitive]`.** The provider's words
  are freed through the wiping allocator unread, and so is any answer the
  slot wrote before refusing; before, every binding but Go copied the words
  into its own string. A provider in any binding builds such a refusal's
  message in the wiping allocator and logs `[sensitive]` when a slot that
  cannot fail fails, and a caller builds the arguments it converts from its
  own data for a sensitive slot there. Rust's `ProviderError::message()`
  still reads the words.
- **`guatiao-kind --import KIND=MODULE` (Node) and `dart run guatiao:kind
  --import KIND=URI` import a kind even when the document embeds a copy.**
  The kind is declared where the import says and not again in the generated
  file; before, an import of a kind the document held was refused.
- **Breaking: a source file must declare its settings, and `source!` takes
  them as a type.** `add_source_file` and `source_file_settings` refuse a
  file that exports no `guatiao_source_settings`
  (`SourceError::Settings`, `GUATIAO_ERR_BAD_VALUE`, "declares no
  settings") before anything is mapped, and `guatiao::source!(serves = ..,
  make = ..)`, which handed `make` the configuration as a `Map`, is gone:
  write `settings = T`. A source written in C exports `const char
  guatiao_source_settings[] = "{...}"` (a JSON Schema object, `{"type":
  "object"}` for one that reads nothing). `add_source` and
  `add_source_table`, which take a table already built and no
  configuration, are unchanged.
- **Breaking: the bridge sources refuse a setting they do not declare, and
  a bridge's `Engine` has typed settings.** The JavaScript, Lua, Rhai,
  WebAssembly and Python sources used to pass an unknown key through; a
  configuration naming one is now refused before the file is mapped
  (`GUATIAO_ERR_BAD_VALUE`), as is a wrong type for a declared key, in the
  schema's words instead of the bridge's (`limits` names a key that is not
  a limit, `isolation` a mode that is not one). In `guatiao-bridge`,
  `Engine` gains `type Settings` (`NoSettings` for none), `Config` becomes
  `Config<S>` with `engine()` in place of `map()` and `from_settings` in
  place of `from_map`, `Limits::from_config` is `LimitsSettings`, and
  `BridgeSource::shared` and `pinned` take a `BridgeSettings<E::Settings>`
  instead of a `Map` (`BridgeSettings::from_map` reads one). A source built
  on `source!` names `settings = BridgeSettings<..>`. Python's note
  `isolation` is told only for a joined interpreter: a configuration that
  sets `inherit` is told by the setting's own mark.
- **Breaking: `RemoteSource::from_settings(RemoteSettings)` replaces
  `RemoteSource::from_config(&Map)`, and a key the remote source does not
  read is refused.** `RemoteSettings` (`guatiao_source_remote::config`) is
  a struct of every key the source reads, whatever features the build has;
  it is `Default`, `Schema`, `FromValue` and `ToValue`, and `Security`
  gained the same three derives. A source file's configuration is checked
  against its schema before the file is mapped, so a key outside it, or one
  of the wrong kind, is `BAD_VALUE` before any code of the file runs
  (`connect`, `child` and `dirs`/`manifests` stay exclusive, and a
  transport missing from the build stays `UNSUPPORTED`, both as the source
  starts).

- **Breaking: a Dart, MATLAB, Go, R or Fortran object handle ends with
  `destroy()`, so a kind may have a slot named `close`.** The Dart
  `KindRemote.close()` and `isClosed` are `destroy()` and `isDestroyed`, and
  `close`, `isClosed` leave the reserved slot names for `destroy`,
  `isDestroyed`. `guatiao.Kind`'s `close()` in MATLAB and Octave is
  `destroy()`, and so is the hook a provider class defines to hear its
  object or instance destroyed. A Go remote's `Close()` and `Closed()` are
  `Destroy()` and `Destroyed()`, an object kind's interface declares
  `Destroy() error`, and a Go value or instance is ended through
  `Destroy() error`, not `io.Closer`. R's `close(remote)` is
  `destroy(remote)`, an exported S3 generic, and the provider's hook is an
  S3 `destroy` method. A Fortran kind remote's and provider type's
  type-bound `close` is `destroy`. *Migration:* rename the calls and the
  hook; regenerate Go and Fortran kind code with `guatiao-kind`.
- **Breaking: a source table's `list` and `notes` carry the source's words.** Both slots of `guatiao_source_info` gained a last
  argument, `guatiao_provider_error *err`, filled as `open`'s is; an exported
  Rust source's `Err(ProviderError)` from `Source::list` or `Source::notes`
  reaches the registry's refusal with its words instead of a status alone.
  A source written in C adds the argument, and every library and source
  reads and writes the envelope version 2 (the headers, the bindings'
  constants and the Dart output follow). See the migration page.
- **Breaking: a call on a C registry handle while another call changes it
  answers `GUATIAO_ERR_BUSY`.** A load, a scan, a refresh, a setting or
  `guatiao_registry_free` holds the handle for the whole call; a call on it
  meanwhile, from another thread or from code that call runs (a library's
  entry point, a host's check or its `release`), answers BUSY (a function
  answering a pointer or count answers as for a null handle, and `free`
  does nothing) instead of aliasing the registry. Calls that only read
  still run side by side.
- **Breaking: a bridge reads its libraries' files through the host.**
  `BridgeSource::shared(host, config)` and `pinned(host, config, thread)`
  take the host `make` was given; `Kinds::load(path, host)`,
  `manifest::find(.., host)` and `manifest::read(.., host)` take an
  `Option<Host>` to read through; `Config::reading_through(host)` and
  `Config::host()` carry it to an engine's `start`. An engine reads its
  library's files with `Manifest::read_file`. `guatiao_host_services` ends
  with the new `read_file` slot, so libraries and hosts are rebuilt
  together.
- **`SchemaDoc::set_extra("anyOf", ..)` is `DocError::Reserved`**, as `anyOf`
  now has methods of its own; `extra("anyOf")` answers `None` and
  `remove_extra("anyOf")` removes nothing. Edit the arms with `set_any_of`.
- **`Kind::values` answers for a declared object too.** On a `Kind::Map` it
  is the kind of a key the object does not declare, read from
  `additionalProperties` as validation reads it: absent or `true` is
  `Kind::Unknown`, `false` is `Kind::Missing`, a schema is its kind. It
  used to answer `Kind::Missing` for every `Map`.
- **The read views' iterators borrow only the schema.** `SchemaRef::fields`,
  `SchemaRef::extras`, `FieldRef::suggestions`, `FieldRef::extras` and
  `ArmRef::fields` return `impl Iterator + use<'a>`, so one built inside a
  closure (`views.flat_map(|s| s.fields())`) no longer fails with E0515.
- **Breaking: a key repeated in one map is refused in every format.**
  `guatiao-serde` read a JSON object holding a key twice by keeping the last
  value, while TOML and YAML already refused the document. Every format read
  through `ValueSeed`, `from_str_as`, `from_deserializer` or
  `deserialize_into` (JSON, TOML, YAML, MessagePack, any serde format) now
  refuses it: `Error::Syntax` with the line and column of the repeat, saying
  "a key repeated in its map" and never quoting the key; through C and every
  binding's `loads` and `parse`, `GUATIAO_ERR_BAD_VALUE`. A nested map may
  repeat its parent's key, and sibling maps may each hold the same key. A
  `#!json` library manifest and a JSON configuration file are read the same
  way. Remove the repeat from the document; where the last value was meant,
  keep only that one.

- **Breaking: a flat store holds every value, and `unflatten` reads typed.**
  `guatiao_intake::unflatten` (and `guatiao_intake_unflatten` in every
  binding) reads each leaf by its field's kind: an integer or real is a
  number, a boolean a boolean, bytes are decoded from base64 and an open
  value is read as JSON, where every leaf came back as text; a text that does
  not read as its kind is left out, and `validate_texts` names it.
  `flatten` writes bytes as base64 (it wrote lossy UTF-8) and an open value
  as one entry of compact JSON, an empty list or object is `[]` or `{}` at
  its key (it wrote nothing), and a union keeps the shape of its arm, so a
  map or list value of a union is stored under its object or array
  alternative. `validate_texts` accepts a required container whose entries
  sit below its key and exactly what `unflatten` reads. See "A flat store
  holds every value" in the migration page.

- **Breaking: `schema::validate::text_of` writes bytes as base64, and
  `validate_text` accepts only that spelling for bytes and a JSON document
  for an open value.** Bytes were spelled as lossy UTF-8, which lost every
  byte that is not text. A text at an open value whose first non-blank
  character is `{`, `[` or `"` must be one JSON document.

- **Breaking: core's JSON reader refuses a key repeated in one object**,
  where the later value replaced the first. It reads kind descriptions, so a
  description document that repeats a key in one object is now refused.

- **A host scope is advisory for in-process Python libraries.**
  `Registry::scope_source` is a boundary for the JavaScript source (each
  library has its own context and host), but every in-process Python
  library shares one interpreter and can reach another library's host and
  the process itself. A host that needs isolation runs untrusted Python
  libraries out of process through `guatiao-source-remote`; `scope_source`
  does not apply to a remote source's libraries, which are not handed the
  registry's host.

- **Breaking: a channel's `close` and `closed` carry a reason.**
  `Channel::close(status, reason: &str)` and
  `ChannelSink::closed(status, reason: &str)` (`guatiao_str` in C): UTF-8
  text lent for the call, empty when there is none, for logs and messages
  only. The host says why it gives up, a failing provider says what
  failed, and a dropped channel or a sink that has gone says `OK` and an
  empty reason. The floor hashes of `channel` and `channel_sink` move
  (3787630980 and 4115266557; `channel_echo` keeps 1869559466), so every
  provider and host of a channel is rebuilt against this release, and the
  echoes in every language take `close_reason` in their configuration.

- **A form's `unit` is accepted on a union with exactly one numeric arm.**
  A bound that may be lifted (`{"anyOf": [{"type": "integer"}, {"type":
  "string", "enum": ["none"]}]}`) is counted in a unit as a number is, and
  the unit belongs to that arm; `check` still refuses one on a union with
  no numeric arm or with two.

- **An object handle ends with `destroy()`, so a kind may have slots named
  `close` and `closed`.** In Node the handle's own `close()` and `closed`
  gave way to a slot of that name on that kind's handles, and QuickJS
  handles gained `destroy()` and the same rule (a channel's `close(status)`
  reaches the provider with its status). `destroy()` and `using` always
  end the object, and `close()` still does where the kind has no such
  slot. A slot named `destroy` is now refused in Node, `destroy` being the
  handle's own.

- **A JavaScript provider's `static available()` is asked each time a host
  asks, under guatiao-source-js as under Node.** A provider unavailable
  when its library opened was left out of the library; it is now listed,
  and a host's `available()` reaches its `static available()` every time,
  so a provider that becomes available is served without a refresh.
- **`guatiao_source_info` ends with a `notes` slot**, so a source table
  built against the previous header is refused by its `struct_size`;
  `Refreshed` and `SourceInfo` gained a `notes` field.
- **A library file is mapped by its absolute path on every platform.**
  `Registry::load_file` with a bare file name loads the file of that name
  in the current directory on Linux, macOS and FreeBSD too, as it already
  did on Windows, rather than whatever the loader's own search
  (`LD_LIBRARY_PATH`, the system directories) finds under that name.
- **`Secret<T>` wipes what it holds when dropped**, through the new
  `Wipe` trait (implemented for `String`, `Vec<u8>`, `Box<str>`,
  `Box<[u8]>`, the scalars, `Option`, `Box` and guatiao's containers):
  `Secret<T>` now requires `T: Wipe`, is no longer `Copy`, and
  `into_inner` requires `T: Default`.
- **Breaking: a library manifest is `<name>.guatiao[.<major>[.<minor>]]`
  and is read through anycfg.** The name is like a versioned shared object
  (`greeters.guatiao`, `greeters.guatiao.2`, `greeters.guatiao.2.1`; digits
  only, `greeters.guatiao.bak` and `.guatiao.2.1.3` are not manifests), and
  a stated `version` must agree with the major (and minor) in the name or the
  manifest is broken, naming both. A `#!toml`, `#!json` or `#!yaml` first
  line names the format and is removed, else TOML; the name never chooses it.
  JSON and YAML are read when guatiao-bridge is built with its new `json`
  and `yaml` features (off by default; every guatiao source turns them on),
  and a manifest naming a format not built in is broken, saying so.
  `manifest::SUFFIX` is gone, and `.guatiao.toml` files are not found.
  `guatiao-remote-server` reads its `--acl` and `--policy` files through
  anycfg by extension (`.toml`, `.json`, `.yaml`, `.yml`, and `.cfg` by a
  first line), so they may be YAML too, and another extension is refused. A
  failure names the file and the position and never quotes the document.
  guatiao-bridge and guatiao-source-remote depend on anycfg by git revision,
  which keeps them from publishing until anycfg is released. *Migration:*
  rename each `*.guatiao.toml` to `*.guatiao`; nothing else in a manifest
  changes. A `--acl` or `--policy` file that is TOML under an extension other
  than `.toml`, `.json`, `.yaml`, `.yml` or `.cfg` takes `.toml` or `.cfg`.

- **guatiao-source-py's interpreter takes nothing from the environment by
  default.** It starts from CPython's isolated configuration: a `._pth`
  or `pyvenv.cfg` shipped beside the host's executable is read, and
  `PYTHONPATH`, `PYTHONHOME`, the other `PYTHON*` variables and user
  site-packages are not. `isolation = "inherit"` starts it as before;
  `isolated` reads only `home` and `paths`. A Python host's interpreter
  is joined as it is.
- **The import search `path` widens only what is missing.** On Windows a
  file refused for a missing import has its import table read, and only
  the libraries it imports itself that the default search leaves missing
  are looked for in the current directory and on `PATH` (after
  `import_dirs` and the Windows directory) and mapped from there; the
  file is then opened again with the default search, so a copy of
  another import in the current directory or on `PATH` is no longer
  taken over the one beside the host. An import the loader finds in a
  directory the process added counts as present. A missing import of an
  import is not looked for, and a name holding a directory or a drive is
  never looked for. What was mapped is let go with the file. A refusal
  names each import found nowhere.
- **guatiao-source-remote: WebSocket and WebTransport run on
  [coqui-web-channel](https://github.com/Boriken-Dev/coqui-web-channel).** Its channels
  replace the tungstenite and wtransport code in `transport::ws` and
  `transport::webtransport`, and in `examples/wire_over_webtransport`; the
  remote protocol, the frames on the wire and the Dart and TypeScript
  clients are unchanged. **coqui-web-channel is a git dependency, pinned to a
  revision, until it is released, so `guatiao-source-remote` cannot be
  published until then.** What changes for a user of the crate:
  - `ws://` listens and dials on this machine alone (loopback) unless
    named: coqui-web-channel carries no plain WebSocket past it, and a listener on
    another address or a connect to one is `PermissionDenied` naming
    `wss://` and the setting below.
  - A plain `ws://` beyond loopback is named and off by default:
    `plain_beyond_loopback = true` in a source file or a peer manifest,
    `--plain-beyond-loopback` on `guatiao-remote-server`,
    `WsListen::bind_beyond_loopback` and `WsConnect::beyond_loopback` in
    Rust. `RemoteSource::tls_differences()` lists it and the server says it at
    start. `tls_differences()` is built with `ws` as well as `tls`, and its
    items are `TlsDifference` (`setting`, `value`, `modern`).
  - Mutual TLS runs over `wss://` and `https://`: coqui-web-channel reports the
    certificate each side presented (`Channel::peer_certificates`, a
    resumed TLS 1.3 session's included), and `Link::peer_id()` names the
    peer by it. A WebTransport server's link is named `https <address>`.
    A WebTransport listener builds each connection's TLS from its source
    and local address, so the list's fingerprint rules decide in the
    handshake and a trust store records a waiting client under its source,
    as on `tls://`; a client the server's TLS refuses is told so
    (`BAD_VALUE`, "the server does not trust this client"). A link raises
    its reader's bound (`FrameRead::set_max_frame`) before the peer can
    send a frame past the handshake's, on a server before its reply goes
    (where a PROOF is read, staged so the PROOF is judged at the
    handshake's bound and what follows at the full one), since a message
    channel judges a message as it arrives. Until the link admits its peer
    (the PROOF holds, or the HELLO where none is read; on a client, the
    WELCOME and its proof), the channel reads one message ahead of the
    link, then 64 (`FrameRead::set_read_ahead`, new, its default answering
    `Unsupported`), so a stranger past the address rules sending a junk
    PROOF and then large messages has one of them held, not 64 of
    `max_frame`. `WsConnect::local_addr` and
    `WtConnect::local_addr` bind a connection's socket first. With `allow_resumption` a WebTransport listener
    asks the list's fingerprint rules after the handshake, as a resumed
    session skips the client verifier. A wildcard plain `ws://` listener refuses a
    client on a list rule naming the address or port it came to, as the TLS
    listeners do.
  - A source an access control list denies, or any connection a
    WebTransport server declines, is QUIC's CONNECTION_REFUSED to its
    client, which reports it as "refused the connection (by its access
    control list, or the server refused the connection)" (`BAD_VALUE`).
  - A write to a WebSocket or WebTransport channel waits for room for the
    link's write timeout, as a stream's does, and a handshake under way is
    cancelled by the link's closer. coqui-web-channel bounds what a channel reads
    and what it sends apart (the link's `max_frame` and the peer's), so an
    answer larger than this side's own `max_frame` crosses as it does over
    `tcp://`. `FrameWrite::set_max_frame` is new, a default that does
    nothing.
  - A list rule naming the local address or port is decided over `wss://` by
    the address the listener is bound to, and refuses every client only on
    a wildcard bind.
  - `WsListen::from_listener`, `from_listener_tls`, `WtListen::from_socket`
    and `from_socket_trusted` are gone: coqui-web-channel binds the address itself.
  - The `webtransport` feature no longer enables `quic`, and `ws` and
    `webtransport` bring coqui-web-channel (with tungstenite, wtransport, mio and
    tokio) instead of tungstenite and wtransport directly.
  - `examples/wire_over_webtransport`: the page opens one bidirectional
    stream and says hello on it, and the server answers on it, where the
    server opened a unidirectional stream before; the server listens on
    IPv4, and a probe dialing `localhost` falls back to it.

- **guatiao-source-remote: a WebTransport client told `certificate_unknown`
  as its link's first read arrives** is told the server does not trust it,
  in the words a QUIC client hears, rather than that the server ended the
  link before answering. QUIC and WebTransport links share how they are
  opened, ended and reported lost; nothing else a peer sees changes.

- **guatiao-source-remote: the access control list and every TLS
  configuration are coqui-peer-tls's.** At mutual TLS a rule naming a
  fingerprint is decided as the client presents its certificate, before
  the pins or the trust store, on `tls://`, `wss://`, `quic://` and
  WebTransport alike; a QUIC or WebTransport listener verifies each
  client through a configuration coqui-peer-tls builds for that
  connection's addresses. A policy may allow TLS 1.2 (`intermediate`,
  `legacy`, or `tls_versions`): `tls://` and `wss://` run it, QUIC and
  WebTransport run TLS 1.3 alone. Every refusal coqui-peer-tls makes has
  its own words (an
  address or a fingerprint the list denies, by `rule N` or `its default`;
  not pinned; not accepted; a chain; not trusted or the wrong name by the
  roots; an unusable CA bundle), and a client told `access_denied` hears
  that the server's list refuses its address. `transport::tls::identity_at`
  is gone: `Identity::open_or_create` reads an identity file holding a
  chain. `config::roots_of` names the bundle by its path; it is read, and
  refused naming the file, when a client's configuration is built over it.

- **guatiao-source-remote takes coqui-net-acl, coqui-peer and
  coqui-peer-tls from crates.io**, coqui-net-acl at `=0.0.0-alpha.0` and
  the other two at `=0.0.0-alpha.1`, so the crate can be published. Over
  them, an identity file holding a chain is read
  by `Identity::read` and `open_or_create` too, and a TLS listener whose
  policy names an access control list gives coqui-peer-tls the
  connection's local address as well as its source. A client the list
  refuses by its certificate's fingerprint now hears `certificate_unknown`,
  as one the server does not trust, and is told so in the same words,
  which name the list too.

- **guatiao-source-remote: the TLS policy's presets are coqui-peer-tls
  `0.0.0-alpha.1`'s.** `strict` is now `modern` (TLS 1.3 only) and
  `compatible` is `intermediate` (TLS 1.2 and 1.3), in Rust
  (`Policy::modern()`, `Policy::intermediate()`) and in a `policy` map or
  `--policy` file (`profile = "modern"`); the old names are refused.
  guatiao keeps TLS 1.3 only as its default, although coqui-peer-tls's
  own is now `intermediate`: `TlsConfig::new` holds a side to `modern`,
  and so does a `policy` map naming no `profile`. `tls_differences()`
  lists every setting that differs from TLS 1.3 only, TLS 1.2 among them,
  and the server prints them as "differs from the modern profile". A policy may name
  `cipher_profiles`, `crypto` (`ring`) and `require_ems`. coqui-peer-tls's
  `tls12` feature is gone (TLS 1.2 is always built, the policy chooses).

- **On Windows, what a loaded file imports is found beside it, beside the
  host and in the system directory, and no longer in the current
  directory or on `PATH`.** A stray DLL there could answer a plugin's
  import before the copy shipped beside it, and a host that verified a
  plugin file could not keep its imports to places it trusts. Every file
  a registry opens (`load_file`, a scan, a watched directory,
  `add_source_file`) is opened with `LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR |
  LOAD_LIBRARY_SEARCH_DEFAULT_DIRS`, what Python's `ctypes` loads a library
  by path with. A host whose files import from elsewhere, such as
  the Python bridge's `python3.dll`, names it:
  `Registry::set_import_search(ImportSearch::Path)` (C
  `guatiao_registry_set_import_search(reg, GUATIAO_IMPORT_SEARCH_PATH)`,
  read back with `guatiao_registry_import_search`; Python
  `set_import_search(ImportSearch.PATH)`, Dart and Node `importSearch`,
  Go `SetImportSearch`, Julia `set_import_search!`, R, MATLAB, Octave,
  Fortran, C++ and Lua `set_import_search`, and
  `guatiao-remote-server --import-search path`), which also searches the
  current directory and `PATH` for an import the default leaves missing.
  Linux and macOS are unchanged.

- **TypeScript: `guatiao-remote` refuses plain data as the `guatiao`
  package does.** A string holding a lone surrogate, as an argument or an
  answer, is a `TypeError` (it was sent with U+FFFD in its place), and so
  is data that refers to itself (it was `BadValue`, nested too deep). Both
  packages read and write the wire encoding with the same code.

- **Every field of a descriptor this build knows is required.** A
  `guatiao_host_info`, `guatiao_host_services`, `guatiao_library_info`,
  `guatiao_provider_info`, `guatiao_kind_table`, `guatiao_source_info` or
  `guatiao_alloc` declaring a `struct_size` below this build's is
  refused, naming both sizes, and so is a provider or table array whose
  stride is; a larger one is still read up to this build's fields. Each
  `floor()` is the whole struct, and the `*_end()` guards are gone.
- **A kind's table covers every slot it has.** `Kind::FLOOR`,
  `<Trait>Vtable::floor()` and `KindDescription::floor()` are the whole
  table, and a table smaller than it, by its descriptor or its header (one
  declaring 0 included), is refused as `BelowFloor` naming both sizes, in
  Rust and in every binding. An optional slot is one a provider leaves
  null: the proxy runs the trait's default body, and a binding's remote
  answers Unsupported. The generated `<method>_end()` functions are gone,
  as is Fortran's `guatiao_kind%floor_size`.
- **A kind's floor hash covers every slot.** `FLOOR_HASH`, the
  `<table>_FLOOR_HASH` a kind header defines and a description's
  `floor_hash` hash the shape and every slot in table order, optional
  slots too, so a table whose optional slot has another signature is
  refused rather than called with the wrong ABI. A kind with an optional
  slot has a new hash: the greeter kind's is 2032737757, the tally kind's
  2688319391. Rebuild its providers, and take the hash a C table or a
  binding's kind declaration writes from the regenerated header or
  document.
- **A kind's required and optional slots come in any order, and the
  library refuses what no kind may declare.** `#[guatiao::kind]` takes a
  required method after one with a default body, and so do Node's
  TypeScript reader, Dart's `describe` (`@optional` marks an optional
  slot), Go's `-document` (`//guatiao:optional` on the kind's interface
  puts optional slots after its methods, on one of its methods before
  it), MATLAB's and Octave's `guatiao.Kind.describe` and
  `guatiao.write_kinds`, R's `kind()` and Fortran's `guatiao-kind`. The
  library's description reader (`guatiao_kind_document_read`,
  `guatiao_kind_floor_hash`, a provider's carried document) refuses
  `bytes_mut` on a kind that is not an object kind, as the kind attribute
  does, and every describer reaches it: Node's TypeScript reader, Go's
  `-document` and Dart's `describe` have it read each kind even when the
  hash is pinned, and Go's `-description` and Dart's `guatiao:kind
  DOCUMENT` before they write code; Node's `kind()` and `kindsOf`,
  Python's `Kind` and Go's `-header`, which build a kind with no
  description to read, refuse it themselves. Go's glue refuses a slot
  named as one of `guatiao.Remote`'s methods from a description or a
  header too, not only from its own interfaces.
- **The library's reader refuses the rest of what the kind attribute
  refuses.** A description passing or answering an `object` on a slot
  that is not `fallible`, or naming a slot `header`, is refused where it says so, by `guatiao_kind_document_read`,
  `guatiao_kind_floor_hash` and a provider's carried document, and so
  through every describer; Node's `kind()` and `kindsOf`, Python's
  `Kind`, Go's `-header`, Julia's `@kind`, R's `kind()`, MATLAB's and
  Octave's `guatiao.Kind.describe` and `guatiao.write_kinds`, which build
  a kind without the library, refuse them themselves, and Julia's, R's
  and MATLAB's declarations now refuse `bytes_mut` on a kind that is not
  an object kind too. The kind attribute words an object on a slot that
  cannot fail as a refusal of its own.
- **A kind needs a slot, and a slot names each argument once.** The
  library's reader, and every binding that builds a kind without it,
  refuse a kind with no slot (an object kind with only `destroy` too) and
  two arguments of one slot with the same name, as the kind attribute
  does; the attribute names a repeated argument itself rather than leaving
  it to rustc. Python's `kinds_of` keeps a description's argument names.
- **A kinds document is `{"kinds": [...]}`.** No writer puts `"format": 1`
  in it any more (the derive, guatiao-bridge, guatiao-source-remote, and
  the Node, Python, Dart and Go describers), and every reader tells a
  document from one kind by its `kinds` key, skipping any other key; one
  without `kinds` is refused. The committed `.kinds.json` files and what
  is generated from them are rewritten.
- **The bindings need `guatiao_value_make_local`,
  `guatiao_map_settle_lent` and `guatiao_kind_document_read`.** Dart, Go,
  Julia, Node, Python, R, MATLAB and Octave, and Fortran no longer leave a
  tree where it stands, or settle a lent map without dropping its bad
  keys, when the core lacks one: Go, R, MATLAB and Fortran refuse to open
  such a core, the others name the missing export when it is called.
- **guatiao-intake reads a dotted top-level field under `[a.b]` alone.**
  `unflatten`, `resolve`, `resolve_in` and `validate_texts` no longer
  read a store key spelled with the field's bare name (`a.b`, `x.y[k]`);
  an open map's key is still read in any spelling the grammar reads.
- **R: `guatiao.serde` and `guatiao.intake` need the `guatiao` package
  of their own version**: a `guatiao_r_api` table of another size is
  refused when the package loads, naming both sizes.
- **guatiao-source-remote: `trust` and `--trust` are unknown names.** A
  peer manifest naming `trust` is refused as any key it does not have,
  `guatiao-remote-server --trust` as any option it does not take, and a
  source's configuration ignores it as any key it does not read. A server
  takes a provider's kind only when it describes every slot of the kind
  it already knows, no fewer.
- **guatiao-source-remote's clients name the host they dial** in the TLS
  handshake on `tls://`, `wss://` and `quic://`, as WebTransport
  already did, rather than `coqui-peer.invalid`: the name a certificate
  an authority issued is checked for. A pinned server is taken whatever
  its certificate names, as before.
- **guatiao-source-remote: large calls, and frames sent together, cost
  fewer copies and writes.** A large last text or bytes argument, and a
  large tree answered, go as their frame's tail from where they lie
  instead of being copied into it; a frame's parts, and every frame
  queued together, leave in one vectored write over TCP, Unix sockets
  and shared memory. Measured locally, provisionally: 4 MiB round trips
  7-29 % faster on every local transport on Windows and in a Linux VM on
  it (from Windows to the VM, no change beyond the spread), and 32
  threads of small calls over TCP 20-38 % faster. A large tree answered
  goes as a tail only for a slot that writes nothing back. The bytes on
  the wire are the same.
- **guatiao-source-remote: a server takes its kinds from the providers it
  serves.** A provider's own descriptions (`Provider::kind_descriptions()`,
  carried by derived and bridged providers) describe its kinds, so
  `guatiao-remote-server` serves such libraries with no `--kinds` file.
  `--kinds` and the `Kinds` `Server::new` takes (guatiao-bridge's,
  re-exported) still describe the kinds they name; a
  provider whose own description calls a kind otherwise than the one
  served (documentation and slots past the shorter aside) is left out.
- **guatiao-source-remote: described peers are listed at once, and a
  replaced peer serves on until its successor opens.** A refresh lists up
  to 16 peers together, so peers slow to refuse cost one wait instead of
  one each; `disconnect()` no longer waits for a connection under way. An
  edited peer manifest keeps the old peer's link while the registry holds
  its library: a new peer that cannot be reached or opened leaves the old
  library answering instead of `GUATIAO_ERR_GONE`.
- **guatiao-source-remote: a link polls just past its own round trip.** A
  waiting thread polled a fixed 50 µs, so across a network an answer
  slower than that paid for the poll and a wake-up both. Now a thread
  polls for 1.5x the typical wait it has seen on its link, at least the
  old 50 µs and at most `LinkOptions::spin`, which becomes the most a
  thread polls (default 200 µs, was a fixed 50 µs), not at all when the
  typical wait is longer, and not while as many threads poll as there are
  cores: a call from a Windows host to a Linux VM on it went from 160 µs
  to 96 µs for the same CPU, locally. *Migration:* a `spin` set to tune a
  link is now its ceiling; set it to zero, as before, to never poll.
- **guatiao-source-remote: `trust = "secure"` is
  `GUATIAO_ERR_UNSUPPORTED`**, from a configuration or a peer manifest,
  where it was `GUATIAO_ERR_BAD_VALUE` naming transports this build does
  not have: the secure level lives outside this build.
- **The source crates are `guatiao-source-<kind>`, and a library's
  manifest is `<name>.guatiao` with a `type`.** `guatiao-py`,
  `guatiao-js`, `guatiao-lua`, `guatiao-wasm`, `guatiao-rhai` and
  `guatiao-remote` are `guatiao-source-py`, `-js`, `-lua`, `-wasm`,
  `-rhai` and `-remote`, their files `guatiao_source_py.dll`,
  `libguatiao_source_lua.so` and so on; the server is still
  `guatiao-remote-server`. A manifest is named `<name>.guatiao`
  whatever serves it, and its `type` names the source as that source
  declares itself: `python`, `js`, `lua`, `wasm` or `rhai`. A source
  passes over a manifest of another of these types, and reports one with
  no `type`, or a type none of them serves, in words naming the file; a
  file named the old way (`*.guatiao-py.toml`, ...) is not read.
  `guatiao-bridge`'s `ManifestFormat` names its type (`serves`) in place
  of a `suffix`, `manifest::SUFFIX` and `manifest::TYPES` are the name
  and the types, and `manifest::read` answers `None` for another source's
  manifest. No release carried these crates; the
  [migration page](https://boriken-dev.github.io/guatiao/migrating/) has
  what a checkout's code writes now.
- **`guatiao_intake.h` names its separator `GUATIAO_INTAKE_SEPARATOR`.**
  The bare `SEPARATOR` macro took the name from every C and C++ file
  including the header; the value is still `'.'`, and Rust's
  `guatiao_intake::SEPARATOR` keeps its name. Dart's generated constant is
  renamed to match.

- **`guatiao-source-py` is CPython as a `guatiao-bridge` engine.** Its
  manifests, stamps, refresh and source table are the bridge's, and its
  entry point is written by `guatiao::source!`; it keeps the interpreter,
  reading a module's `__version__`, and finding its own file. What a host
  sees is unchanged: the same configuration, manifests, statuses and
  words. *Migration:* none.
- **`guatiao-serde` writes a value through its walk**, so a value nested
  deeper than `MAX_DEPTH` containers is refused (`ValueError::TooDeep`
  in the format's error) where serde's own recursion used to follow it,
  and a node a foreign producer wrote wrong is refused in the value
  model's words (`not valid UTF-8`, `not a JSON number`). *Migration:*
  none for a tree built in Rust or read from a document, which never
  nests that deep.
- **Breaking: the Dart packages need Dart 3.10** (Flutter 3.38), the
  first with build hooks; they asked for 3.6. *Migration:* raise the
  application's `sdk:` constraint to `^3.10.0`.
- **Breaking: every binding's packages live in
  `bindings/<language>/<name>`**, each directory named as its registry
  spells the package: `bindings/python/guatiao`, `bindings/dart/guatiao_serde`,
  `bindings/node/guatiao-intake`, `bindings/julia/GuatiaoSerde`,
  `bindings/r/guatiao.intake`, `bindings/matlab/guatiao`,
  `bindings/fortran/guatiao` and so on; the Node packages are developed as
  the workspace `bindings/node`. *Migration:* only what names a path in
  the repository changes. The Go modules are
  `github.com/Boriken-Dev/guatiao/bindings/go/guatiao`,
  `.../bindings/go/guatiao-serde` and `.../bindings/go/guatiao-intake`
  (below), each tagged `bindings/go/<module>/vX.Y.Z`: change the imports
  and `go get` the new paths. A Julia or R install from the repository
  names the new subdirectory (`subdir = "bindings/julia/Guatiao"`,
  `remotes::install_github("Boriken-Dev/guatiao", subdir =
  "bindings/r/guatiao")`); a CMake `add_subdirectory` or `SOURCE_SUBDIR`
  names `bindings/fortran/guatiao`. An fpm git dependency is unchanged: the
  root `fpm.toml` follows the sources.
- **Breaking: JSON, TOML and YAML, and forms, are packages of their own in
  every binding**, each over its own library (`guatiao_serde`,
  `guatiao_intake`) and built on the core package, which offers what they
  need as documented API. Each finds its library through its own variable
  (`GUATIAO_SERDE_LIBRARY`, `GUATIAO_INTAKE_LIBRARY`), then
  `GUATIAO_LIBRARY` (a directory, or a file that exports the surface, else
  the file beside it), then the platform's search. *Migration:*
  - Python: `pip install guatiao-serde guatiao-intake`; `from guatiao
    import serde` is `import guatiao_serde as serde`, `from guatiao import
    intake` is `import guatiao_intake as intake`, and
    `guatiao.errors.ParseError` is `guatiao_serde.ParseError`.
    `guatiao.ffi` is new: the loader, the C structs and a tree crossing as
    its root node, for a package over another guatiao library.
  - Dart: `dart pub add guatiao_serde guatiao_intake`;
    `package:guatiao/serde.dart` is
    `package:guatiao_serde/guatiao_serde.dart` (`Format` and `ParseError`
    with it), `package:guatiao/intake.dart` is
    `package:guatiao_intake/guatiao_intake.dart`. `package:guatiao/ffi.dart`
    is new, and the ffigen symbol file is
    `package:guatiao/ffi_symbols.yaml` (it was `package:guatiao/src/symbols.yaml`).
  - Node: `npm install guatiao-serde guatiao-intake`; `guatiao/serde` is
    `guatiao-serde` (`ParseError` with it) and `guatiao/intake` is
    `guatiao-intake`, each with its own `useLibrary`. `guatiao/ffi` is
    new: `openSurface`, memory, `adopt`, `borrow`, `nodeOf`, `withNodes`
    and the one koffi, for a package over another guatiao library.
  - Go: three modules, one per crate, each with its own tag and
    requiring the core at the same version:
    `github.com/Boriken-Dev/guatiao/bindings/go/guatiao` (package
    `guatiao`), `.../bindings/go/guatiao-serde` (package `serde`) and
    `.../bindings/go/guatiao-intake` (package `intake`). `go get` the
    serde and intake modules; the import
    `"github.com/Boriken-Dev/guatiao/bindings/go/serde"` (or
    `".../bindings/go/guatiao/serde"`) is
    `serde "github.com/Boriken-Dev/guatiao/bindings/go/guatiao-serde"`, and
    `".../bindings/go/intake"` (or `".../bindings/go/guatiao/intake"`) is
    `intake "github.com/Boriken-Dev/guatiao/bindings/go/guatiao-intake"`;
    the package names are unchanged, so the code using them is too. Each
    finds its own library and has its own `UseLibrary`:
    `guatiao.UseLibrary` names only the core's now (a file it named was
    the place the others were looked for beside). The core exports
    `Surface` (a guatiao C library other than its own: found, opened, its
    exports resolved), `Load`, `Adopt`, `WithNodes`, `NodeOf`, `Borrow`
    and `StatusError` for a package over another guatiao library.
  - Julia: `Guatiao.Serde` is the package `GuatiaoSerde` and
    `Guatiao.Intake` is `GuatiaoIntake` (`bindings/julia/GuatiaoSerde`,
    `bindings/julia/GuatiaoIntake`); `ParseError` moves to `GuatiaoSerde`.
    `Guatiao.FFI` is new: `@cdef` usable from any module, `surface!`,
    `find_library` and trees as root nodes.
  - R: `serde_parse`/`serde_emit` are the package `guatiao.serde` and the
    `intake_*` functions `guatiao.intake` (`bindings/r/guatiao.serde`,
    `bindings/r/guatiao.intake`), with the same names; `library(guatiao.serde)`
    attaches `guatiao` too. `use_library(path, library = "guatiao")` names
    any of the three libraries. `guatiao` registers the C table
    `guatiao_r_api` (`include/guatiao_r_api.h`) for a package over another
    guatiao library.
  - MATLAB and Octave: `guatiao.serde` and `guatiao.intake` stay
    sub-packages of the one toolbox and Octave package (one gateway), each
    calling its own library: they gain their own `use_library`, and
    `guatiao.use_library` names only the core's (a file it named was the
    place the others were looked for beside).
  - Fortran: `guatiao_serde` and `guatiao_intake` stay modules of the one
    fpm package (a git dependency reads only a repository's root manifest),
    each over its own library, and the core modules no longer use them:
    they gain `guatiao_serde_use_library` and
    `guatiao_intake_use_library`, and `guatiao_use_library` names only the
    core's.
- **Breaking: `clone()` copies into this binary's allocator.** `clone()`
  (and `to_owned()`) on `Value`, `Map`, `List`, `Text`, `Buffer` and
  `Number` builds the copy through `Alloc::rust()`, whatever allocator the
  source recorded, so a copy of a tree that lives in an arena, a caller's
  allocator or a library's never depends on it. *Migration:* a copy that
  must live beside its source is `v.clone_in(v.alloc()?)`.

### Fixed

- **A form written more than one level down is found.** `form_for`
  (`guatiao_intake_form_for`) looked for a nested field's form in the outer
  form alone, so the hints of `list[0].listen` were lost. It follows the forms
  assigned on the way.
- **`guatiao_flutter`: variant arms that share a name.** A field inside a
  variant is read by the arm the value holds, where it was read by the first
  arm declaring the name, so a group of a later arm drew nothing. Choosing
  another arm keeps under such a name only what stands there, and never puts
  a secret into a plain field.
- **`guatiao_flutter`: form hints and titles.** Secret defaults use a fixed
  mask, numeric box defaults use the spelling used for input, and closed
  dropdown empty entries use the hint style. Switch and checkbox subtitles
  use the text-box helper size by default. Titled radio, slider, bytes, list
  and map controls mark values that still need input.
- `guatiao_flutter`'s box with suggestions and its number-or-word box show the
  field's placeholder while empty, as a text box does; they showed the default
  alone.
- **`guatiao_flutter`: a group emptied again is as if never touched.** Typing
  into a group and emptying the field left it behind as `{}`, so `check()`
  asked for its required fields. It goes, and one around it, unless the
  beginning had it, `setValue` wrote it or it is an entry of a list or a map.
- **`guatiao_flutter`: a secret inside an entry drawn whole is not drawn.** A chip of a list of variants leaves the member out,
  and the box of a map's entry says that a secret is held.
- **`unredact` refuses a placeholder in a map or a list where nothing of the
  kind is stored.** With a `null` (or a text) stored for the whole value or
  for an optional record, the placeholder was kept as if it had been typed.
  In every binding. A `null` for `stored` now reads as nothing stored.
- **A value read beside an enum's tag or another struct's fields leaves their
  keys alone.** A tagged newtype variant, a `#[map(flatten)]` member and an
  untagged enum's record read the whole map, so an open map in one (a
  `#[map(rest)]` field, a `BTreeMap`, a `Map` or a `Value`) took the tag and
  the sibling keys and writing the value again failed with
  `ValueError::DuplicateKey`, and a `deny_unknown_fields` payload refused the
  tag. The derived schema of a struct or a variant arm holding an open member
  now allows the open keys, and `redact`, `unredact`, `differences` and
  `destinations_changed` read an arm's other keys by its
  `additionalProperties`, as an open object's, where they hid or left them out.

- **The Dart packages' build hook runs again when a workspace's `Cargo.toml`
  or `Cargo.lock` changes.** An application's crate is usually a member of a
  workspace whose root manifest names the revisions; moving one left the old
  library in the next Dart or Flutter build, with no word said. The hook now
  watches the root manifest of each workspace, the lock file, and the cargo
  and rustup settings files that exist.
- **A secret's buttons in a Flutter web page with semantics on leave the box
  the focus.** Pressing reveal in a `guatiao_flutter` form, as with a screen
  reader on, lost what was typed next or threw "Null check operator used on a
  null value" from the engine; so did the other buttons in or beside the box
  (copy, clear, keep, add, remove). A button that assistive technology
  focuses before clicking it, as Chrome does, still takes the focus:
  pressing the field again goes on typing.
- **A Dart or Flutter page whose WebAssembly module is missing says how to
  build it**: on a 404, or bytes that are no WebAssembly (such as the index
  page a server answers a missing file with), loading it names `dart run
  guatiao_intake:web` in place of the bare status or the browser's compile
  error.
- **A `oneOf` with `x-variant-tag` is a variant without `"type": "object"`
  too.** It was skipped as a shape not read: validation accepted any value of
  it, `guatiao_intake` found none of its arms' fields, and a
  `guatiao_flutter` form threw `NotFound` once an arm with fields was chosen.
- A `guatiao_flutter` form writes `null` for a required field that may be
  null and holds nothing, and no longer asks for it.
- **`unredact` no longer hands a list entry its neighbour's secret when the
  list marks no `x-identity`.** Such a list paired by index, so deleting the
  first of two entries gave the second the first's secret. Its entries now
  pair by content (what `redact` shows of them, defaults and empty keys read
  as left out, undeclared keys and secrets aside), then by place when one is
  left over on each side; anything else is refused and typed again, which
  includes two entries edited in one call, or one moved and edited.
  `destinations_changed` answers from the same pairing. Lists that name
  their elements are unchanged.
- **`unredact` no longer saves the placeholder in place of a block it hid.**
  A map or list under a schema that does not describe it is shown as the
  placeholder; where nothing stored paired with it (a renamed entry, two
  edited at once) the placeholder was kept as its value. It is refused now,
  as a secret is. A described text equal to the placeholder is still a text.
- `guatiao_flutter` shows every problem given: one for a path with no
  control of its own is said on the field above it, naming what it is about
  (`FormWords.entryProblem`, `namedProblem`), else at the top of the form.
  A box's error is shown whole.
- `guatiao_flutter`'s `FormModel.clearSecret` of an entry of a list took the
  entry out, and `keepSecret` then wrote over the next one, or threw for one a
  host holds. The entry keeps its place, holding `null`.
- `guatiao_flutter`'s add box of a list or a map, left for a dialog or any
  other route opened over the form, adds and refuses nothing and keeps its
  text. The form's own dialog groups and menus still add it.
- `guatiao_flutter` marks a required field with `choicesFor` or `examples` as
  required.
- `guatiao_flutter` calls a member without a `title` by its property's name,
  written for a person, where it had no label; takes the focus to the entry
  of every name picked in a map with fixed names; and no longer throws when
  a form leaves the tree after its model was disposed.
- `guatiao_flutter`'s form passed over the fields of an object in a union with
  a number and a word, though it drew them: `check()`, parts and `focusField`
  read them now. A variant's field takes `required` from its ready part.
- `guatiao_flutter`'s `FormModel.settle(path)` of a field inside a list or map
  entry the beginning did not have took the whole entry in, so `isChanged`
  said no change. It takes nothing now.
- `guatiao_flutter`'s `FormFocusController.focusField` into a dialog group,
  asked from an add box with text, answered `false` though it got there.
- `guatiao_flutter` drew a field behind a local `$ref` as a box of JSON, and
  showed a secret there as typed. It is drawn and kept as the field its
  definition names, and `field(path)` answers that schema.
- **A kind's argument may be written `_name`**, as a default body that does
  not use it writes it: `#[guatiao::kind]` generated names rustc warned
  about (`non_snake_case`). Its description says `name`.
- Flutter forms take text from list add boxes and map new-key boxes on
  leaving the field. `FormModel.commitPendingEntries()` takes it on Save
  and reports refused entries by path. The text is kept while the box is
  closed or not drawn, and an app losing the focus adds nothing.
- **An error's path is spelled as the path grammar reads it.** A field
  inside a list or an open map had no dot (`frontends[0]token`), in every
  error of reading a value as its type, and a map's key that needs quotes
  (`["7"]`, `["a]b"]`) had none, there and in the schema's own check: a
  form could not place such an error.
- **`guatiao_intake::is_sensitive` answers by every field a key passes
  through**, and by both marks `redact` honours: a member of a group
  marked secret (`login.pin` under `login`), a `writeOnly` field, and a
  member secret in one arm of several were answered as plain.
- **Nothing given for a borrowed value argument is a null value.** A
  caller's `None` for a `value` argument that is not `nullable` (an
  `Option<i64>` of a Rust kind, read from a value) is a null value, which
  `Option<T>` reads as `None`; only a `nullable` argument (`Option<&Value>`)
  takes no value at all. Python sent a null pointer, which such a slot
  refuses, and so did Node for `null` and `undefined`. Python reads,
  writes and annotates the flag: `Optional[Ref]` in a kind class,
  `kinds.shapes.nullable(VALUE)` by hand; Node reads and writes it, and
  spells it `t.nullable(t.value)` in `kind()` and a kind class. Go sent a
  null pointer for the zero `Ref` and took one for any value: its glue
  reads the flag from a description, or `//guatiao:nullable` on a header's
  kind, and calls `Call.BorrowNullable`/`Served.BorrowedNullable` for it;
  `Ref.IsZero()` says no value was given. C++ sent a null pointer for an
  empty `view` and took one for any `view`: a slot spells a nullable value
  `guatiao::nullable_view`, which the kind check reads from the flag.
  Fortran refused `guatiao_absent()` for a value that is not `nullable`
  and served a null pointer to one: such a value given nothing is a null
  value, and a served slot refuses the pointer (modules `guatiao-kind`
  wrote for a kind with a borrowed `value` are written again). Julia
  sent a null pointer for `nothing` and served one to a `ValueRef` as
  `nothing`: a nullable value is spelled `Union{ValueRef,Nothing}` in
  `@kind`, which `kinds_of` reads from the flag. R served a null pointer
  for any borrowed or lent tree as a null value: it refuses one, and
  `nullable("value")`, which `kinds_of` reads from the flag, sends and
  receives `NULL` as no value. MATLAB and Octave did the same with a
  null pointer: they refuse one, and `guatiao.nullable('value')`, which
  `guatiao.write_kinds` writes from the flag, sends and receives `[]` as
  no value. Lua sent an absent value for `nil`, which an `Option<T>`
  refuses, and a function received `guatiao.null` where a `nullable`
  argument was given nothing: both are a null value and `nil` now.
  `examples/keeper_library` serves both from Rust.
- **A kind crate without `std` needs no import for the macros.** What
  `#[guatiao::kind]` and the derives write names every trait and type by
  its path; a kind with an argument or an answer of its own type asked for
  `ToString` in scope.
- **Fortran: `errmsg` is allocated, empty, when a call succeeds**, where it
  was left unallocated and joining it to a text crashed under gfortran.
  A registry, an instance, a remote or a receiver a function returned is
  released under gfortran 14 too, which did not finalize one whose
  counting lay in a component: such a registry was never freed.

- **R: `kind()` takes `slots = list()` and refuses a `method()` passed to
  its own arguments.** A slot named `n`, `na`, `f`, `object`, `class`,
  `int64` or `where` passed by keyword into `...` was silently taken for
  `kind()`'s own parameter (exact or partial match); `kind()` now stops
  naming the matched parameter and directing callers to pass such slots in
  `slots = list(...)` (joined after `...`), defines the slot generic
  even when base R's `setGeneric` refuses a primitive such as `class`
  (shadowing `base::class` inside `where`), and `kinds_of()` passes the
  document's slots through `slots =`.

- **CPython served by `guatiao-source-py` inside a Node host frees what a call
  drops, on macOS too.** The bridge finds the region koffi's stack lies in
  with `mach_vm_region` and tells CPython 3.14 its bounds, as it does on
  Linux from `/proc/self/maps`.

- **The Julia package loads on Julia 1.10.** One method named its
  first parameter `_` beside a default argument, which 1.10 refuses as an
  all-underscore identifier used as a value, so `using Guatiao` failed to
  precompile on the oldest Julia the package supports.

- **The Fortran greeter library builds with Intel ifx on Windows and imports
  no Intel runtime DLL.** `examples/fortran_greeter` asked for the static
  runtime on the library alone, so the binding and kinds archives linked the
  dynamic one and the link failed on a duplicate `frexp`. Every target now
  takes the static runtime, and the library imports only `KERNEL32.dll` and
  `imagehlp.dll`.

- **A verified load on macOS shows the check the imports a library names
  beside itself.** A library whose imports are `@loader_path/...`, or
  `@rpath/...` with an `LC_RPATH` of `@loader_path` or `@loader_path/<dir>`,
  loaded from a copy used to have dyld look beside the copy and fail to find
  them, and the check never saw them. Each such file beside the original,
  and the files those import in turn, is now read, shown to the check as an
  import and mapped before the library, so the load either runs exactly the bytes the check accepted or is refused
  naming the import. `@executable_path`, absolute names, system libraries
  and a source file's `import_dirs` are still left to dyld.
- **Sensitive values are recognised across copies of the library.** A
  wiping allocator was recognised by the address of a static in one copy of
  the crate, so a host and a library each linking guatiao disagreed about
  what was a secret: `is_sensitive`, the `[sensitive]` placeholder and the
  rule that a node in the wiping allocator stays in one held within one copy
  only. The allocator now says so itself, with the `GUATIAO_ALLOC_WIPES` bit
  of `guatiao_alloc.flags`, which every copy and binding reads, and any
  allocator of a host's own that wipes may set it.
- **guatiao-source-py: two copies of the Python source in one process no
  longer reset each other's open libraries, or take each other's paths off
  `sys.path`.** Each copy runs its own module, and the lock, the `sys.path`
  entries libraries use and the `sys.dont_write_bytecode` hold are kept once
  for the interpreter; closing a library lets go of the library's own
  instances without holding the interpreter's lock.
- **guatiao-source-py: libraries opened at once in one interpreter no
  longer fail now and then with a `KeyError` from the import caches.**
  Opening and closing a library change the interpreter's `sys.path`,
  `sys.modules`, `sys.meta_path` and import caches; they now hold one lock
  every copy of the source in the process shares.
- **Go: a callback entered on a thread with too much stack is refused
  instead of aborting Go's runtime.** On Windows, Go's runtime aborts a
  callback entered on a thread it did not start when more than 64 MiB of
  that thread's stack lie below the call, as on a script engine's thread
  (the Rhai source's reserves about 300 MiB in a debug build). A registry
  check, a served kind slot or a Go library's descriptor slot entered there
  now answers `GUATIAO_ERR_UNSUPPORTED` with that reason; the C that
  `guatiao-kind` writes carries the same guard, so regenerate a kind
  package's glue.
- **A manifest's module names code inside the library.** The id key
  (`module`, `name`) is joined onto the library's `paths` to find its code,
  and nothing stopped an absolute path, a `..` component, a drive or `:`, or
  a `\` from naming code elsewhere. Such a manifest is now broken in the
  bridge, every source alike, saying which rule the name breaks; a dotted
  name and a relative path of plain components keep working. A JavaScript
  library's `main` or package entry is held to the same rule. The name is
  judged as written: a link inside the library that leads out is the
  library author's choice. `guatiao_bridge::manifest::escapes_library` is the check.
- **The Python source never writes bytecode into a library's directory.**
  A library opened with no host reading its files was imported by Python's
  own importer, which wrote `__pycache__` beside it; such a library now
  imports with bytecode writing off while it is open, and one read through
  a host (with or without a check) is compiled from the bytes read.
- **A source file's `import_dirs` serve Linux and FreeBSD as well as
  Windows.** A bare `DT_NEEDED` name of the file that no loaded library
  answers to and the dynamic loader does not find (`LD_LIBRARY_PATH`, the
  run path, the system's) is mapped by its full path from the first of the
  directories holding it, `RTLD_NOW | RTLD_GLOBAL`, with what it needs and
  is missing in turn, so the Python source loads in a host that is not
  Python with no `LD_LIBRARY_PATH` for libpython. Unchecked, the file is
  opened plainly first and these are taken only when that fails; under a
  registry check each is shown to it as an import (`Role::Import`) and
  mapped from the bytes shown, and a refusal maps none of them and not the
  file. macOS still ignores `import_dirs`.
- **On Linux and FreeBSD, a checked library's needed libraries beside it
  are checked too.** With a registry check set, each file a `DT_NEEDED`
  name of the library (or of such a file, in turn) takes from a directory
  its run path gives relative to `$ORIGIN` is now read, shown to the check
  as `Role::Import` and mapped from the bytes shown before the library,
  under either placement, so the library binds to those by `DT_SONAME`; a
  refusal of any maps none of them and not the library, and the reason
  names the file. Before, none of those files was shown to the check. A
  needed file with no `DT_SONAME` is not bound, and the load fails. macOS
  is not covered. Without a check nothing changes.
- **A Lua library's `dofile`, `loadfile` and `require` read code through the
  host.** They used to read the file themselves, so a registry's check never
  saw what they ran; now each is shown to the check as a file, and a refusal
  fails the call. `package`'s searchers and `package.loadlib` are removed.
- **On Windows, a checked library's imports beside it are checked too.**
  With a registry check set, the imports the loader takes from the
  library's own directory (a direct import not already loaded, not an API
  set and not a known DLL, present there as a file), their own imports
  found there and the libraries their exports forward to are now read,
  shown to the check as `Role::Import`, held in place and mapped by their
  paths before the library, under either placement; a refusal of any maps
  none of them and not the library, and the reason names the file. Before,
  anyone who could write into a plugin's directory could add a DLL it
  imports and have it run unchecked. Without a check nothing changes.
- **A source serves the highest-numbered manifest of a library id, not
  the first in path order**: of `greeter.guatiao.1`, `.2` and `.10` over
  one id, `.10` is served (numerically; an unversioned name is lowest, and
  `.2.1` is above `.2`), and each other is refused once, naming the one
  served, instead of `the source listed it twice` on every refresh. A
  library whose version cannot be read is refused naming its manifest's
  path.
- **Verified loading on Windows checks the directories above a copy
  directory.** `Placement::Copy` judged only the copy directory and each
  `<hex>` folder, so an account that could delete or rename inside the
  parent could swap the directory between the check and the open. Every
  directory above it (and the one holding each junction or link on the way)
  must now be owned by this account, SYSTEM, the Administrators or
  TrustedInstaller and give no one else the right to delete a child or
  change its list or owner, as on unix; `shared-copy-dir` admits otherwise.
- **The Fortran `guatiao-kind` built by CMake with LLVM flang finds a
  Windows path's last `\`**: CMake's Ninja build preprocesses each source
  with `flang -E`, which writes a backslash in a literal as two, so the
  writer looked for `\\` and named a module after the whole path. It now
  spells the backslash `achar(92)`.
- **A Node process using the binding no longer aborts at exit on Windows**
  with `Assertion failed: !(handle->flags & UV_HANDLE_CLOSING), file
  src\win\async.c`. Every read and write of native memory made a koffi
  view, an ArrayBuffer Node frees by posting to its event loop from the
  thread that collects it; V8's background sweeper freeing one while Node
  closes that loop at exit hit libuv's assertion. Scalars now cross
  through `koffi.decode` and `koffi.encode`, and a view of a run of bytes
  is detached before the call that made it returns, freeing it there.
  `guatiao/ffi` exports `withView(ptr, len, use)` for a package that
  reads memory in place.

- **A rotating WebTransport listener's certificates are keyed on P-256.**
  `WtListen::rotating` (and the server's own certificates for a page to pin)
  made them through coqui-peer-tls, which keys with rcgen's default curve,
  P-384 from rcgen 0.14.12: a client pinning them by hash, a browser's
  `serverCertificateHashes` or wtransport's verifier, refused every one. They
  are made on ECDSA P-256 here, with the same name and extensions.

- **The R binding reports a named library that fails to load, and tries
  nothing else.** The platform's search by file name is a candidate only
  when no `use_library`, surface variable or `GUATIAO_LIBRARY` named one,
  and the error lists each path tried with its reason, so a
  `GUATIAO_LIBRARY` built for another architecture is no longer blamed on a
  `guatiao.dll` found on `PATH`.
- **Python loads a kind whose slots open objects of its own kind, or of a
  kind that opens it** (`kinds_of`, `generate`); such a description was
  refused as a cycle.
- **A host thread with a small stack keeps its wasm stack segment.**
  guatiao-source-wasm's entry needs 1 MiB of stack and, from a thread with
  less (the Windows main thread's 1 MiB), runs on a segment of its own; it
  made and freed one on every call (30 us a `greet` on Windows ARM64 against
  1.3 us from a large thread, local and provisional). The thread now keeps
  its segment for its life (a coroutine, a fiber on Windows), and a call
  from a small thread costs what one from a large thread does.
- **A wasm guest's write-backs share one budget per call.** A slot with
  several lent trees let each take the memory limit (or 64 MiB) in turn; their
  decoded sizes are now summed, and a tree past what is left is refused with
  the words a single tree past the limit gets. A refusal's words are cut to a
  few KiB before they are decoded, and a module naming the function index
  `u32::MAX` is refused instead of overflowing in the meter's rewrite.
- **A function pointer read from a vtable or descriptor keeps its provenance.**
  `Alloc::from_raw`, a provider's slots, an object's `destroy` and a foreign
  library's entry, `unload` and imports were each rebuilt from an integer
  address, which Rust does not allow a call through: Miri reported undefined
  behaviour on the first allocation through `Alloc::rust()`. They pass through
  as pointers, and an address that is only an integer (a stub, an import
  `ld.so` filled) becomes one through its exposed provenance.

- **The foreign loader refuses settings it cannot have been meant to take.**
  A second `Foreign::start` with settings unequal to the first's answered the
  running loader and ignored them; it now answers the new
  `foreign::Error::AlreadyStarted { setting }`, naming the first field that
  differs (`Settings` is `PartialEq`: every field as written, `ld_so` by the
  interpreter it names, so `None` equals the usual path). A registry told no
  foreign settings shares the running loader, whoever started it; one given
  them with `set_foreign_settings` refuses to load through a loader started
  with others.
  An `ld_so` whose `DT_SONAME` does not start `ld-linux` or `ld64` (a shared
  library, a static program) is the new `foreign::Error::NotALinker` instead of
  being entered; `Settings::accept_any_ld_so` takes it anyway. A relative
  `ld_so` and an `Environment::Exact` entry holding a NUL byte are refused as
  `Error::Setting` rather than read against the working directory or dropped.
  The default environment (`Environment::WithoutLoaderVariables`) also drops
  the variables glibc drops for a set-id program (`GCONV_PATH`, `LOCPATH`,
  `NLSPATH`, `HOSTALIASES`, `RES_OPTIONS`, `TZDIR`, `TMPDIR`, the `MALLOC_*`
  tunables and the rest of its list), several of which name a file the foreign
  C library reads or maps; `Environment::Inherit` keeps them.

- **Every bound of the foreign loader has a default.** `callback_threads`
  defaults to 64 host threads for calls a library makes from threads of its
  own; a call past them, or one for which no thread can be started, waits for
  a running one instead of starting another or aborting (the process aborts
  only when no such thread runs at all), and a call queued as one went idle is
  no longer missed. A call back into the library from such a host thread, and
  the library thread's calls into the host meanwhile, stay on that one host
  thread however deep, as they do for a worker, where each used to take
  another. `foreign::Settings` gains `max_table_copies` (default 4096): a
  table handed over at run time that needs a copy past it is refused, as the
  new `KindMismatch::TableCopies { limit }` (which a slot answers as
  `GUATIAO_ERR_WRONG_KIND`) for an object or `Remote::from_raw`, and as no
  view from `ProviderInfo::view` or an unpinned answer of a host's services,
  rather than growing host memory for the life of the process; a loaded
  library's own tables are copied whatever the count. `mark_search` (default
  512, refused at zero or past 4096) replaces the fixed window the program
  searched for its thread-local mark. `Library::declaration` reads no
  further than the readable loaded segment holding the declaration: a symbol
  size that runs past it is the new `foreign::Error::DeclarationPastImage`, a
  declaration in no readable segment the new
  `foreign::Error::DeclarationOutsideImage`, and an unsized declaration is
  read up to the window or the segment's end.

- **A flat store of a secret is overwritten.** `guatiao_intake_flatten`,
  `_unflatten` and `_validate_texts` overwrite the `key -> text` store they
  build when the caller's allocator is the wiping one or the value holds a
  secret; `guatiao_intake::flat::wipe` does it for a store a Rust caller holds.
  In `guatiao`, the text an open value is written as is sized before it is
  written when the value is a secret, and reading one into the wiping
  allocator overwrites the strings and keys the reader held, as decoding
  bytes does, a document that is refused partway keeps no part of what was
  read, and `Value::is_sensitive` looks at the first node before it allocates a
  stack.
- **A sensitive slot's frames on a link are overwritten.** In
  `guatiao-source-remote` the frames of a call to a slot its kind marks
  `sensitive` (the call and the answer, on both peers, and the span of the
  reader's buffer a small frame was read into, a refusal quoting a secret, an
  answer that arrives after its caller gave up, and a call or answer a busy
  link refuses) are overwritten once used instead of kept for reuse; an answer
  is encoded into one block sized for it, a refusal and the arguments a
  sensitive slot is handed are built in the wiping allocator, a call's frame
  and an answer's (write-backs included) are sized up front, and a link looks
  a call's slot up only once it knows one can arrive (a library opened, or an
  object handed over, whose kind has a sensitive slot). `FrameWrite` gains
  `mark_secret`, which the writer is told before frames that carry one, and
  the in-process memory transport overwrites the frames it was told carry
  one as they are read. No protocol change.
- **A sensitive slot's refusal no longer leaves its message in plain
  memory.** The side receiving a `ProviderError` from a `#[sensitive]` slot
  (a derived proxy, a run-time table's caller) moves the message into
  `Alloc::wiping()` and overwrites the provider's copy, and `Debug` and
  `Display` of a `ProviderError` print `[sensitive]` in place of a message
  living there (the status is still shown, `message()` still reads it). A C
  provider writes such a message in the allocator the call names for the
  answer. `ProviderError`'s `Debug` is written by hand, so it prints the
  message as text rather than as a `Text` struct.
- **Foreign workers past the starting count end when idle.** A burst of calls
  left up to `max_workers` threads and their stacks for the life of the
  process. `foreign::Settings` gains `worker_idle` (default 60 s): a worker
  past the first `workers` that has had no job for that long ends its thread
  (the workers are made detached, so the stack goes with it), and the next
  call finding every worker busy starts one again. `None` keeps every worker.
  `Foreign::workers` and `thread_ids` count the running ones.

- **A call waiting for a foreign worker has a bound.** Once every one of the
  `max_workers` was busy, the next call waited for ever, so 256 hung calls
  stalled every library the foreign loader held. `foreign::Settings` gains
  `worker_wait` (default 30 s): past it the call answers the new
  `foreign::Error::Busy { waited }` and runs nothing; `None` waits as before.
  A running job is never interrupted, and a library's own functions called
  through their stubs, which cannot answer an error, still wait.

- **A foreign start that failed after the dynamic linker was entered is
  final.** The start timing out, the program refusing its control block or a
  worker not being made left a dynamic linker's thread alive, and the next
  `Registry::load_file` entered a second one in the same process, which
  corrupts it without an error. Every later `Foreign::start` now answers the
  new `foreign::Error::StartFailed { first }`, whatever its settings; a
  failure before the linker was entered (an unreadable `ld.so`) can still be
  retried.

- **A JavaScript provider's failure carries where it was thrown.** The error
  guatiao-source-js answers for an exception that is not a `GuatiaoError` now
  continues past its `Name: message` line with the throw's frames, one
  `at fn (file:line:col)` per line, so a caller can map them back to the
  source a script was built from.
- **`TextDecoder` in guatiao-source-js decodes in the engine, not a byte at a
  time in script.** 4 MiB of UTF-8 took about 8 s of the one thread every call
  of the source shares (debug build) and now takes under 0.1 s; the replacement
  of malformed sequences is unchanged.
- **A Python slot that raises gives up every object it was handed.** A
  `Taken[...]` object or tree is destroyed before the error is answered,
  as it already was when the call failed before the method ran; one the
  method kept past the raise answers `GUATIAO_ERR_GONE`. A provider that
  refuses `start` no longer has to destroy the sink by hand.

- **MATLAB and Octave let go of what a call handed over when the
  dispatcher fails before the method runs.** A slot whose provider could
  not be found, or whose argument could not be wrapped, left the values
  and objects the caller handed over filed and never destroyed; the
  gateway now releases them, and `dispatch` says whether it took them.

- **Python and Dart: one call never has a value lent and borrowed, or lent
  twice.** A slot taking `&mut Map` and `&Map`, called as `f(v, v)` (in
  either order, or with a node of `v` and `v`), handed Rust a `&mut` and
  a `&` onto one tree. Python now reads a borrowed tree for the call and
  claims a lent one, and Dart marks both, so the second is refused
  (`BufferError`, `StateError`) before the call; a provider passing on
  what it was lent is held the same way. Python's reads of a `Value`
  (`to_python`, `clone`, `len`, `[]`, `to_wire`, ...) share it too, so a
  close or a change on another thread is refused while one runs, and a
  read while one of those runs, where before it read memory being freed
  or moved. A Dart call that throws while it is being closed no longer
  leaves its lent values marked lent.
- **No two arguments of a slot are written under one name.**
  `#[guatiao::kind]` renders an argument named `ctx`, `out` or `err`
  with `_` appended until no other argument has the name (`ctx` beside
  `ctx_` is `ctx__`), where it wrote `ctx_` twice; Go's `guatiao-kind`
  names such an argument of a description the same way, where `ctx` met
  the glue's own and `out` in a slot with no answer was taken for it.
  Dart's and Node's generators refuse two arguments one name in their
  language (`foo_bar` and `fooBar`), and give a reserved word `_` until
  it is free; Python names the argument whose made-up name meets a given
  one.
- **guatiao-source-remote: a certificate's chain and the policy's TLS
  versions reach every connection.** A QUIC or WebTransport listener at
  mutual TLS, and a TLS listener whose access control list deferred a
  source to a rule naming a fingerprint, built that connection's TLS
  configuration again by hand: TLS 1.3 alone and the certificate without
  its chain, so a client verifying the server by its roots refused it, and
  a client offering TLS 1.2 under a policy allowing it was refused.
- **guatiao-source-remote: a list naming a fingerprint no longer admits a
  client presenting none.** A QUIC or WebTransport listener at server TLS
  let a client in when the first rule matching its address named a
  fingerprint, whatever the rules after it said; such a rule now never
  matches there, and the others decide.

- **Lua, Rhai and WebAssembly: a call that fails leaves the script's
  objects alive.** A script passing a host's object to a slot, handed over
  or lent, lost it when a later argument of that call was refused, or
  (Lua) when a lent table could not be written back after it: the object
  was destroyed and its handle answered `gone` from then on. A
  WebAssembly guest lost an object it handed over the same way, and when
  it passed one handle twice. It goes back to the handle, as JavaScript's
  already did; all four engines share the rule.

- **Node: text keeps a leading U+FEFF.** Every string the Node binding
  read from a value (`toJS()`, `stringOr`, a map's keys, the registry's
  answers) and from wire bytes (`guatiao/ffi`'s `wireToJS`, so
  `guatiao-serde`'s `parse`) lost a byte order mark at its start. It is
  text, and kept, as `guatiao-remote` keeps it.

- **guatiao-source-remote: a transport write that panics ends the link.**
  The thread writing held the link's writer while it wrote, and a panic
  there lost it: every later frame was queued and never written, the
  link still claimed to run, and every call waited out its timeout. A
  panic in a write now fails it as a transport error does: the link ends
  with words naming the panic, and every call waiting answers
  `GUATIAO_ERR_GONE` at once. Nothing more is written to a writer once a
  write on it has failed.
- **guatiao-source-remote: an empty token no longer admits a client that
  presents none.** A server given `LinkOptions::token("")` read a
  client's missing token as empty and let it in, at server TLS proving
  nobody. A server requiring a token now refuses a client presenting
  none, and a token empty or only white space is refused wherever it is
  set: by a source's configuration (`token`), by `Link` setup at either
  end (the server answering every HELLO `UNSUPPORTED`), as
  `guatiao-remote-server --token-file` already did.
- **TypeScript: the remote client (npm `guatiao-remote`) as the Rust
  one.** A call refused before it runs releases the peer's objects handed
  in it and drops the page's own given back, and a call refused while its
  objects are received lets each later one go; a call waiting for a place
  under the peer's `max_calls` answers `Busy` at its timeout, which bounds
  the wait and the answer together; an object lent for a call named back
  as handed over, in a call or an answer, is `WrongKind` and stays lent.
- **Dart: the remote client (`package:guatiao/remote.dart`) as the Rust
  one.** A call refused before it runs releases the peer's objects handed
  in it and drops the page's own given back; a call waiting for a place
  under the peer's `max_calls` answers `Busy` at its timeout; an object
  lent for a call named back as handed over is `WrongKind` and stays
  lent; a WebSocket opening after its timeout is closed on the VM; a
  peer's values are read as strictly as the wire encoding states.
- **Dart: text keeps a leading U+FEFF, and under dart2js an integer past
  53 bits is a `BigInt`** where values are read in Dart (`wireToDart`,
  `toDart`, the remote client): Dart's UTF-8 decoder dropped the mark,
  and `isValidInt` took 2^60 as an `int` there.
- **guatiao-source-remote: a WebSocket end sends nothing after the peer's
  close.** Once the peer's close had been answered, frames the link still
  had queued, and the link's own close as it ended, went out after it,
  which RFC 6455 does not allow; such a write now fails as the link's
  end.
- **guatiao-source-remote: a trust store no longer keeps waiting a client
  the access control list will never admit.** A listener whose list sends
  every source on to a fingerprint rule (`permit` one fingerprint from
  anywhere, deny the rest) recorded any stranger that proved its key as
  waiting, though accepting it could not let it in. Over TLS, `wss://`,
  QUIC and WebTransport such a client is now refused as it presents its
  certificate, before the store sees it, and the server's refusal names
  the list.
- **guatiao-source-remote: a peer manifest whose identity file the first
  refresh makes stays the same peer.** Its stamp was taken before the
  identity (or a state directory's) was made, so the next refresh saw a
  new peer: it connected again and an unreachable one was reported
  twice.
- **guatiao-source-remote: a call refused before it runs lets go of the
  objects handed over in it.** A call the serving side refused as too
  busy, as made during a call that had returned, as nested too deep, or
  into a library not open on the link left every object handed over in
  it held for the link's life: the caller's until the link ended, and a
  host's own given back never dropped. The serving side now reads the
  call's arguments, sends RELEASE for the caller's objects and drops its
  own; a call refused while its objects are received takes every one of
  them first.
- **guatiao-source-remote: a refused token no longer tells its length.**
  A server compared a client's token with its own only when both were as
  long, so a client timing its refusals could learn the required token's
  length. With `tcp` (every transport another machine reaches) it now
  compares their SHA-256 digests (its own made once), all 32 bytes every
  time.
- **guatiao-source-remote: ending a server's links ends a handshake in
  flight at once on every transport.** On Windows a socket shut down from
  another thread does not wake a read blocked on it, so `end_links` left a
  silent TCP, TLS or WebSocket client's handshake to its 10 s bound, and a
  named pipe's had no closer at all; everywhere, a shared-memory client
  that had mapped its rings was not reached. A closer now cancels the
  socket's I/O after shutting it down on Windows (`tcp` on Windows adds
  `windows-sys`), a pipe's cancels a handshake read, and shared memory's
  closes the local connection it waits on. An ended link's reader also
  stops at once instead of waiting for the peer to close, over TCP, TLS
  and WebSocket on Windows and over shared memory elsewhere; a named
  pipe's, and shared memory's on Windows, still wait for the peer.
- **guatiao-source-remote: a shared-memory or Windows local client that
  stays silent gives up its handshake place at the handshake's time
  limit.** Once its rings were mapped a shared-memory client's handshake
  had no time limit on any platform, and on Windows a named pipe's reads
  had none at all, so a client that connected and said nothing held a
  serving thread and one of `guatiao-remote-server`'s `--max-handshakes`
  places until it went. A pipe's reads during the handshake are now
  watched and cancelled at their bound; `local` on Windows adds
  `windows-sys` (`CancelIoEx`).
- **guatiao-source-remote: a peer calling again the moment it has an
  answer is not refused `GUATIAO_ERR_BUSY`.** A call held its place among
  the receiver's `max_calls` until the pool thread that ran it was free
  again, a little after its answer went, so a caller keeping to
  `max_calls` (a host listing a peer's libraries and then opening one,
  each call made when the last was answered) was refused now and then
  under load. A call's place is now free before its answer is sent, and a
  call arriving while every thread is still finishing waits for the first
  that is.
- **guatiao-source-remote: a call that panics on the side serving it
  answers `GUATIAO_ERR_INTERNAL` and gives its place back.** A panic
  while serving a call, a listing or an open left the call unanswered (its
  caller waited out the timeout) and the pool thread it ran on counted
  against `max_calls` for the link's life, so enough of them refused every
  later call `GUATIAO_ERR_BUSY`. A provider's own code runs behind its C
  table, where a panic still ends the process.
- **guatiao-source-remote: a call the peer cannot start a thread for
  answers `GUATIAO_ERR_BUSY` at once.** It was dropped unanswered, and its
  caller waited out the call's timeout.
- **A provider in another language owns everything handed over in a
  call it refuses.** A call refused while one of its arguments was
  received (a null tree, a tree that could not be moved into the
  binding's allocator, an object whose table is not its kind's) left the
  trees and objects handed over after it never received, so never freed
  or destroyed, in Python, Node, Dart, Go, Julia, R and MATLAB/Octave;
  they are now taken and let go, and Python lets go of them when the
  call returns rather than when its collector runs. R and MATLAB/Octave
  refuse a null tree handed over with `GUATIAO_ERR_NULL`, where they gave
  the method an absent value, and take an object handed over before any
  other argument, so text they refuse no longer leaves it undestroyed;
  MATLAB lets go of what it filed for such a call. R answers such a
  refusal with its own status and words, where it answered
  `GUATIAO_ERR_INTERNAL`, "an R error ended the call", and no longer
  raises an R error back through the caller; text R or the MATLAB
  gateway cannot take (holding a NUL, not UTF-8) is refused as
  `GUATIAO_ERR_BAD_VALUE`.
- **Go: Go data nests as deep as the library allows.** Converting Go data
  counted each interface and pointer on the way as a level of its own, so
  `[]any` nested 64 deep was refused as deeper than 128. Only values count
  now; a value a `Marshaler` answers takes the level of the type it
  stands for.
- **Go: a map whose keys write the same text is refused.** Two keys of a
  Go map that write one text (two `TextMarshaler` keys, say) made a tree
  keep one of them, which one depending on the map's order; it is now an
  `ErrBadValue` naming the key.
- **guatiao-source-remote: a link ended while a write is under way still
  tells the peer.** GOODBYE went out only if the writer was free at that
  moment; over shared memory on Windows the peer then never saw the end.
  It is now queued for the thread writing.
- **guatiao-source-remote: threads calling at once over one link share its
  writes.** Each frame was one write under the link's writer and each
  hand-off of the writer a wake-up, which held TCP from 32 threads near
  20 000 calls a second on Linux. Now a frame is queued and the thread
  that finds the writer free writes every queued frame, a stream in one
  vectored write (`FrameWrite::write_frames`, new, one `write_frame` each
  by default): TCP from 32 threads 2.0x on Linux and 1.6x on Windows,
  locally. A call that times out takes back a frame not yet written.
- **guatiao-source-remote: a peer that takes nothing in holds up no call
  past its timeout.** A write blocked on a full ring or socket held the
  link's writer, so every other call waited behind it, and a call that
  timed out could not send its CANCEL. Now a call waits for the writer at
  most until its deadline (answering `GONE` unsent), a frame nobody waits
  on (CANCEL, RELEASE, a refusal) is queued for the thread holding the
  writer, and a write the peer takes nothing of for the link's timeout
  ends the link: shared memory and RDMA bound their wait for room, TCP
  and Unix sockets set the socket's send timeout. New:
  `FrameWrite::set_timeout` (ignored by a transport that cannot bound a
  write: a named pipe, a child's stdio, memory) and
  `StreamWriter::bounded_by`.
- **Go: a tree a kind call borrows or lends stays alive until the call
  ends.** Glue that did not use its argument again let the collector
  free a `Value` while the slot was reading or changing it; the call now
  holds the tree's owner until it ends.

- **Reading a wide map is linear in its keys.** Every reader of wire
  bytes (`decode`, `decode_as`, `Decoder`, walking `Encoded` bytes,
  `guatiao_wire_decode`, `guatiao_wire_visit`) checked each key against
  every earlier key of its map, and a `Value` built from a walk
  (`decode_as::<Value>`, `TreeSink`, `guatiao_value_from_walker`, and
  through them JSON, TOML and YAML read by guatiao-serde) looked each key
  up the same way. So a document anyone wrote could make a reader spend
  seconds on a few hundred kilobytes and hours on megabytes. Past 16 keys
  a map's keys are now found through a hash: every reader of wire bytes,
  and the `Encoder` that writes them (`to_bytes_of`, `encode_of`,
  `guatiao_wire_encode_walker`, `guatiao_json_to_wire` and the TOML and
  YAML ones), hashes each key once, under seeds drawn for the read or the
  write, into a set sized from the map's count. A `Value` read from wire
  bytes through `decode_as` appends each key, since the reader has
  already refused any repeat, rather than looking it up a second time.
  A repeated key is still refused on the wire at the byte where it
  starts, and where a format allows one it still replaces the first in
  its place.

- **Building, copying and layering a wide map is linear in its keys.**
  Collecting or extending a `Map` from pairs, converting a `BTreeMap` or
  `HashMap` to a value, `Map::copy_from` (and `guatiao_map_copy`), and
  layering two maps with `MergeMode` (the merged map and its provenance)
  each looked every key up by scanning, so 100 000 keys took minutes in
  a debug build. They find keys through a hash past 16 now; a repeated
  key, or two keys of a std map writing one text, still replaces the
  first in its place. That hash is the wire readers': each key hashed
  once, under seeds drawn once per build, into a table with room for the
  map's count when the builder is given one. The same goes for a `Value`
  built by a `TreeSink`, and so for C visitors and JSON, TOML and YAML
  read into a value: two hundred keys from JSON text are built in about
  five sixths of the time they took. `guatiao_map_set` stays a scan per call, and its
  documentation now says so.

- **Layering two long lists with `MergeMode::Deep` is linear in their
  items.** The union compared each later item with every item already
  held, so two lists of 100 000 items took many minutes in a debug build
  (`mergelists` on or off, and `guatiao_merge` through it). Past 16 items
  a held item is found through a hash of its structure; which items are
  kept, and their order, is unchanged.

- **On Windows a library's own directory is searched for what it imports,
  and a source file's too.** A plugin linking `guatiao.dll` shipped beside
  it, in a directory of its own, failed to load: Windows looked beside the
  host and on `PATH` only, and a source file added with
  `add_source_file` likewise. A refused load's reason now carries the
  system's own words ("The specified module could not be found. (os
  error 126)"), not only "LoadLibraryExW failed".

- **CPython served by `guatiao-source-py` inside a Node host frees what a call
  drops, on Linux.** koffi runs each call on a stack of its own, which
  CPython 3.14 took for an overflowing one, deferring every deallocation
  for good: a closed Python conversation kept its listener forever. The
  bridge now tells CPython which stack the call runs on.

- **R and MATLAB name a scan of a file as no directory.** A refused scan
  always suggested a bad rule; a path that is a file or missing now says
  so (`NotFound`), and a bad rule still names the rule (`BadValue`).
- **The Fortran binding built by CMake with LLVM flang finds serde and
  intake beside a backslash path, and quotes keys with one backslash.**
  flang's preprocessing doubled each backslash written as a literal.

- **On FreeBSD a C program needs no `-pthread`.** A program built
  without it bound libc's failing thread stubs, and the library aborted
  with `fatal runtime error: out of TLS keys`. Every library that links
  guatiao now names libthr itself (`NEEDED libthr.so.3`).
- **A `with` field's default is written through its module.** The schema
  wrote a `#[map(default)]` or `#[map(default = ..)]` beside `with`
  through the field type's own `ToValue`, so a type with no value impls
  could not take a default.
- **A tree a Rust provider answers reaches a caller in any language in
  the caller's allocator.** A slot `#[guatiao::kind]` generates called
  `<method>_in` with the carrier's allocator and wrote what it answered
  as it was, so a provider implementing only `<method>` (whose default
  `_in` calls it) answered a C, Python or Dart caller a tree in the
  library's own allocator, which freeing after the library was unloaded
  read from unmapped memory. The shim now moves the answer into the
  carrier's allocator first; only a Rust caller's proxy did before.
- **An instance built through the C surface is released by the provider
  that built it**, and holds its library open until then.
  `guatiao_registry_provider_destroy` found the provider by key, so after
  a retire it released nothing (and the library's own count then refused
  every unload and collect), and after a refresh loaded a new build under
  the key it called the new build's `destroy` with the old build's
  instance. The registry now keeps the building provider per instance:
  `unload` answers `GUATIAO_ERR_BUSY` while one lives, a retired library
  closes once the last is released, and Python's and Dart's
  `Instance.close()` work after a retire.

## [0.0.0-alpha.1] - 2026-10-19

### Changed

- **Breaking: every handle holds a lease on its library, and `Remote` is
  `Clone`, not `Copy`.** A registered library has a lease, an `Arc`
  holding the registry's own copies of its tables (each per-kind table
  and the shared `vtable`, copied under the size its descriptor declares)
  and, for a library the host built, its `LibraryParts`. `Remote`,
  `Offer`, `Instance`, `Object` and `ProviderView` hold a share, and
  their table pointers address the copies; the code those tables name
  and `ctx` are kept mapped by the lease. `Remote` stays `Send + Sync +
  'static`; an `Object` a method returns holds the lease of the `Remote`
  it came through, and `into_raw` lets it go. `Instance::remote()`
  answers `&Remote<K>`, borrowed from the instance it calls. *Migration:*
  a `Remote` used after a move is `.clone()`d; `let r = instance.remote()`
  that needs an owned proxy is `instance.remote().clone()`, valid while
  the instance lives.
- **Breaking: `Registry::unload` is safe, and refuses while a handle
  holds the library.** It answers the new `UnloadError::Busy { key,
  leases }` while any `Remote`, `Offer`, `Instance`, `Object` or
  `ProviderView` taken from the library, or an answer another library
  pinned through the host's services, is alive; then the library's own
  `unload` slot is asked (`Refused`, `NotSupported`), then the mapping is
  closed, and every refusal leaves the library registered. The unsafe
  `unload_unchecked` skips the lease count and a missing slot; a slot's
  refusal still stands. `guatiao_registry_unload` answers
  `GUATIAO_ERR_BUSY` for a held lease too, and Python and Dart raise
  `Busy`. What stays the caller's word is a raw pointer taken on purpose
  (`vtable()`, `table()`, `ctx()`) and kept past the handle it came
  from. *Migration:* drop the `unsafe { }` around
  `unload`; a match on `UnloadError` gains `Busy`; drop what you took
  from a library, or retire it and `collect`, before unloading.
- **A retired library is closed once nothing uses it.** The new
  `Registry::collect() -> Vec<String>` closes every retired library whose
  lease no handle holds and whose `unload` slot agrees, and answers their
  keys; the registry's next `load_file`, `register_local`,
  `register_entry`, `retire` or `unload` collects as well. One that
  refuses stays retired and mapped and is asked again; one with no slot
  stays mapped. Dropping a handle never closes anything, and dropping the
  registry never unmaps. C: `guatiao_registry_collect(reg, alloc, out)`
  writes the keys as a list; Python and Dart `Registry.collect()` return
  them. *Migration:* a raw table or `ctx` taken from a library is valid
  until it is closed, which after a retire may be the registry's next
  call: let it go first.
- **What a call through a kind returns lives in the host's allocator, and
  is built there when the provider can.** Before a call answering a
  `Value`, `Map` or `List`, or a type crossing through `ToValue`, the
  proxy writes into the out slot a carrier: an empty container recording
  the allocator the answer is wanted in, which allocates nothing (for a
  `Value`, ABSENT whose map arm records it). `#[guatiao::kind]` adds
  `<method>_in(.., alloc: Alloc)` to the trait beside every method
  answering a tree; the shim calls it with the carrier's allocator, and its
  default answers `<method>(..)`. A provider that implements `<method>_in`
  with the `_in` forms hands its tree over as it is, and a host can call
  `<method>_in` itself to have the answer built in an arena of its own.
  Any other tree, and a `ProviderError`'s message, is moved by the proxy
  into the carried allocator, the original freed through the allocator
  that made it while the call holds the library's lease. So nothing a host
  keeps from a call needs the library's allocator once the library is
  gone. A C provider builds into the carrier by reading its `alloc`
  (documented beside `guatiao_kind_header` and on each kind's table); a C
  caller of a table passes an initialised out slot, a carrier or zeroes,
  which a shim falls back from to its own allocator. *Migration:* a kind
  method named `<m>_in` beside a method `<m>` answering a tree is refused;
  rename it.
- **Breaking: a host's services answer descriptors the registry built,
  and can pin them.** `get` and `list` answer a descriptor per provider
  that the library's lease built over the registry's copies (its own
  text, values and tables, the library's code and `ctx`), valid until the
  library is retired, rather than the library's own. `HostServices` gains
  four appended slots: `get_pinned` and `list_pinned` answer the same with
  a hold on the library taken for the caller, `pin` takes another and
  `unpin` gives one back. `Host::get` and `Host::list` use them, so a view
  a library reads, and every `Offer` and `Remote` taken from it, keeps the
  provider's library loaded while it lives; from a host without them a
  view copies the tables. This also ends a library inside `get` or `list`
  reading a descriptor another thread had just retired and freed.
  `ProviderView::raw` is gone. *Migration:* a library that kept a
  descriptor pointer from a C `get`/`list` past a call, or that may race
  a retire, uses `get_pinned`/`list_pinned` and `unpin`.
- **Breaking: the descriptor doors take ordinary borrows.**
  `ProviderInfo::{view, as_kind, offer, instantiate}` take `&self` on any
  `ProviderInfo<'_>`, since nothing is kept of the descriptor but code,
  `ctx` and copied tables. `available()` on `ProviderView`, `Provider`
  and `Offer` answers `Result<(), &str>`, the reason borrowed while the
  handle holds its library. *Migration:* a caller that stored the reason
  as `&'static str` stores `reason.to_string()`.
- **Breaking: `Status` is a `u32`, not an enum.** A library or host may
  return a code of its own, as `guatiao.h` allows, and reading one into a
  `repr(u32)` enum was undefined behaviour in the host. `Status` is now
  `#[repr(transparent)]` over `u32` with the same `GUATIAO_*` associated
  constants, `is_ok()`, `Display`, and `From` both ways; any code is a
  `Status`. The C names and values are unchanged; the header's constants
  now belong to `enum guatiao_status_code`, and `guatiao_status` is
  `typedef uint32_t` in C and C++ alike. *Migration:* a `match` on a
  `Status` gains a `_` arm; `status as u32` is `u32::from(status)`, and a
  code read from C is `Status::from(code)`.
- **Breaking: `Tag` is `#[non_exhaustive]`**, as its documentation already
  said kinds are appended. *Migration:* a `match` on a `Tag` outside this
  crate gains a `_` arm.
- **Breaking: the short `set`, `push` and `push_str` abort on an
  allocation failure, as `Vec::push` does, and return no `Result`.**
  `Map::set` and `List::push` return `()`, as do `Text::push_str` and
  `Buffer::push`; each grows through the allocator its container recorded,
  or Rust's own for one that recorded none (a literal), and a refusal goes
  to `alloc::alloc::handle_alloc_error`. The short constructors
  (`Text::new`, `Buffer::new`) abort the same way rather than panicking.
  The fallible paths stay: `try_set`, `try_push` and `try_push_str`
  (`Buffer::try_push`) report an `AllocError` through the recorded
  allocator, for a container built in an arena that may be full, and the
  `_in` forms are unchanged. `Status` converts from an `AllocError`.
  *Migration:* drop the `?`, `.unwrap()` or `let _ =` after
  `set`/`push`/`push_str`; where the container lives in an allocator that
  may refuse and the caller handles it, call `try_set`/`try_push`/
  `try_push_str` (or the `_in` form) instead.
- **Breaking: iterating a `&mut Map` yields `(&Text, &mut Value)`**, as
  `HashMap::iter_mut` does, through the new `Map::iter_mut` and its
  `IterMut`. It yielded `&mut Entry`, so safe code could overwrite a whole
  entry and give a map a repeated key that its own wire encoding then
  refused. *Migration:* `for entry in &mut map { *entry.value_mut() = v }`
  is `for (_key, value) in &mut map { *value = v }`.
- **`clone()` on `Value`, `Map`, `List`, `Text` and `Buffer` aborts on an
  allocation failure**, as the short forms do, and its documented panic is
  the one left: content this build refuses (an unknown tag, text that is
  not UTF-8, a number outside the grammar, nesting past `MAX_DEPTH`),
  which only a foreign producer can write. Its message points at
  `clone_in`, the form that reports it.
- **Breaking: `ToValue::to_value_in(alloc)` and `Schema::schema_in(alloc)`
  take the allocator, and `to_value()` and `schema()` take none**, using
  the crate's own, as building does everywhere else. The derives write
  `to_value_in`. *Migration:* a hand-written `impl ToValue` renames its
  `to_value(&self, alloc)` to `to_value_in`; a call
  `x.to_value(Alloc::rust())` is `x.to_value()` and `T::schema(Alloc::rust())`
  is `T::schema()`; a call naming another allocator is `to_value_in(alloc)`
  or `schema_in(alloc)`.
- **Breaking: a descriptor is checked where it enters, and refused with
  a sentence.** Loading or registering a library is the trust decision, so
  every door that reads a descriptor stays safe (`load_file`,
  `register_local`, `register_entry`, `ProviderInfo::{view, as_kind, offer,
  instantiate}`, `ProviderPartsBuilder::build`) and its fields are its
  producer's contract. What can be checked now is, before anything is read
  through it: every non-null pointer aligned for what it points at, outside
  the low 64 KiB and canonical for the architecture; every length × stride
  addressable and capped (4096 providers; 256 kind names and 256 per-kind
  tables per provider; strides of at most 4096 bytes; text and tables of at
  most 64 KiB); each per-kind table's slots null or a plausible function
  pointer. For a library mapped from a file the loader places its image
  from the platform loader's own record of the mapping, without reading
  the file again (the PE headers at the module's base on Windows, the
  program headers `dl_iterate_phdr` reports on ELF platforms, the Mach-O
  header `dladdr` finds on Apple platforms; elsewhere the file's layout,
  placed where its entry symbol landed), and also refuses a data pointer
  that starts inside the image and runs past it, and a function pointer
  (`available`, `create`, `destroy`, `unload`, a table slot) outside the
  image's executable ranges: sections on Windows, segments on ELF and
  Mach-O. `LoadError::Malformed` gains
  `reason`, naming the part and the fault; `KindMismatch` gains
  `Misaligned` (the table's address, checked by every `Remote`) and
  `Unreadable(reason)` (`ProviderInfo::{as_kind, offer}` over a refused
  descriptor). *Migration:* a `LoadError::Malformed { path }` pattern adds
  `..`; a library a check now refuses fixes what `reason` names.
- **Breaking: `Registry::register_local` takes any `FnOnce(Host) ->
  Option<L>` with `L: Into<LocalLibrary<'a>>`, borrows a descriptor for
  the registration only, and owns a host's own library.** `LocalLibrary<'a>`
  is `Owned(Box<LibraryParts>)` or `Borrowed(&'a LibraryInfo<'a>)`, from
  `LibraryParts`, `Box<LibraryParts>`, `&'a LibraryInfo` or
  `&'a LibraryParts`. The registry copies what a descriptor says (text,
  values, tables) at the registration and keeps only its providers' code
  and `ctx`; owned parts belong to the library's lease and are freed once
  it is retired and its last handle dropped. `local_providers!` writes
  `library(Host) -> Option<LibraryParts>`, built on each call and kept
  nowhere. *Migration:* a describe answering `Option<&'static
  LibraryInfo<'static>>`, and `register_local(name, library)`, compile
  unchanged; a describe that leaked its parts into a `OnceLock` can return
  them by value or by a borrow; a caller of `library(host)` itself gets
  `LibraryParts` (`.info()` for the descriptor).
- **Breaking: `Object::from_cell` takes a cell whose table is paired with
  its value by type.** It is `from_cell(Box<ObjectCell<K::Vtable, T>>)`
  where `K::Vtable: TableFor<T, Kind = K>`; `ObjectCell`'s fields are
  private and `ObjectCell::new(value)` fills the table through the hidden
  `TableFor` the kind attribute implements, so a table built for another
  type or kind does not compile. `into_object` is unchanged. *Migration:*
  `ObjectCell { table: V::of::<T>(), value }` is `ObjectCell::new(value)`.
- **Breaking: `ProviderView`'s fields are private**, so a view can only
  come from reading a descriptor and its safe `available()` cannot be
  pointed at another `ctx`. Migration: `view.id` is `view.id()`, and so
  on for `kinds`, `display_name`, `config`, `meta`, `version`, `vtable`,
  `vtable_size`, `ctx`, `tables`, `create` and `destroy`
  (`version()` is `Option<&str>`, `config()`/`meta()` are
  `Option<&_>`).
- **Breaking: `Host::get` and `Host::list` answer `ProviderView`s**, read
  under the size each descriptor declares, rather than `&'static
  ProviderInfo`: a reference to an older library's shorter descriptor
  claimed bytes it never wrote. `Host::mismatches` pairs a view with its
  mismatch. Migration: drop the `.view()` call.
- **Breaking: an `Offer` no longer derefs to its kind.** A provider built
  only from a configuration has no default instance, so calling it
  through its offer could only fail, and an infallible method panicked
  the host. `Offer::default_instance()` is `Option<&K>`, and `boxed()`,
  `shared()` and `remote()` answer `Option`, `None` for such a provider;
  `Provider::as_kind` and `ProviderInfo::as_kind` answer
  `Result<Option<Remote<K>>, KindMismatch>`, `Ok(None)` for it;
  `From<Offer<K>> for Remote<K>` is gone. Migration: `offer.greet(..)` is
  `offer.default_instance().expect(..).greet(..)`, or skip the offers
  answering `None` and `instantiate` them; `Remote::from(offer)` and
  `offer.remote()` are `offer.remote().expect(..)`, and
  `provider.as_kind()?` is `provider.as_kind()?.expect(..)`. A caller
  speaking C that wants the table of such a provider reads it with
  `table_for(kind)`.
- **Breaking: `instantiate` checks the configuration against the
  provider's schema first**, and answers `InstantiateError`:
  `Invalid(ValidationError)` names a misspelled or ill-typed setting
  before the provider is asked, `Refused(ProviderError)` is the
  provider's own answer. Applies to `Offer`, `Provider` and
  `ProviderInfo::instantiate`, and to the C
  `guatiao_registry_provider_create` (so the Python and Dart `create`),
  which answers `GUATIAO_ERR_BAD_VALUE` with the refusal in `err`.
  Migration: match the two variants, or call `.status()` where `.status`
  was read; a separate `validate_map` before `instantiate` is no longer
  needed.
- **Breaking: `LoadReport.loaded` is `Vec<(PathBuf, String)>`**, each
  loaded file with the library key the registry filed it under, so a host
  can tell which providers a scan added, or retire what it loaded,
  without counting. Migration: `for (path, key) in &report.loaded`; the C
  report is unchanged.
- **Breaking: `ProviderParts::builder(id)` replaces `ProviderParts::new`**
  and its ten positional arguments: `.name`, `.version`, `.kinds`,
  `.table`, `.config`, `.ctx`, `.available`, `.create`, `.destroy`, then
  `.build()`. Every slot defaults to absent, so a provider
  written without the derive keeps compiling when the envelope appends
  one. Migration: `ProviderParts::new(id, name, version, kinds, tables,
  config, ctx, available, create, destroy)` is
  `ProviderParts::builder(id).name(name).version(version).kinds(kinds)`,
  a `.table(..)` per table, `.ctx(ctx)`, a call per slot that is not
  `None`, then `.build()`.
- **An object kind is never served by a provider.** A registry or host
  answers the new `KindMismatch::ObjectKind` for one, and
  `#[provider(..)]` naming one is a compile error on the kind: its shims
  read `ctx` as an object one caller owns, and a provider's is shared.
- **Breaking: a typed value is checked as the type its kind names.**
  `validate_value` and `validate_map` required only that a scalar's text
  passed, so a boolean field took `yes`, a string field took `5900` and a
  number field took `inf` -- values the type's own `FromValue` refuses.
  Now a boolean field takes a boolean, an integer or number field a
  `Number`, a string field text, and `enum` is enforced by value on every
  type. A union tries each arm with the value itself, so a list is
  accepted by an array arm and text by no arm of `anyOf[integer,
  array<string>]`. Migration: build the value as the field's type (a
  `Number` for an integer, `Value::from(true)` for a boolean); a store of
  text keeps `validate_text`, which now reads a number as JSON writes one
  (`inf`, `+1`, `007` and `1e999` are refused).
- **Breaking: `schema::merge::merge_overrides` and `merge_options` return a
  `Result`**, and `merge_with_schema` can fail the same way: a schema
  nested past `MAX_DEPTH` is `MergeError::Build(ValueError::TooDeep)`
  instead of overflowing the stack. Migration: `?` or `.unwrap()`.
- **Breaking: merge paths are segments.** The top-level key `tls.ca` and
  the key `ca` inside `tls` were one leaf; `Provenance::source_of`,
  `Provenance::leaves`, `MergeOverrides::{set, with, get}` now take and
  return a list of segments. Migration: `source_of("tls.ca")` is
  `source_of(["tls", "ca"])`, `.with("tls.ciphers", m)` is
  `.with(["tls", "ciphers"], m)`, and `leaves()` yields `(&[String], &str)`
  (a list position is its decimal text). `MergeError::Kind::path` and the C
  override table's `path` use `guatiao-intake`'s path text (`tls.ca`,
  `peers[0].name`, `["a.b"]`); a plain dotted path is unchanged.
- **Breaking: the symbol `export_schema!` emits uses the crate's name**
  (`CARGO_CRATE_NAME`), as its documentation said. Migration: a crate
  `acme-net` exported `acme-net_conn_schema`, which C could not declare;
  it exports `acme_net_conn_schema`.
- **`SchemaBuilder::finish`, `KindBuilder::map` and arms refuse a field key
  declared twice** with `ValueError::DuplicateKey`, where the second
  silently replaced the first and `required` listed the name twice, and
  `KindBuilder::variant` refuses two arms stored as one discriminant the
  same way. The builders are `#[must_use]`. `ValueError` is
  `#[non_exhaustive]`, so a `match` already had a `_` arm.
- **Breaking: a schema that does not say accepts an undeclared key.** An
  object without `additionalProperties` accepts a key it does not
  declare, as JSON Schema reads it, and one whose `additionalProperties`
  is a schema checks the key's value against it; `false` refuses, and
  every object the builders and the derive seal writes `false`, so their
  documents refuse what they did. Migration: a hand-written schema that
  relied on the refusal writes `"additionalProperties": false`.
- **Breaking: numeric bounds are compared as the exact text that declared
  them, and every JSON Schema bound is enforced.** `exclusiveMinimum` and
  `exclusiveMaximum` were carried and ignored; a bound past `i64` (`1e18`
  on a long integer, `u64::MAX`) was read as no bound. An `enum` beside a
  `type` now applies both, a `type` admitting null beside an `enum` admits
  null only as a member, and below a minimum of zero an integer spelled
  with a minus sign (`-0`) is refused, as an unsigned type refuses it.
  Migration: none for a value the type it describes reads; a value one of
  these keywords refuses was accepted by mistake.
- **Breaking: a derived schema says what `FromValue` reads.**
  `Option<T>`'s kind is `T`'s accepting null as well -- `type: [T,
  "null"]`, or `anyOf: [T, {"type": "null"}]` for an enum, a union or a
  variant -- so an explicit null field, a `None` in a `Vec<Option<T>>` and
  a `None` value in a map of `Option<T>` validate. Integer widths write
  their bounds as exact digits (a `u64` field's `maximum` is
  `18446744073709551615`, `i128`'s `minimum` its own), and `f32` writes
  the exclusive bounds past which no finite `f32` exists, so `2^64` for a
  `u64` and `1e39` for an `f32` are refused by both. `Kind::Int` reads
  `None` for a bound past `i64`, as before. Migration: a consumer reading
  a derived document's `type` as one string reads it through
  `FieldRef::kind` and `is_nullable`, which take either shape.
- **`Kind` gains `Null`** (`#[non_exhaustive]`, so a `match` already had a
  `_` arm), and an integer `enum` reads as `Kind::Enum`, not `Kind::Int`.
  A non-integral integer bound rounds inward (`minimum: 1.5` is 2) instead
  of being dropped.
- **A `pattern` matches ECMA-262's ASCII `\d \D \w \W`**, where the `regex`
  crate's are Unicode (Arabic-Indic digits matched `\d`). `vocab::PATTERN`
  lists the differences that remain.
- **A kind's table hash reads standard and `guatiao` paths as their bare
  names.** `std::vec::Vec<T>` and `Vec<T>`, `guatiao::library::ProviderError`
  and `ProviderError` (and the same under a `crate =` root) now hash
  alike, so respelling a path in a kind crate no longer refuses every
  built provider. A type of the kind crate's own is still hashed by the
  name it is written with; the rule is in `guatiao-derive`'s `AGENTS.md`.
  *Migration:* breaking only for a kind whose required methods spelled
  one of those paths, or a reference's lifetime (`&'_ str` now hashes as
  `&str`): it gets a new `FLOOR_HASH` once, so rebuild its providers (a C
  table takes the new `*_FLOOR_HASH`). A kind spelled with bare names
  keeps its hash.
- **`#[guatiao::kind]` and `#[derive(Provider)]` refuse with a
  sentence what used to fail inside the expansion.** An argument named
  `ctx`, `out` or `err` now compiles (the shim's own parameters are
  `__ctx`, `__out`, `__err`, and the slot type renders it as `ctx_`).
  Types are read by path: guatiao's under `guatiao::`, `::guatiao::` or
  the `crate =` root, the standard ones under `std::`, `core::`,
  `alloc::`, both bare; a type ending in `Value`, `Map`, `List`,
  `String`, `Object` or `ProviderError` under another root is refused
  where it can only mean one of those -- borrowed, returned, as the error,
  or as `other::Object<dyn K>` -- naming the accepted spellings, and taken
  by value as an argument it crosses through `ToValue`/`FromValue` as any
  type of the caller's does (`proto::String`). Also refused: a method
  named `header`, one named `destroy` or `into_object` on an object kind,
  an argument whose name starts with `__`, and a kind named twice in
  `#[provider(..)]`. *Migration:* breaking only where such code compiled:
  an object kind's method named `destroy` or an argument starting with
  `__` is renamed, and `#[provider(K, K)]` drops the repeat.
- **Breaking: an `Object<dyn K>` is `Sync` only when `K`'s trait names
  `Sync`.** It was `Sync` for every kind, and an object's `&self` methods took
  the value as `&mut`, so a kind naming `Sync` called from two threads through
  `&dyn K` made two exclusive references at once. A `&self` slot of an object
  kind's table, and of its `&mut` lent table, now takes `&`; a `&mut self`
  slot still takes `&mut`. Slot signatures and table hashes are unchanged.
  *Migration:* share the handle of a kind naming `Send` alone through a
  `Mutex`, or name `Sync` on the kind.
- **A raw identifier is keyed without its `r#`.** A field `r#type` was
  written, read, described and given form hints under the key `r#type`;
  `ToValue`, `FromValue`, `Schema` and `Form` now key it `type`, as serde
  does. *Migration:* a stored value keyed `r#type` is read as `type`;
  rename the stored key, or keep it with `#[map(rename = "r#type")]`.
- **A `std::` path now marks something that needs the operating system.**
  Everything `core` or `alloc` also holds is spelled that way, enforced by
  the `std_instead_of_core`, `std_instead_of_alloc` and
  `alloc_instead_of_core` clippy lints for the whole workspace. Error types
  implement `core::error::Error`, and the derives and `providers!` reach
  `alloc` items through a hidden `guatiao::__private::alloc`, so the crate
  that expands them declares nothing.
- **`MergeMode::merge_layers` and `merge_layers_with` no longer declare an
  unused lifetime parameter**, `<'a, 'l>` is `<'l>`; no call spelled it, since
  the lifetime was never named by an argument.
- **`guatiao-serde`: reading a JSON number exactly is the opt-in
  `exact-numbers` feature, and `json` no longer turns on
  `serde_json/arbitrary_precision`.** With the default feature set on,
  every crate in the build that deserialised `#[serde(untagged)]` or
  `#[serde(flatten)]` numbers through `serde_json` stopped working, because
  cargo unifies the feature. Without `exact-numbers`, an integer that fits
  `i64`/`u64` is still exact, anything else reads through an `f64` (`1.10`
  as `1.1`) and `1e400` is refused by the parser; writing a number
  verbatim through `text::json` is unchanged. *Migration:* a binary that
  relies on exact reading enables `guatiao-serde/exact-numbers`; a library
  should not. A C host, and the Python and Dart bindings, which ship no
  library of their own, read numbers exactly when the `guatiao_serde`
  library they load was built with `exact-numbers`; a workspace build with
  `--all-features` is.
- **`guatiao-serde`: a document that does not parse is `Error::Syntax`, with
  a `Position`, and its message never quotes the document.** A parse
  refusal used to be `Error::Format` with the parser's whole `Display`,
  which for TOML shows the offending line and for YAML up to three lines
  around it. `Error::Syntax { format, position, detail }` holds the
  parser's message and where it stopped (`Error::position()`, a new
  `Position { line, column }`, both from 1 and the column counted in
  characters in every format) and nothing from the text.
  `Format` is now only a writer refusing a value. *Migration:* match
  `Error::Syntax` where you matched `Error::Format` on a `from_str`, and
  read the position instead of scraping the message.
- **`guatiao-intake`: the path grammar is stricter.** `a[0]b`, `a["x"]y`,
  `a.[0]` and `[a[b]` are refused (`PathError::MissingSeparator` is new, and
  `EmptyField` and `UnclosedIndex` now cover the others), and digits in a
  bracket are a position only without a leading zero: `a[01]` is the key
  `01` and `a[007]` the key `007`, no longer the positions 1 and 7.
  `path::needs_quoting` follows. *Migration:* write a key that starts with
  `0` as itself (`env[01]`) and a position as plain digits; a text that
  relied on the old reading now fails to parse and names its offset.
- **`guatiao-intake`: `flat::split` reads the key with the path grammar.**
  It returns `Option<(&str, Cow<str>)>` (it was `Option<(&str, &str)>`),
  splits before the **last** segment, and agrees with `flatten` and `keys`
  for a member whose name needs a bracket. *Migration:* compare or borrow
  the member through the `Cow` (`&*member`, `member == "x"`).
- **`guatiao-intake`: a top-level field whose key holds a `.`, a bracket or
  nothing is stored under a bracket key** (`a.b` as `[a.b]`), so it no
  longer shares a key with the member `b` of a field `a`. A store written
  the old way still reads back: `unflatten`, `resolve`, `resolve_in` and
  `validate_texts` take a top-level field under its bare name (`a.b`,
  `x.y[k]`) and an open map's key in any spelling the grammar reads
  (`env["01"]` as well as `env[01]`); where both spellings are present the
  new one wins. *Migration:* a front end that builds store keys itself
  asks `flat::keys` for them.

### Added

- **`schema::redact(schema, &value, placeholder)`** (and `redact_in`):
  a copy of a value with every secret replaced -- each field whose schema
  sets `x-sensitive` or `writeOnly`, at any depth, through maps, lists and
  a variant's selected arm, and on the schema an optional wraps or any
  `allOf` member. A value a union accepts is hidden when any accepting arm
  is marked, and whole when the accepting arms would redact it
  differently. What the schema does not describe is hidden too, a
  discriminant that is not text included, and so is everything under a
  `$ref`: run `inline_refs` first.
- **`schema::inline_refs`** (and `inline_refs_in`): a copy of a schema with
  each local `$ref: "#/$defs/Name"` replaced by its definition, so the
  documents a serde-based generator writes are read as they are. A cycle,
  a remote reference or an undefined name stays as written and reads as a
  kind to skip. The copy is budgeted on what it copies, nodes plus bytes
  of text (32 times the document plus 256 Ki), so definitions that name
  each other twice stop growing; a reference naming a reference is
  followed in place, not as a level of nesting; and under `default`,
  `const`, `examples` and `enum` a `{"$ref": ..}` is data.
- **The reader gives generator shapes their meaning.** `type: [T, "null"]`
  and `anyOf: [X, null]` read as an optional `T`/`X`
  (`FieldRef::is_nullable()`); `enum` of any type, a lone `const` and a
  `oneOf` of `const`s read as `Kind::Enum`, `choices()` listing strings and
  numbers; `Kind::Null` is `type: "null"`; a lone `allOf` member -- the
  `{"description": .., "allOf": [{"$ref": ..}]}` written for a documented
  field -- reads as that member. A shape not read at all, and a schema
  that constrains nothing (`{}`, prose alone, an `allOf` of several, the
  schema `true`, which is now a field too), is `Kind::Unknown`;
  `Kind::Missing` is left for a value that is not a schema. Beside an
  `enum`, a `type` admitting null makes a field nullable only when null is
  a member.
- **`schema::PATTERNS_ENFORCED`**: whether this build checks a `pattern`
  (the `regex` feature). `vocab` gains `REF`, `DEFS`, `TYPE_NULL`,
  `ALL_OF`, `EXCLUSIVE_MINIMUM` and `EXCLUSIVE_MAXIMUM`, and the C header
  their `GUATIAO_KEY_*` macros.
- **`Text` and `Number` compare with `str`**, either way round
  (`text == "host"`, `"1.10" == number`); **`Text` is `Ord`** by its text,
  so it sorts and keys a `BTreeMap` as `String` does; **`Entry` is
  `Clone`, `PartialEq` and `Eq`**.
- **`Value::write_to(out, alloc)`**, the `unsafe` step an export of a
  library or host takes to hand its answer to a C caller: a null `out` is
  `GUATIAO_ERR_NULL`, a null `alloc` writes the tree as built, a named one
  gets a deep copy unless the root already records it, and a refused copy
  leaves `out` ABSENT with the status. The registry's and
  `guatiao-serde`'s exports write their answers through it.
- **`guatiao::Payload` and `guatiao::AllocError`** at the crate root,
  beside the `Value::from_raw_parts` that takes the one and the `try_`
  forms that answer the other.
- **`f32` is `ToValue`, `FromValue` and `TryFrom<&Value>`**, so the three
  derives take an `f32` field as they take an `f64` one. It writes its own
  shortest text (`1.1`, not the widened `1.100000023841858`), as
  `Number::try_from(f32)` now does too, and a number with no finite `f32`
  (`1e39`) is `MapError::BadValue`.
- **`Skipped` implements `Display`**: one clause to print after the file's
  name, so every host reports a skip in the same words.
- **`scan_path_with`**: a search-path scan under a closure over what each
  library declares, as `scan_dir_with` is for one directory. A host with
  several kinds can say "any of mine", which a rule set cannot.
- **An `Instance<dyn K>` implements `K`.** `#[guatiao::kind]` writes the
  impl and a `From` for `Box<dyn K>`, so an instance built from a
  configuration is stored as `Arc<dyn K>` or `Box<dyn K>` like any other
  implementation and released when its last owner goes. A host holding
  "a provider, configured or not" no longer wraps the two by hand.
- **`#[map(default)]` and `#[map(default = <expr>)]`** on a field: an
  absent key reads as the type's `Default` or the expression, the field
  leaves the schema's `required` list, and the schema's `default` is the
  same value. A setting with a default is then a plain `T` rather than an
  `Option<T>` resolved by hand, and a document the schema accepts is one
  the type reads. `#[schema(default = ..)]` is unchanged: an annotation
  on a field that stays required.
- **`#[map(other)]`: a unit enum can keep a name it does not know.** One
  variant of the shape `Other(String)` holds any text no other variant is
  stored as, and writes it back, so a model crossing a boundary does not
  fail to decode because the other side knows a newer name. Its schema is
  the new `KindBuilder::open_enumeration`: a string with the known names
  as `examples`, read with `FieldRef::suggestions()`.
- **`#[map(rename_all = "...")]`** on a struct or an enum, as serde
  spells and applies it: `"lowercase"`, `"snake_case"`, `"kebab-case"`,
  `"SCREAMING_SNAKE_CASE"`. On a struct it names every field, on an enum
  every variant, before any `rename`; the schema's `enum`, the reader and
  `#[derive(Form)]`'s keys follow. A closed vocabulary in lower case is
  then a unit enum, validated by its schema, rather than a string with a
  `pattern`.
- **A provider can carry its form.** `#[provider(.., form = Ty)]`, for a
  `Ty` deriving `guatiao_intake::Form`, builds `Ty`'s screen into the
  descriptor's `meta` under `form` (`guatiao_intake::PROVIDER_FORM_KEY`),
  so a host shows a provider's configuration with its sections, labels
  and hints rather than bare section ids. `ProviderPartsBuilder::meta`
  sets a hand-built descriptor's `meta`. **`#[derive(Form)]` takes
  `#[form(crate = <path>)]`**, a re-export of `guatiao_intake`, and now
  reaches `guatiao` through `guatiao_intake` alone.
- **`include/kind_rename.toml`**, shipped beside `guatiao.h`: the C names
  of every guatiao type a kind table names, as a cbindgen configuration.
  A kind crate rendering its own header reads it from
  `DEP_GUATIAO_INCLUDE` and extends its `export.rename` with it, instead
  of copying the list; a test keeps it in step with `guatiao.h` and with
  what the kind attribute writes.
- **Borrowed object arguments.** A kind method may take `&mut dyn K`, or
  `&dyn K`, for an object kind `K`: the caller's value is lent for that
  call. It crosses as a `const guatiao_object *` on the caller's stack,
  whose `ctx` is the address of the caller's own pointer and whose table
  is the kind's lent table, so nothing is allocated and no `destroy` is
  owed. The callee's method gets a `&mut dyn K` over
  `guatiao::library::BorrowedMut` (or `Borrowed`), which has no `Drop`; a
  callee written in C calls its slots during the call, never keeps the
  pointer and never calls its `destroy`. `&dyn K` needs a `&self` method
  on `K`, and lent that way a `&mut self` slot answers
  `GUATIAO_ERR_UNSUPPORTED`; lending a provider kind is a compile error
  with a sentence. A method lending one returns `Result<_,
  ProviderError>`, as one passing an `Object` does. The lent tables are
  named by a hidden `unsafe` trait the attribute implements for every kind
  it declares, so a hand-written `impl Kind` compiles unchanged and cannot
  hand a callee a table of its own. A C lender fills `destroy` (every
  required slot is checked non-null) with a function that frees nothing;
  `guatiao.h` states the rest of the contract beside `guatiao_object`.
- **`crate = <path>` on the derives and on `#[kind]`**: `#[map(crate =
  ..)]`, `#[provider(.., crate = ..)]` and `#[kind(crate = ..)]` root the
  generated code at a re-export of `guatiao` instead of at `::guatiao`.
  A crate that defines kinds can `pub use guatiao;` and be the one thing
  its providers depend on, rather than every provider pinning `guatiao`
  at the same version beside it.
- **`guatiao_json_parse_ex`, `guatiao_toml_parse_ex` and
  `guatiao_yaml_parse_ex`**: the `_parse` calls with one more, nullable,
  `guatiao_parse_error *`. Its `format` (`GUATIAO_FORMAT_JSON`, `_TOML`,
  `_YAML`) is the call's on every return; a document that does not parse,
  or text that is not UTF-8, also fills the line and column and a
  `message` string value that never quotes the document. A C, Python or
  Dart caller can show where a configuration file is wrong instead of a
  bare `GUATIAO_ERR_BAD_VALUE`.
- **The Python and Dart bindings wrap the flat projection and the parse
  positions.** `guatiao.intake` / `package:guatiao/intake.dart` gain
  `resolve`, `flat_keys`, `flatten` and `unflatten` (Dart `resolve`,
  `flatKeys`, `flatten`, `unflatten`) over `guatiao_intake_resolve`,
  `_flat_keys`, `_flatten` and `_unflatten`, and `serde.loads` reads through
  the `_parse_ex` entry points, raising `ParseError` with `format`, `line`
  and `column`: in Python a `BadValue` and a `ValueError`, in Dart a
  `BadValue` and a `FormatException`, so an existing `except BadValue` /
  `on BadValue` still catches it. A kind's borrowed object arguments are
  not wrapped by either binding.

### Fixed

- **The Python binding frees what it builds when a conversion fails.** A
  value that failed half way (an element that cannot convert, a refused
  map or list move), and a list assignment or insert that raised after
  cloning its siblings, each left blocks allocated; the builder now frees
  its target on any failure and the cloned elements on every path.
- **The Dart package exports the struct types its public API names**
  (`guatiao_value`, `guatiao_alloc`) from `package:guatiao/guatiao.dart`,
  so a consumer can write `Pointer<guatiao_value>` without importing a
  `src/` file.
- **A `Simple` merge of two lists nested past `MAX_DEPTH` is
  `MergeError::Build(TooDeep)`** (`GUATIAO_ERR_BAD_VALUE` from
  `guatiao_merge`), where it overflowed the stack; and a stored absent map
  entry or list element keeps the earlier value under `Simple`, as it did
  under `Substitute` and `Deep`, instead of overwriting it with the absent
  marker.
- **`validate_map` checks a root that is not a declared object as the
  value it describes**, so a provider configured by a tagged enum accepts
  that enum's own value instead of refusing its discriminant as an
  unknown field.
- Merge provenance named the wrong layer when a later layer held an absent
  value (it claimed a leaf it did not set) and after a `Simple`-mode
  replace (the replaced subtree's leaves stayed attributed to the layer
  that no longer held them; the root could not be forgotten).
- **Every C function with an out-parameter writes it first.** The `guatiao`
  value constructors (`guatiao_value_null` to `_bytes`) and the registry's
  answers (`guatiao_registry_load_file`, `_register_entry`, `_scan_dir`,
  `_scan_dir_rules`, `_scan_path`, `_libraries`, `_providers`, `_provider`,
  `_available`, `_why_not`, `_best`), `guatiao-serde`'s functions, and
  `guatiao_intake_layout` and `_check` left `out` as the caller had it on
  failure, so a caller freeing it afterwards freed garbage; they now write it
  ABSENT on entry, as each header's preamble says of every such function, and
  `out` must not hold a tree the caller still owns.
  `guatiao_registry_provider_create` writes `out` null and `err` an empty
  error first. The `guatiao_intake_flatten`, `_unflatten` and `_flat_keys`
  docs describe lists, open maps and "nothing stored", and not only variants.
- **A refused `guatiao_map_set` or `guatiao_list_push` leaves the caller's
  value alone.** An allocation failure used to answer `GUATIAO_ERR_ALLOC`
  after the value had been moved in and freed.
- **Statuses say what was wrong.** `guatiao_map_discard` and
  `guatiao_list_discard` on the wrong kind answer `GUATIAO_ERR_WRONG_KIND`
  (they said `NOT_FOUND`); a string or map key that is not UTF-8 is
  `GUATIAO_ERR_BAD_VALUE` (it was `WRONG_KIND`), and in Rust
  `MapError::BadValue` (it was a `WrongType` naming the kind it was); a
  registry function given text that is not UTF-8 answers
  `GUATIAO_ERR_BAD_VALUE`, and one given an unusable allocator
  `GUATIAO_ERR_ALLOC` (both were `GUATIAO_ERR_NULL`).
- **Freeing a literal whose arrays are in read-only memory no longer
  faults.** The free walk moved each element out of a list or map by
  writing a null back into the array and released each key in place, so a
  `GUATIAO_VALUE_LIST_LIT` or `_MAP_LIT` over a `const` array crashed
  `guatiao_value_free` (and a `Value`'s drop), though `guatiao.h` says such
  a literal may be freed. Elements are now read out and nothing is written
  into a literal's storage.
- **Dropping a `Registry` leaves its libraries mapped.** It used to close
  every library it had loaded, while a `Remote`, an `Offer`, a boxed
  trait or an `Instance` taken from it is `'static` and could still be
  called, which jumped into unmapped memory from safe code. A library is
  unmapped only by `unload` or `collect`;
  `guatiao_registry_free` and a Python `Registry.close()` go through the
  same drop. A file passed over by its library key, or refused as a
  duplicate, after its entry point ran keeps its mapping too.
- **`unload` unmaps a library that a hard link to it was passed over
  for.** On Linux the loader answers a hard link to a loaded file with
  the image it already mapped and counts a second reference; the registry
  kept that handle, so `unload` reported success while the image stayed
  mapped. A skipped file whose handle names an image the registry already
  holds is now closed, which only gives that reference back.
- **A scan reads hostile files as data, and answers what it read.** A
  candidate is read on demand rather than whole: headers, export and dynamic
  symbol tables, and the 4 KiB declaration window. A file that only imports
  the entry symbol is not a library (an undefined dynamic symbol was taken for
  an export); an export table that cannot be read is `Skipped::NotExaminable`
  rather than `NoEntrySymbol`; and a universal Mach-O is probed through the
  slice for the running architecture instead of being refused, so a universal
  plugin loads on macOS.
- **A descriptor's array lengths are walked, never reserved for.** A
  corrupt `len` aborted the process allocating for it before a single
  element was read.
- **`providers!(.., unload = <expr>)` gives the expression no `unsafe`.**
  It was evaluated inside the macro's own `unsafe` block, so a raw
  pointer dereference there compiled with none written; it is now bound
  to a typed `let` first, and the slot the macro writes is a safe
  `extern "C" fn`. The macros also name `::core::env!` and
  `::core::option::Option::Some`, and `#[derive(Provider)]` names
  `::core::env!` for the id it gives a provider that names none, so a
  caller's own `env!` or `Some` cannot change their expansion.
- **A panic in a configured instance's `Drop` no longer aborts the host.**
  The `destroy` slot `#[derive(Provider)]` writes runs under the same
  catch as every other shim.
- **A descriptor built by `ProviderParts`, `LibraryParts` or a registry's
  host block keeps its pointers valid when its owner moves.** The text
  and the schema it points into were held in `Box`es, which a move
  retags as unique and Stacked Borrows then treats as invalidating every
  pointer taken earlier; they are `String`s and `Vec`s now.
- **The host block a registry leaks is written through one raw pointer**,
  so the services' `ctx` it holds stays valid under Stacked Borrows.
- **`guatiao-serde`: TOML is read in document order, and a TOML date or time
  is its text.** Reading sorted every table's keys, unlike JSON and YAML
  (`toml/preserve_order` is on now). An offset date-time, local date-time,
  local date or local time read as a map under toml's private key
  `$__toml_private_datetime` and were written back as a table; each now
  reads as the text it was written as. A YAML `!!binary` scalar read as the
  base64 payload decoded as UTF-8, or failed when it was not; it now reads as
  its base64 text.
- **`guatiao-intake`: `is_visible` no longer overflows the stack on a long
  `visibleWhen` chain, and `check` no longer takes cubic time on one.** The
  chain is walked in a loop (about 3000 links overflowed the stack of a
  release build, which `catch_unwind` cannot catch, and `check` accepts such
  a form), and cycles are found in one pass over the conditions instead of
  one walk per field.
- **`guatiao-intake`: a `visibleWhen` naming a field by its store spelling
  is read.** `check` accepted `[a.b]` or `["a.b"]` for the field `a.b`,
  and `is_visible` then never found it, so the field waiting on it was
  never shown; that spelling now names the field there too, its own
  condition and any cycle through it included.
- **`guatiao-intake`: `unflatten` no longer loses a list or an open map
  when a sibling key sorts between the field name and its `[`.** A store
  holding `agent[0]` beside `agentName` or `env[PATH]` beside `env-file`
  read back as nothing, while `validate_texts` called it fine. `flatten`
  also stops at `MAX_DEPTH` (answering `false`) as `unflatten` already did,
  and `flat::keys` lists what `flatten` writes for a member with a `.` in
  its name.
- **A handle held across an `.await` no longer makes the future `!Send`.**
  `Remote`, `Instance` and `Object` were `Send` only for a kind that is
  `'static`, which a future cannot show, so `tokio::spawn` refused any task
  holding one with "implementation of `Kind` is not general enough". The
  `Kind` bound is off those types and their marker impls, and `Offer` and
  `ProviderView` are `Send + Sync` as well.
- **An object kind with methods `x` and `mut_x` compiles.** Its lent
  tables' shims for the two had one name; they are `__guatiao_lentmut__<m>`
  and `__guatiao_lent__<m>` now, which no pair of method names can meet.
- **Python and Dart bindings: a borrowed view no longer outlives what it
  borrows from.** What `intake.resolve` and `intake.at` return holds the
  schema or value it views and refuses access once that is closed
  (`ValueError` in Python, `StateError` in Dart), where it read freed
  memory. Every write through a borrowed view is refused (`TypeError`,
  `StateError`), including deletes that allocate nothing.
- **Python and Dart bindings: `intake.unflatten` raises `TypeError`
  (Python) or `ArgumentError` (Dart) for any store that is not text to
  text**, whether it is a mapping or a value; `None`/`null` means only
  "nothing stored". The Python intake functions accept a `Ref` wherever
  they took a `Value`.
- **Python and Dart bindings: a parse refusal that is not a syntax error
  keeps the library's message** in the exception. Python `GuatiaoError` and
  `ParseError` pickle.

## [0.0.0-alpha.0] - 2026-09-27

First release. An alpha: the API can change between releases, and this
changelog says what did and what to do about it.

### Added

- **`guatiao`** — values as plain C structs: null, bool, number (kept as its
  exact text), string, bytes, list and map, each container carrying the
  allocator that made it, so a tree built in one library frees in another.
  `#[derive(ToValue, FromValue, Schema)]` behind `derive`; merging layered
  values; a byte format and framed channel (`value::wire`) for moving values
  between processes.
- **A schema is a JSON Schema 2020-12 document**, held as an ordinary value:
  builders, a reader and `validate_*`. Text, integers and reals with bounds
  and steps, bytes, lists, objects with declared or open keys, choices,
  unions and tagged variants; `minLength`/`maxLength`, `pattern` (enforced
  with the `regex` feature), `format`, `multipleOf`, `minItems`/`maxItems`,
  `readOnly`, `deprecated`, `examples`, and `x-sensitive` for a secret.
- **A library envelope**: one entry symbol through which a shared library
  offers any number of providers of a kind (`#[guatiao::kind]`,
  `#[derive(Provider)]`), and a `Registry` a host uses to scan for, load and
  retire them (`load` feature).
- **`guatiao-serde`** — one `Serialize`/`DeserializeSeed` pair for every serde
  format, with `text::json`, `text::toml` and `text::yaml`; numbers stay exact
  through JSON.
- **`guatiao-intake`** — how a schema is shown: sections, widget, placeholder
  and unit hints, conditions (`equals`, or `in` for several values),
  sub-forms, and forms written with `#[derive(Form)]` or created from the
  schema alone; a jq-shaped path grammar (`agent[1].name`) and a flat
  `key -> text` projection.
- **A C ABI** for all of it: `guatiao.h`, `guatiao_serde.h`,
  `guatiao_intake.h`.
- **Python** (3.9+) and **Dart** (SDK 3.6+) bindings over that ABI: pure
  `ctypes` and `dart:ffi`, nothing to compile — point them at the library.

Published as `guatiao`, `guatiao-derive`, `guatiao-serde` and
`guatiao-intake` on crates.io, `guatiao` 0.0.0a0 on PyPI, and `guatiao` on
pub.dev.

[Unreleased]: https://github.com/Boriken-Dev/guatiao/compare/v0.0.0-alpha.1...HEAD
[0.0.0-alpha.1]: https://github.com/Boriken-Dev/guatiao/compare/v0.0.0-alpha.0...v0.0.0-alpha.1
[0.0.0-alpha.0]: https://github.com/Boriken-Dev/guatiao/releases/tag/v0.0.0-alpha.0
