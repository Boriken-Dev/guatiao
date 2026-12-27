// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// A required field says so, wherever its choices come from.
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';

import 'harness.dart';

void main() {
  setUpAll(setUpGuatiao);

  testWidgets('a required field with choices from the app says so', (
    tester,
  ) async {
    Map<String, Object?> named(String title) => {
      'type': 'string',
      'title': title,
    };
    await show(
      tester,
      {
        ...obj({
          'closed': named('Closed'),
          'open': named('Open'),
          'offered': {
            ...named('Offered'),
            'examples': ['a'],
          },
          'optional': named('Optional'),
        }),
        'required': ['closed', 'open', 'offered'],
      },
      choicesFor: (slot) => slot.path == 'offered'
          ? null
          : FieldChoices(const ['a', 'b'], open: slot.path == 'open'),
      unavailableChoices: {
        'open': {'b': 'Not yours'},
      },
    );
    for (final title in ['Closed', 'Open', 'Offered']) {
      expect(find.text('$title (required)'), findsOneWidget);
    }
    expect(find.text('Optional'), findsOneWidget);
    // Refusing what is typed keeps the mark.
    await tester.enterText(textIn('open'), 'b');
    await tester.pumpAndSettle();
    expect(find.text('Not yours'), findsOneWidget);
    expect(find.text('Open (required)'), findsOneWidget);
  });
}
