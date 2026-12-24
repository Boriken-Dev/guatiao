// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Parts in lists and maps of groups, moving and going with their entries,
// and a part in a part.
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao/guatiao.dart' as guatiao;
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

const _secretA = 'secret-of-a';
const _secretB = 'secret-of-b';

Map<String, Object?> account() => obj({
  'provider': {
    'type': 'string',
    'enum': ['a', 'b'],
  },
  'settings': {'type': 'object', 'format': 'settings-of:provider'},
});

Map<String, Object?> record() => obj({
  'accounts': {'type': 'array', 'items': account()},
  'byName': {'type': 'object', 'additionalProperties': account()},
});

Map<String, Object?> schemaA() => obj({
  'url': {'type': 'string'},
  'token': {'type': 'string', 'x-sensitive': true},
});

Map<String, Object?> schemaB() => obj({
  'region': {'type': 'string'},
  'token': {'type': 'string', 'x-sensitive': true},
});

FormPart? parts(FormFieldSlot field) {
  if (field.schema.format != 'settings-of:provider') return null;
  return switch (field.holder?.asMap()['provider']?.toDart()) {
    'a' => FormPartReady('a', schema: schemaA()),
    'b' => FormPartReady('b', schema: schemaB()),
    _ => null,
  };
}

FormModel model(Object? value, [PartFor partFor = parts]) {
  final m = FormModel(schema: record(), value: value, partFor: partFor);
  addTearDown(m.dispose);
  return m;
}

String boxText(WidgetTester tester, String path) =>
    tester.widget<EditableText>(textIn(path)).controller.text;

