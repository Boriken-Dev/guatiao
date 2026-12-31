// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import 'field_schema.dart';

/// What a field is called, how it is explained, the unit it is in, what
/// its empty box shows and what it is called while it holds nothing, in
/// place of its schema's `title` and `description`, its form's `unit` and
/// `placeholder` and the form's own words: a `null` keeps theirs.
class FieldText {
  const FieldText({
    this.title,
    this.help,
    this.unit,
    this.placeholder,
    this.unset,
    this.mediaType,
  });

  final String? title;
  final String? help;
  final String? unit;
  final String? placeholder;

  /// What the field is called wherever the form says it holds nothing: a
  /// choice's or a picker's empty entry, a union's or a variant's arm not
  /// chosen, an empty list, bytes or read-only secret, and the hint of an
  /// empty box with a default, in place of the default's text
  /// ([FormWords.defaultIs]).
  final String? unset;

  /// What a bytes field's `contentMediaType` is called.
  final String? mediaType;
}

/// What a section is called and how it is explained, in place of its form's
/// `title` and `description`: a `null` keeps theirs.
class SectionText {
  const SectionText({this.title, this.help});

  final String? title;
  final String? help;
}

/// What a choice is called, and the line under its label: a `null` label
/// keeps the schema's, a `null` detail shows none.
class ChoiceText {
  const ChoiceText({this.label, this.detail});

  final String? label;
  final String? detail;
}

/// Every text a form draws or answers, in English. An app in another
/// language extends it and overrides what it says; the form asks it for
/// each text where the text is shown.
///
/// Methods taking a path take it twice, in guatiao_intake's grammar: `path`
/// as the field stands now (`agents[1].name`, `env[PATH]`), and `fieldPath`,
/// the same without list positions and map keys (`agents.name`, `env`), one
/// for every entry, which is what an app looks its words up by. A method
/// answering `null` keeps the schema's and the form's words.
///
/// A [FormModel] answers its issues in these words, and an
/// [IntakeFormView] draws with the ones it is given, else with those of the
/// model it shows.
class FormWords {
  const FormWords();

  // --- fields ---------------------------------------------------------------

  /// A title, a help, a unit, a placeholder, what it is called while it
  /// holds nothing and what its media type is called, for the field at
  /// [path], whose schema is [field], in place of its schema's, its form's
  /// and the form's own words, or `null` to keep theirs.
  FieldText? textOf(String path, String fieldPath, FieldSchema field) => null;

  /// The title and help of the section [id] (`''` for the default one) of
  /// what is at [path] (`''` for the record), in place of its form's.
  SectionText? sectionOf(String path, String fieldPath, String id) => null;

  /// The label and detail of the choice [value] of the field at [path],
  /// whose schema is [field]: an `enum`'s or a union's word, a suggestion
  /// (`examples`), a name a map takes (`propertyNames`, [field] the map's)
  /// or an entry of a list ([field] the list's). Asked wherever the value is
  /// shown as a choice, defaults included.
  ChoiceText? choiceOf(
    String path,
    String fieldPath,
    FieldSchema field,
    Object? value,
  ) => null;

  /// What the arm [name] of the variant or union at [path], whose schema is
  /// [field], is called, in place of its `title`: [name] is what a variant's
  /// tag holds for it, `null` for a union's arm of fields of its own.
  String? armOf(
    String path,
    String fieldPath,
    FieldSchema field,
    Object? name,
  ) => null;

  /// What a field shows while its part is being asked for, and what
  /// `check()` answers for it.
  String get partPending => 'Being asked for; wait for it.';

  /// A required field's title, as its label shows it.
  String requiredTitle(String title) => '$title (required)';

  /// What an empty field takes when nothing is given, [shown] being the
  /// default as the field shows a value.
  String defaultIs(String shown) => 'Default: $shown';

  /// The title of a `deprecated` field.
  String deprecatedTitle(String title) =>
      title.isEmpty ? 'Deprecated' : '$title (deprecated)';

