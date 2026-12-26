// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import 'dart:convert';
import 'dart:math' as math;

import 'package:flutter/services.dart';
import 'package:guatiao/guatiao.dart' as guatiao;
import 'package:material_ui/material_ui.dart';

import 'field_schema.dart';
import 'form_model.dart';
import 'paths.dart';
import 'pending_entry.dart';
import 'prose.dart';
import 'words.dart';

part 'controls.dart';

/// What a field that names something may hold: what to offer, and whether
/// a value not offered is taken too.
class FieldChoices {
  const FieldChoices(
    this.values, {
    this.open = false,
    this.labels = const {},
    this.details = const {},
  });

  final List<String> values;

  /// A list that cannot be complete, so a typed value is taken.
  final bool open;

  /// What a person is shown for a value, when not the value itself.
  final Map<String, String> labels;

  /// A second line shown under a value's label, by value.
  final Map<String, String> details;
}

/// Answers the choices for the field [slot] describes (its `format`, its
/// form's `widget`, what its neighbours hold); `null` when it offers none.
/// It is asked again each time anything in the record changes.
typedef ChoicesFor = FieldChoices? Function(FormFieldSlot slot);

/// Draws the field [slot] describes: [standard], the form's own control
/// for it, as it is, wrapped, or something else in its place.
typedef FieldBuilder = Widget Function(
  BuildContext context,
  FormFieldSlot slot,
  Widget standard,
);

/// Draws around [control], drawn bare, the field's title, help, note and
/// problem, which [slot] holds. A screen reader hears those from [control]:
/// what the frame draws of them goes in an [ExcludeSemantics], or it is
/// heard twice.
typedef FieldFrame = Widget Function(
  BuildContext context,
  FormFieldSlot slot,
  Widget control,
);

/// Draws the entry of a list or a map of groups [entry] describes:
/// [standard], the form's own entry, as it is, wrapped, or another drawing
/// of [FormEntrySlot.members] and [FormEntrySlot.buttons].
typedef EntryBuilder = Widget Function(
  BuildContext context,
  FormEntrySlot entry,
  Widget standard,
);

/// Answers the map a new entry of the list or map of groups [field]
/// describes begins with, or `null` for an empty one. A key not given takes
/// its schema's default, as in an empty entry; a key given is written, and
/// stays when it is the default.
typedef NewEntry = Object? Function(FormFieldSlot field);

/// One entry of a list or a map of groups, as the form would draw it.
///
/// It holds no value: what the entry holds is read through [model] at
/// [path], and a secret in it only through its members' controls.
class FormEntrySlot {
  const FormEntrySlot._({
    required this.model,
    required this.path,
    required this.ownerPath,
    required this.schema,
    required this.position,
    required this.entryKey,
    required this.title,
    required this.enabled,
    required this.reason,
    required this.lock,
    required this.members,
    required this.advanced,
    required this.moveUp,
    required this.moveDown,
    required this.remove,
    required this.buttons,
  });

  final FormModel model;

  /// The entry's path (`agents[1]`, `env[PATH]`), and its list's or map's.
  final String path;
  final String ownerPath;

  /// The schema each entry has.
  final FieldSchema schema;

  /// Where it stands in its list, or its key in its map; the other is
  /// `null`.
  final int? position;
  final String? entryKey;

  /// What the entry is called (`Agent 2`, or its key).
  final String title;

  /// Whether a person may change it now.
  final bool enabled;

  /// Why it may not be changed, as `unavailable` names it; `null` when it
  /// may.
  final String? reason;

  /// Why it may not be taken out: it, or something in it or after it in
  /// its list, is unavailable; `null` when it may.
  final String? lock;

  /// The controls of its shown members, by key, in the order the form lays
  /// them out, each drawn as anywhere else (`fieldBuilder` and `frame`
  /// apply); a part's members standing beside its field are among them.
  final Map<String, Widget> members;

  /// The shown members folded behind "more settings", which [members]
  /// leaves out.
  final Map<String, Widget> advanced;

  /// Move it one place up or down in its list, and take it out; `null`
  /// where the form's own button is disabled or absent.
  final VoidCallback? moveUp;
  final VoidCallback? moveDown;
  final VoidCallback? remove;

  /// The form's own buttons for it, with their keys
  /// (`form-up-<list>-<i>`, `form-down-<list>-<i>`, `form-remove-<list>-<i>`,
  /// `form-remove-<map>-<key>`) and tooltips.
  final List<Widget> buttons;

