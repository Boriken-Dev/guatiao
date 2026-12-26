// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Text typed in an add box whose part is then closed or changed: it is
// still counted, and there when the box is drawn again.
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

Finder addBox(String path) => find.byKey(Key('form-add-$path'));

String textOf(WidgetTester tester, String path) =>
    tester.widget<TextField>(addBox(path)).controller!.text;

Map<String, Object?> get tags => {
  'type': 'array',
  'items': {'type': 'string'},
};

/// Draws each entry folded by a tile of the app's own, which drops what it
/// folds away.
Widget fold(BuildContext context, FormEntrySlot entry, Widget standard) =>
    ExpansionTile(
      title: Text('fold ${entry.path}'),
      initiallyExpanded: true,
      children: [standard],
    );

/// Folds or opens an entry with no pointer: in a browser a press outside a
/// text box takes its focus, which adds what is typed.
Future<void> toggle(WidgetTester tester, String path) async {
  final tile = find.ancestor(
    of: find.text('fold $path'),
    matching: find.byType(ListTile),
  );
  tester.widget<ListTile>(tile).onTap!();
  await tester.pumpAndSettle();
}

void main() {
  setUpAll(setUpGuatiao);

  final agents = obj({
    'agents': {
      'type': 'array',
      'items': obj({
        'tags': tags,
        'pins': {
          'type': 'array',
          'items': {'type': 'integer', 'writeOnly': true},
        },
        'env': {
          'type': 'object',
          'additionalProperties': {'type': 'string'},
        },
      }),
    },
  });

  Future<FormModel> open(WidgetTester tester, {int count = 1}) => show(
    tester,
    agents,
    value: {
      'agents': [for (var at = 0; at < count; at++) <String, Object?>{}],
    },
    entryBuilder: fold,
  );

  for (final path in ['agents[0].tags', 'agents[0].env']) {
    testWidgets('$path is there when its closed entry is opened again', (
      tester,
    ) async {
      final model = await open(tester);
      await tester.enterText(addBox(path), 'typed');
      await toggle(tester, 'agents[0]');
      expect(addBox(path), findsNothing);
      await toggle(tester, 'agents[0]');
      expect(textOf(tester, path), 'typed');

      await toggle(tester, 'agents[0]');
      expect(model.commitPendingEntries(), isEmpty);
      final held = (model.value()['agents'] as List).single as Map;
      expect(
        held[path.split('.').last],
        path.endsWith('tags') ? ['typed'] : {'typed': ''},
      );
      await toggle(tester, 'agents[0]');
      expect(textOf(tester, path), '');
    });
  }

  testWidgets('a refused secret in a closed entry is still reported', (
    tester,
  ) async {
    final model = await open(tester);
    await tester.enterText(addBox('agents[0].pins'), 'private text');
    await toggle(tester, 'agents[0]');
    final refused = model.commitPendingEntries();
    expect(refused.keys, ['agents[0].pins']);
    expect(refused.toString(), isNot(contains('private')));
    await toggle(tester, 'agents[0]');
    final box = tester.widget<TextField>(addBox('agents[0].pins'));
    expect(box.controller!.text, 'private text');
    expect(box.decoration!.errorText, refused['agents[0].pins']);
    expect(box.controller.toString(), isNot(contains('private')));
  });

  testWidgets('text of a closed entry moves and is removed with it', (
    tester,
  ) async {
    final model = await open(tester, count: 2);
    await tester.enterText(addBox('agents[1].tags'), 'second');
    await toggle(tester, 'agents[1]');
    model.moveInList('agents', 1, 0);
    await tester.pumpAndSettle();
    expect(model.commitPendingEntries(), isEmpty);
    expect(model.value()['agents'], [
      {
        'tags': ['second'],
      },
      <String, Object?>{},
    ]);

    await tester.enterText(addBox('agents[1].tags'), 'gone');
    await toggle(tester, 'agents[1]');
    model.removeFromList('agents', 1);
    await tester.pumpAndSettle();
    expect(model.commitPendingEntries(), isEmpty);
    expect((model.value()['agents'] as List), hasLength(1));
  });

  testWidgets('text stays with the model while no view draws it', (
    tester,
  ) async {
    final model = await show(tester, obj({'tags': tags}));
    await tester.enterText(addBox('tags'), 'kept');
    await tester.pumpWidget(const SizedBox());
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: SingleChildScrollView(child: IntakeFormView(model: model)),
        ),
      ),
    );
    expect(textOf(tester, 'tags'), 'kept');
    await tester.pumpWidget(const SizedBox());
    expect(model.commitPendingEntries(), isEmpty);
    expect(model.value()['tags'], ['kept']);
    model.discardPendingEntries();
    expect(model.commitPendingEntries(), isEmpty);
  });

  testWidgets('a box in a dialog that is closed loses nothing', (tester) async {
    final model = await show(
      tester,
      obj({
        'group': obj({'tags': tags}),
      }),
      form: {
        'fields': {
          'group': {'widget': 'dialog'},
        },
      },
    );
    await tester.tap(find.byKey(const Key('form-open-group')));
    await tester.pumpAndSettle();
    await tester.enterText(addBox('group.tags'), 'typed');
    await tester.tap(find.byKey(const Key('form-close-group')));
    await tester.pumpAndSettle();
    expect(model.commitPendingEntries(), isEmpty);
    expect(model.value()['group'], {
      'tags': ['typed'],
    });
  });

  testWidgets('a field hidden keeps its text, not added, until shown', (
    tester,
  ) async {
    final model = await show(
      tester,
      obj({
        'on': {'type': 'boolean'},
        'tags': tags,
      }),
      form: {
        'fields': {
          'tags': {
            'visibleWhen': {'field': 'on', 'equals': true},
          },
        },
      },
      value: {'on': true},
    );
    await tester.enterText(addBox('tags'), 'typed');
    model.setValue('on', false);
    await tester.pumpAndSettle();
    expect(addBox('tags'), findsNothing);
    expect(model.commitPendingEntries(), isEmpty);
    expect(model.value().containsKey('tags'), isFalse);
    model.setValue('on', true);
    await tester.pumpAndSettle();
    expect(textOf(tester, 'tags'), 'typed');
  });

  testWidgets('taking one of several values out keeps what is typed', (
    tester,
  ) async {
    final model = await show(
      tester,
      obj({
        'one': {
          'anyOf': [
            {'type': 'string'},
            tags,
          ],
        },
      }),
      value: {
        'one': ['a', 'b'],
      },
    );
    await tester.enterText(addBox('one'), 'typed');
    model.removeFromList('one', 0);
    await tester.pumpAndSettle();
    expect(textOf(tester, 'one'), 'typed');
    model.removeFromList('one', 0);
    await tester.pumpAndSettle();
    expect(textOf(tester, 'one'), 'typed');
  });

  testWidgets('text typed for one part comes back with it', (tester) async {
    final model = await show(
      tester,
      obj({
        'provider': {
          'type': 'string',
          'enum': ['a', 'b'],
        },
        'settings': {'type': 'object'},
      }),
      value: {'provider': 'a'},
      partFor: (field) {
        if (field.path != 'settings') return null;
        final id = field.holder!.asMap()['provider']!.toDart() as String;
        return FormPartReady(id, schema: obj({'tags': tags}));
      },
    );
    await tester.enterText(addBox('settings.tags'), 'for a');
    model.setValue('provider', 'b');
    await tester.pumpAndSettle();
    expect(textOf(tester, 'settings.tags'), '');
    expect(model.commitPendingEntries(), isEmpty);
    expect(model.value().containsKey('settings'), isFalse);
    model.setValue('provider', 'a');
    await tester.pumpAndSettle();
    expect(textOf(tester, 'settings.tags'), 'for a');
  });
}