  /// A boolean default, as [defaultIs] shows it.
  String get switchedOn => 'on';
  String get switchedOff => 'off';

  /// A number as a person reads it: a whole one in groups of three.
  String number(num value) {
    final text = value.toString();
    if (value is! int) return text;
    final out = StringBuffer();
    for (var index = 0; index < text.length; index++) {
      if (index > 0 &&
          (text.length - index) % 3 == 0 &&
          text[index - 1] != '-') {
        out.write(',');
      }
      out.write(text[index]);
    }
    return out.toString();
  }

  /// Several values in one line, a list's default.
  String several(List<String> values) => values.join(', ');

  /// An optional field holding nothing, with no default.
  String get notSet => 'Not set';

  /// An optional boolean drawn as a choice: its two values.
  String get trueChoice => 'On';
  String get falseChoice => 'Off';

  /// A choice a field holds that is not offered now, [label] being how
  /// the choice is shown.
  String notOffered(String label) => '$label (not offered now)';

  /// The choice that is a field's default, [label] being how the choice is
  /// shown, on the radio button that stands while the field holds nothing.
  String defaultChoice(String label) => '$label (default)';

  /// A list of choices' empty entry.
  String get none => 'None';

  /// A union's entry for leaving the field to its default.
  String get byDefault => 'Default';

  /// A union's arm of fields of its own, when it has no title.
  String get custom => 'Custom';

  /// Where the fields few people change are folded away.
  String get moreSettings => 'More settings';

  // --- problems -------------------------------------------------------------

  /// [message], a problem with the entry at [position] (from 1) of a list, as
  /// the list or a field above it says it, the entry having no control of its
  /// own for it.
  String entryProblem(int position, String message) => '$position: $message';

  /// [message], a problem with the member or map entry called [name], as a
  /// field above it or the top of the form says it, [name] having no control
  /// drawn.
  String namedProblem(String name, String message) => '$name: $message';

  // --- secrets --------------------------------------------------------------

  /// A secret's empty box, over a secret that is held.
  String get secretHeld => 'Set; type to replace it';

  /// Showing, and hiding again, what a secret's box holds.
  String get reveal => 'Show';
  String get conceal => 'Hide';

  /// Copying a secret shown read-only.
  String get copy => 'Copy';

  /// Taking a held secret out, and putting it back.
  String get clearSecret => 'Clear';
  String get keepSecret => 'Keep the one held';

  /// The box a new password titled [title] is typed into once more, and what
  /// is said while the two differ.
  String again(String title) => '$title, once more';
  String get notRepeated => 'Type the same in both boxes.';

  // --- paths ----------------------------------------------------------------

  /// The button that chooses the path of a file, of a file to be made and of
  /// a folder.
  String get chooseFile => 'Choose a file';
  String get chooseNewFile => 'Choose where to make the file';
  String get chooseFolder => 'Choose a folder';

  // --- bytes ----------------------------------------------------------------

  /// A bytes field holding nothing.
  String get empty => 'Empty';

  /// A secret's bytes, which show no length.
  String get held => 'Set';

  /// How many bytes a field holds.
  String bytes(int count) => '${number(count)} bytes';

  /// Picking a file, handing one out, and emptying the field.
  String get choose => 'Choose';
  String get save => 'Save';
  String get clear => 'Clear';

  // --- groups ---------------------------------------------------------------

  /// Opening a group drawn in a window of its own, as one that may be
  /// changed or one that may only be seen; and closing it.
  String get edit => 'Edit';
  String get view => 'View';
  String get close => 'Close';

  // --- lists and maps -------------------------------------------------------

  /// The entry at [position] (from 1) of the list titled [title].
  String entry(String title, int position) => '$title $position';

