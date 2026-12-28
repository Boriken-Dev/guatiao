// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// An application may dispose its model while the form is still in the tree.
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

const text = {'type': 'string'};
const secret = {'type': 'string', 'x-sensitive': true};

void main() {
  setUpAll(setUpGuatiao);

  for (final (what, schema, value, offered, boxes) in [
    ('a text box', text, 'a', null, 1),
    ('a secret\'s box', secret, 'a', null, 1),
    (
      'choices from the application, with no box',
      text,
      'a',
      const FieldChoices(['a', 'b']),
      0,
    ),
    (
      'choices that take what is typed',
      text,
      'a',
      const FieldChoices(['a', 'b'], open: true),
      1,
    ),
    (
      'a number or a word',
      {
        'anyOf': [
          {'type': 'integer'},
          {'const': 'unlimited'},
        ],
      },
      3,
      null,
      1,
    ),
    (
      // With the box for a new key.
      'the entry of a map',
      {'type': 'object', 'additionalProperties': text},
      {'A': '1'},
      null,
      2,
    ),
    (
      'a secret entry of a map',
      {'type': 'object', 'additionalProperties': secret},
      {'A': '1'},
      null,
      2,
    ),
    ('a list\'s add box', {'type': 'array', 'items': text}, ['a'], null, 1),
  ]) {
    testWidgets('a form leaves the tree after its model, $what', (
      tester,
    ) async {
      final model = FormModel(schema: obj({'f': schema}), value: {'f': value});
      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: IntakeFormView(model: model, choicesFor: (_) => offered),
          ),
        ),
      );
      expect(find.byType(EditableText), findsNWidgets(boxes));
      model.dispose();
      await tester.pumpWidget(const SizedBox());
      expect(tester.takeException(), isNull);
    });
  }
}
