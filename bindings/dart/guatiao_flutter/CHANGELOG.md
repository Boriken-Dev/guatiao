# Changelog

All notable changes to this package will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Changed

- A list or an open map of variants is drawn as entries with fields, in place
  of value chips and JSON boxes: each entry holds the variant's choice and
  the chosen arm's fields, at paths such as `steps[0].command`, which
  `check()`, `fields()`, `placesTo`, problems, focus, `openValue()` and `at:`
  answer for. `entryBuilder`, `newEntry`, `onAdded` and `entryOf` serve them
  as they do entries of groups. A new entry is the entries' `default` or
  their only arm, else it holds no arm and one is needed.
- A `form:` given to a `FormModel`, or a part's `form`, is laid over the one
  the schema implies, hint by hint, so it keeps the `password` and file
  widgets without naming them, and the schema's sections unless it writes
  its own. `FormModel.forProvider` answers a provider's declared
  form the same way.
- `IntakeFormView(unsetChoice:)` is a function of the field's slot
  (`UnsetChoice`) in place of a `bool`, so one view holds switches and
  choices of three: `unsetChoice: true` becomes `(_) => true`, and `false` is
  left out.
- Radio buttons say the default in its own choice's row, "TCP (default)",
  which stands chosen while the field holds nothing and empties it when
  chosen. The row "Default: TCP" above the choices is drawn only for a default
  that is not one of them, for a secret, and where the app words the field's
  `unset`.

### Added

- `FormWords.defaultChoice(label)`, the words of the radio button that is a
  field's default. An app whose words replace every text overrides it too.
- `IntakeFormView(framed:)` says by the slot which fields `frame` draws
  around; the others are drawn as in a view with no `frame`.
- `IntakeFormView(onAdded:)` reports the new entry's path and a required
  `pressed` flag. The flag is true for explicit adds and false for text added
  when leaving an add box.
- `FormModel.placesTo(path)`: the groups, lists, maps and entries a path is in,
  each one a view draws with `at:`.
- `FormWords.entryOf(path, fieldPath, field)` names an entry of a list or a map:
  its title, its buttons and a problem in it.
- `FormModel.fieldPath(path)` and `FormModel.isClosed`.
- `FormModel.fields(words:)` can word its titles, help and issues for each call.
- `FormModel.addToList` answers the path of the entry it added, where it
  answered nothing; an override of it answers a `String` too.
- `IntakeFormView(words:)` says what that view draws and says in place of
  `FormModel.words`. Others given on a rebuild are drawn in that frame, open
  dialogs and menus included, over what is typed and focused, so changing
  language needs nothing set on the model while building. A refusal is said
  in the words of whoever reads it, so two views of one model may be in two
  languages. An open dialog's title and close button now follow a change of
  `model.words` too.
- `IntakeFormView(at: 'sources[3]')` draws what is under one path: a group's or
  an entry's members, a list or a map with its add box, or one field, over or
  beside a view of the whole record on the same model.
- `FormModel.problemsIn(path, problems)`: the app's problems not mended yet and
  the model's issues at or under a path. What is mended of a `problems` map is
  judged once for the model and the map, so every view given it agrees.
- `FormModel.fields()`: every field that shows now, at any depth, in the order
  a view draws them, each as a `FormFieldSlot`.
- `FormModel.openValue()`: the value without its secrets, only what is known
  to be open, in the shape `value()` gives.
- `FormModel.placeOf(path)` and `FormFieldSlot.place`: a name for where a
  field is that stays while entries before it come and go, the same for no two
  fields.
- `ownerPath(path)`, exported, and `FormFieldSlot.ownerPath`: the path of
  what holds a field.
- `FormFieldSlot.pathKind`: the kind of path the field's box offers to choose,
  or `null` for a field the form draws no path button for.
- `FormFocusController.focusProblem(path)` goes to where the problem of a path
  is shown: its control, the field above that says it, or the top of the form,
  with the message in view; to a list's or a map's add box where only its
  own refusal is shown.