  /// What the entry at [path] of a list or a map is called, whose schema is
  /// [field] (the list's `items`, the map's values), or `null` to keep
  /// [entry]'s words or the map's key. It is the entry's title, what its
  /// buttons to move and take it out name, and what a problem in it is named
  /// by above it; a list of plain values still shows each value, and names
  /// it here in its button alone. Asked as it is drawn, so a name made from
  /// what is typed follows it; what is secret is the app's to leave out.
  String? entryOf(String path, String fieldPath, FieldSchema field) => null;

  /// Adding an entry to the list or map titled [title].
  String addTo(String title) => 'Add to $title';

  /// The button that adds what is typed.
  String get add => 'Add';

  /// Taking out [what], an entry as it is shown.
  String remove(String what) => 'Remove $what';

  /// Taking out the entry at [position] (from 1), whose value is not shown.
  String removeEntry(int position) => 'Remove entry $position';

  /// Moving [what], an entry as it is shown, one place up or down.
  String moveUp(String what) => 'Move $what up';
  String moveDown(String what) => 'Move $what down';

  /// The box asking for a new key of the map titled [title].
  String newKey(String title) => 'Add to $title: name';

  /// The box holding the value under [key] of a map.
  String valueOf(String key) => 'Value of $key';

  // --- issues ---------------------------------------------------------------

  /// Text that does not read as a boolean.
  String get notBoolean => 'true or false, please.';

  /// Text that does not read as an integer.
  String get notWhole => 'A whole number, please.';

  /// Text that does not read as a number.
  String get notNumber => 'A number, please.';

  /// Text that is not the base64 its field holds bytes in.
  String get notBase64 => 'Not base64.';

  /// A `required` field, whose schema is [field], holding nothing.
  String needed(FieldSchema field) => 'This is needed.';

  /// A key the map holds already.
  String keyTaken(String key) => '$key is there already.';

  /// An add box whose entry cannot be taken.
  String get entryRefused => 'This entry cannot be added.';

  /// What is refused in a field whose schema is [field], by the library or
  /// by the form's own check of a number against its bounds, as
  /// [refusal] says: the keyword that refused and its limit, to be worded
  /// in another language, and the library's own English.
  String invalid(FieldSchema field, FormRefusal refusal) {
    final expected = refusal.expected;
    return expected != null && expected.isNotEmpty
        ? 'Expects $expected.'
        : refusal.message;
  }
}

/// A refusal as it is kept, said in the words of who reads it: a view's, or
/// the model's.
typedef Worded = String Function(FormWords words);

/// Why the library refused what a field holds, as [FormWords.invalid] is
/// given it.
class FormRefusal {
  const FormRefusal({
    this.keyword,
    this.limit,
    this.expected,
    required this.message,
  });

  /// A typed number below [limit], the field's `minimum`.
  const FormRefusal.atLeast(Object this.limit)
    : keyword = 'minimum',
      expected = null,
      message = 'At least $limit.';

  /// A typed number above [limit], the field's `maximum`.
  const FormRefusal.atMost(Object this.limit)
    : keyword = 'maximum',
      expected = null,
      message = 'At most $limit.';

  /// The JSON Schema keyword that refused, as the schema spells it
  /// (`minLength`, `maximum`, `pattern`, `enum`, `required`,
  /// `x-variant-tag`...), or `null` when none did: a tree too deep, or a
  /// library that does not say.
  final String? keyword;

  /// The keyword's own value, copied from the schema (`4` for
  /// `minLength: 4`, the pattern's text, the list of an `enum`), the
  /// missing member's name for `required` and the arms' names for
  /// `x-variant-tag`; `null` for a keyword whose limit is a subschema
  /// (`anyOf`, `oneOf`, `items`, `not`) and when [keyword] is.
  final Object? limit;

  /// What the field expects (`text of at least 4 characters`) when the
  /// refusal is of the field itself; `null` when it is of an entry or a
  /// member in it, whose [keyword] and [limit] are then that one's.
  final String? expected;

  /// The library's own English sentence, which names the entry or member
  /// refused and never quotes the value.
  final String message;
}
