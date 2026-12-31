// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

/// Words naming every field that holds nothing `Nada`, but `other`.
class Nada extends FormWords {
  const Nada();

  @override
  FieldText? textOf(String path, String fieldPath, FieldSchema field) =>
      path == 'other' ? null : const FieldText(unset: 'Nada');
}

/// Words that name titles only, leaving the form's words for an unset field.
class TitlesOnly extends FormWords {
  const TitlesOnly();

  @override
  FieldText? textOf(String path, String fieldPath, FieldSchema field) =>
      FieldText(title: 'T $path');
}

final everything = obj({
  'mode': {
    'type': 'string',
    'enum': ['a', 'b'],
  },
  'level': {
    'type': 'string',
    'enum': ['low', 'high'],
    'default': 'low',
  },
  'radio': {
    'type': 'string',
    'enum': ['x', 'y'],
  },
  'city': {'type': 'string', 'format': 'city'},
  'town': {'type': 'string', 'format': 'town', 'default': 'ponce'},
  'on': {'type': 'boolean'},
  'proxy': {
    'anyOf': [
      {
        'type': 'string',
        'enum': ['auto'],
      },
      obj({
        'host': {'type': 'string'},
      }),
    ],
  },
  'auth': {
    'x-variant-tag': 'kind',
    'oneOf': [
      obj({
        'kind': {'const': 'none'},
      }),
      obj({
        'kind': {'const': 'token'},
      }),
    ],
  },
  'targets': {
    'anyOf': [
      {'type': 'string'},
      {
        'type': 'array',
        'items': {'type': 'string'},
      },
    ],
  },
  'pairs': {
    'anyOf': [
      {
        'type': 'array',
        'items': {'type': 'string'},
      },
      {
        'type': 'array',
        'items': {'type': 'integer'},
      },
    ],
  },
  'key': {'type': 'string', 'x-sensitive': true, 'readOnly': true},
  'port': {'type': 'integer', 'default': 5},
  'limit': {
    'anyOf': [
      {'type': 'integer'},
      {
        'type': 'string',
        'enum': ['unlimited'],
      },
    ],
    'default': 10,
  },
  'blob': {'type': 'bytes'},
  'other': {'type': 'integer', 'default': 7},
});

final form = {
  'sections': [
    {
      'id': 'main',
      'fields': [
        'mode',
        'level',
        'radio',
        'city',
        'town',
        'on',
        'proxy',
        'auth',
        'targets',
        'pairs',
        'key',
        'port',
        'limit',
        'blob',
        'other',
      ],
    },
  ],
  'fields': {
    'radio': {'widget': 'radio'},
  },
};

FieldChoices? places(FormFieldSlot slot) => switch (slot.format) {
  'city' => const FieldChoices(['ponce', 'mayaguez']),
  'town' => const FieldChoices(['ponce'], open: true),
  _ => null,
};

/// The hint each text box shows, by its field's path.
String? hintOf(WidgetTester tester, String path) => tester
    .widget<TextField>(
      find.descendant(
        of: field(path),
        matching: find.byType(TextField),
        matchRoot: true,
      ),
    )
    .decoration
    ?.hintText;

/// What a dropdown at [path] shows chosen.
Finder shownIn(String path, String text) =>
    find.descendant(of: field(path), matching: find.text(text));

void main() {
  setUpAll(setUpGuatiao);

  testWidgets('names every field holding nothing as the app says', (
    tester,
  ) async {
    await show(
      tester,
      everything,
      form: form,
      words: const Nada(),
      choicesFor: places,
      unsetChoice: (_) => true,
    );
    for (final path in [
      'mode',
      'level',
      'radio',
      'city',
      'on',
      'proxy',
      'auth',
      'targets',
      'pairs',
      'blob',
    ]) {
      expect(shownIn(path, 'Nada'), findsWidgets, reason: path);
    }
    for (final path in ['town', 'key', 'port', 'limit']) {
      expect(hintOf(tester, path), 'Nada', reason: path);
    }
    expect(find.text('Not set'), findsNothing);
    expect(find.text('None'), findsNothing);
    expect(find.text('Empty'), findsNothing);
    // Only the field the app names nothing for keeps the form's words.
    expect(find.textContaining('Default'), findsOneWidget);
    expect(hintOf(tester, 'other'), 'Default: 7');
  });

  testWidgets('names a choice\'s empty entry in its list too', (tester) async {
    await show(tester, everything, form: form, words: const Nada());
    await tester.tap(field('mode'));
    await tester.pumpAndSettle();
    expect(find.text('Nada'), findsWidgets);
    expect(find.text('Not set'), findsNothing);
  });

  testWidgets('a box with no default shows no hint', (tester) async {
    await show(
      tester,
      obj({
        'name': {'type': 'string'},
      }),
      words: const Nada(),
    );
    expect(hintOf(tester, 'name'), isNull);
  });

  testWidgets('null keeps the form\'s words', (tester) async {
    await show(
      tester,
      everything,
      form: form,
      words: const TitlesOnly(),
      choicesFor: places,
      unsetChoice: (_) => true,
    );
    expect(shownIn('mode', 'Not set'), findsWidgets);
    expect(shownIn('level', 'Default: low'), findsWidgets);
    expect(shownIn('city', 'None'), findsWidgets);
    expect(shownIn('on', 'Not set'), findsWidgets);
    expect(shownIn('proxy', 'Default'), findsWidgets);
    expect(shownIn('auth', 'Not set'), findsWidgets);
    expect(shownIn('pairs', 'Not set'), findsWidgets);
    expect(shownIn('blob', 'Empty'), findsWidgets);
    expect(hintOf(tester, 'key'), 'Not set');
    expect(hintOf(tester, 'port'), 'Default: 5');
    expect(hintOf(tester, 'limit'), 'Default: 10');
    expect(hintOf(tester, 'town'), 'Default: ponce');
  });

  testWidgets('a field holding something shows it, not the word', (
    tester,
  ) async {
    await show(
      tester,
      everything,
      form: form,
      words: const Nada(),
      value: {
        'mode': 'a',
        'blob': Uint8List.fromList([1, 2]),
        'port': 6,
      },
    );
    expect(shownIn('mode', 'a'), findsWidgets);
    expect(shownIn('blob', 'Nada'), findsNothing);
    expect(tester.widget<EditableText>(textIn('port')).controller.text, '6');
  });
}