  @override
  String toString() => 'FormEntrySlot($path)';
}

/// Hears Enter pressed in the one-line field at [path].
typedef FieldSubmitted = void Function(String path);

/// Asks the person for the bytes of the field at [path], whose schema is
/// [field] (its `contentMediaType` says what they are); `null` when they
/// chose nothing.
typedef PickBytes = Future<Uint8List?> Function(String path, FieldSchema field);

/// Hands the bytes the field at [path] holds to the person, to keep.
typedef SaveBytes = Future<void> Function(
  String path,
  Uint8List bytes,
  FieldSchema field,
);

/// Draws a [FormModel]: its sections in order, each control by what the
/// schema says the field holds, the fields the form hides left out, and
/// what is rarely changed (`x-advanced`) folded away.
class IntakeFormView extends StatelessWidget {
  const IntakeFormView({
    required this.model,
    this.choicesFor,
    this.problems = const {},
    this.notes = const {},
    this.enabled = true,
    this.unavailable = const {},
    this.unavailableChoices = const {},
    this.onPickBytes,
    this.onSaveBytes,
    this.fieldBuilder,
    this.entryBuilder,
    this.newEntry,
    this.frame,
    this.unsetChoice = false,
    this.onSubmitted,
    this.prose,
    super.key,
  });

  final FormModel model;

  /// Choices for a field that names something, from the app.
  final ChoicesFor? choicesFor;

  /// What is wrong with a field, by its path; shown before the model's
  /// own [FormModel.issues].
  final Map<String, String> problems;

  /// What the app says of a field, by its path: shown with it, and
  /// refusing nothing.
  final Map<String, String> notes;

  /// `false` shows every control disabled.
  final bool enabled;

  /// Fields the person may not change, by path, with the reason: each is
  /// disabled and greyed with its reason shown, and keeps its value. A
  /// field with members takes everything under it along.
  final Map<String, String> unavailable;

  /// Choices the person may not pick, by the field's path and then the
  /// choice's value, with the reason: each is disabled and greyed with its
  /// reason shown. A field holding one keeps it.
  final Map<String, Map<Object, String>> unavailableChoices;

  /// Fills a bytes field; without it a bytes field cannot be filled.
  final PickBytes? onPickBytes;

  /// Hands a bytes field's content out; without it there is no save.
  final SaveBytes? onSaveBytes;

  /// Draws each field in the app's way, given the form's own control.
  final FieldBuilder? fieldBuilder;

  /// Draws each entry of a list or a map of groups in the app's way, given
  /// the form's own entry.
  final EntryBuilder? entryBuilder;

  /// What an entry the person adds to a list or a map of groups begins
  /// with; without it, an empty one.
  final NewEntry? newEntry;

  /// Draws each field's title, help, note and problem around its control,
  /// which is then drawn bare but tells a screen reader all of them.
  final FieldFrame? frame;

  /// `true` draws an optional boolean as a choice of on, off or not set,
  /// for when a value not given means something of its own.
  final bool unsetChoice;

  /// Hears Enter in a one-line field; a text area takes Enter as a new
  /// line, and the box adding an entry adds it.
  final FieldSubmitted? onSubmitted;

  /// Draws the helps, notes and reasons, which may hold code between
  /// backticks; without it each is a [FormProse]. A problem is drawn as it
  /// is written, since a backtick may be part of what it names.
  final FormProseBuilder? prose;

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: model,
    builder: (context, _) => _Fields(
      form: _FormContext(
        model: model,
        choicesFor: choicesFor,
        problems: problems,
        notes: notes,
        enabled: enabled,
        unavailable: unavailable,
        unavailableChoices: unavailableChoices,
        onPickBytes: onPickBytes,
        onSaveBytes: onSaveBytes,
        fieldBuilder: fieldBuilder,
        entryBuilder: entryBuilder,
        newEntry: newEntry,
        frame: frame,
        unsetChoice: unsetChoice,
        onSubmitted: onSubmitted,
        proseBuilder: prose,
      ),
      path: '',
      schema: model.schema,
    ),
  );
}

class _FormContext {
  const _FormContext({
    required this.model,
    required this.choicesFor,
    required this.problems,
    required this.notes,
    required this.enabled,
    required this.unavailable,
    required this.unavailableChoices,
    required this.onPickBytes,
    required this.onSaveBytes,
    required this.fieldBuilder,
    required this.entryBuilder,
    required this.newEntry,
    required this.frame,
    required this.unsetChoice,
    required this.onSubmitted,
    required this.proseBuilder,
  });

