// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

export 'support.dart';

Map<String, Object?> obj(Map<String, Object?> props) => {
  'type': 'object',
  'properties': props,
};

Future<FormModel> show(
  WidgetTester tester,
  Map<String, Object?> schema, {
  Map<String, Object?>? form,
  Object? value,
  Map<String, String> problems = const {},
  Map<String, String> unavailable = const {},
  Map<String, Map<Object, String>> unavailableChoices = const {},
  PickBytes? onPickBytes,
  PickPath? onPickPath,
  SaveBytes? onSaveBytes,
  bool enabled = true,
  ChoicesFor? choicesFor,
  FormWords words = const FormWords(),
  Map<String, String> notes = const {},
  FieldBuilder? fieldBuilder,
  EntryBuilder? entryBuilder,
  FieldFrame? frame,
  FieldFramed? framed,
  UnsetChoice? unsetChoice,
  FieldSubmitted? onSubmitted,
  EntryAdded? onAdded,
  FormProseBuilder? prose,
  Iterable<String> held = const [],
  PartFor? partFor,
  CopySecret? copySecret,
  ThemeData? theme,
}) async {
  final model = FormModel(
    schema: schema,
    form: form,
    value: value,
    words: words,
    held: held,
    partFor: partFor,
  );
  addTearDown(model.dispose);
  tester.view.physicalSize = const Size(900, 3000);
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  await tester.pumpWidget(
    MaterialApp(
      theme: theme,
      home: Scaffold(
        body: SingleChildScrollView(
          child: IntakeFormView(
            model: model,
            problems: problems,
            unavailable: unavailable,
            unavailableChoices: unavailableChoices,
            onPickBytes: onPickBytes,
            onPickPath: onPickPath,
            onSaveBytes: onSaveBytes,
            enabled: enabled,
            choicesFor: choicesFor,
            notes: notes,
            fieldBuilder: fieldBuilder,
            entryBuilder: entryBuilder,
            frame: frame,
            framed: framed,
            unsetChoice: unsetChoice,
            onSubmitted: onSubmitted,
            onAdded: onAdded,
            prose: prose,
            copySecret: copySecret,
          ),
        ),
      ),
    ),
  );
  return model;
}

Finder field(String path) => find.byKey(Key('form-field-$path'));
Finder textIn(String path) =>
    find.descendant(of: field(path), matching: find.byType(EditableText));

/// Every text the tree of widgets holds, and every one of the semantics.
Set<String> shownTexts(WidgetTester tester) {
  final out = <String>{};
  void add(String? text) {
    if (text != null && text.isNotEmpty) out.add(text);
  }

  for (final element
      in find.byWidgetPredicate((_) => true, skipOffstage: false).evaluate()) {
    switch (element.widget) {
      case Text(:final data, :final textSpan):
        add(data);
        add(textSpan?.toPlainText());
      case RichText(:final text):
        add(text.toPlainText(includeSemanticsLabels: false));
      case Tooltip(:final message):
        add(message);
      case IconButton(:final tooltip):
        add(tooltip);
      case InputChip(:final tooltip, :final deleteButtonTooltipMessage):
        add(tooltip);
        add(deleteButtonTooltipMessage);
      case ActionChip(:final tooltip):
        add(tooltip);
      case InputDecorator(:final decoration):
        add(decoration.labelText);
        add(decoration.helperText);
        add(decoration.hintText);
        add(decoration.errorText);
        add(decoration.suffixText);
      case EditableText(:final controller, :final obscureText):
        if (!obscureText) add(controller.text);
    }
  }
  for (final node in find.semantics.byPredicate((_) => true).evaluate()) {
    final data = node.getSemanticsData();
    add(data.label);
    add(data.value);
    add(data.hint);
    add(data.tooltip);
    add(data.increasedValue);
    add(data.decreasedValue);
  }
  return out;
}

/// The texts of [texts] with a letter outside a mark, the framework's own
/// words ([theirs]) aside.
List<String> unmarked(Set<String> texts, Set<String> theirs) {
  final mark = RegExp('«[^«»]*»');
  final letter = RegExp(r'\p{L}', unicode: true);
  return [
    for (final text in texts)
      if (() {
        var left = text;
        // Longest first: one of them is another's beginning.
        for (final own in [
          ...theirs,
        ]..sort((a, b) => b.length.compareTo(a.length))) {
          left = left.replaceAll(own, '');
        }
        while (mark.hasMatch(left)) {
          left = left.replaceAll(mark, '');
        }
        return letter.hasMatch(left);
      }())
        text,
  ];
}

/// What the framework itself says around a form.
Set<String> frameworkTexts(WidgetTester tester) {
  final localizations = MaterialLocalizations.of(
    tester.element(find.byType(IntakeFormView).first),
  );
  return {
    localizations.collapsedIconTapHint,
    localizations.expandedIconTapHint,
    localizations.collapsedHint,
    localizations.expandedHint,
    localizations.expansionTileCollapsedHint,
    localizations.expansionTileExpandedHint,
    localizations.expansionTileCollapsedTapHint,
    localizations.expansionTileExpandedTapHint,
    localizations.modalBarrierDismissLabel,
    localizations.menuDismissLabel,
    localizations.popupMenuLabel,
    localizations.dialogLabel,
    localizations.alertDialogLabel,
  };
}
