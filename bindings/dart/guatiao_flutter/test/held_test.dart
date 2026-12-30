// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Values that exist and may not be shown: held paths.
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao/guatiao.dart' as guatiao;
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

const _stored = 'stored-secret';

void main() {
  setUpAll(setUpGuatiao);

  final login = obj({
    'user': {'type': 'string'},
    'key': {'type': 'string', 'minLength': 30},
  })..['required'] = ['user', 'key'];

  testWidgets('a held path shows as set, gives no value, and is not checked', (
    tester,
  ) async {
    final slots = <String, FormFieldSlot>{};
    final m = await show(
      tester,
      login,
      value: {'user': 'ana'},
      held: ['key'],
      fieldBuilder: (context, slot, standard) {
        slots[slot.path] = slot;
        return standard;
      },
    );
    expect(m.holds('key'), isTrue);
    expect(m.read('key'), guatiao.absent);
    expect(find.text(const FormWords().secretHeld), findsOneWidget);
    expect(slots['key']!.isHeld, isTrue);
    expect(slots['key']!.sensitive, isTrue);
    expect(slots['key']!.value, isNull);
    expect(m.check(), isEmpty);
  });

  test('without held the same field is needed', () {
    final m = FormModel(schema: login, value: {'user': 'ana'});
    addTearDown(m.dispose);
    expect(m.check().keys, ['key']);
    expect(m.value(), {'user': 'ana'});
  });

  test('value() with no placeholder names the held path, never a value', () {
    final m = FormModel(
      schema: login,
      value: {'user': 'ana', 'key': _stored},
      held: ['key'],
    );
    addTearDown(m.dispose);
    // What the value held at a held path is not shown, nor kept.
    expect(m.read('key'), guatiao.absent);
    expect(
      m.value,
      throwsA(
        isA<StateError>()
            .having((e) => e.message, 'message', contains('key'))
            .having((e) => e.message, 'message', isNot(contains(_stored))),
      ),
    );
    expect(m.shownValue, throwsStateError);
    expect(m.value(placeholder: '[redacted]'), {
      'user': 'ana',
      'key': '[redacted]',
    });
    expect(m.shownValue(placeholder: '[redacted]'), {
      'user': 'ana',
      'key': '[redacted]',
    });
  });

  test('the first held untouched path is the one named', () {
    final m = FormModel(
      schema: obj({
        'a': {'type': 'string'},
        'b': {'type': 'string'},
      }),
      held: ['a', 'b'],
    );
    addTearDown(m.dispose);
    m.setText('a', 'typed');
    expect(
      m.value,
      throwsA(
        isA<StateError>().having((e) => e.message, 'message', contains('b')),
      ),
    );
    expect(m.value(placeholder: '*'), {'a': 'typed', 'b': '*'});
  });

  test('the placeholder is what unredact puts the stored secret back for', () {
    final schema = obj({
      'user': {'type': 'string'},
      'key': {'type': 'string', 'x-sensitive': true},
    });
    final m = FormModel(schema: schema, value: {'user': 'ana'}, held: ['key']);
    addTearDown(m.dispose);
    m.setText('user', 'bea');
    final submitted = m.value(placeholder: '[redacted]');
    final back = guatiao.unredact(schema, submitted, {
      'user': 'ana',
      'key': _stored,
    });
    addTearDown(back.close);
    expect(back.toDart(), {'user': 'bea', 'key': _stored});
  });

  testWidgets('a held path takes a new value, and is then no longer held', (
    tester,
  ) async {
    final m = await show(tester, login, value: {'user': 'ana'}, held: ['key']);
    await tester.enterText(textIn('key'), 'a-new-key-that-is-long-enough-yes');
    expect(m.value(), {
      'user': 'ana',
      'key': 'a-new-key-that-is-long-enough-yes',
    });
    expect(m.check(), isEmpty);
    // Emptying the box puts the held one back.
    await tester.enterText(textIn('key'), '');
    expect(m.holds('key'), isTrue);
    expect(m.value, throwsStateError);
  });

  testWidgets('a held path is cleared, with an undo', (tester) async {
    final m = await show(tester, login, value: {'user': 'ana'}, held: ['key']);
    await tester.tap(find.byKey(const Key('form-clear-key')));
    await tester.pump();
    expect(m.holds('key'), isFalse);
    expect(m.isSecretCleared('key'), isTrue);
    // Cleared, it is left out, and a required field is needed again.
    expect(m.value(), {'user': 'ana'});
    expect(m.check().keys, ['key']);
    await tester.tap(find.byKey(const Key('form-keep-key')));
    await tester.pump();
    expect(m.holds('key'), isTrue);
    expect(m.check(), isEmpty);
    expect(m.value(placeholder: '*'), {'user': 'ana', 'key': '*'});
  });

  test('clearSecret and keepSecret on a held path', () {
    final m = FormModel(schema: login, held: ['key']);
    addTearDown(m.dispose);
    m.clearSecret('key');
    expect(m.holds('key'), isFalse);
    expect(m.keepSecret('key'), isTrue);
    expect(m.holds('key'), isTrue);
    m.setText('key', 'typed');
    expect(m.keepSecret('key'), isTrue);
    expect(m.read('key'), guatiao.absent);
    expect(m.holds('key'), isTrue);
  });

  test('keepSecret puts back a held entry of a list, in its place', () {
    final m = FormModel(
      schema: obj({
        'pins': {
          'type': 'array',
          'items': {'type': 'string', 'writeOnly': true},
        },
      }),
      held: ['pins[0]'],
    );
    addTearDown(m.dispose);
    m.setText('pins[0]', 'typed');
    expect(m.keepSecret('pins[0]'), isTrue);
    expect(m.holds('pins[0]'), isTrue);
    expect(m.value(placeholder: '*'), {
      'pins': ['*'],
    });
  });

  test('clearSecret empties a held entry of a list in its place', () {
    final m = FormModel(
      schema: obj({
        'pins': {
          'type': 'array',
          'items': {'type': 'string', 'writeOnly': true},
        },
      }),
      value: {
        'pins': ['', 'two'],
      },
      held: ['pins[0]'],
    );
    addTearDown(m.dispose);
    m.clearSecret('pins[0]');
    expect(m.isSecretCleared('pins[0]'), isTrue);
    expect(m.value(), {
      'pins': [null, 'two'],
    });
    expect(m.keepSecret('pins[0]'), isTrue);
    expect(m.value(placeholder: '*'), {
      'pins': ['*', 'two'],
    });
  });

  test('a held path in a list of groups moves and goes with its entry', () {
    final m = FormModel(
      schema: obj({
        'servers': {
          'type': 'array',
          'items': obj({
            'host': {'type': 'string'},
            'key': {'type': 'string'},
          }),
        },
      }),
      value: {
        'servers': [
          {'host': 'a'},
          {'host': 'b'},
        ],
      },
      held: ['servers[1].key'],
    );
    addTearDown(m.dispose);
    m.moveInList('servers', 1, 0);
    expect(m.holds('servers[0].key'), isTrue);
    expect(m.holds('servers[1].key'), isFalse);
    expect(m.value(placeholder: '*'), {
      'servers': [
        {'host': 'b', 'key': '*'},
        {'host': 'a'},
      ],
    });
    m.removeFromList('servers', 0);
    expect(m.value(), {
      'servers': [
        {'host': 'a'},
      ],
    });
  });

  test('a hidden held path stays in the value shown, as its placeholder', () {
    final m = FormModel(
      schema: obj({
        'on': {'type': 'boolean'},
        'key': {'type': 'string'},
      }),
      form: {
        'fields': {
          'key': {
            'visibleWhen': {'field': 'on', 'equals': true},
          },
        },
      },
      value: {'on': false},
      held: ['key'],
    );
    addTearDown(m.dispose);
    expect(m.shownValue(placeholder: '*'), {'on': false, 'key': '*'});
  });

  test('a model with held paths keeps its value in the wiping allocator', () {
    final m = FormModel(schema: login, held: ['key']);
    addTearDown(m.dispose);
    expect(m.tree.isSensitive, isTrue);
    final plain = FormModel(schema: login);
    addTearDown(plain.dispose);
    expect(plain.tree.isSensitive, isFalse);
  });
}
