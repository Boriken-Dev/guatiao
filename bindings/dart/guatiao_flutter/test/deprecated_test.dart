// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// A field the schema marks `deprecated`.
import 'package:flutter_test/flutter_test.dart';

import 'harness.dart';

Map<String, Object?> old(String title) => {
  'type': 'string',
  'title': title,
  'deprecated': true,
};

void main() {
  setUpAll(setUpGuatiao);

  testWidgets(
    'a deprecated field shows only where it holds something, marked',
    (tester) async {
      final model = await show(
        tester,
        {
          ...obj({
            'name': {'type': 'string', 'title': 'Name'},
            'unset': old('Unset'),
            'nothing': old('Nothing'),
            'host': old('Host'),
            'needed': old('Needed'),
            'tags': {
              'type': 'array',
              'title': 'Tags',
              'items': {'type': 'string'},
              'deprecated': true,
            },
            'auth': {
              'type': 'object',
              'x-variant-tag': 'kind',
              'oneOf': [
                obj({
                  'kind': {'const': 'token'},
                  'token': old('Token'),
                  'realm': old('Realm'),
                }),
              ],
            },
          }),
          'required': ['needed'],
        },
        value: {
          'nothing': null,
          'host': 'a.example',
          'tags': ['one'],
          'auth': {'kind': 'token', 'realm': 'r'},
        },
      );
      expect(field('name'), findsOneWidget);
      expect(field('unset'), findsNothing);
      expect(field('nothing'), findsNothing);
      expect(field('auth.token'), findsNothing);
      expect(field('auth.realm'), findsOneWidget);
      expect(find.text('Name'), findsOneWidget);
      expect(find.text('Host (deprecated)'), findsOneWidget);
      expect(find.text('Tags (deprecated)'), findsOneWidget);
      expect(find.text('Add to Tags'), findsOneWidget);
      expect(find.text('Needed (deprecated) (required)'), findsOneWidget);
      // Nothing is taken out for not being shown.
      expect(model.shownValue(), model.value());
      expect(model.check().keys, ['needed']);
    },
  );

  testWidgets('a deprecated field being emptied stays', (tester) async {
    final model = await show(
      tester,
      obj({'host': old('Host')}),
      value: {'host': 'a'},
    );
    await tester.enterText(textIn('host'), '');
    await tester.pumpAndSettle();
    expect(model.holds('host'), isFalse);
    expect(field('host'), findsOneWidget);
    await tester.enterText(textIn('host'), 'b');
    expect(model.value(), {'host': 'b'});
  });
}