- `FormModel.isChanged`, whether the value differs from what the model
  began with, and `FormModel.settle([path])`, which makes what is held now
  the beginning. No copy of a secret is kept for it.
- `FormModel.pendingEntries`: the paths of the add boxes holding text
  `commitPendingEntries()` would try to add, looked at and left as they are.
- `FormWords.entryProblem` and `namedProblem`, for a problem said on a field
  above the one it is about.
- A new password is typed twice: the widget `new_password`, which a form made
  from a schema gives a text with `format: "new-password"`. `check()` and
  `issues` name the field while the two differ (`FormWords.again`,
  `notRepeated`); the second typing is kept nowhere.
- A button that chooses a path in the box of a field drawn as `file`,
  `new_file` or `folder` (`format: "file-path"`, `"new-file-path"`,
  `"folder-path"`), where the app gives `IntakeFormView(onPickPath:)`.

### Fixed

- Where two arms of a variant declared one name in different ways, the field
  was read by the first arm whichever was chosen: a group of a later arm drew
  nothing, and a list, a map, a choice, a secret or a number took the other
  arm's rules. It is read by the chosen arm, at any depth.
- Choosing another arm kept whatever had the same name: a number stayed in a
  text field, a typed text that did not read stayed as a problem, and a secret
  of the old arm showed in a plain box. What the new arm declares otherwise
  keeps only what stands under it, and a secret never goes to a plain field.
- `FormModel.fieldNamedIn` answered `null` for a refusal naming a field inside
  an entry of a list or a map. It names the entry's field or the entry, at any
  depth; an index or a key that nothing holds names the list or the map.
- A box with suggestions and a number-or-word box show the field's placeholder
  while empty, as a text box does; they showed the default alone.
- Secret default hints use a fixed mask, and numeric text-box defaults use
  the spelling used for input.
- Closed dropdown empty entries use the theme's hint style. Switch and
  checkbox subtitles use the text-box helper size by default.
- Titled radio, slider, bytes, list and map controls mark values that still
  need input.
- An empty box with a default or a placeholder shows it without the focus,
  its label standing over it.
- A group typed into and emptied again stayed as `{}`, so `check()` asked for
  its required fields and `value()` held it. It goes, unless the beginning had
  it, `setValue` wrote it or it is an entry of a list or a map.
- A secret inside an entry drawn whole is not drawn: a chip of a list leaves the
  member out, a map's box says that a secret is held.
- A union of a number, a word and an object holding an object drew its fields,
  which `check()`, parts and `focusField` passed over. They are read now.
- A variant's field with a ready part drawn as its value was marked required
  by its declared schema, not the part's.
- `FormModel.settle(path)` of a field inside an entry the beginning did not
  have took the whole entry in: `isChanged` said no change, and a new entry
  could be lost without a question. It takes nothing now.
- `FormFocusController.focusField` into a dialog group, asked while an add box
  with text had the focus, answered `false` though it got there: the box
  adding as the dialog opened counted as typing.
- `FormModel.setValue` of a list kept the identities of the entries it
  replaced (`entryIds`, and with them their controls). The entries written
  are new ones.
- A field behind a local `$ref` was drawn as a box of JSON, and a secret
  there was shown as typed. It is the field its definition names.
- A problem given to `IntakeFormView` for a path with no control of its own
  was drawn nowhere, as was an issue of the model's there: an entry of a
  list of values, a key a map lacks, an entry past the end, a member of an
  arm not chosen, a hidden field, a path the schema does not know. It is
  said on the nearest field above that is drawn, after that field's own,
  naming what it is about (`FormWords.entryProblem`, `namedProblem`), else
  at the top of the form.
- A list's add box or a map's new-key box left for a dialog, or any other
  route opened over the form, added what was typed, or refused it. It now
  keeps the text. The form's own dialog groups and menus still add it, and a
  press elsewhere now adds it once let go, after what it pressed has run: an
  app saving calls `commitPendingEntries()`.
- A box cut its error at six lines, and a map's entry at one; every message
  is shown. A typed choice refused no longer hides the field's problem.
