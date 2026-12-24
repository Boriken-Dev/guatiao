// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'support.dart';

// The README's example, as it is written there.
FormModel readmeModel() {
  return FormModel(
    schema: {
      'type': 'object',
      'properties': {
        'name': {'type': 'string', 'title': 'Name'},
        'retries': {'type': 'integer', 'title': 'Retries', 'minimum': 0},
        'verbose': {'type': 'boolean', 'title': 'Verbose'},
      },
    },
    value: {'name': 'demo', 'retries': 3},
  );
}

Widget readmeExample(FormModel model) {
  return MaterialApp(
    home: Scaffold(
      body: SingleChildScrollView(child: IntakeFormView(model: model)),
    ),
  );
}

// The README's parts example, as it is written there.
FormModel readmeParts(
  Map<String, Object?> stored,
  Map<String, Map<String, Object?>> catalog,
) {
  final model = FormModel(
    schema: {
      'type': 'object',
      'properties': {
        'provider': {'type': 'string', 'title': 'Provider'},
        'settings': {'type': 'object', 'title': 'Settings'},
      },
    },
    value: stored,
    partFor: (field) {
      if (field.path != 'settings') return null;
      final chosen = field.holder?.asMap()['provider']?.toDart();
      if (chosen is! String) return null;
      final schema = catalog[chosen];
      return schema == null
          ? FormPartPending(chosen)
          : FormPartReady(chosen, schema: schema);
    },
  );
  // Once the catalog knows more:
  model.partsChanged();
  return model;
}

// The README's entries example, as it is written there.
Widget readmeEntries(FormModel model) {
  return IntakeFormView(
    model: model,
    entryBuilder: (context, entry, standard) => Row(
      children: [
        for (final member in entry.members.values) Expanded(child: member),
        ...entry.buttons,
      ],
    ),
    newEntry: (field) => {
      'name': 'agent ${field.model.lengthOf(field.path) + 1}',
    },
  );
}

void main() {
  setUpAll(setUpGuatiao);

  testWidgets('the README entries example draws an entry on one line', (
    tester,
  ) async {
    final model = FormModel(
      schema: {
        'type': 'object',
        'properties': {
          'agents': {
            'type': 'array',
            'title': 'Agent',
            'items': {
              'type': 'object',
              'properties': {
                'name': {'type': 'string'},
                'port': {'type': 'integer'},
              },
            },
          },
        },
      },
      value: {
        'agents': [
          {'name': 'a', 'port': 1},
        ],
      },
    );
    addTearDown(model.dispose);
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: SingleChildScrollView(child: readmeEntries(model)),
        ),
      ),
    );
    final row = find.ancestor(
      of: find.byKey(const Key('form-field-agents[0].name')),
      matching: find.byType(Row),
    );
    expect(
      find.descendant(
        of: row,
        matching: find.byKey(const Key('form-field-agents[0].port')),
      ),
      findsOneWidget,
    );
    await tester.tap(find.byKey(const Key('form-add-agents')));
    await tester.pump();
    expect(model.value()['agents'], [
      {'name': 'a', 'port': 1},
      {'name': 'agent 2'},
    ]);
  });

  test('the README parts example asks, then draws, the settings', () {
    final catalog = <String, Map<String, Object?>>{};
    const stored = {
      'provider': 'a',
      'settings': {'url': 'http://a'},
    };
    final model = readmeParts(stored, catalog);
    addTearDown(model.dispose);
    expect(model.check().keys, ['settings']);
    catalog['a'] = {
      'type': 'object',
      'properties': {
        'url': {'type': 'string'},
      },
    };
    model.partsChanged();
    expect(model.check(), isEmpty);
    expect(model.field('settings.url'), isNotNull);
    expect(model.value(), stored);
  });

  testWidgets('the README example draws its three fields', (tester) async {
    final model = readmeModel();
    addTearDown(model.dispose);
    await tester.pumpWidget(readmeExample(model));
    expect(find.text('Name'), findsWidgets);
    expect(find.text('Retries'), findsWidgets);
    expect(find.text('Verbose'), findsWidgets);
    expect(find.text('demo'), findsOneWidget);
    // What the README says the model answers.
    expect(model.value(), {'name': 'demo', 'retries': 3});
  });
}
