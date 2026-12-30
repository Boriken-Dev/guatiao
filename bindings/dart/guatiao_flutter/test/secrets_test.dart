// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Secrets away from the plain field: named by the form alone, in a
// variant, in a map, in a group handed to an app's builder.
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';

import 'harness.dart';

const _held = 'held-secret';

void main() {
  setUpAll(setUpGuatiao);

  final variant = obj({
    'auth': {
      'type': 'object',
      'x-variant-tag': 'kind',
      'oneOf': [
        obj({
          'kind': {'const': 'none'},
        }),
        obj({
          'kind': {'const': 'token'},
          'token': {'type': 'string'},
        }),
      ],
    },
  });

  testWidgets(
    "a variant's field the form calls a password keeps what is held when its box is emptied",
    (tester) async {
      final m = await show(
        tester,
        variant,
        form: {
          'fields': {
            'auth.token': {'widget': 'password'},
          },
        },
        value: {
          'auth': {'kind': 'token', 'token': _held},
        },
      );
      expect(find.text(_held), findsNothing);
      await tester.enterText(textIn('auth.token'), 'x');
      expect(m.read('auth.token'), 'x');
      await tester.enterText(textIn('auth.token'), '');
      expect(m.read('auth.token'), _held);
      m.clearSecret('auth.token');
      expect(m.holds('auth.token'), isFalse);
      expect(m.keepSecret('auth.token'), isTrue);
      expect(m.read('auth.token'), _held);
    },
  );

  // Marked on the entries, or on the list that holds them.
  for (final (where, pins) in [
    (
      'entry',
      {
        'type': 'array',
        'items': {'type': 'string', 'writeOnly': true},
      },
    ),
    (
      'list',
      {
        'type': 'array',
        'items': {'type': 'string'},
        'x-sensitive': true,
      },
    ),
  ]) {
    test('a cleared entry of a secret $where keeps its place', () {
      final m = FormModel(
        schema: obj({'pins': pins}),
        value: {
          'pins': ['a', 'b'],
        },
      );
      addTearDown(m.dispose);
      m.clearSecret('pins[0]');
      expect(m.isSecretCleared('pins[0]'), isTrue);
      expect(m.holds('pins[0]'), isFalse);
      expect(m.value(), {
        'pins': [null, 'b'],
      });
      // Empty, it is no text: the form is not saved over it unseen.
      expect(m.check().keys, ['pins']);
      expect(m.keepSecret('pins[0]'), isTrue);
      expect(m.value(), {
        'pins': ['a', 'b'],
      });
      expect(m.isChanged, isFalse);
      // The last one too, with nothing after it to close the gap.
      m.clearSecret('pins[1]');
      expect(m.lengthOf('pins'), 2);
      expect(m.keepSecret('pins[1]'), isTrue);
      expect(m.value(), {
        'pins': ['a', 'b'],
      });
    });
  }

  testWidgets('a slot gives no value of a field with a secret in it', (
    tester,
  ) async {
    final slots = <String, FormFieldSlot>{};
    await show(
      tester,
      obj({
        'server': obj({
          'host': {'type': 'string'},
          'key': {'type': 'string', 'x-sensitive': true},
        }),
        'servers': {
          'type': 'array',
          'items': obj({
            'pin': {'type': 'string', 'writeOnly': true},
          }),
        },
        'env': {
          'type': 'object',
          'additionalProperties': {'type': 'string', 'x-sensitive': true},
        },
        'login': obj({
          'word': {'type': 'string'},
        }),
        'place': obj({
          'city': {'type': 'string'},
        }),
      }),
      form: {
        'fields': {
          'login': {
            'form': {
              'fields': {
                'word': {'widget': 'password'},
              },
            },
          },
        },
      },
      value: {
        'server': {'host': 'a', 'key': _held},
        'servers': [
          {'pin': _held},
        ],
        'env': {'TOKEN': _held},
        'login': {'word': _held},
        'place': {'city': 'Ponce'},
      },
      fieldBuilder: (context, slot, standard) {
        slots[slot.path] = slot;
        return standard;
      },
    );
    for (final path in ['server', 'servers', 'env', 'login', 'server.key']) {
      expect(slots[path]!.value, isNull, reason: path);
      expect(slots[path]!.text, isNull, reason: path);
      expect(slots[path]!.isHeld, isTrue, reason: path);
      expect(slots[path]!.sensitive, isTrue, reason: path);
    }
    expect(slots['server.host']!.value, 'a');
    expect(slots['place']!.value, {'city': 'Ponce'});
    expect(slots['place']!.sensitive, isFalse);
  });

  test('a placeholder in a map of secrets is held, and not checked', () {
    final m = FormModel(
      schema: obj({
        'env': {
          'type': 'object',
          'additionalProperties': {
            'type': 'string',
            'x-sensitive': true,
            'minLength': 20,
          },
        },
      }),
      value: {
        'env': {'TOKEN': '***'},
      },
    );
    addTearDown(m.dispose);
    expect(m.check(placeholder: '***'), isEmpty);
    expect(m.check(), isNotEmpty);
    m.setValue('env[TOKEN]', 'short');
    expect(m.check(placeholder: '***'), isNotEmpty);
  });

  test('a typed entry is checked beside one that is held', () {
    final m = FormModel(
      schema: obj({
        'env': {
          'type': 'object',
          'additionalProperties': {
            'type': 'string',
            'x-sensitive': true,
            'minLength': 20,
          },
        },
        'keys': {
          'type': 'array',
          'items': {'type': 'string', 'x-sensitive': true, 'minLength': 20},
        },
      }),
      value: {
        'env': {'HELD': '***', 'NEW': 'short'},
        'keys': ['***', 'short'],
      },
    );
    addTearDown(m.dispose);
    final found = m.check(placeholder: '***');
    expect(found.keys, containsAll(['env', 'keys']));
    expect('$found', isNot(contains('short')));
  });

  test('a hidden secret only the form names stays in the value shown while untouched', () {
    final m = FormModel(
      schema: obj({
        'on': {'type': 'boolean'},
        'login': obj({
          'user': {'type': 'string'},
          'word': {'type': 'string'},
        }),
      }),
      form: {
        'fields': {
          'login': {
            'visibleWhen': {'field': 'on', 'equals': true},
            'form': {
              'fields': {
                'word': {'widget': 'password'},
              },
            },
          },
        },
      },
      value: {
        'on': false,
        'login': {'user': 'ana', 'word': _held},
      },
    );
    addTearDown(m.dispose);
    expect(m.shownValue(), {
      'on': false,
      'login': {'word': _held},
    });
    m.setText('login.word', 'typed');
    expect(m.shownValue(), {'on': false});
  });
}
