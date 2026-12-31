// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// A box with suggestions and a number-or-word box show the placeholder.
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

class _Words extends FormWords {
  const _Words();

  @override
  FieldText? textOf(String path, String fieldPath, FieldSchema field) =>
      const FieldText(placeholder: 'from the app');
}

final _schema = obj({
  'town': {
    'type': 'string',
    'examples': ['ponce', 'lares'],
  },
  'zone': {
    'type': 'string',
    'default': 'north',
    'examples': ['north', 'south'],
  },
  'city': {'type': 'string', 'format': 'city'},
  'limit': {
    'default': 10,
    'anyOf': [
      {'type': 'integer'},
      {
        'type': 'string',
        'enum': ['none'],
      },
    ],
  },
});

const _form = {
  'fields': {
    'town': {'placeholder': 'a town'},
    'zone': {'placeholder': 'a zone'},
    'city': {'placeholder': 'a city'},
    'limit': {'placeholder': 'a number'},
  },
};

FieldChoices? _cities(FormFieldSlot slot) =>
    slot.format == 'city' ? const FieldChoices(['ponce'], open: true) : null;

String? _hint(WidgetTester tester, String path) => tester
    .widget<TextField>(
      find.descendant(
        of: field(path),
        matching: find.byType(TextField),
        matchRoot: true,
      ),
    )
    .decoration
    ?.hintText;

void main() {
  setUpAll(setUpGuatiao);

  testWidgets('the form\'s placeholder stands over the default', (
    tester,
  ) async {
    await show(tester, _schema, form: _form, choicesFor: _cities);
    expect(_hint(tester, 'town'), 'a town');
    expect(_hint(tester, 'zone'), 'a zone');
    expect(_hint(tester, 'city'), 'a city');
    expect(_hint(tester, 'limit'), 'a number');
  });

  testWidgets('the app\'s placeholder stands over the form\'s', (tester) async {
    await show(
      tester,
      _schema,
      form: _form,
      choicesFor: _cities,
      words: const _Words(),
    );
    for (final path in ['town', 'zone', 'city', 'limit']) {
      expect(_hint(tester, path), 'from the app', reason: path);
    }
  });

  testWidgets('with no placeholder the default is shown', (tester) async {
    await show(tester, _schema, choicesFor: _cities);
    expect(_hint(tester, 'town'), isNull);
    expect(_hint(tester, 'zone'), 'Default: north');
    expect(_hint(tester, 'limit'), 'Default: 10');
  });

  testWidgets('a box with the word chosen shows none', (tester) async {
    await show(tester, _schema, form: _form, value: {'limit': 'none'});
    expect(_hint(tester, 'limit'), isNull);
  });
}
