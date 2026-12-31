// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao/guatiao.dart' as guatiao;
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

/// The widget tree of the form as text, with what differs between two
/// drawings of the same form (object hashes) taken out.
String treeOf(WidgetTester tester) => tester
    .element(find.byType(IntakeFormView))
    .toStringDeep()
    .replaceAll(RegExp('#[0-9a-f]{5}'), '#');

/// Every node of the semantics tree, the root first.
List<SemanticsNode> semanticsNodes(WidgetTester tester) {
  var root = tester.getSemantics(find.byType(IntakeFormView));
  while (root.parent != null) {
    root = root.parent!;
  }
  final all = <SemanticsNode>[];
  void walk(SemanticsNode node) {
    all.add(node);
    node.visitChildren((child) {
      walk(child);
      return true;
    });
  }

  walk(root);
  return all;
}

/// How many times [text] is heard across the whole semantics tree.
int timesHeard(WidgetTester tester, String text) {
  var count = 0;
  for (final node in semanticsNodes(tester)) {
    final data = node.getSemanticsData();
    for (final said in [data.label, data.hint, data.value, data.tooltip]) {
      count += text.allMatches(said).length;
    }
  }
  return count;
}

/// Words that give the app's own unit and empty-box text for `weight`.
class Weighed extends FormWords {
  const Weighed();

  @override
  FieldText? textOf(String path, String fieldPath, FieldSchema field) =>
      path == 'weight'
      ? const FieldText(unit: 'kg', placeholder: 'How heavy')
      : null;
}

