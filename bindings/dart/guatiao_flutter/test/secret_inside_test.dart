// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// A secret inside an entry of a list, a map or one-or-many is not drawn.
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

const _held = 'sesame';

Map<String, Object?> _variants({bool marked = true}) => {
  'x-variant-tag': 'kind',
  'oneOf': [
    obj({
      'kind': {'const': 'token'},
      'host': {'type': 'string'},
      'secret': {'type': 'string', if (marked) 'x-sensitive': true},
    }),
    obj({
      'kind': {'const': 'none'},
      'host': {'type': 'string'},
    }),
  ],
};

const _entry = {'kind': 'token', 'host': 'h1', 'secret': _held};

void main() {
  setUpAll(setUpGuatiao);

  Iterable<String> chips(WidgetTester tester) => tester
      .widgetList<InputChip>(find.byType(InputChip))
      .map((chip) => (chip.label as Text).data!);

  /// Nothing drawn, held in a box or told says the secret.
  void saysNothing(WidgetTester tester) {
    expect(find.textContaining(_held), findsNothing);
    for (final box in tester.widgetList<EditableText>(
      find.byType(EditableText),
    )) {
      expect(box.controller.text, isNot(contains(_held)));
    }
    expect(find.byTooltip(RegExp(_held)), findsNothing);
  }

  testWidgets('a list of variants keeps it in its own box', (tester) async {
    final m = await show(
      tester,
      obj({
        'all': {'type': 'array', 'items': _variants()},
      }),
      value: {
        'all': [
          _entry,
          {'kind': 'none', 'host': 'h2'},
        ],
      },
    );
    expect(chips(tester), isEmpty);
    expect(field('all[0].secret'), findsOneWidget);
    saysNothing(tester);
    expect(m.read('all[0].secret'), _held);
  });

  testWidgets('one variant or many leaves it out too', (tester) async {
    for (final value in [
      [_entry],
      _entry,
    ]) {
      await show(
        tester,
        obj({
          'all': {
            'anyOf': [
              _variants(),
              {'type': 'array', 'items': _variants()},
            ],
          },
        }),
        value: {'all': value},
      );
      saysNothing(tester);
    }
  });

  testWidgets('a map of variants keeps it in its own box', (tester) async {
    final m = await show(
      tester,
      obj({
        'all': {'type': 'object', 'additionalProperties': _variants()},
      }),
      value: {
        'all': {'a': _entry},
      },
    );
    expect(field('all[a].secret'), findsOneWidget);
    saysNothing(tester);
    expect(m.read('all[a].secret'), _held);
  });

  testWidgets('an arm that marks none shows it in its box', (tester) async {
    await show(
      tester,
      obj({
        'all': {'type': 'array', 'items': _variants(marked: false)},
      }),
      value: {
        'all': [_entry],
      },
    );
    final box = tester.widget<EditableText>(textIn('all[0].secret'));
    expect(box.controller.text, _held);
  });
}