- `focusField` and `commitPendingEntries()` reach the fields of a map's
  entry that a host holds, which the form draws.
- `FormModel.clearSecret` of an entry of a list took the entry out, moving
  the next into its place, where `keepSecret` then wrote the old value over
  it (of an entry a host holds, `held: ['pins[0]']`, it threw). The entry
  keeps its place, holding `null`.
- In a web page with semantics on, pressing a button in or beside a focused
  secret's box (reveal, copy, clear, keep, add, a map entry's remove) took the
  browser's focus from it: what was typed next was lost, or the reveal threw
  "Null check operator used on a null value" from the web engine. A button
  that assistive technology focuses before clicking it, as Chrome does,
  still takes the focus: pressing the field again goes on typing.
- A variant whose schema gives no `type` threw `NotFound` once an arm with
  fields was chosen; its library now reads it as a variant.
- A name picked in a map with fixed names takes the focus to its entry, not
  only the last one; with others left it stayed on the choice.
- A form may leave the tree after its model was disposed: a list of choices,
  which draws no box, threw "the model is closed".
- A field without a `title` had no label at all. A member is called by its
  property's name, written for a person (`lend_seconds` as "Lend seconds");
  `FormWords.textOf` still comes first. A `title` is still the better thing
  to give.
- A required field whose schema takes `null` and gives no `default` is
  written as `null` by `value()` and `shownValue()` while it holds nothing,
  is not asked for by `check()`, and is drawn as one that may be left unset.
  A `null` in a field of a declared kind shows no text, and `holds` answers
  `false` for it.
- The suggestions under a box are listed by their labels (`x-enum-labels`,
  `FieldChoices.labels`) when none has a detail, as they are when one has;
  they showed the values themselves.
- A required field whose choices the app gives (`choicesFor`), or with
  `examples`, says that it is required, as every other text field does.
- List add boxes and map new-key boxes take their text on leaving the
  field. `FormModel.commitPendingEntries()` takes it on Save and names
  any entries still awaiting correction. The model keeps the text while
  the box is closed or not drawn, and an app losing the focus adds
  nothing.
- A switch drawn in a `frame` answers a press anywhere in its place, which is
  what a screen reader is told; only the drawn switch did.
- What is in a group marked secret (`x-sensitive` or `writeOnly` on an
  object, a list or a map) is a secret itself: a member with no mark of its
  own was drawn as an ordinary text box, with what it held.
- A text box shows what the app sets in answer to typing: a value a
  `FormModel` listener changed at once (trimmed, or taken apart) reached
  the model and never the box, which kept what was typed. A number half
  typed still stays as it is, and the caret keeps its place.

### Changed

- `FormModel` throws `ArgumentError` for a schema that as a whole is a map, a
  variant without `properties` or a list, which drew an empty page. Put it
  in a field of an object's `properties`.
- A problem given to `IntakeFormView(problems:)` is shown until what it is
  about changes, on its own control too: what stands at its path, or, for
  one said on a field above where nothing stands, in that field. Another
  map instance is a new judgement and shows all of it; the same instance
  brings nothing back. A secret written counts whatever its text.
- `FormWords.textOf` is given the field's path twice: as the field stands and
  without list positions and map keys. Write
  `textOf(String path, String fieldPath, FieldSchema field)`.
- `FormModel.words` is settable: the form is drawn anew in the words given,
  refusals included, keeping what is typed, folded, focused and held.

### Added

- `IntakeFormView(copySecret:)` (`CopySecret`) takes every copy and cut of a
  secret's box in place of the clipboard: the read-only secret's button, the
  keys, the menu, a screen reader's actions and, in a browser, the input
  element's own events. It answers whether the text was copied, and a cut
  takes the text out on `true` alone. A secret's menu then offers cut, copy,
  paste and select all alone. Depends on `cupertino_ui` and `web`.
- A secret's box with suggestions or choices, or one taking a number or a
  word, takes no suggestions from the keyboard, as the other secret boxes do.
