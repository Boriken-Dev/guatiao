// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Which optional booleans are a choice of three is asked per field.

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

void main() {
  setUpAll(setUpGuatiao);

  testWidgets('a flag with a default stays a switch beside a choice', (
    tester,
  ) async {
    final asked = <String>{};
    await show(
      tester,
      {
        'type': 'object',
        'properties': {
          'flag': {'type': 'boolean', 'default': true},
          'maybe': {'type': 'boolean'},
          'needed': {'type': 'boolean'},
          'name': {'type': 'string'},
        },
        'required': ['needed'],
      },
      unsetChoice: (slot) {
        asked.add(slot.path);
        return !slot.schema.hasDefault;
      },
    );
    Finder drawnAs<T>(String path) => find.descendant(
      of: field(path),
      matching: find.byType(T),
      matchRoot: true,
    );
    expect(drawnAs<SwitchListTile>('flag'), findsOneWidget);
    expect(drawnAs<DropdownButtonFormField<int>>('maybe'), findsOneWidget);
    expect(drawnAs<SwitchListTile>('needed'), findsOneWidget);
    expect(asked, {'flag', 'maybe'});
  });
}
