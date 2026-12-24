// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

String treeOf(WidgetTester tester) => tester
    .element(find.byType(IntakeFormView))
    .toStringDeep()
    .replaceAll(RegExp('#[0-9a-f]{5}'), '#');

/// Draws [model] with [entryBuilder], in a frame of the suite's size.
Future<void> draw(
  WidgetTester tester,
  FormModel model, {
  EntryBuilder? entryBuilder,
  Map<String, String> unavailable = const {},
  FieldBuilder? fieldBuilder,
  FieldFrame? frame,
}) async {
  tester.view.physicalSize = const Size(900, 3000);
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  await tester.pumpWidget(
    MaterialApp(
      home: Scaffold(
        body: SingleChildScrollView(
          child: IntakeFormView(
            model: model,
            entryBuilder: entryBuilder,
            unavailable: unavailable,
            fieldBuilder: fieldBuilder,
            frame: frame,
          ),
        ),
      ),
    ),
  );
}

FormModel open(Map<String, Object?> schema, Object? value) {
  final model = FormModel(schema: schema, value: value);
  addTearDown(model.dispose);
  return model;
}

/// An entry on one line: its members side by side, then its buttons.
Widget oneLine(BuildContext context, FormEntrySlot entry, Widget standard) =>
    _Line(entry.path, [
      for (final member in entry.members.values) Expanded(child: member),
      ...entry.buttons,
    ]);

/// A row that says which entry it draws, for a finder; its key is not its
/// path, which would remount it whenever the entry moves.
class _Line extends StatelessWidget {
  const _Line(this.path, this.children);

  final String path;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) =>
      Row(crossAxisAlignment: CrossAxisAlignment.start, children: children);
}

Finder line(String path) =>
    find.byWidgetPredicate((widget) => widget is _Line && widget.path == path);