- `FormWords.sectionOf`, `choiceOf` and `armOf` word a section's title and
  help, a choice's label and detail wherever it is shown, and a variant's or
  union's arm (`SectionText`, `ChoiceText`); `FieldText.mediaType` words a
  bytes field's media type.
- A map whose keys are a fixed set (`propertyNames` with an `enum`, a
  `const` or a `oneOf` of `const`s) is added to by choosing among the names
  not used yet, shown by their labels, in place of typing one.
  `FieldSchema.propertyNames`.
- A field the schema marks `deprecated` is shown only while it holds
  something (or is required), with "(deprecated)" after its title
  (`FormWords.deprecatedTitle`). One emptied in the form stays until the
  form is opened again. `FieldSchema.deprecated`.
- `IntakeFormView(initialFocusPath:)` opens a form at a field, and
  `FormFocusController.focusField(path)` goes to one later, as to the field
  an error names: the folds, entries and dialogs around it open, it is
  scrolled into view and focused. `FormEntrySlot.sought` tells an app's own
  entry drawing to open.
- The advanced part of a section stays open once the problem that opened it
  is mended.
- `FormFieldSlot.toggle` turns a yes-or-no field over, for the label a frame
  draws beside its switch; `null` for another field and while it may not change.
- Code between backticks in a help, a note or a reason is drawn as code, and
  told to a screen reader without them: `FormProse`, or the app's own with
  `IntakeFormView(prose:)`.
- `IntakeFormView(entryBuilder:)` draws each entry of a list or a map of
  groups from a `FormEntrySlot`: its shown members' controls by key (those
  folded behind "more settings" in `advanced`), its reason and lock, its
  move and remove callbacks and the form's own buttons. An entry keeps its
  controls' state and focus when it moves or one before it is removed,
  with a builder or without. Each entry's remove button has a key,
  `form-remove-<path>-<i>` or `form-remove-<path>-<key>`.
- `IntakeFormView(newEntry:)` answers the map an entry the person adds to
  a list or a map of groups begins with; an empty one without it.
- `FieldText.unset`: what a field holding nothing is called wherever the
  form says so, the hint naming its default included.

### Changed

- A dropdown's long label is shown whole, on as many lines as it takes, in
  the menu and in the closed box; it was cut with an ellipsis. The control
  is a dropdown however long its labels are, and one with short labels is
  as high as before.
- The advanced part of a section starts open when a field in it is set to
  something other than its default. It is decided once, as the form opens:
  nothing folds or unfolds while the person types.
- A form can be gone through with arrows and OK alone, as with a remote. A
  field with suggestions (`examples`, or open choices) shows them on OK, a
  tap, Tab or typing, no longer whenever it has the focus, so an arrow
  passes it by. An arrow into a list or a map lands in its box or its first
  row, never on the button that adds, moves or removes, unless that is all
  there is; those are reached from inside. Left leaves an empty text box.
- An add box keeps the focus after Enter or the keyboard's Done, for the
  next entry; Done still closes the on-screen keyboard, except in a browser.
- A typed number past its `minimum` or `maximum` is worded by
  `FormWords.invalid`, with the field and the limit, as every other refusal
  is. `FormWords.atLeast` and `atMost` are gone: word the keywords `minimum`
  and `maximum` there.
- `FormWords.invalid(field, refusal)` takes a `FormRefusal` in place of
  `expected` and `message`: the keyword that refused (`minLength`,
  `maximum`, `pattern`...) and its limit, copied from the schema, beside
  the library's `expected` and `message`, so another language can word
  each refusal by its keyword. The English words are unchanged.
- A widget key naming a path (`form-field-<path>` and the others) is still
  found by `find.byKey(Key(...))`, but is not a `ValueKey`: a `ValueKey`
  compared with it is not equal to it.

