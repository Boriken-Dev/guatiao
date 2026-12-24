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

## Forms

`IntakeFormView` draws a form for a schema: a control for each field by
what the schema says it holds, the sections and visibility of the form it
is shown with, and the value being filled in kept as a guatiao value.

- **Controls by kind**: text, number, integer, boolean, enum, a union's
  arm, one-or-many `anyOf` unions drawn as a list control (an edited
  one-entry list becomes the value itself; an untouched held list stays as
  it is), lists and maps of values or of groups, nested groups.
- **Secrets**: a sensitive writable field is a password field with a reveal
  toggle for what is typed in it; a sensitive read-only one is masked, with
  a reveal toggle and a copy action; sensitive lists mask every held entry.
- **Bytes**: the app supplies `onPickBytes` and `onSaveBytes`; the view
  shows a length and the `contentMediaType`.
- **Unavailable**: `unavailable` and `unavailableChoices` grey out a field
  or a choice the person lacks, with the reason as helper text and tooltip;
  the value is kept.
- **Problems**: `problems` shows what is wrong with a field by its path,
  `notes` what the app says of it. `model.check()` answers whether the
  value may be saved: every shown field's problem by its path, hidden
  fields and those the app fills itself left out.
- **Secrets held**: a held secret is cleared and kept again with a button
  (`clearSecret`, `keepSecret`); `shownValue()` leaves hidden fields out.
- **The app's words**: every text the form draws or answers comes from a
  `FormWords`, English by default, which an app subclasses for its own
  language and its own titles, help, units and placeholders per field.
- **The app's drawing**: `fieldBuilder` wraps or replaces any field's
  control, given a `FormFieldSlot` that reads and sets its value; `frame`
  draws every field's title, help, note and problem around a bare control,
  which still tells a screen reader all four (exclude your drawing of them
  from semantics). `choicesFor` answers choices for
  a slot, so they may depend on what the record holds.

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

`model.value()` answers the value as plain Dart; call `model.dispose()`
when done. To speak Spanish:

```dart
class Palabras extends FormWords {
  const Palabras();
  @override
  String requiredTitle(String title) => '$title (obligatorio)';
  // ... every other text
}

final model = FormModel(schema: schema, words: const Palabras());
```

A provider's configuration form comes from
`FormModel.forProvider(schema: ..., meta: ...)`.

## Native library

Like `guatiao_intake`, the package needs the guatiao library: an
application's build hook bundles it; for this package's own tests set
`GUATIAO_LIBRARY` to a directory built with `cargo build -p guatiao-intake`.
