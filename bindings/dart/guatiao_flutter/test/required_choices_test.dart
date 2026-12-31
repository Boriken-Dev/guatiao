// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// A required field says so, wherever its choices come from.
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';

import 'harness.dart';

void main() {
  setUpAll(setUpGuatiao);

  testWidgets('titled controls mark a missing value or too few entries', (
    tester,
  ) async {
    const text = {'type': 'string'};
    const radio = {
      'type': 'string',
      'enum': ['a', 'b'],
    };
    const list = {'type': 'array', 'items': text};
    final group = obj({'name': text});
    final fields = {
      'tags': {...list, 'minItems': 2},
      'rows': {'type': 'array', 'items': group, 'minItems': 1},
      'empty': {...list, 'title': 'Optional entries'},
      'group': group,
      'method': radio,
      'fallback': {...radio, 'default': 'a'},
      'data': {'type': 'bytes'},
      'level': {'type': 'integer', 'minimum': 0, 'maximum': 9},
      'env': {
        'type': 'object',
        'additionalProperties': text,
        'minProperties': 1,
      },
      'extra': {'type': 'object', 'additionalProperties': text},
    };
    final model = await show(
      tester,
      {...obj(fields), 'required': fields.keys.toList()},
      form: {
        'fields': {
          'method': {'widget': 'radio'},
          'fallback': {'widget': 'radio'},
          'level': {'widget': 'slider'},
        },
      },
      value: {
        'tags': ['one'],
        'empty': <String>[],
        'group': <String, Object?>{},
        'extra': <String, Object?>{},
      },
    );
    await tester.pumpAndSettle();
    const marked = ['Tags', 'Rows', 'Method', 'Data', 'Level', 'Env'];
    expect(
      model.check().keys,
      unorderedEquals(['tags', 'rows', 'method', 'data', 'level', 'env']),
    );
    for (final title in marked) {
      expect(find.text('$title (required)'), findsOneWidget);
    }
    for (final title in ['Group', 'Optional entries', 'Fallback', 'Extra']) {
      expect(find.text(title), findsOneWidget);
      expect(find.text('$title (required)'), findsNothing);
    }
    model.addToList('tags', 'two');
    model.addToList('rows', {'name': 'first'});
    model.setValue('method', 'a');
    model.setValue('data', Uint8List.fromList([1]));
    model.setValue('level', 3);
    model.addToMap('env', 'HOME', '/h');
    await tester.pumpAndSettle();
    expect(model.check(), isEmpty);
    for (final title in marked) {
      expect(find.text(title), findsOneWidget);
      expect(find.text('$title (required)'), findsNothing);
    }
  });

  testWidgets('a required field with choices from the app says so', (
    tester,
  ) async {
    Map<String, Object?> named(String title) => {
      'type': 'string',
      'title': title,
    };
    await show(
      tester,
      {
        ...obj({
          'closed': named('Closed'),
          'open': named('Open'),
          'offered': {
            ...named('Offered'),
            'examples': ['a'],
          },
          'optional': named('Optional'),
        }),
        'required': ['closed', 'open', 'offered'],
      },
      choicesFor: (slot) => slot.path == 'offered'
          ? null
          : FieldChoices(const ['a', 'b'], open: slot.path == 'open'),
      unavailableChoices: {
        'open': {'b': 'Not yours'},
      },
    );
    for (final title in ['Closed', 'Open', 'Offered']) {
      expect(find.text('$title (required)'), findsOneWidget);
    }
    expect(find.text('Optional'), findsOneWidget);
    // Refusing what is typed keeps the mark.
    await tester.enterText(textIn('open'), 'b');
    await tester.pumpAndSettle();
    expect(find.text('Not yours'), findsOneWidget);
    expect(find.text('Open (required)'), findsOneWidget);
  });
}