  final FormModel model;
  final ChoicesFor? choicesFor;
  final Map<String, String> problems;
  final Map<String, String> notes;
  final bool enabled;
  final Map<String, String> unavailable;
  final Map<String, Map<Object, String>> unavailableChoices;
  final PickBytes? onPickBytes;
  final SaveBytes? onSaveBytes;
  final FieldBuilder? fieldBuilder;
  final EntryBuilder? entryBuilder;
  final NewEntry? newEntry;
  final FieldFrame? frame;
  final bool unsetChoice;
  final FieldSubmitted? onSubmitted;

  /// The key named [prefix], [path] and [suffix], matched from one build
  /// to the next by where the field stands rather than by its position, so
  /// an entry keeps its controls' state and focus when it moves.
  Key keyAt(String prefix, String path, [String suffix = '']) => _PlaceKey(
    '$prefix$path$suffix',
    '$prefix${placeOf(path, model.entryIds)}$suffix',
  );

  /// What a new entry of the list or map of groups [field] describes
  /// begins with: [newEntry]'s answer, else an empty map.
  Map<String, Object?> entryBegun(FormFieldSlot field) {
    final begun = newEntry?.call(field);
    if (begun == null) return <String, Object?>{};
    // The value is not named: it may hold a secret.
    if (begun is! Map || begun.keys.any((key) => key is! String)) {
      final what = begun.runtimeType;
      throw ArgumentError(
        'newEntry answered a $what, not a map with text keys',
      );
    }
    return Map<String, Object?>.from(begun);
  }

  final FormProseBuilder? proseBuilder;

  /// Whether [text] is drawn by [prose] where a plain string would do too.
  bool drawsProse(String text) =>
      text.isNotEmpty &&
      (proseBuilder != null || FormProse.plain(text) != text);

  /// A help, a note or a reason, drawn by the app or as a [FormProse].
  Widget prose(
    BuildContext context,
    String text,
    TextStyle? style, {
    int? maxLines,
    TextOverflow? overflow,
  }) =>
      proseBuilder?.call(context, text, style) ??
      FormProse(text, style: style, maxLines: maxLines, overflow: overflow);

  /// Whether controls are drawn bare, their texts left to a frame.
  bool get bare => frame != null;

  /// What [onSubmitted] hears for [path], or `null` without one.
  ValueChanged<String>? submitted(String path) {
    final heard = onSubmitted;
    return heard == null ? null : (_) => heard(path);
  }

  /// The words everything is drawn with: the model's.
  FormWords get words => model.words;

  /// What the field at [path] is called: the app's title for it, else its
  /// schema's.
  String titleOf(String path, FieldSchema schema) =>
      words.textOf(path, schema)?.title ?? schema.title;

  /// How the field at [path] is explained: the app's help for it, else
  /// its schema's `description`.
  String helpOf(String path, FieldSchema schema) =>
      words.textOf(path, schema)?.help ?? schema.description;

  /// The unit the field at [path] is in: the app's, else its form's.
  String? unitOf(String path, FieldSchema schema, FieldHints? hints) =>
      words.textOf(path, schema)?.unit ?? hints?.unit;

  /// What the empty box of the field at [path] shows: the app's, else its
  /// form's `placeholder`.
  String? placeholderOf(String path, FieldSchema schema, FieldHints? hints) =>
      words.textOf(path, schema)?.placeholder ?? hints?.placeholder;

  /// What the field at [path] is called while it holds nothing, by the app,
  /// or `null` to keep the form's words.
  String? unsetOf(String path, FieldSchema schema) =>
      words.textOf(path, schema)?.unset;

  /// The host's problem with [path], else the model's own.
  String? problemAt(String path) => problems[path] ?? model.issues[path];

  bool hasProblemIn(String path) =>
      problems.keys.any((key) => isAtOrUnder(key, path)) ||
      model.issues.keys.any((key) => isAtOrUnder(key, path));

  /// Why [path] may not be changed: its own entry in [unavailable], else
  /// the nearest field above it that has one.
  String? unavailableReason(String path) {
    String? found;
    var longest = -1;
    for (final MapEntry(:key, :value) in unavailable.entries) {
      if (key.isNotEmpty && isAtOrUnder(path, key) && key.length > longest) {
        found = value;
        longest = key.length;
      }
    }
    return found;
  }

