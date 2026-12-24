// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import 'dart:convert';

import 'package:flutter/foundation.dart' show setEquals;
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:guatiao/guatiao.dart' as guatiao;
import 'package:guatiao_intake/guatiao_intake.dart' as intake;
import 'package:material_ui/material_ui.dart';

import 'field_schema.dart';
import 'form_model.dart';
import 'paths.dart';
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
/// problem, which [slot] holds.
typedef FieldFrame = Widget Function(
  BuildContext context,
  FormFieldSlot slot,
  Widget control,
);

/// Hears Enter pressed in the one-line field at [path].
typedef FieldSubmitted = void Function(String path);

/// One field as the form draws it, for an app's [FieldBuilder],
/// [FieldFrame] and [ChoicesFor]: what it is, how it is shown now, and
/// its value, read and set through the model.
///
/// A secret's slot says whether one is held ([isHeld]) and gives no value:
/// [value] and [text] are `null`.
class FormFieldSlot {
  FormFieldSlot._({
    required this.model,
    required this.path,
    required this.schema,
    required this.hints,
    required this.required,
    required this.enabled,
    required this.title,
    required this.help,
    required this.problem,
    required this.note,
    required this.sensitive,
  });

  final FormModel model;

  /// The field's path, in guatiao_intake's grammar.
  final String path;
  final FieldSchema schema;

  /// The form's hints for it: `widget`, `placeholder`, `unit`.
  final FieldHints hints;
  final bool required;

  /// Whether a person may change it now.
  final bool enabled;

  /// What it is called and how it is explained: the app's words for it
  /// ([FormWords.textOf]), else its schema's.
  final String title;
  final String help;

  /// What is wrong with it (the host's problem, else the model's issue),
  /// and the app's note on it; `null` when there is none.
  final String? problem;
  final String? note;

  /// Whether it is a secret, by its schema or its form.
  final bool sensitive;

  /// The `format` it names, or its entries' for a list.
  String? get format =>
      schema.format ??
      schema.items?.format ??
      schema.oneOrManyArm?.items?.format;

  /// The form's `widget` for it.
  String? get widget => hints.widget;

  /// Whether anything is held or typed there.
  bool get isHeld => model.holds(path);

  /// What it holds as plain Dart, `guatiao.absent` when nothing; `null`
  /// for a secret.
  Object? get value => sensitive ? null : model.read(path);

  /// What its text box shows; `null` for a secret.
  String? get text => sensitive ? null : model.text(path);

  /// Sets it to [value], as [FormModel.setValue] does.
  void setValue(Object? value) => model.setValue(path, value);

  /// Sets it from [text], read as its kind, as [FormModel.setText] does.
  void setText(String? text) => model.setText(path, text, at: schema);

  /// Clears it.
  void remove() => model.remove(path);

  /// The object the field is a member of (an entry's list or map), as it
  /// stands now: a read-only view of the value, not a copy; `null` when
  /// nothing holds it yet.
  guatiao.Ref? get holder => intake.at(model.tree, _ownerOf(path));

  /// The whole record as it stands now, a read-only view of the value.
  guatiao.Ref get root {
    final tree = model.tree;
    return guatiao.Ref.borrowedFrom(tree, tree.requireNode);
  }

  @override
  String toString() => 'FormFieldSlot($path)';
}

/// The path of what holds [path]: `''` for a member of the record.
String _ownerOf(String path) {
  final steps = parsePath(path);
  var owner = '';
  for (final step in steps.take(steps.length - 1)) {
    owner = switch (step) {
      KeyStep(:final key) => memberPath(owner, key),
      PositionStep(:final position) => entryPath(owner, position),
    };
  }
  return owner;
}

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
    this.frame,
    this.unsetChoice = false,
    this.onSubmitted,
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

  /// Draws each field's title, help, note and problem around its control,
  /// which is then drawn bare. A screen reader hears them once, from the
  /// control: what the frame draws of them is seen, not heard.
  final FieldFrame? frame;

  /// `true` draws an optional boolean as a choice of on, off or not set,
  /// for when a value not given means something of its own.
  final bool unsetChoice;

  /// Hears Enter in a one-line field; a text area takes Enter as a new
  /// line, and the box adding an entry adds it.
  final FieldSubmitted? onSubmitted;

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
        frame: frame,
        unsetChoice: unsetChoice,
        onSubmitted: onSubmitted,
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
    required this.frame,
    required this.unsetChoice,
    required this.onSubmitted,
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
  final FieldFrame? frame;
  final bool unsetChoice;
  final FieldSubmitted? onSubmitted;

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

  /// Whether a person may change [path] now.
  bool canEdit(String path, FieldSchema schema) =>
      enabled && !schema.readOnly && unavailableReason(path) == null;
}

/// The members of what is at [path]: the record, a group, an entry.
class _Fields extends StatelessWidget {
  const _Fields({required this.form, required this.path, required this.schema});

  final _FormContext form;
  final String path;
  final FieldSchema schema;