void main() {
  setUpAll(setUpGuatiao);

  final many = obj({
    'name': {'type': 'string', 'title': 'Name', 'description': 'Who'},
    'count': {'type': 'integer'},
    'on': {'type': 'boolean'},
    'mode': {
      'type': 'string',
      'enum': ['a', 'b'],
    },
    'token': {'type': 'string', 'writeOnly': true},
    'agents': {
      'type': 'array',
      'title': 'Agent',
      'items': obj({
        'name': {'type': 'string'},
      }),
    },
  });
  final manyValue = {
    'name': 'n',
    'count': 3,
    'on': true,
    'mode': 'a',
    'token': 's3cret',
    'agents': [
      {'name': 'x'},
      {'name': 'y'},
    ],
  };

  group('a field builder', () {
    testWidgets('returning the standard control changes nothing', (
      tester,
    ) async {
      await show(tester, many, value: manyValue);
      final without = treeOf(tester);
      await show(
        tester,
        many,
        value: manyValue,
        fieldBuilder: (context, slot, standard) => standard,
      );
      expect(treeOf(tester), without);
    });

    testWidgets('wraps one field and replaces another', (tester) async {
      await show(
        tester,
        many,
        value: manyValue,
        fieldBuilder: (context, slot, standard) => switch (slot.path) {
          'name' => KeyedSubtree(key: const Key('wrapped'), child: standard),
          'count' => Text('count is ${slot.value}'),
          _ => standard,
        },
      );
      expect(
        find.descendant(
          of: find.byKey(const Key('wrapped')),
          matching: field('name'),
        ),
        findsOneWidget,
      );
      expect(field('count'), findsNothing);
      expect(find.text('count is 3'), findsOneWidget);
    });

    testWidgets('a slot reads its holder and the record in place', (
      tester,
    ) async {
      final slots = <String, FormFieldSlot>{};
      final m = await show(
        tester,
        many,
        value: manyValue,
        fieldBuilder: (context, slot, standard) {
          slots[slot.path] = slot;
          return standard;
        },
      );
      final entry = slots['agents[1].name']!;
      expect(entry.holder!.toDart(), {'name': 'y'});
      expect((entry.root.toDart()! as Map)['count'], 3);
      expect(entry.value, 'y');
      expect(slots['name']!.title, 'Name');
      expect(slots['name']!.help, 'Who');
      // A view, not a copy: it sees what the model holds now.
      m.setValue('count', 4);
      expect((entry.root.toDart()! as Map)['count'], 4);
      expect(slots['count']!.toString(), 'FormFieldSlot(count)');
    });

    testWidgets('a secret slot says one is held and gives no value', (
      tester,
    ) async {
      final slots = <String, FormFieldSlot>{};
      await show(
        tester,
        many,
        value: manyValue,
        fieldBuilder: (context, slot, standard) {
          slots[slot.path] = slot;
          return standard;
        },
      );
      final token = slots['token']!;
      expect(token.sensitive, isTrue);
      expect(token.isHeld, isTrue);
      expect(token.value, isNull);
      expect(token.text, isNull);
      expect(token.toString(), isNot(contains('s3cret')));
    });
  });

  group('choices', () {
    final places = obj({
      'country': {
        'type': 'string',
        'enum': ['pr', 'es'],
      },
      'city': {'type': 'string', 'format': 'city'},
    });
    FieldChoices? cities(FormFieldSlot slot) {
      if (slot.format != 'city') return null;
      final country = (slot.root.toDart()! as Map)['country'];
      return FieldChoices(
        country == 'es' ? const ['madrid'] : const ['ponce'],
        details: const {'ponce': 'On the south coast'},
      );
    }

    testWidgets('are asked again when a neighbour changes', (tester) async {
      final m = await show(
        tester,
        places,
        value: {'country': 'pr'},
        choicesFor: cities,
      );
      await tester.tap(find.byType(DropdownButtonFormField<String>).last);
      await tester.pumpAndSettle();
      expect(find.text('ponce'), findsWidgets);
      expect(find.text('madrid'), findsNothing);
      await tester.tapAt(Offset.zero);
      await tester.pumpAndSettle();
      m.setValue('country', 'es');
      await tester.pumpAndSettle();
      await tester.tap(find.byType(DropdownButtonFormField<String>).last);
      await tester.pumpAndSettle();
      expect(find.text('madrid'), findsWidgets);
      expect(find.text('ponce'), findsNothing);
    });

    testWidgets('show a value\'s details under its label', (tester) async {
      await show(tester, places, value: {'country': 'pr'}, choicesFor: cities);
      await tester.tap(find.byType(DropdownButtonFormField<String>).last);
      await tester.pumpAndSettle();
      expect(find.text('On the south coast'), findsWidgets);
    });

    testWidgets('show details in an open list\'s options', (tester) async {
      await show(
        tester,
        places,
        choicesFor: (slot) => slot.format == 'city'
            ? const FieldChoices(
                ['ponce'],
                open: true,
                details: {'ponce': 'On the south coast'},
              )
            : null,
      );
      await tester.enterText(textIn('city'), 'po');
      await tester.pumpAndSettle();
      expect(find.text('On the south coast'), findsOneWidget);
      await tester.tap(find.text('ponce').last);
      await tester.pumpAndSettle();
    });

    testWidgets('show a value\'s details on its chip', (tester) async {
      await show(
        tester,
        obj({
          'hosts': {
            'type': 'array',
            'items': {'type': 'string', 'format': 'host'},
          },
        }),
        choicesFor: (slot) => slot.format == 'host'
            ? const FieldChoices(['h1'], details: {'h1': 'The main one'})
            : null,
      );
      expect(find.byTooltip('The main one'), findsOneWidget);
    });

    testWidgets('a held choice no longer offered is marked and kept', (
      tester,
    ) async {
      final m = await show(
        tester,
        places,
        value: {'country': 'pr', 'city': 'arecibo'},
        choicesFor: cities,
      );
      expect(find.text('arecibo (not offered now)'), findsWidgets);
      expect(m.value()['city'], 'arecibo');
    });

    testWidgets('a held enum value the schema no longer lists is marked', (
      tester,
    ) async {
      final m = await show(tester, places, value: {'country': 'us'});
      expect(find.text('us (not offered now)'), findsWidgets);
      expect(m.value()['country'], 'us');
    });

    testWidgets('a held radio value no longer offered is marked', (
      tester,
    ) async {
      await show(
        tester,
        places,
        form: {
          'fields': {
            'country': {'widget': 'radio'},
          },
        },
        value: {'country': 'us'},
      );
      expect(find.text('us (not offered now)'), findsOneWidget);
    });

    testWidgets('an unavailable choice is greyed with its reason', (
      tester,
    ) async {
      await show(
        tester,
        places,
        unavailableChoices: {
          'country': {'es': 'Not shipped there'},
        },
      );
      await tester.tap(find.byType(DropdownButtonFormField<int>).first);
      await tester.pumpAndSettle();
      expect(find.text('Not shipped there'), findsWidgets);
    });
  });

  group('the app\'s words for a field', () {
    testWidgets('give its unit and its empty box\'s text', (tester) async {
      await show(
        tester,
        obj({
          'weight': {'type': 'number'},
          'height': {'type': 'number'},
        }),
        form: {
          'fields': {
            'height': {'unit': 'cm'},
          },
        },
        words: const Weighed(),
      );
      expect(find.text('kg'), findsOneWidget);
      expect(find.text('How heavy'), findsOneWidget);
      expect(find.text('cm'), findsOneWidget);
    });
  });

  group('a number or a word holding null', () {
    Map<String, Object?> limit({Object? fallback}) => obj({
      'limit': {
        'anyOf': [
          {'type': 'integer'},
          {
            'type': 'string',
            'enum': ['unlimited'],
          },
          {'type': 'null'},
        ],
        'default': ?fallback,
      },
    });

    testWidgets('reads as the word where the default is the word', (
      tester,
    ) async {
      final m = await show(
        tester,
        limit(fallback: 'unlimited'),
        value: {'limit': null},
      );
      expect(
        tester
            .widget<CheckboxListTile>(find.byKey(const Key('form-word-limit')))
            .value,
        isTrue,
      );
      expect(find.text('null'), findsNothing);
      expect(m.value()['limit'], isNull);
    });

    testWidgets('is an empty box elsewhere, and nothing is written', (
      tester,
    ) async {
      final m = await show(tester, limit(), value: {'limit': null});
      expect(
        tester
            .widget<CheckboxListTile>(find.byKey(const Key('form-word-limit')))
            .value,
        isFalse,
      );
      expect(
        tester.widget<EditableText>(textIn('limit')).controller.text,
        isEmpty,
      );
      expect(find.text('null'), findsNothing);
      expect(m.value()['limit'], isNull);
      expect(m.issues, isEmpty);
    });
  });

  group('notes', () {
    testWidgets('are shown with their field and refuse nothing', (
      tester,
    ) async {
      final m = await show(
        tester,
        obj({
          'name': {'type': 'string'},
        }),
        value: {'name': 'n'},
        notes: {'name': 'Seen by everyone'},
      );
      expect(find.byKey(const Key('form-note-name')), findsOneWidget);
      expect(find.text('Seen by everyone'), findsOneWidget);
      expect(m.check(), isEmpty);
      expect(m.issues, isEmpty);
    });
  });

  group('an optional boolean as a choice', () {
    final schema = obj({
      'on': {'type': 'boolean'},
      'must': {'type': 'boolean'},
    });
    final required = {
      ...schema,
      'required': ['must'],
    };

    testWidgets('offers on, off and not set', (tester) async {
      final m = await show(tester, required, unsetChoice: (_) => true);
      expect(field('must'), findsOneWidget);
      expect(find.byType(Switch), findsOneWidget);
      await tester.tap(find.byType(DropdownButtonFormField<int>));
      await tester.pumpAndSettle();
      expect(find.text('Not set'), findsWidgets);
      await tester.tap(find.text('Off').last);
      await tester.pumpAndSettle();
      expect(m.read('on'), false);
      await tester.tap(find.byType(DropdownButtonFormField<int>));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Not set').last);
      await tester.pumpAndSettle();
      expect(m.read('on'), isA<guatiao.Absent>());
    });

    testWidgets('is a switch without it', (tester) async {
      await show(tester, schema);
      expect(find.byType(Switch), findsNWidgets(2));
      expect(find.byType(DropdownButtonFormField<int>), findsNothing);
    });
  });

  group('moving an entry', () {
    testWidgets('up and down swaps it with its neighbour', (tester) async {
      final m = await show(tester, many, value: manyValue);
      expect(
        tester
            .widget<IconButton>(find.byKey(const Key('form-up-agents-0')))
            .onPressed,
        isNull,
      );
      expect(
        tester
            .widget<IconButton>(find.byKey(const Key('form-down-agents-1')))
            .onPressed,
        isNull,
      );
      await tester.tap(find.byKey(const Key('form-down-agents-0')));
      await tester.pump();
      expect(m.value()['agents'], [
        {'name': 'y'},
        {'name': 'x'},
      ]);
      await tester.tap(find.byKey(const Key('form-up-agents-1')));
      await tester.pump();
      expect(m.value()['agents'], [
        {'name': 'x'},
        {'name': 'y'},
      ]);
      expect(find.byTooltip('Move Agent 2 up'), findsOneWidget);
    });

    testWidgets('waits while either entry holds something unavailable', (
      tester,
    ) async {
      await show(
        tester,
        many,
        value: manyValue,
        unavailable: {'agents[1].name': 'Set by the admin'},
      );
      for (final key in ['form-down-agents-0', 'form-up-agents-1']) {
        expect(
          tester.widget<IconButton>(find.byKey(Key(key))).onPressed,
          isNull,
        );
      }
    });

    testWidgets('a single entry has no buttons to move it', (tester) async {
      await show(
        tester,
        many,
        value: {
          'agents': [
            {'name': 'x'},
          ],
        },
      );
      expect(find.byKey(const Key('form-up-agents-0')), findsNothing);
    });
  });

  group('Enter', () {
    final schema = obj({
      'name': {'type': 'string'},
      'about': {'type': 'string'},
      'tags': {
        'type': 'array',
        'items': {'type': 'string'},
      },
    });
    final form = {
      'fields': {
        'about': {'widget': 'textarea'},
      },
    };

    testWidgets('in a one-line field is heard', (tester) async {
      final heard = <String>[];
      await show(tester, schema, form: form, onSubmitted: heard.add);
      await tester.enterText(textIn('name'), 'n');
      await tester.testTextInput.receiveAction(TextInputAction.done);
      await tester.pump();
      expect(heard, ['name']);
    });

    testWidgets('in a text area is a new line, not heard', (tester) async {
      final heard = <String>[];
      await show(tester, schema, form: form, onSubmitted: heard.add);
      await tester.enterText(textIn('about'), 'a');
      await tester.testTextInput.receiveAction(TextInputAction.newline);
      await tester.pump();
      expect(heard, isEmpty);
    });

    testWidgets('in an add box adds the entry, not heard', (tester) async {
      final heard = <String>[];
      final m = await show(tester, schema, form: form, onSubmitted: heard.add);
      await tester.enterText(find.byKey(const Key('form-add-tags')), 't');
      await tester.testTextInput.receiveAction(TextInputAction.done);
      await tester.pump();
      expect(m.value()['tags'], ['t']);
      expect(heard, isEmpty);
    });
  });

  group('a frame', () {
    final schema = {
      ...obj({
        'name': {'type': 'string', 'title': 'Name', 'description': 'Who'},
        'on': {'type': 'boolean', 'title': 'Lit', 'description': 'Lamp'},
      }),
      'required': ['name'],
    };
    Widget frame(BuildContext context, FormFieldSlot slot, Widget control) =>
        Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            ExcludeSemantics(child: Text(slot.title)),
            control,
            ExcludeSemantics(
              child: Text([slot.help, ?slot.problem, ?slot.note].join(' / ')),
            ),
            TextButton(onPressed: () {}, child: Text('More on ${slot.path}')),
          ],
        );

    testWidgets('draws the texts, the control drawing none', (tester) async {
      await show(tester, schema, frame: frame);
      expect(find.text('Name'), findsOneWidget);
      expect(find.text('Name (required)'), findsNothing);
      expect(find.text('Who'), findsOneWidget);
      expect(find.text('Lit'), findsOneWidget);
      expect(find.byType(SwitchListTile), findsNothing);
      expect(
        find.descendant(of: field('on'), matching: find.byType(Switch)),
        findsOneWidget,
      );
    });

    testWidgets('is heard once, from the control', (tester) async {
      final handle = tester.ensureSemantics();
      await show(
        tester,
        schema,
        frame: frame,
        problems: {'name': 'Too short'},
        notes: {'name': 'Public'},
      );
      expect(timesHeard(tester, 'Name (required)'), 1);
      expect(timesHeard(tester, 'Who'), 1);
      expect(timesHeard(tester, 'Too short'), 1);
      expect(timesHeard(tester, 'Public'), 1);
      expect(timesHeard(tester, 'Lit'), 1);
      expect(timesHeard(tester, 'Lamp'), 1);
      // What else the frame draws is heard as usual.
      expect(timesHeard(tester, 'More on name'), 1);
      expect(
        tester.getSemantics(textIn('name')),
        matchesSemantics(
          label: 'Name (required)',
          hint: 'Who\nToo short\nPublic',
          isTextField: true,
          hasEnabledState: true,
          isEnabled: true,
          isFocusable: true,
          hasTapAction: true,
          hasFocusAction: true,
        ),
      );
      handle.dispose();
    });

    testWidgets('the control follows its value under a frame', (tester) async {
      final handle = tester.ensureSemantics();
      final m = await show(tester, schema, frame: frame);
      await tester.enterText(textIn('name'), 'Ana');
      await tester.pump();
      expect(m.read('name'), 'Ana');
      expect(timesHeard(tester, 'Ana'), 1);
      await tester.tap(find.byType(Switch));
      await tester.pump();
      expect(m.read('on'), true);
      handle.dispose();
    });
  });
}