  /// Why something under [path] may not be changed (the first of its
  /// entries in [unavailable]), or `null`.
  String? unavailableUnder(String path) {
    for (final MapEntry(:key, :value) in unavailable.entries) {
      if (key != path && isAtOrUnder(key, path)) return value;
    }
    return null;
  }

  /// Why [path] may not be replaced or taken out as a whole: it is
  /// unavailable, or something under it is, and a replacement would drop
  /// that.
  String? lockReason(String path) =>
      unavailableReason(path) ?? unavailableUnder(path);

  /// Why the entry at position [at] of the [length] entries of the list at
  /// [path] may not be taken out: taking it out moves each later entry up
  /// one, so an unavailable path at or under any of them holds it.
  String? removeLock(String path, int at, int length) {
    for (var next = at; next < length; next++) {
      final reason = lockReason(entryPath(path, next));
      if (reason != null) return reason;
    }
    return null;
  }

  /// Why the choice [value] of [path] may not be picked, or `null`.
  String? choiceReason(String path, Object? value) =>
      value == null ? null : unavailableChoices[path]?[value];

  /// Why the switch at [path], showing [on], may not be turned over: a held
  /// unavailable choice is locked, and an unavailable one is not newly
  /// chosen. `null` when it may.
  String? switchLocked(String path, {required bool on}) {
    final held = model.read(path);
    return choiceReason(path, !on) ??
        (held is bool ? choiceReason(path, held) : null);
  }

  /// Whether the yes-or-no field at [path] shows as on.
  bool isOn(String path, FieldSchema schema) {
    final held = model.read(path);
    return held is bool ? held : schema.defaultValue == true;
  }

  /// What turns the yes-or-no field at [path] over, or `null` when it is
  /// another kind of field, holds what is not shown, or may not change.
  void Function()? toggleOf(String path, FieldSchema schema) {
    if (!schema.isBool || schema.arms.isNotEmpty || !canEdit(path, schema)) {
      return null;
    }
    if (isHeldPath(model, path) ||
        isHeldWhole(model, path) ||
        switchLocked(path, on: isOn(path, schema)) != null) {
      return null;
    }
    return () => model.setValue(path, !isOn(path, schema));
  }

  /// Whether a person may change [path] now.
  bool canEdit(String path, FieldSchema schema) =>
      enabled && !schema.readOnly && unavailableReason(path) == null;
}

/// A key that a finder matches by [name], the path it is drawn at, and
/// that a rebuild matches by [place], that path with each list position
/// spelled as its entry's identity: a widget keeps its element, and its
/// state and focus, while its entry moves or one before it is taken out.
///
/// Equal to a `ValueKey<String>` of [name] one way only, so that
/// `find.byKey(Key('form-field-<path>'))` finds it; two of them are equal
/// by [place], and hash by it.
final class _PlaceKey extends LocalKey {
  const _PlaceKey(this.name, this.place);

  final String name;
  final String place;

  @override
  bool operator ==(Object other) => other is _PlaceKey
      ? other.place == place
      : other is ValueKey<String> && other.value == name;

  @override
  int get hashCode => place.hashCode;

  @override
  String toString() => "[<'$name'>]";
}

/// The shown members of one section, in order: each control by its key,
/// and whether it is folded behind "more settings".
typedef _Members = ({FormGroup group, List<(String, Widget, bool)> members});