  @override
  Widget build(BuildContext context) {
    final model = form.model;
    final children = <Widget>[];
    for (final group in model.layout(path, schema)) {
      final basic = <Widget>[];
      final advanced = <Widget>[];
      var advancedProblem = false;
      for (final key in group.fields) {
        if (!model.isVisible(path, key, schema)) continue;
        final field = schema.member(key);
        if (field == null) continue;
        final full = memberPath(path, key);
        final control = _Control(
          key: ValueKey('form-control-$full'),
          form: form,
          scopePath: path,
          scopeSchema: schema,
          relativeKey: key,
          path: full,
          schema: field,
          hints: model.hints(path, key, schema),
          required: schema.requiredKeys.contains(key),
        );
        if (field.advanced) {
          advanced.add(control);
          advancedProblem = advancedProblem || form.hasProblemIn(full);
        } else {
          basic.add(control);
        }
      }
      if (basic.isEmpty && advanced.isEmpty) continue;
      children.add(
        _Section(
          words: model.words,
          id: path.isEmpty ? group.id : '$path/${group.id}',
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
    required this.words,
    required this.id,
    required this.title,
    required this.help,
    required this.basic,
    required this.advanced,
    required this.showAdvanced,
  });

  final FormWords words;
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
      subtitle: basic.isEmpty && help.isNotEmpty ? Text(help) : null,
      childrenPadding: const EdgeInsets.only(bottom: 8),
      children: advanced,
    );
    if (basic.isEmpty) {
      return folded(title.isEmpty ? words.moreSettings : title);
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
              child: Text(help, style: theme.textTheme.bodySmall),
            ),
          const SizedBox(height: 8),
          ...basic,
          if (advanced.isNotEmpty) folded(words.moreSettings),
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
    final slot = FormFieldSlot._(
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
          schema.sensitive ||
          schema.items?.sensitive == true ||
          schema.arms.any(
            (arm) => arm.sensitive || arm.items?.sensitive == true,
          ) ||
          widget == 'password',
    );
    final choices = form.choicesFor?.call(slot);
    final Widget control;
    if (schema.isBytes) {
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
          ? _ListOfGroups(form, path, schema, items)
          : _ListOfValues(form, path, schema, items, choices, hints: hints);
    } else if (schema.arms.any((arm) => arm.isList) &&
        (form.model.read(path) is List ||
            !schema.arms.any((arm) => !arm.isList))) {
      control = _ReadOnlyListUnion(form, path, schema, hints);
    } else if (schema.isOpenMap) {
      final values = schema.values ?? FieldSchema(const {});
      control = values.hasMembers
          ? _MapOfGroups(form, path, schema, values)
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
    final Widget shown;
    if (form.frame case final frame?) {
      final title = required ? words.requiredTitle(slot.title) : slot.title;
      final said = [
        slot.help,
        ?slot.problem,
        ?slot.note,
      ].where((text) => text.isNotEmpty).join('\n');
      // The bare control is heard with all the field's texts, so the
      // frame's drawing of them is left out of what a screen reader hears.
      shown = _FrameSemantics(
        heard: {slot.title, title, slot.help, ?slot.problem, ?slot.note},
        child: frame(
          context,
          slot,
          Semantics(
            container: true,
            label: title,
            hint: said.isEmpty ? null : said,
            child: control,
          ),
        ),
      );
    } else if (slot.note case final note?) {
      shown = Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          control,
          Padding(
            padding: const EdgeInsets.only(top: 4, left: 12),
            child: Text(
              note,
              key: Key('form-note-$path'),
              style: Theme.of(context).textTheme.bodySmall,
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
      child: reason == null ? shown : _Greyed(path, reason, shown),
    );
    return form.fieldBuilder?.call(context, slot, standard) ?? standard;
  }
}

/// A frame around a bare control: a text it draws that says one of the
/// field's own ([heard]) is left out of the semantics tree, as the
/// control carries it; whatever else it draws is heard as usual.
class _FrameSemantics extends SingleChildRenderObjectWidget {
  const _FrameSemantics({required this.heard, required super.child});

  final Set<String> heard;

  @override
  _RenderFrameSemantics createRenderObject(BuildContext context) =>
      _RenderFrameSemantics(heard);

  @override
  void updateRenderObject(
    BuildContext context,
    _RenderFrameSemantics renderObject,
  ) {
    renderObject.heard = heard;
  }
}

class _RenderFrameSemantics extends RenderProxyBox {
  _RenderFrameSemantics(this._heard);

  Set<String> _heard;

  set heard(Set<String> heard) {
    if (setEquals(heard, _heard)) return;
    _heard = heard;
    markNeedsSemanticsUpdate();
  }

  // Presents the nearest descendants that have semantics of their own as
  // this node's children, passing over a plain text that repeats one of
  // the field's. Each is reached through its real parents, which place it.
  @override
  void visitChildrenForSemantics(RenderObjectVisitor visitor) {
    void walk(RenderObject node) {
      if (node is RenderParagraph && _heard.contains(node.text.toPlainText())) {
        return;
      }
      final config = SemanticsConfiguration();
      node.describeSemanticsConfiguration(config);
      if (config.isSemanticBoundary || config.hasBeenAnnotated) {
        visitor(node);
        return;
      }
      node.visitChildrenForSemantics(walk);
    }

    final only = child;
    if (only != null) walk(only);
  }
}
