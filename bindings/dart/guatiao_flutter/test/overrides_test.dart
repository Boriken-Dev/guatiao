// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// What a person types goes through the model's own methods, so an app's
// subclass may read it its own way.
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

class _Reading extends FormModel {
  _Reading({required super.schema});

  @override
  void setText(String path, String? text, {FieldSchema? at}) =>
      super.setText(path, text?.toUpperCase(), at: at);

  @override
  String? addTextToList(
    String path,
    String text, {
    FieldSchema? at,
    FieldSchema? schema,
  }) {
    for (final each in text.split(';')) {
      final refused = super.addTextToList(path, each, at: at, schema: schema);
      if (refused != null) return refused;
    }
    return null;
  }
}

void main() {
  setUpAll(setUpGuatiao);

  testWidgets('a subclass reads what is typed its own way', (tester) async {
    final model = _Reading(
      schema: obj({
        'code': {'type': 'string'},
        'host': {
          'type': 'string',
          'examples': ['alpha'],
        },
        'tags': {
          'type': 'array',
          'items': {'type': 'string'},
        },
      }),
    );
    addTearDown(model.dispose);
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: SingleChildScrollView(child: IntakeFormView(model: model)),
        ),
      ),
    );
    await tester.enterText(textIn('code'), 'ab');
    expect(model.read('code'), 'AB');
    await tester.enterText(textIn('host'), 'beta');
    await tester.pumpAndSettle();
    expect(model.read('host'), 'BETA');

    final box = find.byKey(const Key('form-add-tags'));
    await tester.enterText(box, 'one;two');
    await tester.testTextInput.receiveAction(TextInputAction.done);
    await tester.pumpAndSettle();
    expect(model.read('tags'), ['one', 'two']);
    await tester.enterText(box, 'three;four');
    expect(model.commitPendingEntries(), isEmpty);
    expect(model.read('tags'), ['one', 'two', 'three', 'four']);
  });
}