/// The sections of what is at [path] with their shown members' controls.
List<_Members> _membersOf(_FormContext form, String path, FieldSchema schema) {
  final model = form.model;
  final sections = <_Members>[];
  for (final group in model.layout(path, schema)) {
    final members = <(String, Widget, bool)>[];
    for (final key in group.fields) {
      if (!model.isVisible(path, key, schema)) continue;
      final member = memberAt(model, path, schema, key);
      if (member == null) continue;
      final field = member.schema;
      final full = memberPath(path, key);
      // A member of a part beside its field is a new control per id; the
      // field it stands beside draws nothing.
      final id = member.partId;
      final control = _Control(
        key: ValueKey('form-control-$key${id == null ? '' : '#$id'}'),
        form: form,
        scopePath: path,
        scopeSchema: schema,
        relativeKey: key,
        path: full,
        schema: field,
        hints: model.hints(path, key, schema),
        required: member.required,
      );
      members.add((key, control, field.advanced));
    }
    sections.add((group: group, members: members));
  }
  return sections;
}

/// Whether the field at [path] draws nothing: a part ready beside it
/// stands in its place.
bool _standsAside(FormModel model, String path) {
  final part = partAt(model, path);
  final answer = part?.answer;
  return answer is FormPartReady && answer.beside && part?.schema != null;
}

/// The members of what is at [path]: the record, a group, an entry.
class _Fields extends StatelessWidget {
  const _Fields({
    required this.form,
    required this.path,
    required this.schema,
    this.sections,
  });

  final _FormContext form;
  final String path;
  final FieldSchema schema;

  /// Its sections, when its caller has them already.
  final List<_Members>? sections;

  @override
  Widget build(BuildContext context) {
    final children = <Widget>[];
    for (final (:group, :members)
        in sections ?? _membersOf(form, path, schema)) {
      final basic = <Widget>[];
      final advanced = <Widget>[];
      var advancedProblem = false;
      for (final (key, control, folded) in members) {
        if (folded) {
          advanced.add(control);
          advancedProblem =
              advancedProblem || form.hasProblemIn(memberPath(path, key));
        } else {
          basic.add(control);
        }
      }
      if (basic.isEmpty && advanced.isEmpty) continue;
      children.add(
        _Section(
          key: ValueKey(group.id),
          form: form,
          id: group.id,
          title: group.title,
          help: group.help,
          basic: basic,
          advanced: advanced,
          showAdvanced: advancedProblem,
        ),
      );
    }
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: children,
    );
  }
}

/// One section: what most people need, then what few do, folded. A section
/// of only the latter is folded whole.
class _Section extends StatelessWidget {
  const _Section({
    required this.form,
    required this.id,
    required this.title,
    required this.help,
    required this.basic,
    required this.advanced,
    required this.showAdvanced,
    super.key,
  });

  final _FormContext form;
  final String id;
  final String title;
  final String help;
  final List<Widget> basic;
  final List<Widget> advanced;
  final bool showAdvanced;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    Widget folded(String label) => ExpansionTile(
      key: ValueKey('form-more-$id-$showAdvanced'),
      tilePadding: EdgeInsets.zero,
      initiallyExpanded: showAdvanced,
      title: Text(label),
      subtitle: basic.isEmpty && help.isNotEmpty
          ? form.prose(context, help, null)
          : null,
      childrenPadding: const EdgeInsets.only(bottom: 8),
      children: advanced,
    );
    if (basic.isEmpty) {
      return folded(title.isEmpty ? form.words.moreSettings : title);
    }
    return Padding(
      key: ValueKey('form-section-$id'),
      padding: const EdgeInsets.only(bottom: 16),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          if (title.isNotEmpty)
            Semantics(
              header: true,
              child: Text(title, style: theme.textTheme.titleSmall),
            ),
          if (help.isNotEmpty)
            Padding(
              padding: const EdgeInsets.only(top: 2),
              child: form.prose(context, help, theme.textTheme.bodySmall),
            ),
          const SizedBox(height: 8),
          ...basic,
          if (advanced.isNotEmpty) folded(form.words.moreSettings),
        ],
      ),
    );
  }
}

/// Picks the control for one field, from what its schema says it holds.
class _Control extends StatelessWidget {
  const _Control({
    required this.form,
    required this.scopePath,
    required this.scopeSchema,
    required this.relativeKey,
    required this.path,
    required this.schema,
    required this.hints,
    required this.required,
    super.key,
  });

  final _FormContext form;

  /// The record, group or entry the field is a member of, and its schema:
  /// where its hints and visibility are asked.
  final String scopePath;
  final FieldSchema scopeSchema;

  /// The field's key there: a member, or `owner.member` for a variant's.
  final String relativeKey;
  final String path;
  final FieldSchema schema;
  final FieldHints hints;
  final bool required;