void main() {
  setUpAll(setUpGuatiao);

  final twoAccounts = {
    'accounts': [
      {
        'provider': 'a',
        'settings': {'url': 'http://first', 'token': _secretA},
      },
      {
        'provider': 'b',
        'settings': {'region': 'north', 'token': _secretB},
      },
    ],
  };

  testWidgets('each entry of a list of groups has a part of its own', (
    tester,
  ) async {
    await show(tester, record(), value: twoAccounts, partFor: parts);
    expect(field('accounts[0].settings.url'), findsOneWidget);
    expect(field('accounts[0].settings.region'), findsNothing);
    expect(field('accounts[1].settings.region'), findsOneWidget);
    expect(boxText(tester, 'accounts[1].settings.region'), 'north');
  });

  testWidgets('a part moves with its entry, what it keeps for other ids too', (
    tester,
  ) async {
    final m = await show(tester, record(), value: twoAccounts, partFor: parts);
    // The first entry's a is kept aside while it is b.
    m.setValue('accounts[0].provider', 'b');
    m.setText('accounts[0].settings.token', 'typed-for-first-b');
    await tester.tap(find.byKey(const Key('form-down-accounts-0')));
    await tester.pump();
    expect(m.read('accounts[0].settings.token'), _secretB);
    expect(m.read('accounts[1].settings.token'), 'typed-for-first-b');
    // The entry now first never held an a: it shows empty, with nothing
    // of the other entry's a to keep.
    m.setValue('accounts[0].provider', 'a');
    await tester.pump();
    expect(m.read('accounts[0].settings'), guatiao.absent);
    expect(m.keepSecret('accounts[0].settings.token'), isFalse);
    expect(boxText(tester, 'accounts[0].settings.url'), '');
    // The moved entry's a comes back with it, where it is now.
    m.setValue('accounts[1].provider', 'a');
    await tester.pump();
    expect(boxText(tester, 'accounts[1].settings.url'), 'http://first');
    expect(m.read('accounts[1].settings.token'), _secretA);
    m.setValue('accounts[0].provider', 'b');
    expect(m.read('accounts[0].settings.token'), _secretB);
    expect(m.value(), {
      'accounts': [
        {
          'provider': 'b',
          'settings': {'region': 'north', 'token': _secretB},
        },
        {
          'provider': 'a',
          'settings': {'url': 'http://first', 'token': _secretA},
        },
      ],
    });
  });

  test('a part goes with its entry, and what it kept is released', () {
    final m = model(twoAccounts);
    m.setValue('accounts[0].provider', 'b');
    final kept = m.debugPartMemory;
    m.removeFromList('accounts', 0);
    final left = m.debugPartMemory;
    expect(left.length, lessThan(kept.length));
    for (final value in kept) {
      expect(value.isClosed, !left.any((other) => identical(other, value)));
    }
    expect(m.value(), {
      'accounts': [
        {
          'provider': 'b',
          'settings': {'region': 'north', 'token': _secretB},
        },
      ],
    });
    // The entry left, now first, keeps its own, and finds nothing of the
    // entry that was there.
    m.setValue('accounts[0].provider', 'a');
    expect(m.read('accounts[0].settings'), guatiao.absent);
    expect(m.keepSecret('accounts[0].settings.token'), isFalse);
    m.setValue('accounts[0].provider', 'b');
    expect(m.read('accounts[0].settings.region'), 'north');
  });

  test(
    'a list replaced or cleared keeps nothing of its parts for the next',
    () {
      for (final replace in [true, false]) {
        final m = model(twoAccounts);
        m.setValue('accounts[0].provider', 'b');
        if (replace) {
          m.setValue('accounts', [
            {'provider': 'b'},
          ]);
        } else {
          m.remove('accounts');
          m.addToList('accounts', {'provider': 'b'});
        }
        m.setValue('accounts[0].provider', 'a');
        expect(
          m.read('accounts[0].settings'),
          guatiao.absent,
          reason: '$replace',
        );
        expect(m.keepSecret('accounts[0].settings.token'), isFalse);
      }
    },
  );

  test('an entry added has a part once its provider is chosen', () {
    final m = model(twoAccounts);
    m.addToList('accounts', <String, Object?>{});
    expect(m.field('accounts[2].settings')?.hasMembers, isFalse);
    m.setValue('accounts[2].provider', 'b');
    expect(m.field('accounts[2].settings')?.memberKeys, ['region', 'token']);
    m.setText('accounts[2].settings.region', 'south');
    m.removeFromList('accounts', 0);
    expect(m.read('accounts[1].settings.region'), 'south');
    expect(m.field('accounts[1].settings')?.memberKeys, ['region', 'token']);
    expect(m.field('accounts[0].settings')?.memberKeys, ['region', 'token']);
  });

  test('each entry of a map of groups has a part, and goes with it', () {
    final m = model({
      'byName': {
        'one': {
          'provider': 'a',
          'settings': {'token': _secretA},
        },
        'two': {
          'provider': 'b',
          'settings': {'token': _secretB},
        },
      },
    });
    expect(m.field('byName[one].settings.url'), isNotNull);
    expect(m.field('byName[two].settings.region'), isNotNull);
    m.setValue('byName[one].provider', 'b');
    expect(m.read('byName[one].settings'), guatiao.absent);
    m.removeFromMap('byName', 'one');
    m.addToMap('byName', 'one', {'provider': 'a'});
    // A new entry under the same key holds nothing of the old one.
    expect(m.read('byName[one].settings'), guatiao.absent);
    m.setValue('byName[one].provider', 'b');
    m.setValue('byName[one].provider', 'a');
    expect(m.read('byName[one].settings'), guatiao.absent);
    expect(m.keepSecret('byName[one].settings.token'), isFalse);
    expect(m.read('byName[two].settings.token'), _secretB);
  });

  test('a part in a part is asked for too, and kept with the outer id', () {
    FormPart? nested(FormFieldSlot field) {
      final chosen = field.holder?.asMap()['provider']?.toDart();
      if (field.schema.format == 'settings-of:provider') {
        return switch (chosen) {
          'a' => FormPartReady(
            'a',
            schema: obj({
              'provider': {'type': 'string'},
              'inner': {'type': 'object', 'format': 'inner-of:provider'},
            }),
          ),
          'b' => FormPartReady('b', schema: schemaB()),
          _ => null,
        };
      }
      if (field.schema.format == 'inner-of:provider' && chosen is String) {
        return FormPartReady(
          'inner-$chosen',
          schema: obj({
            'key': {'type': 'string', 'x-sensitive': true},
          }),
        );
      }
      return null;
    }

    final m = model({
      'accounts': [
        {
          'provider': 'a',
          'settings': {
            'provider': 'x',
            'inner': {'key': _secretA},
          },
        },
      ],
    }, nested);
    expect(m.field('accounts[0].settings.inner.key')?.sensitive, isTrue);
    m.setValue('accounts[0].settings.provider', 'y');
    expect(m.read('accounts[0].settings.inner'), guatiao.absent);
    m.setValue('accounts[0].provider', 'b');
    m.setValue('accounts[0].provider', 'a');
    m.setValue('accounts[0].settings.provider', 'x');
    expect(m.read('accounts[0].settings.inner.key'), _secretA);
    expect(m.check(), isEmpty);
  });

  test('parts nest eight deep at most', () {
    FormPart? deeper(FormFieldSlot field) => field.schema.format == 'deeper'
        ? FormPartReady(
            'level',
            schema: obj({
              'inner': {'type': 'object', 'format': 'deeper'},
            }),
          )
        : null;
    final m = FormModel(
      schema: obj({
        'inner': {'type': 'object', 'format': 'deeper'},
      }),
      partFor: deeper,
    );
    addTearDown(m.dispose);
    String at(int depth) => List.filled(depth, 'inner').join('.');
    expect(m.field(at(8))?.memberKeys, ['inner']);
    expect(m.field(at(9))?.hasMembers, isFalse);
  });
}
