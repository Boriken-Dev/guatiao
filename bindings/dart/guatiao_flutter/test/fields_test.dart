// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// The model lists the fields a view draws, as the view draws them.
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';

import 'harness.dart';

const _text = {'type': 'string'};
const _secret = {'type': 'string', 'x-sensitive': true};

/// Draws [schema] and holds `fields()` to what the view's builder was given.
Future<FormModel> _agree(
  WidgetTester tester,
  Map<String, Object?> schema, {
  Map<String, Object?>? form,
  Object? value,
  Iterable<String> held = const [],
  PartFor? partFor,
}) async {
  final drawn = <String, FormFieldSlot>{};
  final model = await show(
    tester,
    schema,
    form: form,
    value: value,
    held: held,
    partFor: partFor,
    fieldBuilder: (context, slot, standard) {
      drawn[slot.path] = slot;
      return standard;
    },
  );
  await tester.pumpAndSettle();
  final listed = model.fields();
  expect([for (final slot in listed) slot.path], drawn.keys.toList());
  for (final slot in listed) {
    final other = drawn[slot.path]!;
    expect(slot.schema.node, other.schema.node, reason: slot.path);
    expect(slot.required, other.required, reason: slot.path);
    expect(slot.sensitive, other.sensitive, reason: slot.path);
  }
  return model;
}

List<String> _paths(FormModel model) => [
  for (final slot in model.fields()) slot.path,
];

class _Words extends FormWords {
  const _Words(this.language);

  final String language;

  @override
  FieldText textOf(String path, String fieldPath, FieldSchema field) =>
      FieldText(title: '$language title', help: '$language help');

  @override
  String get notWhole => '$language issue';
}

void main() {
  setUpAll(setUpGuatiao);

  test('fields can read the same model in different words', () {
    final model = FormModel(
      schema: obj({
        'count': {'type': 'integer'},
      }),
      words: const _Words('Model'),
    );
    addTearDown(model.dispose);
    model.setText('count', 'many');

    final other = model.fields(words: const _Words('Other')).single;
    expect(
      (other.title, other.help, other.problem),
      ('Other title', 'Other help', 'Other issue'),
    );
    final own = model.fields().single;
    expect(
      (own.title, own.help, own.problem),
      ('Model title', 'Model help', 'Model issue'),
    );
  });

  testWidgets('groups, entries and arms, with and without a value', (
    tester,
  ) async {
    final schema = {
      ...obj({
        'name': _text,
        'key': _secret,
        'group': obj({
          'port': _text,
          'inner': obj({'deep': _secret}),
        }),
        'odd': obj({'a': _text}),
        'servers': {
          'type': 'array',
          'items': obj({'host': _text, 'key': _secret}),
        },
        'by': {
          'type': 'object',
          'additionalProperties': obj({'a': _text}),
        },
        'auth': {
          'x-variant-tag': 'kind',
          'oneOf': [
            {
              ...obj({
                'kind': {'const': 'token'},
                'token': _secret,
                'who': {
                  'type': ['string', 'null'],
                },
              }),
              'required': ['token', 'who'],
            },
          ],
        },
        'vs': {
          'type': 'array',
          'items': {
            'x-variant-tag': 'kind',
            'oneOf': [
              obj({
                'kind': {'const': 'a'},
                'h': _text,
              }),
            ],
          },
        },
        'mixed': {
          'anyOf': [
            {'type': 'integer'},
            {'type': 'string'},
            obj({'m': _text}),
          ],
        },
        'gone': _text,
      }),
      'required': ['name', 'group'],
    };
    final m = await _agree(
      tester,
      schema,
      form: {
        'fields': {
          'gone': {
            'visibleWhen': {'field': 'name', 'equals': 'show'},
          },
        },
      },
      value: {
        'odd': 'not a map',
        'servers': [<String, Object?>{}, <String, Object?>{}],
        'by': {'x': <String, Object?>{}},
        'auth': {'kind': 'token'},
        'vs': [
          {'kind': 'a', 'h': 'x'},
        ],
        'mixed': {'m': 'y'},
      },
    );
    expect(_paths(m), [
      'name',
      'key',
      'group',
      'group.port',
      'group.inner',
      'group.inner.deep',
      'odd',
      'odd.a',
      'servers',
      'servers[0].host',
      'servers[0].key',
      'servers[1].host',
      'servers[1].key',
      'by',
      'by[x].a',
      'auth',
      'auth.token',
      'auth.who',
      'vs',
      'vs[0]',
      'vs[0].h',
      'mixed',
      'mixed.m',
    ]);
    // A group holding nothing lists its fields.
    expect(m.holds('group'), isFalse);
    m.setText('name', 'show');
    expect(_paths(m).last, 'gone');
  });

  testWidgets('what a host holds', (tester) async {
    final m = await _agree(
      tester,
      obj({
        'group': obj({'a': _text}),
        'by': {
          'type': 'object',
          'additionalProperties': obj({'a': _text}),
        },
        'rows': {
          'type': 'array',
          'items': obj({'a': _text}),
        },
      }),
      held: ['group', 'by[x]', 'rows'],
    );
    // A group held whole draws nothing under it.
    expect(_paths(m), ['group', 'by', 'by[x].a', 'rows']);
  });

  testWidgets('parts: ready, beside, pending, and in an arm', (tester) async {
    final m = await _agree(
      tester,
      {
        ...obj({
          'ready': obj({}),
          'beside': _text,
          'later': _text,
          'z': _text,
          'auth': {
            'x-variant-tag': 'kind',
            'oneOf': [
              {
                ...obj({
                  'kind': {'const': 'x'},
                  'cfg': obj({}),
                }),
                'required': ['cfg'],
              },
            ],
          },
        }),
        'required': ['ready'],
      },
      value: {
        'auth': {'kind': 'x'},
      },
      partFor: (slot) => switch (slot.path) {
        // Its part takes nothing, which its declared schema does not.
        'auth.cfg' => FormPartReady(
          'c',
          schema: {
            ...obj({'a': _text}),
            'type': ['object', 'null'],
          },
        ),
        'ready' => FormPartReady('r', schema: obj({'a': _text, 'b': _secret})),
        'beside' => FormPartReady(
          'b',
          schema: obj({'extra': _text}),
          beside: true,
        ),
        'later' => const FormPartPending('l'),
        _ => null,
      },
    );
    expect(_paths(m), [
      'ready',
      'ready.a',
      'ready.b',
      'extra',
      'later',
      'z',
      'auth',
      'auth.cfg',
      'auth.cfg.a',
    ]);
  });

  testWidgets('advanced fields and a dialog are listed unbuilt', (
    tester,
  ) async {
    final m = await show(
      tester,
      obj({
        'rare': {..._text, 'x-advanced': true},
        'plain': _text,
        'window': obj({'inside': _text}),
      }),
      form: {
        'fields': {
          'window': {'widget': 'dialog'},
        },
      },
    );
    expect(field('window.inside'), findsNothing);
    expect(_paths(m), ['plain', 'window', 'window.inside', 'rare']);
  });
}
