// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// A map whose schema names every key it may have.
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

const names = {
  'enum': ['low', 'mid', 'high'],
  'x-enum-labels': {'low': 'Low', 'mid': 'Middle', 'high': 'High'},
};

Finder get add => find.byKey(const Key('form-add-levels'));

void main() {
  setUpAll(setUpGuatiao);

  testWidgets('a map with fixed names offers those not used yet', (
    tester,
  ) async {
    final model = await show(
      tester,
      obj({
        'levels': {
          'type': 'object',
          'title': 'Levels',
          'propertyNames': names,
          'additionalProperties': {'type': 'string'},
        },
      }),
      value: {
        'levels': {'mid': '5'},
      },
    );
    expect(
      find.descendant(of: add, matching: find.byType(EditableText)),
      findsNothing,
    );
    expect(find.text('Middle'), findsOneWidget, reason: 'the entry held');
    await tester.tap(add);
    await tester.pumpAndSettle();
    expect(find.text('Low'), findsOneWidget);
    expect(find.text('High'), findsOneWidget);
    expect(find.text('Middle'), findsOneWidget, reason: 'not offered again');
    await tester.tap(find.text('High'));
    await tester.pumpAndSettle();
    expect(model.mapKeys('levels'), ['mid', 'high']);

    // The last name takes the choice away, and the focus goes to its entry.
    await tester.tap(add);
    await tester.pumpAndSettle();
    await tester.tap(find.text('Low'));
    await tester.pumpAndSettle();
    expect(model.mapKeys('levels'), unorderedEquals(['low', 'mid', 'high']));
    expect(add, findsNothing);
    expect(
      tester.widget<EditableText>(textIn('levels[low]')).focusNode.hasFocus,
      isTrue,
    );

    // One taken out is offered again.
    model.removeFromMap('levels', 'mid');
    await tester.pumpAndSettle();
    await tester.tap(add);
    await tester.pumpAndSettle();
    await tester.tap(find.text('Middle').last);
    await tester.pumpAndSettle();
    expect(model.mapKeys('levels'), contains('mid'));
  });

  testWidgets('a map of groups with fixed names offers them too', (
    tester,
  ) async {
    final model = await show(
      tester,
      obj({
        'levels': {
          'type': 'object',
          'propertyNames': names,
          'additionalProperties': obj({
            'rate': {'type': 'integer'},
          }),
        },
      }),
    );
    await tester.tap(add);
    await tester.pumpAndSettle();
    await tester.tap(find.text('Low').last);
    await tester.pumpAndSettle();
    expect(model.mapKeys('levels'), ['low']);
    expect(field('levels[low].rate'), findsOneWidget);
    expect(find.text('Low'), findsOneWidget);
  });
}
