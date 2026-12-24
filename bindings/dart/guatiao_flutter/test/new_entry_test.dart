// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

Future<FormModel> draw(
  WidgetTester tester, {
  Object? value,
  NewEntry? newEntry,
}) async {
  final model = FormModel(schema: schema, value: value);
  addTearDown(model.dispose);
  tester.view.physicalSize = const Size(900, 3000);
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  await tester.pumpWidget(
    MaterialApp(
      home: Scaffold(
        body: SingleChildScrollView(
          child: IntakeFormView(model: model, newEntry: newEntry),
        ),
      ),
    ),
  );
  return model;
}

final schema = obj({
  'agents': {
    'type': 'array',
    'title': 'Agent',
    'items': obj({
      'name': {'type': 'string'},
      'port': {'type': 'integer', 'default': 80},
      'token': {'type': 'string', 'writeOnly': true},
    }),
  },
  'env': {
    'type': 'object',
    'title': 'Env',
    'additionalProperties': obj({
      'value': {'type': 'string'},
    }),
  },
});

Future<void> addAgent(WidgetTester tester) async {
  await tester.tap(find.byKey(const Key('form-add-agents')));
  await tester.pump();
}

Future<void> addEnv(WidgetTester tester, String key) async {
  await tester.enterText(find.byKey(const Key('form-add-env')), key);
  await tester.testTextInput.receiveAction(TextInputAction.done);
  await tester.pump();
}

void main() {
  setUpAll(setUpGuatiao);

  testWidgets('without it an entry begins empty', (tester) async {
    final m = await draw(tester);
    await addAgent(tester);
    await addEnv(tester, 'HOME');
    expect(m.value(), {
      'agents': [<String, Object?>{}],
      'env': {'HOME': <String, Object?>{}},
    });
  });

  testWidgets('an entry of a list begins with what it answers', (tester) async {
    final asked = <String>[];
    final m = await draw(
      tester,
      value: {
        'agents': [
          {'name': 'a'},
        ],
      },
      newEntry: (field) {
        asked.add(field.path);
        // The list holds a secret's field: its slot gives no value.
        final count = field.model.lengthOf(field.path);
        return {'name': 'agent ${count + 1}'};
      },
    );
    await addAgent(tester);
    expect(asked, ['agents']);
    // A key not given takes its default, and is not written.
    expect(m.value()['agents'], [
      {'name': 'a'},
      {'name': 'agent 2'},
    ]);
    expect(
      tester.widget<EditableText>(textIn('agents[1].name')).controller.text,
      'agent 2',
    );
  });

  testWidgets('an entry of a map begins with what it answers', (tester) async {
    final asked = <String>[];
    final m = await draw(
      tester,
      newEntry: (field) {
        asked.add(field.path);
        return {'value': '/usr'};
      },
    );
    await addEnv(tester, 'HOME');
    expect(asked, ['env']);
    expect(m.value()['env'], {
      'HOME': {'value': '/usr'},
    });
  });

  testWidgets('null begins an empty entry', (tester) async {
    final m = await draw(tester, newEntry: (field) => null);
    await addAgent(tester);
    expect(m.value()['agents'], [<String, Object?>{}]);
  });

  testWidgets('a key given is written, its default or not', (tester) async {
    final m = await draw(tester, newEntry: (field) => {'port': 80});
    await addAgent(tester);
    expect(m.value()['agents'], [
      {'port': 80},
    ]);
  });

  testWidgets('what is not a map is refused, naming no value', (tester) async {
    final m = await draw(tester, newEntry: (field) => 's3cret');
    await addAgent(tester);
    final error = tester.takeException();
    expect(error, isA<ArgumentError>());
    expect('$error', isNot(contains('s3cret')));
    expect(m.value(), <String, Object?>{});
  });

  testWidgets('a secret it begins with is held, not shown', (tester) async {
    final semantics = tester.ensureSemantics();
    final m = await draw(
      tester,
      newEntry: (field) => {'name': 'n', 'token': 'n3w-s3cret'},
    );
    await addAgent(tester);
    expect(m.value()['agents'], [
      {'name': 'n', 'token': 'n3w-s3cret'},
    ]);
    final box = tester.widget<EditableText>(textIn('agents[0].token'));
    expect(box.controller.text, isEmpty);
    expect(find.text('Set; type to replace it'), findsOneWidget);
    expect(find.textContaining('n3w-s3cret'), findsNothing);
    var root = tester.getSemantics(find.byType(IntakeFormView));
    while (root.parent != null) {
      root = root.parent!;
    }
    void walk(SemanticsNode node) {
      final data = node.getSemanticsData();
      for (final said in [data.label, data.hint, data.value, data.tooltip]) {
        expect(said, isNot(contains('n3w-s3cret')));
      }
      node.visitChildren((child) {
        walk(child);
        return true;
      });
    }

    walk(root);
    // Typing over it and emptying the box again keeps it.
    await tester.enterText(textIn('agents[0].token'), 'x');
    await tester.enterText(textIn('agents[0].token'), '');
    expect(m.read('agents[0].token'), 'n3w-s3cret');
    semantics.dispose();
  });
}