  @override
  Widget build(BuildContext context) {
    final words = form.words;
    final widget = hints.widget;
    final slot = formFieldSlot(
      model: form.model,
      path: path,
      schema: schema,
      hints: hints,
      required: required,
      enabled: form.canEdit(path, schema),
      title: form.titleOf(path, schema),
      help: form.helpOf(path, schema),
      problem: form.problemAt(path),
      note: form.notes[path],
      sensitive:
          form.model.holdsSecret(scopePath, relativeKey, schema, scopeSchema) ||
          isHeldPath(form.model, path),
      toggle: form.toggleOf(path, schema),
    );
    final choices = form.choicesFor?.call(slot);
    final part = partAt(form.model, path);
    // A part standing beside the field is drawn by its holder.
    if (_standsAside(form.model, path)) {
      return SizedBox.shrink(key: form.keyAt('form-field-', path));
    }
    Widget control;
    if (part != null) {
      control = _PartControl(form, path, schema, part.answer, part.schema);
    } else if (schema.isBytes) {
      control = _BytesControl(form, path, schema);
    } else if (schema.variantTag != null) {
      control = _VariantChoice(this);
    } else if (schema.memberArm != null) {
      control = _ArmChoice(form, path, schema);
    } else if (schema.oneOrManyArm case final arrayArm?) {
      final items = arrayArm.items ?? FieldSchema(const {});
      control = _ListOfValues(
        form,
        path,
        schema,
        items,
        choices,
        hints: hints,
        oneOrMany: true,
      );
    } else if (schema.numberArm != null &&
        schema.wordArm != null &&
        form.model.read(path) is! List) {
      control = _NumberOrWord(form, path, schema, hints);
    } else if (schema.hasMembers) {
      control = widget == 'dialog'
          ? _DialogGroup(form, path, schema)
          : _Group(form, path, schema);
    } else if (schema.isList) {
      final items = schema.items ?? FieldSchema(const {});
      control = items.hasMembers
          ? _ListOfGroups(form, slot, items)
          : _ListOfValues(form, path, schema, items, choices, hints: hints);
    } else if (schema.arms.any((arm) => arm.isList) &&
        (form.model.read(path) is List ||
            !schema.arms.any((arm) => !arm.isList))) {
      control = _ReadOnlyListUnion(form, path, schema, hints);
    } else if (schema.isOpenMap) {
      final values = schema.values ?? FieldSchema(const {});
      control = values.hasMembers
          ? _MapOfGroups(form, slot, values)
          : _MapOfValues(form, path, schema, values);
    } else if (schema.isBool && form.unsetChoice && !required) {
      control = _Choice(
        form,
        path,
        schema,
        required,
        values: const [true, false],
        labelOf: (value) =>
            value == true ? words.trueChoice : words.falseChoice,
      );
    } else if (schema.isBool) {
      control = _Switch(form, path, schema, checkbox: widget == 'checkbox');
    } else if (schema.sensitive && schema.readOnly) {
      control = _SecretView(form, path, schema, hints);
    } else if (schema.choices != null) {
      control = widget == 'radio'
          ? _RadioChoice(form, path, schema, required)
          : _Choice(form, path, schema, required);
    } else if (choices != null) {
      control = _Picker(form, path, schema, choices);
    } else if (schema.suggestions case final offered?) {
      control = _Picker(
        form,
        path,
        schema,
        FieldChoices(
          offered,
          open: true,
          labels: {for (final value in offered) value: schema.labelOf(value)},
        ),
      );
    } else if (widget == 'slider' &&
        (schema.isInteger || schema.isNumber) &&
        schema.hasRange) {
      control = _SliderControl(form, path, schema, hints);
    } else {
      control = _TextControl(form, path, schema, hints, required);
    }
    // A box says by itself that it is held; every other control would stand
    // there empty.
    if (control is! _TextControl &&
        control is! _BytesControl &&
        control is! _PartControl) {
      if (isHeldWhole(form.model, path)) {
        control = _HeldWhole(form, path, schema);
      } else if (isHeldCleared(form.model, path)) {
        control = _HeldCleared(form, path, schema, control);
      }
    }
    final Widget shown;
    if (form.frame case final frame?) {
      final title = required ? words.requiredTitle(slot.title) : slot.title;
      final said = [
        FormProse.plain(slot.help),
        ?slot.problem,
        if (slot.note case final note?) FormProse.plain(note),
      ].where((text) => text.isNotEmpty).join('\n');
      shown = frame(
        context,
        slot,
        Semantics(
          container: true,
          label: title,
          hint: said.isEmpty ? null : said,
          child: control,
        ),
      );
    } else if (slot.note case final note?) {
      shown = Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          control,
          Padding(
            padding: const EdgeInsets.only(top: 4, left: 12),
            child: KeyedSubtree(
              key: form.keyAt('form-note-', path),
              child: form.prose(
                context,
                note,
                Theme.of(context).textTheme.bodySmall,
              ),
            ),
          ),
        ],
      );
    } else {
      shown = control;
    }
    // The reason shows on the field it names; what is under it is only
    // disabled.
    final reason = form.unavailable[path];
    final standard = Padding(
      padding: const EdgeInsets.only(bottom: 12),
      child: reason == null ? shown : _Greyed(form, path, reason, shown),
    );
    return form.fieldBuilder?.call(context, slot, standard) ?? standard;
  }
}
