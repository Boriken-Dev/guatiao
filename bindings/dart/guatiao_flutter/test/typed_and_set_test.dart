// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/// What the app sets while the person types: every kind of text box shows
/// it, and leaves alone what is only half typed.
library;

import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

final _boxes = obj({
  'name': {'type': 'string'},
  'ratio': {'type': 'number'},
  'city': {
    'type': 'string',
    'examples': ['ponce', 'caguas'],
  },
  'limit': {
    'anyOf': [
      {'type': 'integer'},
      {
        'type': 'string',
        'enum': ['none'],
      },
    ],
  },
  'labels': {
    'type': 'object',
    'additionalProperties': {'type': 'string'},
  },
});

/// Each kind of box: its path, what is typed and what the app sets.
const _cases = [
  ('name', 'ana@host', 'host'),
  ('ratio', '15', 2.5),
  ('city', 'ponce ', 'ponce'),
  ('limit', '15', 7),
  ('labels.a', 'typed', 'set'),
];

Finder _box(String path) => find.descendant(
  of: find.byType(IntakeFormView),
  matching: find.byWidgetPredicate(
    (w) => w is EditableText && identical(w.controller, _controllers[path]),
  ),
);

final _controllers = <String, TextEditingController>{};

/// Finds each box by what it shows first: a distinct text a field.
Future<FormModel> _show(WidgetTester tester) async {
  final m = await show(
    tester,
    _boxes,
    value: {
      'name': 'n0',
      'ratio': 1,
      'city': 'c0',
      'limit': 3,
      'labels': {'a': 'l0'},
    },
  );
  final firsts = {
    'n0': 'name',
    '1': 'ratio',
    'c0': 'city',
    '3': 'limit',
    'l0': 'labels.a',
  };
  _controllers.clear();
  for (final box in tester.widgetList<EditableText>(
    find.byType(EditableText),
  )) {
    final path = firsts[box.controller.text];
    if (path != null) _controllers[path] = box.controller;
  }
  expect(_controllers.keys.toSet(), firsts.values.toSet());
  return m;
}

String _shown(String path) => _controllers[path]!.text;

void main() {
  setUpAll(setUpGuatiao);

  for (final (path, typed, set) in _cases) {
    testWidgets('$path shows what the app sets before the next frame', (
      tester,
    ) async {
      final m = await _show(tester);
      await tester.enterText(_box(path), typed);
      m.setValue(path, set);
      await tester.pump();
      expect(m.read(path), set);
      expect(_shown(path), '$set');
    });

    testWidgets('$path shows what a listener sets in answer', (tester) async {
      final m = await _show(tester);
      var answered = false;
      m.addListener(() {
        if (answered) return;
        answered = true;
        m.setValue(path, set);
      });
      await tester.enterText(_box(path), typed);
      await tester.pump();
      expect(m.read(path), set);
      expect(_shown(path), '$set');
    });
  }

  testWidgets('a listener that clears the field clears its box', (
    tester,
  ) async {
    final m = await _show(tester);
    m.addListener(() {
      if (m.holds('name')) m.remove('name');
    });
    await tester.enterText(_box('name'), 'user:hunter2@host');
    await tester.pump();
    expect(m.holds('name'), isFalse);
    expect(_shown('name'), '');
  });

  testWidgets('a text half typed stays as it was typed', (tester) async {
    final m = await _show(tester);
    for (final (path, texts) in [
      ('ratio', ['1.', '1.0', '01', '-', '1e']),
      ('limit', ['0', '07']),
    ]) {
      for (final text in texts) {
        await tester.enterText(_box(path), text);
        await tester.pump();
        expect(_shown(path), text);
        m.setValue('name', 'other $text');
        await tester.pump();
        expect(_shown(path), text, reason: 'another field changed');
      }
    }
  });

  testWidgets('the caret stays where it was', (tester) async {
    final m = await _show(tester);
    m.addListener(() {
      final held = m.read('name');
      if (held is String && held != held.toUpperCase()) {
        m.setValue('name', held.toUpperCase());
      }
    });
    await tester.showKeyboard(_box('name'));
    tester.testTextInput.updateEditingValue(
      const TextEditingValue(
        text: 'abcd',
        selection: TextSelection.collapsed(offset: 2),
      ),
    );
    await tester.pump();
    expect(_shown('name'), 'ABCD');
    expect(_controllers['name']!.selection.baseOffset, 2);
  });
}
