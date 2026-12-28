// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import 'package:flutter_test/flutter_test.dart';

import 'harness.dart';

const none = {'type': 'null'};

/// Fields the schema requires and lets be null, one of each kind.
final nullable = <String, Map<String, Object?>>{
  'count': {
    'type': ['integer', 'null'],
  },
  'name': {
    'type': ['string', 'null'],
  },
  'token': {
    'type': ['string', 'null'],
    'x-sensitive': true,
  },
  'on': {
    'type': ['boolean', 'null'],
  },
  'mode': {
    'anyOf': [
      {
        'type': 'string',
        'enum': ['a', 'b'],
      },
      none,
    ],
  },
  'list': {
    'type': ['array', 'null'],
    'items': {'type': 'string'},
  },
  'map': {
    'type': ['object', 'null'],
    'additionalProperties': {'type': 'string'},
  },
  'any': {},
  'group': {
    'anyOf': [
      {
        'type': 'object',
        'properties': {
          'inner': {'type': 'string'},
        },
      },
      none,
    ],
  },
};

final record = {...obj(nullable), 'required': nullable.keys.toList()};

final nothing = {for (final key in nullable.keys) key: null};

void main() {
  setUpAll(setUpGuatiao);

  for (final (name, value) in [('no value', null), ('nulls', nothing)]) {
    testWidgets('a form opened with $name shows unset and writes null', (
      tester,
    ) async {
      final model = await show(tester, record, value: value);

      expect(model.value(), nothing);
      expect(model.shownValue(), nothing);
      expect(model.check(), isEmpty);
      for (final key in nullable.keys) {
        expect(model.holds(key), isFalse, reason: key);
        // A field of any kind holds a null it was given as a value of it.
        final written = key == 'any' && value != null;
        expect(model.text(key), written ? 'null' : isNull, reason: key);
      }
      expect(find.textContaining('(required)'), findsNothing);
      expect(find.textContaining('Set'), findsNothing);
    });
  }

  testWidgets('a field emptied again is written as null', (tester) async {
    final model = await show(tester, record);

    await tester.enterText(textIn('count'), '3');
    await tester.enterText(textIn('name'), 'x');
    expect(model.value(), {...nothing, 'count': 3, 'name': 'x'});

    await tester.enterText(textIn('count'), '');
    await tester.enterText(textIn('name'), '');
    expect(model.value(), nothing);
    expect(model.check(), isEmpty);

    model.setValue('mode', 'a');
    model.remove('mode');
    expect(model.value(), nothing);
  });

  testWidgets('text that does not read is not written as null', (tester) async {
    final model = await show(tester, record);

    await tester.enterText(textIn('count'), 'many');

    final issues = <String, String>{};
    expect(model.value(issues: issues), {...nothing}..remove('count'));
    expect(issues.keys, ['count']);
    expect(model.check().keys, ['count']);
  });

  testWidgets('a group and a list entry write their own members', (
    tester,
  ) async {
    final row = {
      ...obj({
        'note': {
          'type': ['string', 'null'],
        },
        'n': {'type': 'integer'},
      }),
      'required': ['note', 'n'],
    };
    final model = await show(
      tester,
      {
        ...obj({
          'here': row,
          'rows': {'type': 'array', 'items': row},
          'away': row,
        }),
      },
      value: {
        'here': {'n': 1},
        'rows': [
          {'n': 2},
        ],
      },
    );

    expect(model.value(), {
      'here': {'n': 1, 'note': null},
      'rows': [
        {'n': 2, 'note': null},
      ],
    });
  });

  testWidgets('a field of a variant arm is written as null', (tester) async {
    final model = await show(
      tester,
      obj({
        'auth': {
          'type': 'object',
          'x-variant-tag': 'kind',
          'oneOf': [
            {
              ...obj({
                'kind': {'const': 'token'},
                'note': {
                  'type': ['string', 'null'],
                },
              }),
              'required': ['kind', 'note'],
            },
          ],
        },
      }),
      value: {
        'auth': {'kind': 'token'},
      },
    );

    const written = {
      'auth': {'kind': 'token', 'note': null},
    };
    expect(model.value(), written);
    expect(model.check(), isEmpty);
  });

  testWidgets('no object is made to hold a null', (tester) async {
    final row = {
      ...obj({
        'note': {
          'type': ['string', 'null'],
        },
      }),
      'required': ['note'],
    };
    final model = await show(
      tester,
      obj({
        'rows': {
          'type': 'array',
          'items': {
            'anyOf': [row, none],
          },
        },
        'away': row,
      }),
      value: {
        'rows': [null, <String, Object?>{}],
      },
    );

    const held = {
      'rows': [
        null,
        {'note': null},
      ],
    };
    expect(model.value(), held);
    expect(model.shownValue(), held);
  });

  testWidgets('a field not shown is written only in the whole value', (
    tester,
  ) async {
    final model = await show(
      tester,
      {
        ...obj({
          'on': {'type': 'boolean'},
          'note': {
            'type': ['string', 'null'],
          },
        }),
        'required': ['note'],
      },
      form: {
        'fields': {
          'note': {
            'visibleWhen': {'field': 'on', 'equals': true},
          },
        },
      },
      value: {'on': false},
    );

    expect(model.value(), {'on': false, 'note': null});
    expect(model.shownValue(), {'on': false});
  });

  testWidgets('a default or a schema without null still asks', (tester) async {
    final model = await show(tester, {
      ...obj({
        'plain': {'type': 'integer'},
        'port': {
          'type': ['integer', 'null'],
          'default': 5,
        },
        'free': {
          'type': ['integer', 'null'],
        },
      }),
      'required': ['plain', 'port'],
    });

    expect(model.value(), isEmpty);
    expect(model.check().keys, ['plain']);
  });
}