- Parts: `FormModel(partFor:)` asks the app, for each shown field, for the
  part drawn there when its schema depends on another field:
  `FormPartReady(id, schema:, form:, beside:, held:)`, drawn as the field's
  value or with its members beside it, `FormPartPending(id)` (no input;
  `check()` reports it) and `FormPartUnknown(id, why)` (no input; written
  back untouched). What a field holds belongs to its part's `id`, moved
  aside in the wiping allocator when another is chosen, and never passes
  to another. Parts per entry of lists and maps of groups, a part in a
  part (eight deep at most); `partsChanged()` asks again; each schema is
  compiled once per place and `id`. `FormWords.partPending`.
- `FormModel(held:)`: paths whose values a host keeps, shown as set, not
  checked, replaced or cleared with an undo; `value(placeholder:)` and
  `shownValue(placeholder:)` write the placeholder there, and throw a
  `StateError` naming the first such path without one.
- `FormModel.forProvider` takes `held` and `partFor`.

- `FormModel.check({placeholder, except})`: whether the value may be saved,
  every shown field's problem at the paths `issues` and `fieldNamedIn` use;
  `shownValue({issues})`, the value without hidden fields at any depth;
  `clearSecret`, `keepSecret` and `isSecretCleared`, with buttons on a held
  secret; `moveInList(path, from, to)`, with up and down buttons on a list
  of groups.
- A plain text or number field is checked against its own schema as it is
  typed (`exclusiveMinimum`, `exclusiveMaximum`, `multipleOf`, lengths).
- `FormWords` and `FieldText`: every text a form draws or answers, English
  by default, given to `FormModel(words:)`; `textOf` answers a field's
  title, help, unit and placeholder.
- `IntakeFormView`'s `fieldBuilder` and `frame` over a `FormFieldSlot`,
  `notes`, `unsetChoice` and `onSubmitted`; `FieldChoices.details`. A held
  choice no longer offered is shown marked, and kept. A number-or-word field
  holding `null` shows the word only where the schema's default is the
  word.
- `FieldSchema.oneOrManyArm`: recognizes an `anyOf` of one single-value arm
  and one `array` arm (null aside, in either order, with `minItems` at most
  1) whose `items` accept that kind.
- `IntakeFormView` and `FormModel` draw one-or-many `anyOf` fields (text,
  numbers, `enum`, `format`, `pattern`, and widget hints) as the list control
  over the array arm's `items`, checking individual entries against `items`
  and whole values against the `anyOf` when the arms differ: an untouched
  held one-entry list stays a list until edited, an edited one-entry list
  becomes the value itself, two or more become a list, and an emptied list
  writes `[]`.
- Sensitive lists and one-or-many fields mask every held entry and obscure
  the entry box with a reveal toggle for newly typed input.
- Any other `anyOf` with an array arm that no editable control fits keeps a
  held list read-only instead of drawing a text field that writes text over
  it.
- The package: Flutter widgets for guatiao values, its first content a form
  renderer, `IntakeFormView` over a `FormModel` holding a guatiao value.

### Changed

- `choicesFor` takes a `FormFieldSlot` in place of a `format`, and is asked
  for every field, again whenever the record changes.
- The widgets draw with `package:material_ui` in place of
  `package:flutter/material.dart`: an app gives them that package's `Theme`
  and `Material`. Flutter 3.47 (Dart 3.13) or later.

### Fixed

- What a host holds (`held`) is seen to be set in every kind of field. A
  boolean, a choice, a list, a map, a group and a union looked empty; an
  entry of a map or a list, and a group with nothing else in it, were not
  drawn and `check()` asked for them.
- A held entry in the middle of a list keeps its place: the entries after it
  moved up, and `value(placeholder:)` wrote over one of them.
- A held secret is seen to be held before its box is touched: the label
  stands over the box and `FormWords.secretHeld` in it, which a screen
  reader hears too. It looked empty until it was focused.
- `FormFieldSlot.holder` is the record for a member of the record, not
  `null`.
- A part beside its field is drawn inside an entry of a map of groups too,
  whatever its key.
- A held path naming a map's entry as a member (`env.KEY` for `env[KEY]`) is
  held where the form draws it, not shown as empty.
