// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// What a host holds and gives no value for is seen to be set in every kind
// of field, passes the check, and is cleared and kept again.
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

const _words = FormWords();
const _secret = {'type': 'string', 'x-sensitive': true};

/// Each kind of field, the path held in it, and what is written there with
/// the placeholder.
final _kinds = <String, (Map<String, Object?>, String, Object?)>{
  'text': (_secret, 'x', '***'),
  'a number': ({'type': 'integer', 'x-sensitive': true}, 'x', '***'),
  'a boolean': ({'type': 'boolean', 'x-sensitive': true}, 'x', '***'),
  'a choice': (
    {
      'type': 'string',
      'enum': ['a', 'b'],
      'x-sensitive': true,
    },
    'x',
    '***',
  ),
  'bytes': ({'type': 'bytes', 'x-sensitive': true}, 'x', '***'),
  'a read-only secret': ({..._secret, 'readOnly': true}, 'x', '***'),
  'a list': ({'type': 'array', 'items': _secret}, 'x', '***'),
  'an entry of a list': ({'type': 'array', 'items': _secret}, 'x[0]', ['***']),
  'one or many': (
    {
      'anyOf': [
        {'type': 'string'},
        {
          'type': 'array',
          'items': {'type': 'string'},
        },
      ],
      'x-sensitive': true,
    },
    'x',
    '***',
  ),
  'a map': ({'type': 'object', 'additionalProperties': _secret}, 'x', '***'),
  'an entry of a map': (
    {'type': 'object', 'additionalProperties': _secret},
    'x[TOKEN]',
    {'TOKEN': '***'},
  ),
  'a group': (obj({'k': _secret}), 'x', '***'),
  'a member of a group': (obj({'k': _secret}), 'x.k', {'k': '***'}),
  'a member in a map of groups': (
    {
      'type': 'object',
      'additionalProperties': obj({'k': _secret}),
    },
    'x[main].k',
    {
      'main': {'k': '***'},
    },
  ),
  'a member in a list of groups': (
    {
      'type': 'array',
      'items': obj({'k': _secret}),
    },
    'x[0].k',
    [
      {'k': '***'},
    ],
  ),
  'a number or a word': (
    {
      'anyOf': [
        {'type': 'integer'},
        {
          'type': 'string',
          'enum': ['none'],
        },
      ],
      'x-sensitive': true,
    },
    'x',
    '***',
  ),
};

Map<String, Object?> _record(Map<String, Object?> kind) => {
  ...obj({
    'x': {...kind, 'title': 'X'},
  }),
  'required': ['x'],
};

/// Whether the form says somewhere that something is set.
bool _saysSet(WidgetTester tester) =>
    find.text(_words.secretHeld).evaluate().isNotEmpty ||
    find.text(_words.held).evaluate().isNotEmpty ||
    find.textContaining('\u2022\u2022').evaluate().isNotEmpty;

