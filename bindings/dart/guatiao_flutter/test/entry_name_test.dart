// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// An entry's name from the app's words.
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

const _text = {'type': 'string'};

final _schema = obj({
  'sources': {
    'type': 'array',
    'items': obj({'name': _text}),
  },
  'named': {
    'type': 'object',
    'additionalProperties': obj({'name': _text}),
  },
  'env': {'type': 'object', 'additionalProperties': _text},
  'tags': {'type': 'array', 'items': _text},
});

const _value = {
  'sources': [
    {'name': 'first'},
    {'name': 'second'},
  ],
  'named': {'k': <String, Object?>{}},
  'env': {'PATH': '/bin'},
  'tags': ['x'],
};

/// Names a source by what it holds, and each other entry after its list.
class _Words extends FormWords {
  _Words(this.asked);

  final Map<String, String> asked;
  late FormModel model;

  @override
  String? entryOf(String path, String fieldPath, FieldSchema field) {
    asked[path] = '$fieldPath ${field.types.join()}';
    if (fieldPath == 'sources') return 'Source ${model.read('$path.name')}';
    return 'the $fieldPath one';
  }
}

void main() {
  setUpAll(setUpGuatiao);

  testWidgets('the words name an entry wherever it is named', (tester) async {
    final asked = <String, String>{};
    final words = _Words(asked);
    final slots = <String>[];
    final model = FormModel(schema: _schema, value: _value);
    addTearDown(model.dispose);
    words.model = model;
    tester.view.physicalSize = const Size(900, 3000);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: SingleChildScrollView(
            child: IntakeFormView(
              model: model,
              words: words,
              entryBuilder: (context, slot, child) {
                slots.add(slot.title);
                return child;
              },
            ),
          ),
        ),
      ),
    );
    await tester.pump();

    expect(asked, {
      'sources[0]': 'sources object',
      'sources[1]': 'sources object',
      'named[k]': 'named object',
      'env[PATH]': 'env string',
      'tags[0]': 'tags string',
    });
    expect(slots, containsAll(['Source first', 'the named one']));
    expect(find.text('Source second'), findsOneWidget);
    expect(find.byTooltip('Remove Source first'), findsOneWidget);
    expect(find.byTooltip('Move Source first down'), findsOneWidget);
    expect(find.byTooltip('Move Source second up'), findsOneWidget);
    expect(find.text('the env one'), findsOneWidget);
    expect(find.byTooltip('Remove the env one'), findsOneWidget);
    // A chip still shows its value.
    expect(find.widgetWithText(InputChip, 'x'), findsOneWidget);
    expect(find.byTooltip('Remove the tags one'), findsOneWidget);

    await tester.enterText(textIn('sources[0].name'), 'other');
    await tester.pump();
    expect(find.text('Source other'), findsOneWidget);
    expect(find.byTooltip('Remove Source other'), findsOneWidget);
  });

  testWidgets('a problem on top names an entry by the words', (tester) async {
    for (final named in [true, false]) {
      final words = _Words({});
      final model = FormModel(schema: _schema, value: _value);
      addTearDown(model.dispose);
      words.model = model;
      await tester.pumpWidget(
        MaterialApp(
          key: UniqueKey(),
          home: Scaffold(
            body: SingleChildScrollView(
              child: IntakeFormView(
                model: model,
                words: named ? words : const FormWords(),
                // Nothing is drawn at the path, so the list says it.
                problems: const {'sources[1].gone': 'taken'},
              ),
            ),
          ),
        ),
      );
      await tester.pump();
      expect(
        shownTexts(tester).where((text) => text.contains('taken')),
        contains(contains(named ? 'Source second' : '2')),
        reason: '$named',
      );
    }
  });
}