void main() {
  setUpAll(setUpGuatiao);

  final agents = obj({
    'agents': {
      'type': 'array',
      'title': 'Agent',
      'items': obj({
        'name': {'type': 'string', 'title': 'Name'},
        'port': {'type': 'integer', 'title': 'Port'},
        'token': {'type': 'string', 'writeOnly': true},
        'notes': {'type': 'string', 'x-advanced': true},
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
  Map<String, Object?> stored() => {
    'agents': [
      {'name': 'a', 'port': 1, 'token': 's3cret'},
      {'name': 'b', 'port': 2},
      {'name': 'c', 'port': 3},
    ],
    'env': {
      'PATH': {'value': '/bin'},
    },
  };

  group('an entry builder', () {
    testWidgets('returning the standard entry changes nothing', (tester) async {
      final model = open(agents, stored());
      await draw(tester, model);
      final without = treeOf(tester);
      await draw(
        tester,
        model,
        entryBuilder: (context, entry, standard) => standard,
      );
      expect(treeOf(tester), without);
    });

    testWidgets('is asked for each entry of a list and of a map of groups', (
      tester,
    ) async {
      final slots = <String, FormEntrySlot>{};
      final model = open(agents, stored());
      await draw(
        tester,
        model,
        entryBuilder: (context, entry, standard) {
          slots[entry.path] = entry;
          return standard;
        },
      );
      expect(slots.keys, ['agents[0]', 'agents[1]', 'agents[2]', 'env[PATH]']);
      final first = slots['agents[0]']!;
      expect(first.model, same(model));
      expect(first.ownerPath, 'agents');
      expect(first.position, 0);
      expect(first.entryKey, isNull);
      expect(first.title, 'Agent 1');
      expect(first.schema.memberKeys, contains('name'));
      expect(first.enabled, isTrue);
      expect(first.reason, isNull);
      expect(first.lock, isNull);
      expect(first.members.keys, ['name', 'port', 'token']);
      expect(first.advanced.keys, ['notes']);
      expect(first.moveUp, isNull);
      expect(first.moveDown, isNotNull);
      expect(first.remove, isNotNull);
      expect(first.toString(), isNot(contains('s3cret')));
      final env = slots['env[PATH]']!;
      expect(env.ownerPath, 'env');
      expect(env.entryKey, 'PATH');
      expect(env.position, isNull);
      expect(env.title, 'PATH');
      expect(env.moveUp, isNull);
      expect(env.moveDown, isNull);
      expect(env.members.keys, ['value']);
      // The buttons drawn are the slot's, found by their keys.
      Widget found(String key) => tester.widget(find.byKey(Key(key)));
      expect(env.buttons, [found('form-remove-env-PATH')]);
      expect(first.buttons, [
        found('form-up-agents-0'),
        found('form-down-agents-0'),
        found('form-remove-agents-0'),
      ]);
      expect(
        [for (final button in first.buttons) (button as IconButton).tooltip],
        ['Move Agent 1 up', 'Move Agent 1 down', 'Remove Agent 1'],
      );
    });

    testWidgets('says why an entry may not be changed or taken out', (
      tester,
    ) async {
      final slots = <String, FormEntrySlot>{};
      final model = open(agents, stored());
      await draw(
        tester,
        model,
        unavailable: {
          'agents[1]': 'Kept by the admin',
          'env[PATH].value': 'Set by the system',
        },
        entryBuilder: (context, entry, standard) {
          slots[entry.path] = entry;
          return standard;
        },
      );
      final second = slots['agents[1]']!;
      expect(second.reason, 'Kept by the admin');
      expect(second.lock, 'Kept by the admin');
      expect(second.enabled, isFalse);
      expect(second.remove, isNull);
      expect(second.moveUp, isNull);
      expect(second.moveDown, isNull);
      // Taking out one before it would move it.
      expect(slots['agents[0]']!.lock, 'Kept by the admin');
      expect(slots['agents[0]']!.moveDown, isNull);
      final third = slots['agents[2]']!;
      expect(third.lock, isNull);
      expect(third.remove, isNotNull);
      expect(third.moveUp, isNull);
      final env = slots['env[PATH]']!;
      expect(env.reason, isNull);
      expect(env.lock, 'Set by the system');
      expect(env.remove, isNull);
      expect((env.buttons.single as IconButton).tooltip, 'Set by the system');
    });

    testWidgets('a disabled form gives no callbacks', (tester) async {
      final slots = <FormEntrySlot>[];
      final model = open(agents, stored());
      tester.view.physicalSize = const Size(900, 3000);
      addTearDown(tester.view.reset);
      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: SingleChildScrollView(
              child: IntakeFormView(
                model: model,
                enabled: false,
                entryBuilder: (context, entry, standard) {
                  slots.add(entry);
                  return standard;
                },
              ),
            ),
          ),
        ),
      );
      for (final entry in slots) {
        expect(entry.enabled, isFalse);
        expect(entry.moveUp ?? entry.moveDown ?? entry.remove, isNull);
      }
    });

    testWidgets('lists the members of a part beside a field', (tester) async {
      final schema = obj({
        'routes': {
          'type': 'array',
          'items': obj({
            'kind': {'type': 'string'},
            'settings': {'type': 'object'},
          }),
        },
      });
      final model = FormModel(
        schema: schema,
        value: {
          'routes': [
            {'kind': 'http', 'url': 'u'},
          ],
        },
        partFor: (field) => field.path.endsWith('.settings')
            ? FormPartReady(
                'http',
                beside: true,
                schema: obj({
                  'url': {'type': 'string'},
                }),
              )
            : null,
      );
      addTearDown(model.dispose);
      FormEntrySlot? seen;
      await draw(
        tester,
        model,
        entryBuilder: (context, entry, standard) {
          seen = entry;
          return standard;
        },
      );
      expect(seen!.members.keys, ['kind', 'url']);
    });

    testWidgets('draws an entry on one line that moves, removes and types', (
      tester,
    ) async {
      final semantics = tester.ensureSemantics();
      final model = open(agents, stored());
      await draw(tester, model, entryBuilder: oneLine);
      expect(line('agents[0]'), findsOneWidget);
      expect(
        find.descendant(
          of: line('agents[0]'),
          matching: field('agents[0].name'),
        ),
        findsOneWidget,
      );
      // The members behind "more settings" are left out.
      expect(field('agents[0].notes'), findsNothing);
      // Each button keeps its name.
      expect(
        tester.getSemantics(find.byKey(const Key('form-up-agents-1'))),
        matchesSemantics(
          tooltip: 'Move Agent 2 up',
          isButton: true,
          hasEnabledState: true,
          isEnabled: true,
          isFocusable: true,
          hasTapAction: true,
          hasFocusAction: true,
        ),
      );
      await tester.tap(find.byKey(const Key('form-down-agents-0')));
      await tester.pump();
      expect(
        [
          for (final entry in model.value()['agents']! as List)
            (entry as Map)['name'],
        ],
        ['b', 'a', 'c'],
      );
      await tester.tap(find.byKey(const Key('form-remove-agents-2')));
      await tester.pump();
      expect(
        [
          for (final entry in model.value()['agents']! as List)
            (entry as Map)['name'],
        ],
        ['b', 'a'],
      );
      await tester.enterText(textIn('agents[1].name'), 'z');
      expect(model.read('agents[1].name'), 'z');
      // A refusal shows at the member that holds it.
      await tester.enterText(textIn('agents[1].port'), 'x');
      await tester.pump();
      expect(model.issues.keys, ['agents[1].port']);
      expect(
        find.descendant(
          of: line('agents[1]'),
          matching: find.text('A whole number, please.'),
        ),
        findsOneWidget,
      );
      await tester.tap(find.byKey(const Key('form-remove-env-PATH')));
      await tester.pump();
      expect(model.value()['env'], <String, Object?>{});
      semantics.dispose();
    });

    testWidgets('a field builder and a frame apply to its members', (
      tester,
    ) async {
      final model = open(agents, stored());
      await draw(
        tester,
        model,
        entryBuilder: oneLine,
        fieldBuilder: (context, slot, standard) => slot.path == 'agents[0].port'
            ? Text('port ${slot.value}')
            : standard,
        frame: (context, slot, control) => Column(
          children: [
            ExcludeSemantics(child: Text('framed ${slot.path}')),
            control,
          ],
        ),
      );
      expect(
        find.descendant(of: line('agents[0]'), matching: find.text('port 1')),
        findsOneWidget,
      );
      expect(
        find.descendant(
          of: line('agents[1]'),
          matching: find.text('framed agents[1].name'),
        ),
        findsOneWidget,
      );
    });
  });

  group('an entry keeps its controls', () {
    Future<void> check(WidgetTester tester, EntryBuilder? builder) async {
      final model = open(agents, stored());
      await draw(tester, model, entryBuilder: builder);
      await tester.tap(textIn('agents[2].name'));
      await tester.pump();
      State<StatefulWidget> stateOf(String path) => tester.state(
        find.ancestor(of: textIn(path), matching: find.byType(TextField)),
      );
      bool focused(String path) =>
          tester.widget<EditableText>(textIn(path)).focusNode.hasFocus;
      final before = stateOf('agents[2].name');
      expect(focused('agents[2].name'), isTrue);
      // It moves up one.
      model.moveInList('agents', 2, 1);
      await tester.pump();
      expect(stateOf('agents[1].name'), same(before));
      expect(focused('agents[1].name'), isTrue);
      // Another before it is taken out.
      model.removeFromList('agents', 0);
      await tester.pump();
      expect(stateOf('agents[0].name'), same(before));
      expect(focused('agents[0].name'), isTrue);
      tester.testTextInput.enterText('typed');
      await tester.pump();
      expect(model.read('agents[0].name'), 'typed');
    }

    testWidgets('as the form draws it', (tester) => check(tester, null));
    testWidgets('with a builder', (tester) => check(tester, oneLine));
    testWidgets('with a builder answering the standard entry', (tester) {
      return check(tester, (context, entry, standard) => standard);
    });
  });
}
