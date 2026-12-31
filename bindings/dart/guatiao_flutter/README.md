# guatiao_flutter

[![License: MPL 2.0](https://img.shields.io/badge/license-MPL--2.0-blue.svg)](https://github.com/Boriken-Dev/guatiao/blob/main/LICENSE)

Flutter widgets for [guatiao](https://github.com/Boriken-Dev/guatiao/)
values, over the [`guatiao`](https://pub.dev/packages/guatiao) and
[`guatiao_intake`](https://pub.dev/packages/guatiao_intake) packages, which
stay free of Flutter.

> **Status: alpha.** It draws with
> [`material_ui`](https://pub.dev/packages/material_ui), Flutter's Material
> widgets as a package, so it follows the theme of an app built on that one,
> and needs Flutter 3.47 or later.

## Installation

```bash
flutter pub add guatiao_flutter
```

From git, name the package and override the two it builds on, all at one
revision: they ask for each other from pub.dev, and pub takes a git one in
its place only where the root package overrides it. `ref` is the full
40-character commit.

```yaml
dependencies:
  guatiao_flutter:
    git:
      url: https://github.com/Boriken-Dev/guatiao
      ref: 0123456789abcdef0123456789abcdef01234567
      path: bindings/dart/guatiao_flutter
dependency_overrides:
  guatiao:
    git:
      url: https://github.com/Boriken-Dev/guatiao
      ref: 0123456789abcdef0123456789abcdef01234567
      path: bindings/dart/guatiao
  guatiao_intake:
    git:
      url: https://github.com/Boriken-Dev/guatiao
      ref: 0123456789abcdef0123456789abcdef01234567
      path: bindings/dart/guatiao_intake
```

An app that also imports package:guatiao or package:guatiao_intake itself
names it under `dependencies` too, with the same `git` entry. A checkout
works the same way with `path:` in place of `git:`. The libraries are built
by the packages' hooks, as
[package:guatiao](https://pub.dev/packages/guatiao#installation) says.

## Forms

`IntakeFormView` draws a form for a schema: a control for each field by
what the schema says it holds, the sections and visibility of the form it
is shown with, and the value being filled in kept as a guatiao value.

- **Controls by kind**: text, number, integer, boolean, enum, a union's
  arm, one-or-many `anyOf` unions drawn as a list control (an edited
  one-entry list becomes the value itself; an untouched held list stays as
  it is), lists and maps of values or of groups, nested groups. A map whose
  schema names every key (`propertyNames`) offers those not used yet, and
  the focus goes to the entry of the one picked.
- **Secrets**: a sensitive writable field is a password field with a reveal
  toggle for what is typed in it; a sensitive read-only one is masked, with
  a reveal toggle and a copy action; sensitive lists mask every held entry.
- **New passwords**: a field with the form's `new_password` widget, or the
  schema's `format: "new-password"`, is typed twice, and `check()` names it
  while the two differ.
- **Paths**: the widgets `file`, `new_file` and `folder` (`format:
  "file-path"`, `"new-file-path"`, `"folder-path"`) add a button to the box
  where the app gives `IntakeFormView(onPickPath:)`.
- **Copying a secret**: a revealed secret is copied as any text is, unless
  the app gives `IntakeFormView(copySecret:)`, which takes every copy and cut
  of a secret's box (button, keys, menu, screen reader, browser) in place of
  the clipboard, so the app may keep it out of the history and clear it. The
  package brings no clipboard of its own; `AGENTS.md` says what the callback
  does not reach.
- **Bytes**: the app supplies `onPickBytes` and `onSaveBytes`; the view
  shows a length and the `contentMediaType`.
- **Unavailable**: `unavailable` and `unavailableChoices` grey out a field
  or a choice the person lacks, with the reason as helper text and tooltip;
  the value is kept.
- **Problems**: `problems` shows what is wrong with a field by its path,
  `notes` what the app says of it. None is lost: one for a path with no
  control of its own, as an entry of a list drawn as chips, is said on the
  field above it, naming the entry, else at the top of the form. One goes
  once the person changes what it was about; give a new map to judge again.
  `model.check()` answers whether the
  value may be saved: every shown field's problem by its path, hidden
  fields and those the app fills itself left out.
- **Secrets held**: a held secret is cleared and kept again with a button
  (`clearSecret`, `keepSecret`); `shownValue()` leaves hidden fields out.
- **The app's words**: every text the form draws or answers comes from a
  `FormWords`, English by default, which an app subclasses for its own
  language and its own titles, help, units and placeholders per field.
- **Field names**: a field is called by its schema's `title`, and without
  one by its property's name written for a person (`lend_seconds` as "Lend
  seconds"). A title is still the better thing to give.
- **The app's drawing**: `fieldBuilder` wraps or replaces any field's
  control, given a `FormFieldSlot` that reads and sets its value; `frame`
  draws every field's title, help, note and problem around a bare control,
  which still tells a screen reader all four (exclude your drawing of them
  from semantics), and `framed` says which fields it draws around.
  `unsetChoice` says which optional booleans offer on, off and not set in
  place of a switch. `choicesFor` answers choices for
  a slot, so they may depend on what the record holds. `entryBuilder`
  draws each entry of a list or map of groups from its members' controls
  and buttons, and the entry keeps its controls' state and focus as it
  moves; `newEntry` answers what an added entry begins with.
- **Arrows and OK alone**: a remote goes through the whole form.
  Suggestions show on OK, an arrow into a list or a map lands in a box or a
  row and not on a button that adds or removes, and Left leaves an empty
  box.
- **Deprecated**: a field the schema marks `deprecated` is shown only while
  it holds something, and says so after its title.
- **What an empty field is called**: `FieldText.unset`, from
  `FormWords.textOf`, names a field holding nothing wherever the form says
  so, its default's text included.
- **Held by a host**: `held` names paths whose values exist and may not be
  shown; each shows as set, is not checked, and can be replaced or cleared.
  `value(placeholder: ...)` writes the placeholder there for `unredact` to
  put back.
- **Parts**: `partFor` answers, for a field whose schema depends on another
  (a provider's settings, by the provider chosen), the part drawn there:
  ready with its schema, as the field's value or `beside` it, being asked
  for, or not to be had. What a field holds belongs to the part's `id`:
  choosing another provider shows its settings empty, or as left earlier,
  and nothing, a secret least of all, passes between them.

```dart
final model = FormModel(
  schema: {
    'type': 'object',
    'properties': {
      'name': {'type': 'string', 'title': 'Name'},
      'retries': {'type': 'integer', 'title': 'Retries', 'minimum': 0},
      'verbose': {'type': 'boolean', 'title': 'Verbose'},
    },
  },
  value: {'name': 'demo', 'retries': 3},
);
// In a build method, inside a scrollable:
IntakeFormView(model: model)
```

When saving, call `model.commitPendingEntries()` before `model.check()`
and `model.value()`. This takes text still in a list's add box or a map's
new-key box, even while the box has focus or after what it is in was
closed. If it returns any paths, hold the save. The refused entries stay
in their boxes with their messages. Call `model.discardPendingEntries()`
to clear the boxes on undo or reload.
`model.pendingEntries` names the boxes still holding text without adding
anything, to ask before the form is left.

`model.isChanged` says whether the value differs from what the model began
with, a change taken back being none. After a save call `model.settle()`,
which also makes a saved secret the one "keep" puts back:

```dart
if (model.isChanged) {
  await save(model.value());
  model.settle();
}
```

To open the form at a field, give the view `initialFocusPath`. To go to
one later, or to where a problem is shown, give it a
`FormFocusController`:

```dart
final focus = FormFocusController();

// In a build method, inside a scrollable:
IntakeFormView(
  model: model,
  problems: problems,
  initialFocusPath: 'name',
  focusController: focus,
);

// A save refused: with `problems` in the view, go to the first one.
await focus.focusProblem(problems.keys.first);
```

What is folded around the field opens, it is scrolled into view and takes
the focus. `focusField(path)` answers `false` for a path the form does not
draw, and changes nothing. `focusProblem(path)` goes wherever the problem is
said, which for a problem with no control of its own is a field above it or
the top of the form, and answers `false` where no problem is shown for the
path. An `entryBuilder` that folds entries opens the one whose `sought` is
`true`.

`model.value()` answers the value as plain Dart. Call `model.dispose()`
when done.

To speak Spanish, extend `FormWords`: besides the form's own texts it is
asked for every text of the schema and its form, and a method answering
`null` keeps theirs. Look words up by `fieldPath`, the field's path without
list positions and map keys (`agents[1].name` is `agents.name`), so that one
key serves a field however many entries there are; a choice is also looked
up by its value and a variant's arm by its name:

```dart
class Palabras extends FormWords {
  const Palabras();

  // The app's own words, by each field's path without list positions and
  // map keys.
  static const _fields = {'name': 'Nombre', 'agents.name': 'Nombre'};
  static const _choices = {'mode=fast': 'Rápido'};

  @override
  FieldText? textOf(String path, String fieldPath, FieldSchema field) {
    final title = _fields[fieldPath];
    return title == null ? null : FieldText(title: title);
  }

  @override
  SectionText? sectionOf(String path, String fieldPath, String id) =>
      id == 'net' ? const SectionText(title: 'Red') : null;

  @override
  ChoiceText? choiceOf(
    String path,
    String fieldPath,
    FieldSchema field,
    Object? value,
  ) {
    final label = _choices['$fieldPath=$value'];
    return label == null ? null : ChoiceText(label: label);
  }

  @override
  String? armOf(
    String path,
    String fieldPath,
    FieldSchema field,
    Object? name,
  ) => fieldPath == 'shape' && name == 'tcp' ? 'Por TCP' : null;

  @override
  String requiredTitle(String title) => '$title (obligatorio)';
  // ... every other text
}

final model = FormModel(schema: schema, words: const Palabras());
// The person picks another language while the form is open:
model.words = const FormWords();
```

Setting `words` draws the labels, refusals and hints anew; what is typed,
folded, focused and held stays. It tells the model's listeners, so it cannot
be set while building: where the words come from a build method (the app's
locale), give them to the view, `IntakeFormView(model: model, words: ...)`,
and they are drawn in that same frame.

Each agent of a list on one line, its members side by side and then its
buttons, and a new one named after its place:

```dart
IntakeFormView(
  model: model,
  entryBuilder: (context, entry, standard) => Row(
    children: [
      for (final member in entry.members.values) Expanded(child: member),
      ...entry.buttons,
    ],
  ),
  newEntry: (field) => {
    'name': 'agent ${field.model.lengthOf(field.path) + 1}',
  },
)
```

Key nothing the builder draws by the entry's path, which changes as the
entry moves; `entry.advanced` holds the members folded away, which this
example leaves out.

On the web, dart2js crashes (seen with Flutter 33d7f282aa: `'HPhi' is not a
subtype of type 'HLocalValue'`) where it inlines the constructor of a class
extending `FormModel` into a caller that hands it a conditional. Make the
model in a function of its own marked `@pragma('dart2js:never-inline')`.

A provider's configuration form comes from
`FormModel.forProvider(schema: ..., meta: ...)`.

A record naming a provider and holding its settings, whose schema the app
learns from a catalog of its own:

```dart
final model = FormModel(
  schema: {
    'type': 'object',
    'properties': {
      'provider': {'type': 'string', 'title': 'Provider'},
      'settings': {'type': 'object', 'title': 'Settings'},
    },
  },
  value: stored,
  partFor: (field) {
    if (field.path != 'settings') return null;
    final chosen = field.holder?.asMap()['provider']?.toDart();
    if (chosen is! String) return null;
    final schema = catalog[chosen];
    return schema == null
        ? FormPartPending(chosen)
        : FormPartReady(chosen, schema: schema);
  },
);
// Once the catalog knows more:
model.partsChanged();
```

## Native library

Like `guatiao_intake`, the package needs the guatiao library: an
application's build hook bundles it; for this package's own tests set
`GUATIAO_LIBRARY` to the library file `cargo build -p guatiao-intake`
builds. On the web nothing bundles it: `dart run guatiao_intake:web` builds
the module into the application's `web/` folder, to run before `flutter
build web`, and the page loads it with package:guatiao's `loadModule`.
