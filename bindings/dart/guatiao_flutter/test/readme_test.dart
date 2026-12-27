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

// The README's words example, as it is written there.
class Palabras extends FormWords {
  const Palabras();

  // The app's own words, by each field's path without list positions and
  // map keys.
  static const _fields = {'name': 'Nombre', 'agents.name': 'Nombre'};
  static const _choices = {'mode=fast': 'Rápido'};

  @override
  FieldText? textOf(String path, String fieldPath, FieldSchema field) {
    final title = _fields[fieldPath];
    return title == null ? null : FieldText(title: title);
  }

  @override
  SectionText? sectionOf(String path, String fieldPath, String id) =>
      id == 'net' ? const SectionText(title: 'Red') : null;

  @override
  ChoiceText? choiceOf(
    String path,
    String fieldPath,
    FieldSchema field,
    Object? value,
  ) {
    final label = _choices['$fieldPath=$value'];
    return label == null ? null : ChoiceText(label: label);
  }

  @override
  String? armOf(
    String path,
    String fieldPath,
    FieldSchema field,
    Object? name,
  ) => fieldPath == 'shape' && name == 'tcp' ? 'Por TCP' : null;

  @override
  String requiredTitle(String title) => '$title (obligatorio)';
  // ... every other text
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

  testWidgets('the README words example speaks of each field by its path', (
    tester,
  ) async {
    final model = FormModel(
      schema: {
        'type': 'object',
        'properties': {
          'mode': {
            'type': 'string',
            'x-section': 'net',
            'enum': ['fast', 'slow'],
          },
          'shape': {
            'x-variant-tag': 'kind',
            'oneOf': [
              {
                'type': 'object',
                'properties': {
                  'kind': {'const': 'tcp'},
                },
              },
            ],
          },
          'agents': {
            'type': 'array',
            'items': {
              'type': 'object',
              'properties': {
                'name': {'type': 'string', 'title': 'Name'},
              },
            },
          },
        },
      },
      value: {
        'mode': 'fast',
        'shape': {'kind': 'tcp'},
        'agents': [<String, Object?>{}, <String, Object?>{}],
      },
      words: const Palabras(),
    );
    addTearDown(model.dispose);
    await tester.pumpWidget(readmeExample(model));
    expect(find.text('Red'), findsOneWidget);
    expect(find.text('R\u00e1pido'), findsWidgets);
    expect(find.text('Por TCP'), findsWidgets);
    expect(find.text('Nombre'), findsNWidgets(2));
    model.words = const FormWords();
    await tester.pump();
    expect(find.text('Name'), findsNWidgets(2));
    expect(find.text('fast'), findsWidgets);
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