void main() {
  setUpAll(setUpGuatiao);

  for (final MapEntry(:key, value: (kind, held, written)) in _kinds.entries) {
    testWidgets('$key held is seen to be set, and may be saved', (
      tester,
    ) async {
      final m = await show(tester, _record(kind), held: [held]);
      await tester.pumpAndSettle();
      expect(_saysSet(tester), isTrue);
      expect(m.holds(held), isTrue);
      expect(m.check(), isEmpty);
      expect(m.value(placeholder: '***'), {'x': written});
      expect(m.shownValue(placeholder: '***'), {'x': written});
      expect(() => m.value(), throwsStateError);
    });
  }

  for (final key in [
    'a boolean',
    'a choice',
    'a list',
    'one or many',
    'a map',
    'a group',
    'a number or a word',
  ]) {
    testWidgets('$key held whole is cleared and kept again', (tester) async {
      final (kind, held, _) = _kinds[key]!;
      final m = await show(tester, _record(kind), held: [held]);
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('form-clear-x')));
      await tester.pumpAndSettle();
      expect(_saysSet(tester), isFalse);
      expect(m.value(), isNot(contains('x')));
      expect(m.check(), isNotEmpty);
      // Its own control is there to give a new one.
      expect(field('x'), findsOneWidget);
      await tester.tap(find.byKey(const Key('form-keep-x')));
      await tester.pumpAndSettle();
      expect(_saysSet(tester), isTrue);
      expect(m.value(placeholder: '***'), {'x': '***'});
      expect(m.check(), isEmpty);
    });
  }

  testWidgets('a new value in place of one held whole', (tester) async {
    final (kind, held, _) = _kinds['a map']!;
    final m = await show(tester, _record(kind), held: [held]);
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('form-clear-x')));
    await tester.pumpAndSettle();
    expect(m.addToMap('x', 'NEW', 'typed'), isNull);
    expect(m.value(), {
      'x': {'NEW': 'typed'},
    });
    expect(m.keepSecret('x'), isTrue);
    expect(m.value(placeholder: '***'), {'x': '***'});
  });

  testWidgets('one that may not be changed says so and has no button', (
    tester,
  ) async {
    final (kind, held, _) = _kinds['a read-only secret']!;
    await show(tester, _record(kind), held: [held]);
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('form-clear-x')), findsNothing);
  });

  testWidgets(
    "a map's held entry is replaced, taken out, and not added twice",
    (tester) async {
      final m = await show(
        tester,
        _record({'type': 'object', 'additionalProperties': _secret}),
        value: {
          'x': {'PLAIN': 'given'},
        },
        held: ['x[A]', 'x[B]'],
      );
      await tester.pumpAndSettle();
      expect(m.mapKeys('x'), ['A', 'B', 'PLAIN']);
      expect(m.addToMap('x', 'A'), _words.keyTaken('A'));
      await tester.enterText(textIn('x[B]'), 'typed');
      await tester.pumpAndSettle();
      // The entries stay where they are while one is typed in.
      expect(m.mapKeys('x'), ['A', 'B', 'PLAIN']);
      expect(m.value(placeholder: '***'), {
        'x': {'A': '***', 'B': 'typed', 'PLAIN': 'given'},
      });
      await tester.enterText(textIn('x[B]'), '');
      expect(m.value(placeholder: '***'), {
        'x': {'A': '***', 'B': '***', 'PLAIN': 'given'},
      });
      m.removeFromMap('x', 'A');
      await tester.pumpAndSettle();
      expect(m.mapKeys('x'), ['B', 'PLAIN']);
      expect(m.value(placeholder: '***'), {
        'x': {'B': '***', 'PLAIN': 'given'},
      });
      expect(m.addToMap('x', 'A', 'new'), isNull);
      expect(m.value(placeholder: '***'), {
        'x': {'A': 'new', 'B': '***', 'PLAIN': 'given'},
      });
    },
  );

  test('a held entry of a list keeps its place, and those beside it', () {
    final m = FormModel(
      schema: _record({'type': 'array', 'items': _secret}),
      value: {
        'x': ['one', 'two', 'three'],
      },
      held: ['x[1]'],
    );
    addTearDown(m.dispose);
    expect(m.lengthOf('x'), 3);
    expect(m.check(), isEmpty);
    expect(m.value(placeholder: '***'), {
      'x': ['one', '***', 'three'],
    });
    m.removeFromList('x', 0);
    expect(m.value(placeholder: '***'), {
      'x': ['***', 'three'],
    });
    m.moveInList('x', 0, 1);
    expect(m.value(placeholder: '***'), {
      'x': ['three', '***'],
    });
  });

  test('a list of groups held further in has the entries before it', () {
    final m = FormModel(
      schema: _record({
        'type': 'array',
        'items': obj({'k': _secret}),
      }),
      held: ['x[1].k', 'x[0].k'],
    );
    addTearDown(m.dispose);
    expect(m.value(placeholder: '***'), {
      'x': [
        {'k': '***'},
        {'k': '***'},
      ],
    });
  });
}
