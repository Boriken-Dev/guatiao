# guatiao_flutter — API header

Flutter widgets for guatiao values: https://github.com/Boriken-Dev/guatiao/
Self-contained — this file ships with the package, so it names no repo path.
Depends on Flutter's SDK (3.47 or later), `package:material_ui`, whose
widgets it draws with (an app on `package:flutter/material.dart` has another
`Theme`: give the view one of material_ui's, and its `Material`), package:guatiao
and package:guatiao_intake at the same version; needs their native library
(see package:guatiao_intake's header) or, on the web, the module the page
loaded with `loadModule`.

Import `package:guatiao_flutter/guatiao_flutter.dart`.

## Forms

### `IntakeFormView`

`IntakeFormView({required model, words, at = '', choicesFor, problems = {}, notes = {},
prose, enabled = true, unavailable = {}, unavailableChoices = {}, onPickBytes,
onPickPath, onSaveBytes, fieldBuilder, entryBuilder, newEntry, frame, framed,
unsetChoice, onSubmitted, onAdded, initialFocusPath, onInitialFocusResult,
focusController, copySecret})` draws a `FormModel`; put it in a scrollable.

- `words` (`FormWords?`) is what this view draws and says, what a screen
  reader hears, its dialogs and its menus included; `null`, the default, is
  `model.words`. Others given on a later build are drawn in that same frame,
  open dialogs, menus and suggestions too, with nothing told by the model:
  what is typed, folded, focused and held stays. So a change of language is
  a rebuild with other words.
  - A refusal the model keeps (`issues`, an add box's) is said in the words
    of whoever reads it: two views of one model may be in two languages at
    once.
  - A `FormFieldSlot` or `FormEntrySlot` given to a builder (`fieldBuilder`,
    `entryBuilder`, `frame`, `framed`, `choicesFor`, `unsetChoice`,
    `newEntry`) has its texts in the
    view's words; one the model makes (`fields()` by default, `partFor`) and whatever
    the model answers itself (`issues`, `check`, `problemsIn`,
    `commitPendingEntries`, `addTextToList`, `addToMap`, `layout`) are in
    `model.words`.
  - `problems`, `notes`, `unavailable`, `unavailableChoices`, a `refuse`
    reason and `FieldChoices` labels are the app's text, shown as given.
- `at` is the one path the view draws, `''` the whole record; every path it
  takes and answers stays the record's. It draws there:
  - the members of a group, or of an entry of a list or a map of groups, with
    their sections, parts and `$ref`s, and no title, note or entry buttons
    (`entryBuilder` is not asked for that entry);
  - an entry of a list or a map of variants, its choice and the chosen arm's
    fields, with no entry buttons;
  - a list or a map with its entries and add box, or a field with a part, with
    its help and problem and no title or `frame` around it;
  - one plain field, and the value box of a map's entry (`env[PATH]`), as the
    full view draws it;
  - nothing while nothing stands there (an entry not there yet, a hidden
    field, an entry of a list of values, what a host holds whole above it),
    and it is drawn when it comes.
  It does not follow an entry: once another stands at the path, it draws that
  one, with new controls. A changed `at` is another place, and what was typed
  and not taken in the old one is held by the model as when a view goes. A
  path off the grammar throws `FormatException`. The page's title and any way
  to take the entry out are the app's.
- Two views of one model may be up at once, on two routes or side by side:
  what one changes the other draws, text typed and not taken included;
  folding and focus are each view's own.

- `copySecret(context, text)` (`typedef CopySecret = Future<bool>
  Function(BuildContext context, String text)`; `null`, the default, copies
  a secret as any text is) takes every copy and cut of a secret's box in
  place of the clipboard:
  - by the copy button of a read-only secret, shown or hidden (`text` is the
    whole secret), and, of what is selected while the box shows it, by the
    copy and cut keys, the menu, a screen reader's copy and cut, and in a
    browser the input element's `copy` and `cut` events;
  - in every box holding a secret: a field, shown or read-only, a list's add
    box, a map's entry, a union's text arm, one with choices or suggestions
    (never hidden). A hidden box gives nothing to copy; a field that is no
    secret is untouched.
  - `context` is the field's. Write the clipboard before awaiting anything: a
    browser allows it only while it handles the person's action.
  - It answers whether the text was copied. On `true` a cut takes out what was
    selected when it began, and nothing where the text up to its end has
    changed since. On `false` the text stays, and nothing else happens: the
    app tells the person. A clipboard that reports a refusal as a value has it
    turned into `false` here, or a cut loses the secret.
  - A future that fails leaves the text, writes nothing to the clipboard and
    goes to `FlutterError.onError` (library `guatiao_flutter`) with the error
    as thrown: keep the secret out of it.
  - A secret's menu then has cut, copy, paste and select all and nothing else
    the system offers (share, search, look up, another app's actions).
  - In a browser the right-click menu is the browser's own, listing what the
    browser lists (a search among them), unless the app calls
    `BrowserContextMenu.disableContextMenu()`; its copy and cut reach the
    callback either way. A box focused while it is revealed stays a password
    input there, which raises no event: the keys (Ctrl, or ⌘ on Apple, with
    C or X) are heard, and the browser's menu offers no copy.
  - Not reached: what Flutter's engine writes to the clipboard itself, for a
    soft keyboard's Copy or Cut key on Android and iOS, and for iOS's
    three-finger gestures.
- Every box holding a secret has `enableSuggestions: false` and
  `autocorrect: false`, with or without `copySecret`.
- `initialFocusPath`: goes to that field or entry, as `focusField` does,
  once, when the view opens on its model; a later value of it moves nothing.
  It takes the focus from no text box. `onInitialFocusResult(bool)` hears
  whether it arrived.
- `focusController`: a `FormFocusController`, whose `focusField(path)`
  answers `Future<bool>`. It opens the folded sections, list and map
  entries and dialog groups around `path`, scrolls it into view and focuses
  it, to go to the field an error names. `path` is spelled as `check()` and
  `issues` spell it (`agents[0].name`, `env[PATH]`, `tls.ca`). A field is
  focused at its control (a list at its add box), an entry at its first
  member, else at itself, never at a button that moves or removes it.
  `false`, with nothing changed, for a path the form does not draw (hidden,
  unknown, malformed); also `false` where a later request, typing or a move
  of the focus came first, or an open dialog or the app's own drawing keeps
  it from being shown. A dialog opened on the way takes the text of the add
  box left, as any does: that is no typing. A controller moves the last view
  given it, so give each view its own. A view with `at` reaches what it draws
  and answers `false` for the rest.

  `focusProblem(path)` (`Future<bool>`) goes to where the problem of `path`
  is shown, one given in `problems` or the model's issue: its own control,
  else the nearest field above that says it, as `focusField` goes to a field;
  else the top of the form, where the message is scrolled into view and the
  focus goes to the first thing that takes it without scrolling the message
  away (nothing, where nothing does). In a field taller than the screen the
  message's end of it is shown and focused. A `path` given in `problems` is
  found after its entry has moved. Where nothing is shown for a list or a
  map at `path` but its add box refused what was typed there (Enter or its
  button), it goes to that box. `false`, with nothing changed, for a path
  with no problem shown (none, or gone since what it was about changed), and
  where `focusField` would answer `false`.
- The advanced part of a section starts open when a field in it holds
  something other than its default (a held secret counts, an empty group or
  list does not), decided once as it is first drawn or the view is given
  another model: typing neither folds nor unfolds it. It opens when a
  problem in it appears and stays open once it is mended.
- `onPickPath(path, field, kind)` (`typedef PickPath = Future<String?>
  Function(String path, FieldSchema field, PathKind kind)`; `PathKind.{file,
  newFile, folder}`) fills a one-line text field whose widget is `file`,
  `new_file` or `folder` from a button in its box; the box stays one to type
  in, and `null` changes nothing. Without the callback, and on a secret, a
  field that may not be changed or a list's elements, there is no button. The
  path is one of the computer the program with these settings runs on, which
  only the app knows.
- `choicesFor(slot)` answers `FieldChoices?` for the field a `FormFieldSlot`
  describes (its `format`, `widget`, `holder`, `root`), asked for every
  field and again whenever anything in the record changes. A held value
  no longer offered (by the app or the schema's `enum`) stays, shown with
  `FormWords.notOffered`, and `value()` keeps it.
- `problems`: path to message, shown before the model's own `issues`. Each
  is said once: on the control of its path, else (an entry of a list of
  values, a list's entry of groups itself, a key a map lacks, an entry past
  the end, a member of an arm not chosen, a hidden field, a path the schema
  does not know or off the grammar) on the nearest field above it that is
  drawn, after that field's own, a line each naming what it is about
  (`FormWords.entryProblem`, `namedProblem`; a map's entry by its key's
  label), else at the top of the form, before the first field, announced
  (`form-problems`). The model's `issues` move the same way; a problem given
  for a path stands for its issue. `slot.problem` is every line of a field,
  joined by `\n`. Nothing a field holds is read to name it. A member of a
  group drawn as a dialog is said in the dialog. `focusField` answers `false`
  for a path with no control of its own; `focusProblem` goes to where its
  problem is said.

  A view with `at` shows the problems of that path alone: one no control there
  says is at the top of that view, its steps named from `at`; one outside it
  is not shown.

  The judgement is one for a model and a map: every view given the map and
  `problemsIn` share it, so what is mended in one is mended in all.

  A problem goes once what it is about changes after the map was given: what
  stands at its path, or, for one said on a field above where nothing stands
  at the path, what stands in that field. A value, typed text that did not
  read and a held secret's state count; a change taken back does not bring
  it back; a change elsewhere hides nothing. A secret written counts whatever
  its text. A map given again as the same instance keeps what was hidden;
  another instance is a new judgement and shows all of it. An entry's problem
  follows the entry as it moves, and goes with it; one said on a list or a
  map (nothing standing at its path) goes when that changes in any way. A
  path off the grammar names nothing and stays. A part that comes to be read
  is no change. So mutate nothing: give a new map to judge again.
- `notes`: path to text shown with the field (`form-note-<path>`); it
  refuses nothing.
- `fieldBuilder(context, slot, standard)` draws each field: answer
  `standard` (the form's own control, which changes nothing), wrap it, or
  draw another.
- `entryBuilder(context, entry, standard)` draws each entry of a list or a
  map of groups or of variants: answer `standard` (the form's own entry, which changes
  nothing), wrap it, or draw another from the `FormEntrySlot`. An entry
  keeps its controls' state and focus when it moves or one before it is
  taken out, drawn either way; a builder that keys what it draws by the
  entry's path loses that.
- `FormEntrySlot`: `model`, `path` (the entry's), `ownerPath`, `schema`
  (each entry's), `position` (a list's) or `entryKey` (a map's), `title`,
  `enabled`, `reason` (why it may not be changed) and `lock` (why it may
  not be taken out); `members`, the shown members' controls by key in the
  order the form lays them out (a part's members beside its field among
  them, the field itself left out), each drawn as anywhere else
  (`fieldBuilder` and `frame` apply), and `advanced`, those folded behind
  "more settings", which `members` leaves out (of an entry of variants,
  `members` is its choice under the tag, whose slot has the entry's path,
  then the chosen arm's fields, and `advanced` is empty); `moveUp`, `moveDown`,
  `remove`, `null` where the form's own button is disabled or absent;
  `sought`, `true` while the form is going to this entry or something in it
  (a drawing that folds entries opens it then, and leaves it open); and
  `buttons`, those buttons as the form draws them, keys and tooltips
  included. It holds no value: a secret is read only through its member's
  control.
- `newEntry(field)` answers the map an entry the person adds to a list or a
  map of groups begins with, given the list's or map's `FormFieldSlot`, or
  `null` for an empty one (the default without it). A key not given takes
  its default, as in an empty entry; a key given is written, and stays
  even when it is the default. Of variants, without an answer the entry is
  the entries' `default`, else the tag of their only arm, else empty, with
  no arm. An answer that is not a map with text keys
  is an `ArgumentError` naming no value. What it answers is not a change by
  the person: a secret in it is held, drawn as set and never shown.
- `frame(context, slot, control)`: when given, each control is drawn bare
  (no title, help, note or problem text of its own; a problem still marks
  its border) and the frame draws them from the slot. A screen reader hears
  the title, help, problem and note from the control: put what the frame
  draws of them in an `ExcludeSemantics`, or they are heard twice.
- `framed(field)` (`bool`) says which fields the `frame` draws around,
  given each field's `FormFieldSlot` before its control is drawn: a field it
  answers `false` for is drawn, and heard, as in a view with no `frame`.
  `null`, the default, frames all; without a `frame` it is not asked. It is
  called while drawing, so it changes nothing, and a field whose answer
  changes draws its control anew: answer by what stays, as its path or
  schema.
- The box of a text or a number shows what stands for it while it is empty
  (`Default: 5`, a placeholder, a held secret) without the focus: its label
  stands over it. A box with nothing to show has its label inside. A numeric
  default in a box uses its spelling for input. A secret's default is
  displayed and announced with a fixed mask. Custom unset text is used as given.
  A placeholder (`FieldText`'s, else the form's) stands in place of the
  default, in a box with suggestions and a number-or-word box too; the latter
  shows neither while its word is chosen.
- Radio buttons (`widget: radio`) say a default that is one of the choices in
  that choice's row (`FormWords.defaultChoice`), with no row for nothing: it is
  chosen while the field holds nothing, as while it holds that value, and
  choosing it removes the value, for a required field too. An unavailable
  default is shown chosen the same way and cannot be chosen. A default that is
  no choice, or none, has the row for nothing (no required field has one). So
  has a field the app gives an `unset` word, and a secret: their default's row
  is an ordinary choice and says nothing of being the default.
- A titled radio group, slider or bytes field marks a missing required value.
  A list or map title is marked when more entries are needed to meet its
  `minItems` or `minProperties`; one that may be empty is not marked.
- Switch and checkbox messages have the size of the helper and error text
  under a box, unless `ListTileTheme` supplies a subtitle style.
- `prose(context, text, style)` draws the helps (a section's too), notes and
  reasons, dialogs included, in place of `FormProse`, which draws the code
  between backticks as code (`` The `bw` program ``) and tells a screen
  reader the text without them. The code has the font around it on a tint: a page
  has no other font than the app brings, and an app that brings one draws
  `FormProse(text, style: style, codeStyle: ...)`. `FormProse(text, {style,
  codeStyle, maxLines, overflow})` is also there for an app's own `frame`, whose `slot.help` and
  `slot.note` keep the backticks; `FormProse.plain(text)` leaves them out,
  `FormProse.partsOf(text)` splits. Only code spans are read, no other
  mark-up. A problem is drawn as it is written, since a backtick may be part
  of what it names, and so are titles.
- `unsetChoice(field)` (`bool`) draws the optional booleans it answers
  `true` for as a choice of not set, on and off (`FormWords.notSet`,
  `trueChoice`, `falseChoice`), for when a value not given means something
  of its own; the others, and all with `null`, the default, are switches.
  It is asked for an optional boolean only, given its `FormFieldSlot`, and
  called while drawing, so it changes nothing:
  `unsetChoice: (field) => !field.schema.hasDefault`.
- `onSubmitted(path)` hears Enter in a one-line field (text, number,
  number-or-word, a map entry's value, an open choice); a text area takes
  Enter as a new line. A box adding a list value or a map key takes the
  entry on Enter, Add or leaving the box for another part of the app (not
  when the whole app loses the focus). Left for a dialog or any other route
  opened over the form, in its navigator or one around it, it adds and
  refuses nothing and keeps its text; the form's own dialog groups and menus
  are no such route. A press elsewhere is judged once it is let go, after
  what it pressed has run and a frame has passed (a dialog opened later than
  that finds the text added). Call `model.commitPendingEntries()` when
  saving: the box still has focus, or has not added yet, as Save runs.
- A dropdown shows a long label (and a choice's detail and reason) whole, on
  as many lines as it takes, open and closed. Its closed empty entry
  uses the theme's hint style. Which control a field gets
  never depends on how long its labels are: ask for radio buttons with
  `widget: radio`.
- `onAdded(path, {required bool pressed})` hears the path of each entry added
  in the view. `pressed` is true for Add, Enter, an offered chip or a picked
  map key, and false for text added on leaving an add box. It runs after the
  model holds the entry and has told its listeners, outside build.
  Not called for a refused add, for `commitPendingEntries` or for anything
  else the app adds through the model. The first entry of a one-or-many field
  is the value itself, so its path is the field's.
- `unavailable`: path to reason. The field is disabled and greyed with its
  reason, its value kept. Everything under it is disabled too, and an entry
  of a list or map can be named (`tags[1]`, `env[PATH]`). A container whose
  entry, or something in it, is unavailable cannot take that entry out, and
  an arm of a union or variant cannot be switched while a field under it is
  unavailable (the switch would drop it).
- `unavailableChoices`: path, then choice, to reason. An unavailable choice
  is listed greyed with its reason and is never newly chosen, typed in
  included; a field holding one is locked, and keeps it.
- `onPickBytes(path, field)` answers `Uint8List?`; `onSaveBytes(path, bytes,
  field)`. Without them a bytes field cannot be filled or saved. A sensitive
  bytes field shows `Set`, never a length.
- `FieldChoices(values, {open = false, labels = {}, details = {}})`: what a
  field that names something may hold; `open` takes a typed value too;
  `details` a second line under a value's label (a chip's tooltip in a
  list).
- `FormFieldSlot`: `model`, `path`, `place` (`placeOf` it), `ownerPath` (what
  holds it, `''` for a member of the record), `schema`, `hints`, `required`,
  `enabled`, `title` and `help` (`FormWords.textOf`, else the schema's, and
  for a title the schema does not give, the member's name),
  `problem`, `note`, `sensitive`; `format` (its entries' for a list),
  `widget`, `pathKind` (`PathKind?`: the kind of path the box of widget
  `file`, `new_file` or `folder` offers to choose, with or without
  `onPickPath`; `null` for any other widget, for a secret, a `readOnly`
  field and any field drawn as other than a one-line text box, such as a
  list, a field with choices or suggestions, or one with a part. Choices an
  app gives (`choicesFor`) are the view's: the model does not know them, so
  such a field says its kind and draws no button), `isHeld`, `value` and
  `text` (`null` when `sensitive`: a secret, or a field with one in it, says
  only that something is held), `setValue`,
  `setText`, `remove`, `toggle` (`void Function()?`: turns a yes-or-no field
  over, for a frame's label; `null` otherwise); `holder` (the object or list the field is in) and
  `root` (the record), read-only views of the value as it stands now, its
  secrets included, not copies. A field held by a host (`held`) is
  `sensitive`, its `isHeld` true.
- A list or an open map of variants (`items` or `additionalProperties` with
  `x-variant-tag`) is drawn as one of groups is, each entry holding the
  variant's choice (titled by the tag unless the schema or `textOf` titles
  it) and the chosen arm's fields, at paths of their own
  (`steps[0].command`), lists and maps inside an arm at any depth. A new
  entry with no arm is an empty map, its choice open and unmarked, and
  `check()` says one is needed. `chooseVariant(path, schema, null)` leaves
  the entry in place, as `null` where it may be that (such an entry need
  hold no arm), else as an empty map. An entry that is no map, or whose tag
  no arm has, is kept as it is, its choice unmarked. A form names no field
  of such an entry, so there it gives no hint and no `visibleWhen`.
- A list of groups or of variants with two entries or more has up and down
  buttons on each
  (`form-up-<path>-<i>`, `form-down-<path>-<i>`, `model.moveInList`),
  disabled while either entry holds something unavailable; every entry of a
  list or map of groups or of variants has a remove button (`form-remove-<path>-<i>`,
  `form-remove-<path>-<key>`).
- Arrows and OK alone (a remote), where the app makes an arrow move the
  focus: a field with suggestions shows them on OK (`select`,
  `gameButtonA`), a tap, Tab or typing, not when an arrow or the app brings
  the focus. While they show, up and down go through them, OK takes the
  highlighted one, up from the first and Escape close them; the OK that
  opens them is left to the app too, which may begin typing. An arrow from
  outside a list, a map or an entry never lands on its buttons that add,
  move or remove, unless nothing else there takes the focus; from inside,
  and with Tab, they are reached as any other. An arrow up or down from the
  button in a row of a map or in an add box leaves from that row's box. Left
  in an empty text box
  asks for `DirectionalFocusIntent(left)` from the form's place, on every
  platform. A box adding an entry keeps the focus after Enter or Done, which closes
  the on-screen keyboard except in a browser.
- A number-or-word field holding `null` shows the word chosen where the
  schema's `default` is that word, and otherwise an empty box with the
  default; nothing is written until it is touched.
- Typedefs `FormProseBuilder`, `ChoicesFor`, `CopySecret`, `EntryAdded`,
  `EntryBuilder`, `FieldBuilder`, `FieldFrame`, `FieldFramed`, `FieldSubmitted`,
  `NewEntry`, `PickBytes`, `SaveBytes`, `UnsetChoice`.

### `FormWords`

Every text the package draws or answers: titles' marks, defaults, buttons,
tooltips, semantics labels, dialog buttons, the texts of `issues` and
`check()`, and the schema's and the form's own texts. English by default; an
app subclasses it and gives it to `IntakeFormView(words:)`, or to
`FormModel(words:)` for the views given none and for what the model answers.
Setting `model.words` on an open form draws every text anew in such a view,
refusals included (`issues`, the add boxes'), and keeps what is typed,
folded, focused and held; a reason the app gave (`refuse`, `unavailable`,
`unavailableChoices`) stays as it gave it, and `partFor` is asked again.

A method taking a path gets two, both in guatiao_intake's grammar: `path`
as the field stands (`agents[1].name`, `env[PATH]`) and `fieldPath`, the
same without list positions and map keys (`agents.name`, `env`), one for
every entry, so an app keys its words by it. A member whose name is not
bare stays in it, written as the path writes it (`[a.b]`). A method
answering `null` keeps the schema's and the form's words.

- `textOf(path, fieldPath, field)` answers a `FieldText({title, help, unit,
  placeholder, unset, mediaType})` in place of the schema's and the form's;
  it is the one place a field's words are given. `mediaType` is what a bytes
  field's `contentMediaType` is called. `unset` is what the field
  is called wherever the form says it holds nothing: a choice's and a
  picker's empty entry (`notSet`, `none`, or `defaultIs` with a default),
  an optional boolean drawn as a choice, a union's arm or a variant not
  chosen (`byDefault`, `notSet`), an empty list or one-or-many field, empty
  bytes (`empty`), a read-only secret holding nothing, and the hint of an
  empty box with a default, in place of the default's text (`Default: 5`).
  `null` keeps the form's words.
- `sectionOf(path, fieldPath, id)` answers a `SectionText({title, help})`
  for the section `id` (`''` for the default one) of what is at `path`
  (`''` for the record, a group's or an entry's path); `layout` answers these
  words too.
- `choiceOf(path, fieldPath, field, value)` answers a `ChoiceText({label,
  detail})` for a choice: an `enum`'s or a union's word, a suggestion
  (`examples`), a name of a map with `propertyNames` (`field` the map's), an
  entry of a list (`field` the list's), a default, a held value no longer
  offered. `detail` is a second line under the label where the value is
  offered (a dropdown's entry, a radio button, a suggestion), a chip's or a
  map key's tooltip. Choices an app gives (`choicesFor`) are its own words
  (`FieldChoices.labels`, `details`) and are not asked for.
- `entryOf(path, fieldPath, field)` answers what an entry of a list or a map
  is called, `path` the entry's (`sources[1]`, `env[PATH]`) and `field` its
  schema (the list's `items`, the map's values); `null` keeps `entry`'s
  `Sources 2`, or the map's key. It is the entry's title (`FormEntrySlot.title`
  too), what its Remove, Move up and Move down buttons name, and what a problem
  in it is named by where the list or above says it. A list of plain values
  still shows each value in its chip, and an answer names it in the chip's
  delete button and in such a problem. Asked as it is drawn, so a name made
  from what is typed follows it; what is secret is the app's to leave out.
- `armOf(path, fieldPath, field, name)` answers what a variant's arm is
  called, `name` being what its tag holds, or a union's arm of fields of its
  own, `name` being `null` (without an answer, its `title`, else `custom`).
- `invalid(field, refusal)` words what is refused, by the library or by the
  form's own check of a typed number against `minimum` and `maximum`, given the
  field's schema and a `FormRefusal({keyword, limit, expected,
  message})`: the JSON Schema keyword that refused as the schema spells it
  and its limit copied from the schema (the missing member's name for
  `required`, the arms' names for `x-variant-tag`, `null` for a keyword
  whose limit is a subschema; both `null` where no keyword refused), what
  the field expects when the refusal is of the field itself (`null` for an
  entry or a member in it), and the library's English sentence, which
  never quotes the value. English answers `Expects <expected>.`, else the
  sentence. `needed(field)` words a required field with no value.
- The rest: `requiredTitle`, `deprecatedTitle`, `defaultIs`, `switchedOn`, `switchedOff`,
  `number`, `several`, `notSet`, `trueChoice`, `falseChoice`,
  `notOffered`, `defaultChoice`, `none`, `byDefault`, `custom`, `moreSettings`,
  `secretHeld`, `reveal`, `conceal`, `copy`, `clearSecret`, `keepSecret`,
  `empty`, `held`, `bytes`, `choose`, `save`, `clear`, `edit`, `view`,
  `close`, `entry`, `addTo`, `add`, `remove`, `removeEntry`, `moveUp`,
  `moveDown`, `newKey`, `valueOf`, `notBoolean`, `notWhole`, `notNumber`,
  `notBase64`, `keyTaken`, `entryRefused`, `partPending`.
- `entryProblem(position, message)` (`position` from 1; `3: <message>`) and
  `namedProblem(name, message)` (`<name>: <message>`) word a problem said
  on a field above the one it is about, or at the top; several wrap, the
  outermost first (`2: N: taken`).

### `FormModel` (a `ChangeNotifier`)

`FormModel({required schema, form, value, words = const FormWords(), held
= [], partFor})`: `schema` and `form` plain maps;
`form` lies over guatiao_intake's `forSchema` (that alone when `null`).
`value` is a map or a `Ref`, copied. A schema with an `x-sensitive` or `writeOnly` field, a
`held` path or a `partFor` keeps the whole value in the wiping allocator.
Throws `StateError` when the form does not fit the schema,
`ArgumentError` when the value is not a map, or when `schema` as a whole is
a map (`type: object` with `additionalProperties` and no `properties`), a
variant without `properties` or a list: a form draws the fields of a record,
so put such a thing in a field (`properties`). `FormatException` for a held
path off the path grammar. A held path may name a map's entry either way
(`env.KEY`, `env[KEY]`); every other path given to the model or the view is
matched as the form spells it, `env[KEY]` for a map's entry and `tls.ca` for
a member. `partFor` is under "Parts" below.
`FormModel.forProvider({required schema, meta, value, words, held,
partFor})` takes the form `providerForm` answers for a provider's
configuration.

- dart2js crashes (Flutter 33d7f282aa, `'HPhi' is not a subtype of type
  'HLocalValue'`) where a conditional reaches the constructor of a class
  extending `FormModel`: put `@pragma('dart2js:never-inline')` on the function
  that makes it.
- Held: `held` names paths whose values exist (a host keeps them) and may
  not be shown. Each is drawn as a held secret (`FormWords.secretHeld`),
  `holds(path)` is true and `read(path)` absent; it is not checked, takes a
  new value, and is cleared with `clearSecret` and put back with
  `keepSecret` (the buttons a held secret has; emptying its box puts it
  back too). What `value` holds at a held path is taken out. Any kind of
  field may be held: a text, number or bytes box says so itself; a boolean,
  a choice, a list, a map, a group or a union held whole shows
  `FormWords.held` (`form-held-<path>`) in place of its control, with
  `form-clear-<path>`, and once cleared its control with `form-keep-<path>`.
  What a held path lies in exists too: the group, the list and its entries
  are made where `value` has none, so they are drawn and pass `check()`.
  `mapKeys` names a map's held entries first, and `addToMap` refuses their
  keys as taken; a held entry of a list keeps its place, masked.
  `value(placeholder:)` and `shownValue(placeholder:)` write the placeholder
  at every held path left untouched, hidden or not, which `unredact` puts
  back where the schema marks it secret; with no placeholder each throws a
  `StateError` naming the first such path (never a value), since leaving it
  out would remove it. Held paths move and go with list entries. An app
  that names none sees no change.

- `words`: the `FormWords` of what the model answers, and of a view given
  none; settable (see "`FormWords`").
- `fieldPath(path)` is what `FormWords` gets as the `fieldPath` of `path`
  (`agents[1].env[PATH]` as `agents.env`); `isClosed` says whether `close` was
  called.
- `placesTo(path)` answers the groups, lists, maps and entries `path` is in,
  outermost first, `path` itself last when it is one of them, as
  `List<({String path, bool isEntry})>`: each is a path `IntakeFormView(at:)`
  draws, spelled as the form spells it, and `isEntry` says it is an entry of a
  list or a map. A variant, a union and a field with a part count as what holds
  others; an entry of a list of plain values is not drawn alone, so it is not
  listed. Where nothing stands on the way (an entry not there, a hidden field,
  what a host holds whole) it ends with what does. A path off the grammar
  throws `FormatException`. An app opens one page after the other from it to
  show a refusal at `path`.
- Properties: `schema` (`FieldSchema`), `tree` (the `guatiao.Value` being
  filled in; change it through the model), `form` (plain Dart), `issues`
  (path to text that did not read as its kind or that its schema
  refuses).
- Checking: `check({placeholder, except = {}})` answers path to problem
  for every shown field, at the paths `issues`, `problems` and
  `fieldNamedIn` use: a draft that did not read, a required field with no
  value and no default whose schema does not take `null`, and the field's own
  schema through `guatiao.validate`. Hidden fields are not checked (a hidden group's
  members neither), nor those in `except` (fields the app fills itself),
  nor keys the form does not draw; a secret holding `placeholder` is held,
  not checked, nor is an entry of a list or map of secrets holding it (what
  is typed beside it is). An entry of variants is checked at its own path (a
  map without the tag needs an arm; one that is no map, or names no arm, is
  refused whole) and its arm's fields at theirs. A `pattern` is checked only by a library built with core's
  `regex` feature; elsewhere it is carried and not checked.
- Reading: `value({issues, placeholder})` the whole value as plain Dart (a
  map), hidden fields and keys the form does not draw included. A required
  field whose schema takes `null` and gives no `default` is written as `null`
  while it holds nothing, in an object the value holds (none is made for it);
  text typed there that did not read is left out. The view draws such a field
  as one that may be left unset, without the required mark. A schema takes
  `null` where it says so: a local `$ref` is followed, a list of types must
  name `null`, and `allOf` needs every schema to take it, `anyOf` one;
  `shownValue({issues, placeholder})`
  the same without hidden fields at any depth (a hidden secret held since
  the start and untouched stays, as leaving it out would remove it);
  `read(path)`
  one field as plain Dart, `guatiao.absent` when unset; `holds(path)`
  (`false` for a `null`); `text(path)` what a text box shows (`null` for a
  `null`, but in a field of no declared kind); `copyOf(path)` an independent
  `guatiao.Value` the caller closes (a secret's copy is in the wiping
  allocator); `lengthOf`, `positions`, `entryIds` for lists; `mapKeys` for
  open maps; `usesMemberArm`, `variantName` for unions.
- `placeOf(path)` (`String`): a name for where a field is, to compare and to
  key by; it is no path, and is read by nothing. It stays while entries
  before it are removed, added or moved (a list's entry by its `entryIds`, a
  map's by its key, so one removed and added again under the same key has
  the same place). Two different fields never have the same one: an entry
  added where one was taken out of a list, a list written whole
  (`setValue`), and a field of one variant arm or part and one of the same
  name in another, all have places of their own.
- Writing: `setText(path, text, {at})` reads text as the field's kind (an
  integer past 2^53 stays exact, bounds compare exactly, `0x1F` is not a
  number) and keeps text that does not read in a draft named in `issues`;
  `setValue`, `remove`; `addToList(path, value)` (answers the path of the entry
  added, which stays right while none is moved; a one-or-many field's first
  entry is the value itself, reached by `path` until a second makes it
  `path[0]`), `addTextToList(path, text,
  {at})` (answers why it refused, or `null`), `moveInList(path, from, to)`
  (drafts, issues, cleared secrets and entry ids move along),
  `removeFromList` (for an
  `anyOf` of one single-value arm and an `array` arm over that kind, an
  untouched held `["a"]` stays a list until edited, an edited one-entry
  list becomes the value itself, two or more become a list, and an emptied
  list stays `[]`);
  `addToMap(path, key, [value])` (answers why it refused, or `null`: an
  existing key is refused), `removeFromMap`; `chooseArm(path, word)` and
  `chooseVariant(path, schema, name)` pick an arm and drop what the new
  arm does not declare. A plain text or number field is checked against
  its own schema as it is typed.
- Switching a variant's arm (`chooseVariant`, which the view's choice calls),
  a name both arms declare alike keeps all it has, typed text included. One
  they declare otherwise loses the text typed there, in its box or add box,
  and what `keepSecret` would put back; its value stays where the new
  declaration takes it, and goes where it does not. In a group, a list, a map
  or a variant inside, each member or entry is kept or dropped the same way,
  a key the new one does not declare and what is left empty going too, and
  one that then breaks its own count (`minItems`, `maxProperties`) goes
  whole. A secret never goes where it would not be one: not from
  `x-sensitive` or `writeOnly` to a plain field, nor from a value holding a
  secret to one judged whole. Where no arm was held, a name is taken as the
  first arm declaring it a secret says, else the first declaring it.
- A group (an object with `properties`) goes out again once nothing is left
  in it, the last field emptied or removed, or the last entry of a list or
  map in it taken out, and so does a group around it; a `null` the beginning
  had there comes back. A group the beginning had, one `setValue` wrote, one
  a host holds something in and an entry of a list or a map stay, as `{}`.
- Secrets: `clearSecret(path)` removes a held secret, `keepSecret(path)`
  takes that back (answers whether there was one to keep); a cleared entry
  of a list keeps its place, holding `null`, so it is put back where it was;
  `isSecretCleared(path)`, `holdsSecret(path, key, field, [schema])` (it is
  one or has one in it, by the schema or the form's `password` widget);
  emptying a secret's box keeps what is held. A
  held secret never reaches a text controller, a semantics label, an issue
  or a `toString`.
- Layout: `layout([path, schema])` the sections of a group (`FormGroup`: `id`,
  `title`, `help`, `fields`), `field(path)` a field's schema, `hints(path,
  key, [schema])` (`FieldHints`: `widget`, `placeholder`, `unit`, `form`,
  `node`), `isVisible(path, key, [schema])`.
- A path inside a variant is read by the arm the value holds, at every
  variant on the way, in groups, in entries of lists and maps and in parts:
  arms may declare one name in different ways, and `field(path)`, the view,
  the hints, sections and every method taking a path follow the chosen one.
  Where the value holds no arm there, or one the schema does not know, and
  for a name the held arm does not declare, the first arm declaring it
  answers. A `form` names a variant's field as `owner.member`, for every arm
  alike.
- `fields({FormWords? words})` (`List<FormFieldSlot>`): every field that shows now, at any
  depth, in the order a view draws them, folded, scrolled away or in a dialog
  not opened included. A hidden field and what is under it are not listed,
  nor is a field a part stands beside (the part's members are). A `$ref` and
  a ready part are followed; a pending or unknown part's field is listed with
  nothing inside. The entries of a list or a map of values are no fields of
  their own: the list or the map is one. An entry of a list or a map of
  variants is one (its choice, at the entry's path), followed by the fields
  of its arm. A group holding
  nothing lists its fields, as it is drawn: `holds(ownerPath(path))` says
  whether it is there. A group a host holds whole lists none. `schema`,
  `required` and `sensitive` are what a `FieldBuilder` is given; the rest is
  the model's own, as for `partFor`: `problem` is the model's issue, no
  `note` or `toggle`, `enabled` unless `readOnly`, and nothing of a view's
  `choicesFor`, `unavailable` or `enabled`. Titles, help and issues are in
  `words`, falling back to `model.words`.
- `openValue()` (`Map<String, Object?>`): what of `value()` is known to be no
  secret, in the same shape, for a draft kept or shown where a secret may not
  be. It is built from what each field says, never by cutting the whole. A
  list keeps its positions: an entry with nothing to show is an empty map, or
  `null`. Left out, with nothing said: a field that is a secret by its schema
  or its form, or whose entries are; a path a host holds, and what was typed
  in its place; a key the schema does not declare; a list or a map where the
  schema describes none, and any value where it names no kind; a variant
  naming no arm (such an entry of variants is `null` in a list and has no key
  in a map; one holding nothing is an empty map); a field with a pending or
  unknown part; and, in a model with
  `partFor`, what is inside a hidden field (no part was asked there; the
  group is an empty map). A map's entry that is a secret has no key. A value
  hidden for now is in it, as in `value()`, and a `null` `value()` writes.
- `fieldNamedIn(reason)` the longest path a refusal's text names, spelled as
  the model spells it: a field's (hidden ones and every arm's included), that
  of an entry of a list or a map held now (`frontends[0]`, `tags[2]`,
  `env[PATH]`), or that of a field in such an entry, at any depth. An index or a
  key that nothing holds leaves what holds it (`frontends[7].listen` of two
  entries: `frontends`). A one-or-many field's single value is at the field's
  own path. `null` when it names none; a closed model knows no entries.
- `problemsIn(path, [given = const {}])` (`Map<String, String>`): the problems
  at or under `path` (`''` for all), by path: those of `given`, the app's, not
  mended yet, where each is now, and the model's `issues`, a given one standing
  for the issue of its path. `given` is judged as a view given the same map
  judges it, with no view needed, from the first time either asks. It is as
  live as the model: ask in a listener. A closed model answers its `issues`
  alone. `FormatException` for a path off the grammar.
- `commitPendingEntries()` takes the text of each add box as Enter would
  and returns a path-to-message map for the entries that remain
  unfinished. A refusal keeps the text and shows its message in the box.
  Check for an empty map before validating or reading the value to save.
  Secret text is kept out of the messages and diagnostics.
- The model holds what is typed in an add box, not the box: it stays, and
  is committed, while the box is closed or not drawn (a folded or removed
  entry, a closed dialog, a view taken away), and is there when drawn
  again. It moves with its list entry, goes with a removed one and moves
  aside with a part not chosen. A field hidden now (`visibleWhen`) keeps
  its text, neither added nor reported, until it is shown.
- `pendingEntries` (`List<String>`): the paths of the add boxes holding
  text `commitPendingEntries()` would try to add, a refused one included, in
  the order they are drawn. Looking changes nothing and tells no listener,
  and it holds paths alone, never the text. Typing in a box tells no
  listener of the model either, so ask when it matters, as on leaving.
- `isChanged` (`bool`): whether what the model holds differs from what it
  began with, or was last `settle`d. Compared by value, so a change taken
  back is none; a number counts by its value (`1.50` is `1.5`), and an empty
  list or group is as nothing there. A `null` or a default written where
  nothing was counts. A secret is not compared, since no copy of one is kept
  for it: once written or cleared it counts, whatever its text, until
  `keepSecret` (or emptying its box) or `settle`, and it counts when moved
  or removed with its entry. A key no schema describes in a model with
  `partFor` is treated as a secret. Text in an add box does not count
  (`pendingEntries`), nor does a part that comes to be read. It is the
  model's, so it outlives a view. Each call compares the whole value: ask on
  leaving or in a listener, not for each row drawn.
- `settle([path = ''])` makes what is held now, at `path` or everywhere, the
  beginning, and tells the listeners: after a save, or for a value the app
  puts in itself (`setValue`, then `settle` of its path). A secret under it
  is from then on the one `keepSecret` puts back; a cleared one is gone,
  held or not; a held one that was written stays written
  (`value(placeholder:)` gives its text, not the placeholder). A path inside
  an entry of a list or a map that the beginning does not have, or that is
  not there now, takes nothing and tells no listener: that entry stays a
  change as a whole, its key and other fields included, until the entry
  itself, its list or map, an owner or everything is settled. Throws
  `FormatException` for a path off the grammar.
- `discardPendingEntries()` clears the add boxes and their refusals, for
  undo or reload. Replacing or removing a value also clears add boxes at
  and under that path (taking one entry out of a list keeps what is typed
  to add to it).
- `partsChanged()` asks for every shown field's part again.
- `debugBeginning` (`@visibleForTesting`): what `isChanged` compares with,
  written out; no secret is in it.
- `debugNullsAsked` (`@visibleForTesting`): how often the library was asked
  whether a node takes `null`; once for each node and schema that holds it.
- `close()` releases the value, the schemas, and what parts compiled and
  kept (wiping what was typed for an `id` not chosen); `dispose()` closes
  and disposes. A view of the model may leave the tree afterwards.

### Parts: a field whose schema depends on another

A record names a provider in one field and holds that provider's settings in
another; which settings those are is known once the provider is chosen.
`FormModel(partFor:)` asks the app for them.

- `typedef PartFor = FormPart? Function(FormFieldSlot field)`: `null` for
  an ordinary field, drawn by its own schema, and for one whose part is not
  chosen. **Never `null` for a part chosen and not known yet: that is
  `FormPartPending`.** What a field holds while it is answered `null` is no
  part's, so a part named later shows empty and the stored value is left
  out of `value()`. It is asked for each field, hidden ones too (what they
  hold leaves with their part), but not for what is inside a hidden one,
  when the model opens, after every change to the record, and at
  `model.partsChanged()`; the slot's `schema` is the field's own, its
  `holder` and `root` the record as it stands. The slot it is given
  is the model's own: `problem` is the model's issue, `note` is `null`, it
  is `enabled` unless `readOnly`.
- `FormPartReady(id, {required schema, form, beside = false, held = []})`:
  the part's fields are drawn from `schema` and `form` (laid over
  `forSchema`, that alone when `null`), as the field's own value, under its title. Its schema is compiled
  once per place and `id`: an answer with the same `id` rebuilds no schema,
  no control and no focus, and a provider whose schema changed must answer
  another `id`. A form that does not fit is a `StateError` naming the `id`.
  A ready part's required fields are checked while it holds nothing yet.
- `beside: true`: its members stand next to the field, in the object that
  holds it (`layout` lists them after the field; they are hidden with it),
  and the field draws nothing. A member the holder's schema declares too is
  a `StateError` naming it, thrown from the call that asked. A key neither
  declares belongs to the `id` stored with it: kept while that `id` is
  chosen, left out when another is (with two such parts in one holder, it
  goes with the first that switches).
- `FormPartPending(id, {beside = false})`: being asked for. The field says so
  (`FormWords.partPending`, `form-part-pending-<path>`) and takes no input;
  what it holds stays in `value()` as it was, and `check()` reports the
  field, so a form is not saved over what nobody has seen.
- `FormPartUnknown(id, why, {beside = false})`: cannot be had. The field shows `why`
  (`form-part-unknown-<path>`) and takes no input; `check()` lets it pass,
  so what is stored is written back untouched.
- `beside` on a part not ready: say it wherever the settings stand flat, or
  what is stored beside the field cannot be told from the holder's own and
  stays when another `id` is chosen.
- Values belong to their `id`. What the record held when the form opened
  belongs to the `id` chosen then (or to no part, for a field answered
  `null`). Choosing another moves what the field holds aside, with what was
  typed, refused, cleared or kept for it, in the wiping allocator, and shows
  the other `id` empty or as the person left it earlier; choosing the first
  again shows what is stored and typed. Nothing passes between ids, not
  under the same name, not a secret, not through `keepSecret` and not in a
  text box (each `id` draws new controls). `value()` holds the chosen part
  alone; what was kept for the others is wiped at `close`.
- `held`: paths within the part of values that exist for this `id` and may
  not be shown (name none for an `id` nothing is stored for: `unredact`
  would put another's value in the placeholder's place),
  as `FormModel(held:)` names them for the record (beside the field, from
  the holder), taken in the first time the `id` is ready.
- Every path inside a part reads, checks and writes as anywhere else:
  `field`, `hints`, `layout`, `isVisible`, `holdsSecret`, `fieldNamedIn`,
  `issues`, `check`, `shownValue`, `moveInList`, `clearSecret`,
  `keepSecret`.
- Lists and maps of groups have a part per entry, moving with the entry,
  removed with it; a value replaced or cleared above a part (`setValue`,
  `remove`) takes what that part kept with it, so an entry that comes to
  the same path finds nothing of another's.
- An entry of a list or a map of variants has no part of its own; `partFor`
  is asked for the fields of its arm.
- A part may hold a part: `partFor` is asked for its fields too, eight parts
  deep at most; a field deeper than that is drawn by its own schema.
- A field switches `id` at most once per change: an answer that follows
  what its own part holds (choosing a version inside it names another `id`,
  shown empty, whose answer is the first again) is taken at the next
  change, not in a loop.
- A model with `partFor` keeps its whole value in the wiping allocator from
  the start, since a secret may come with a part.
- `debugPartsCompiled` and `debugPartMemory` (`@visibleForTesting`): how
  many part schemas were compiled, and the native values the parts hold.

### Schemas and paths

- `FieldSchema(node)` reads a JSON Schema node: `node`, `isBool`,
  `isInteger`, `isNumber`, `isText`, `isList`, `isObject`, `isBytes`,
  `isAny`, `hasMembers`, `isOpenMap`, `title`, `description`, `format`,
  `section`, `order`, `advanced`, `sensitive`, `readOnly`, `deprecated`,
  `defaultValue`,
  `hasDefault`, `minimum` and `maximum` (a `num` or a `BigInt`), `hasRange`,
  `contentEncoding`, `contentMediaType`, `isBase64`, `requiredKeys`,
  `choices`, `propertyNames`, `suggestions`, `labelOf(value)`, `arms`, `numberArm`,
  `wordArm`, `memberArm`, `oneOrManyArm`, `variantTag`, `variantArms`,
  `variantArm(name)`, `member(key)`, `memberKeys`, `items`, `values`.
- `VariantArm`: `tag`, `name`, `schema`, `label`, `memberKeys`.
- Path helpers (guatiao_intake's grammar, `agent[1].name`, `env["a b"]`):
  `memberPath(owner, key)`, `entryPath(owner, position)`, `keyedPath(owner,
  key)`, `ownerPath(path)` (what holds it: `''` for a member of the record),
  `isBareName`, `needsQuoting`.

### What it reads

- From the schema: `type`, `format`, `enum`, `const`, `oneOf` and
  `x-enum-labels`, `examples` (suggestions for text), `x-variant-tag` (with
  `oneOf` arms each holding the tag's `const`), `anyOf` (object/word unions,
  number/word unions, one-or-many single/array pairs drawn as the list
  control over `items` where an edited one-entry list becomes the value
  itself, and read-only chip display when another `anyOf` with an array arm
  holds a list), `minimum`, `maximum`, `exclusiveMinimum`,
  `exclusiveMaximum`, `multipleOf`, `minLength`, `maxLength`, `pattern`,
  `minItems`, `maxItems`, `uniqueItems`, `default`, `title`, `description`,
  `required`, `items`, `properties`, `additionalProperties`,
  `propertyNames` (an `enum`, a `const` or a `oneOf` of `const`s, with their
  labels: a map's `form-add-<path>` is then a dropdown of the names not used
  yet, picking one adds its entry and takes the focus to it, at its first
  control, and the dropdown is gone once all are used),
  `x-sensitive`/`writeOnly`, `readOnly`, `deprecated`, `contentEncoding`,
  `contentMediaType`, `x-section`, `x-order`, `x-advanced`.
- A local `$ref` (`#/$defs/Name` or `#/definitions/Name`, the root's too) is
  read as what it names, a chain of them as well, the keywords beside the
  `$ref` over the definition's: the view draws it, and `schema`, `field(path)`
  and a `FormFieldSlot.schema` answer it. A secret mark on the definition
  stays. A reference elsewhere, to nothing, or back into a definition it is
  already inside (a recursive type, past its first level) stays as written and
  is drawn as a field of no kind.
- A member without a `title` is called by its property's name, written for
  a person (`lend_seconds` and `lendSeconds` as "Lend seconds", `serverURL`
  as "Server URL"), wherever a title is used: labels, headings, dialogs,
  semantics, "Add to …", removal and `FormFieldSlot.title`.
  `FormWords.textOf` comes first, and `FieldSchema.title` stays what the
  schema says. An entry of a list or a map is no member: it is called by
  its list and position, or by its key. A `title` is still the better thing
  to give.
- A `deprecated` field is shown while it holds something other than `null`,
  is required, is held by a host or was written in this form (emptying it
  does not take it away under the person's hands), its title marked by
  `FormWords.deprecatedTitle`; else `isVisible` is `false` for it. A `null`
  it holds stays in `shownValue()`.
- From the form: `widget` (`radio`, `checkbox`, `slider`, `textarea`,
  `password`, `new_password`, `file`, `new_file`, `folder`, `dialog`),
  `placeholder`, `unit`, `visibleWhen`, sections.
- A sensitive writable field is a password field, never pre-filled, with a
  reveal toggle that shows only what is typed in the box; a
  sensitive read-only one is masked, with a reveal toggle and a copy action;
  a sensitive list or one-or-many field masks every held entry and obscures
  the entry box with a reveal toggle for newly typed input.
- `new_password` on a one-line field is a password field, marked by the
  schema or not, with a second box under it. While the two differ `issues`,
  `check()` and `shownValue(issues:)` name the field (`FormWords.notRepeated`).
  The second typing is compared (`compareTyped(path, text, again)`) and is in no value,
  message or log. One that is held and left alone has no second box.
- Widget keys: `form-field-<path>` on each control (a part's group too);
  `form-again-<path>` on a new password's second box; `form-pick-<path>` on
  the button that chooses a file's content or a path;
  `form-clear-<path>` and `form-keep-<path>` on a held secret's buttons;
  `form-part-pending-<path>` and `form-part-unknown-<path>` on a part's
  message. A key naming a path is found by `find.byKey(Key('form-...'))`,
  and follows the entry it is in as it moves, so it is not a `ValueKey`: a
  `ValueKey` compared with it is not equal; find the widget by it instead.
