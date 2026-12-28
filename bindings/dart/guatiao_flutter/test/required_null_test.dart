// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';

import 'harness.dart';

const none = {'type': 'null'};

const mode = {
  'anyOf': [
    {
      'type': 'string',
      'enum': ['a', 'b'],
    },
    none,
  ],
};

/// What the dropdown at [path] shows chosen.
Finder shownIn(String path, String text) =>
    find.descendant(of: field(path), matching: find.text(text));

Future<void> pick(WidgetTester tester, String path, String choice) async {
  await tester.tap(field(path));
  await tester.pumpAndSettle();
  await tester.tap(find.text(choice).last);
  await tester.pumpAndSettle();
}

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

  testWidgets('a field of a variant arm may be left unset', (tester) async {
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
                'id': {'type': 'string'},
                'note': {
                  'type': ['string', 'null'],
                },
                'mode': mode,
              }),
              'required': ['kind', 'id', 'note', 'mode'],
            },
          ],
        },
      }),
      value: {
        'auth': {'kind': 'token', 'id': 'i'},
      },
    );

    const written = {
      'auth': {'kind': 'token', 'id': 'i', 'note': null, 'mode': null},
    };
    expect(model.value(), written);
    expect(model.check(), isEmpty);
    // `id` takes no null, and is the one field asked for.
    expect(find.textContaining('(required)'), findsOneWidget);
    expect(find.text('Id (required)'), findsOneWidget);
    expect(shownIn('auth.mode', 'Not set'), findsWidgets);

    await pick(tester, 'auth.mode', 'a');
    expect((model.value()['auth'] as Map)['mode'], 'a');
    await pick(tester, 'auth.mode', 'Not set');
    expect(model.value(), written);
  });

  testWidgets('a field of a union arm may be left unset', (tester) async {
    final model = await show(
      tester,
      obj({
        'proxy': {
          'anyOf': [
            {
              'type': 'string',
              'enum': ['off'],
            },
            {
              ...obj({'via': mode}),
              'required': ['via'],
            },
          ],
        },
      }),
      value: {'proxy': <String, Object?>{}},
    );

    const written = {
      'proxy': {'via': null},
    };
    expect(model.value(), written);
    expect(find.textContaining('(required)'), findsNothing);
    expect(shownIn('proxy.via', 'Not set'), findsWidgets);

    await pick(tester, 'proxy.via', 'b');
    await pick(tester, 'proxy.via', 'Not set');
    expect(model.value(), written);
  });

  testWidgets('a part\'s member finds the part\'s own definitions', (
    tester,
  ) async {
    final model = await show(
      tester,
      {
        ...obj({
          'cfg': {'type': 'object'},
        }),
        // The record's own `how` is another one, taking no `null`.
        r'$defs': {
          'how': {'type': 'string'},
        },
      },
      value: {'cfg': <String, Object?>{}},
      partFor: (slot) => slot.path == 'cfg'
          ? FormPartReady(
              'p',
              schema: {
                'type': 'object',
                r'$defs': {
                  'how': {
                    'type': ['string', 'null'],
                  },
                },
                'properties': {
                  'how': {r'$ref': r'#/$defs/how'},
                },
                'required': ['how'],
              },
            )
          : null,
    );

    expect(model.value(), {
      'cfg': {'how': null},
    });
    expect(find.textContaining('(required)'), findsNothing);
  });

  testWidgets('the library is asked once of each node', (tester) async {
    final row = {
      ...obj({
        'note': {
          'type': ['string', 'null'],
        },
      }),
      'required': ['note'],
    };
    Map<String, Object?> part(String key) => {
      ...obj({
        key: {
          'type': ['string', 'null'],
        },
      }),
      'required': [key],
    };
    final model = await show(
      tester,
      {
        ...obj({
          'name': {
            'type': ['string', 'null'],
          },
          // Not a `Map<String, Object?>`: read through a cast.
          'odd': <Object?, Object?>{
            'type': ['string', 'null'],
          },
          'rows': {'type': 'array', 'items': row},
          'auth': {
            'type': 'object',
            'x-variant-tag': 'kind',
            'oneOf': [
              {
                ...obj({
                  'kind': {'const': 'token'},
                  'mode': mode,
                }),
                'required': ['kind', 'mode'],
              },
            ],
          },
          'proxy': {
            'anyOf': [
              {
                'type': 'string',
                'enum': ['off'],
              },
              row,
            ],
          },
          'pick': {'type': 'string'},
          'cfg': {'type': 'object'},
        }),
        'required': ['name', 'odd'],
      },
      value: {
        'rows': [<String, Object?>{}, <String, Object?>{}],
        'auth': {'kind': 'token'},
        'proxy': <String, Object?>{},
        'pick': 'a',
        'cfg': <String, Object?>{},
      },
      partFor: (slot) {
        if (slot.path != 'cfg') return null;
        final id = slot.root.asMap()['pick']!.toDart() as String;
        return FormPartReady(id, schema: part(id));
      },
    );

    void read() {
      model.value();
      model.shownValue();
      model.check();
    }

    read();
    final asked = model.debugNullsAsked;
    expect(asked, greaterThan(0));

    model.setValue('name', 'x');
    await tester.pump();
    model.setValue('name', null);
    await tester.pump();
    read();
    expect(model.debugNullsAsked, asked);
    expect(find.textContaining('(required)'), findsNothing);

    // Another part is another schema, asked of once; the first is known.
    model.setValue('pick', 'b');
    await tester.pump();
    read();
    expect(model.debugNullsAsked, asked + 1);
    model.setValue('pick', 'a');
    await tester.pump();
    read();
    expect(model.debugNullsAsked, asked + 1);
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

  // The validator accepts any value of what it reads no kind of.
  testWidgets('a reference or a list of types takes null only if it says so', (
    tester,
  ) async {
    final properties = {
      'name': {r'$ref': r'#/$defs/name'},
      'note': {r'$ref': r'#/definitions/note'},
      'both': {
        'allOf': [
          {r'$ref': r'#/$defs/name'},
          {'description': 'd'},
        ],
      },
      'one': {
        'anyOf': [
          {r'$ref': r'#/$defs/name'},
          {r'$ref': r'#/$defs/name'},
        ],
      },
      'either': {
        'type': ['string', 'integer'],
      },
      'gone': {r'$ref': r'#/$defs/gone'},
      'loop': {r'$ref': r'#/$defs/loop'},
    };
    final model = await show(tester, {
      ...obj(properties),
      'required': properties.keys.toList(),
      r'$defs': {
        'name': {'type': 'string'},
        'loop': {r'$ref': r'#/$defs/loop'},
      },
      'definitions': {
        'note': {
          'type': ['string', 'null'],
        },
      },
    });

    expect(model.value(), {'note': null});
    expect(
      model.check().keys,
      unorderedEquals(properties.keys.where((key) => key != 'note')),
    );
  });

  testWidgets('a part says whether its field may be left unset', (
    tester,
  ) async {
    final required = <String, bool>{};
    final model = await show(
      tester,
      {
        ...obj({
          'cfg': {
            'type': ['object', 'null'],
          },
        }),
        'required': ['cfg'],
      },
      partFor: (slot) => FormPartReady('p', schema: const {'type': 'object'}),
      fieldBuilder: (context, slot, standard) {
        required[slot.path] = slot.required;
        return standard;
      },
    );

    expect(model.check().keys, ['cfg']);
    expect(required, {'cfg': true});
  });
}
