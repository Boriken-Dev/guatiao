// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// What is rarely changed is folded away, unless it was changed.
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import 'harness.dart';

final schema = obj({
  'name': {'type': 'string'},
  'port': {'type': 'integer', 'default': 80, 'x-advanced': true},
  'hosts': {
    'type': 'array',
    'items': {'type': 'string'},
    'default': ['a', 'b'],
    'x-advanced': true,
  },
  'key': {'type': 'string', 'x-sensitive': true, 'x-advanced': true},
  'tls': {
    ...obj({
      'ca': {'type': 'string'},
      'verify': {'type': 'boolean', 'default': true},
    }),
    'x-advanced': true,
  },
});

/// Whether the advanced part is open.
bool open() => textIn('port').hitTestable().evaluate().isNotEmpty;

void main() {
  setUpAll(setUpGuatiao);

  for (final (what, value, opens) in [
    ('nothing', <String, Object?>{'name': 'n'}, false),
    (
      'defaults and empty groups',
      <String, Object?>{
        'port': 80,
        'hosts': ['a', 'b'],
        'key': null,
        'tls': {'verify': true},
      },
      false,
    ),
    ('a number', <String, Object?>{'port': 81}, true),
    (
      'a list',
      <String, Object?>{
        'hosts': ['a'],
      },
      true,
    ),
    ('a secret', <String, Object?>{'key': 'hush'}, true),
    (
      'a member of a group',
      <String, Object?>{
        'tls': {'verify': false},
      },
      true,
    ),
  ]) {
    testWidgets('the advanced part holding $what starts '
        '${opens ? 'open' : 'folded'}', (tester) async {
      await show(tester, schema, value: value);
      await tester.pumpAndSettle();
      expect(open(), opens);
    });
  }

  testWidgets("the first advanced field's label is not cut", (tester) async {
    await show(
      tester,
      obj({
        'port': {'type': 'integer', 'title': 'Port', 'x-advanced': true},
      }),
      value: {'port': 81},
    );
    await tester.pumpAndSettle();
    final clip = find.ancestor(
      of: field('port'),
      matching: find.byType(ClipRect),
    );
    expect(
      tester.getRect(find.text('Port')).top,
      greaterThanOrEqualTo(tester.getRect(clip.first).top),
    );
  });

  testWidgets('the advanced part stays as it is while the person types', (
    tester,
  ) async {
    final model = await show(tester, schema, value: {'port': 81});
    await tester.pumpAndSettle();
    expect(open(), isTrue);
    for (final typed in ['8', '80', '']) {
      await tester.enterText(textIn('port'), typed);
      await tester.pumpAndSettle();
      expect(open(), isTrue, reason: 'typed "$typed"');
    }
    // Folded by hand, it stays folded whatever is set in it.
    await tester.tap(find.text('More settings'));
    await tester.pumpAndSettle();
    expect(open(), isFalse);
    model.setValue('port', 99);
    await tester.pumpAndSettle();
    expect(open(), isFalse);
  });
}
