// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Going through a form with arrows and OK alone, as a remote does.
import 'package:flutter/foundation.dart' show kIsWeb;
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

const text = {'type': 'string'};
const up = LogicalKeyboardKey.arrowUp;
const down = LogicalKeyboardKey.arrowDown;
const left = LogicalKeyboardKey.arrowLeft;
const right = LogicalKeyboardKey.arrowRight;
const ok = LogicalKeyboardKey.select;

/// What opens a dropdown and picks in it: a page has no `select` to Flutter.
const activate = kIsWeb ? LogicalKeyboardKey.enter : ok;

/// A form on a page where every arrow moves the focus, out of a text box
/// too, as an app for a remote has it.
Future<FormModel> remote(
  WidgetTester tester,
  Map<String, Object?> schema, {
  Object? value,
}) async {
  final model = FormModel(schema: schema, value: value);
  addTearDown(model.dispose);
  tester.view.physicalSize = const Size(900, 1600);
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  SingleActivator key(LogicalKeyboardKey key) => SingleActivator(key);
  DirectionalFocusIntent go(TraversalDirection to) =>
      DirectionalFocusIntent(to, ignoreTextFields: false);
  await tester.pumpWidget(
    MaterialApp(
      home: Scaffold(
        body: Shortcuts(
          shortcuts: {
            key(up): go(TraversalDirection.up),
            key(down): go(TraversalDirection.down),
            key(left): go(TraversalDirection.left),
            key(right): go(TraversalDirection.right),
          },
          child: SingleChildScrollView(child: IntakeFormView(model: model)),
        ),
      ),
    ),
  );
  return model;
}

FocusNode boxNode(WidgetTester tester, Finder box) => tester
    .widget<EditableText>(
      find.descendant(of: box, matching: find.byType(EditableText)),
    )
    .focusNode;

Finder add(String path) => find.byKey(Key('form-add-$path'));

/// The box that has the focus, by the key it is found by; else the tooltip
/// or the text of the button that has it.
String at() {
  final context = FocusManager.instance.primaryFocus!.context!;
  String? found;
  context.visitAncestorElements((above) {
    final widget = above.widget;
    if (widget is Tooltip) found = widget.message;
    if (widget is TextField || widget is Autocomplete<String>) {
      final key = widget.key;
      if (key != null) found = '$key';
    }
    if (widget is TextButton) found = 'button ${widget.key}';
    return found == null;
  });
  return found ?? 'nothing named';
}

Matcher isAt(String key) => contains("<'$key'>");

Future<void> press(WidgetTester tester, LogicalKeyboardKey key) async {
  await tester.sendKeyEvent(key);
  await tester.pumpAndSettle();
}

/// Whether what has the focus is drawn inside [finder].
bool inside(Finder finder) {
  final target = finder.evaluate().single;
  var found = false;
  FocusManager.instance.primaryFocus!.context!.visitAncestorElements((above) {
    found = above == target;
    return !found;
  });
  return found;
}

void main() {
  setUpAll(setUpGuatiao);

  testWidgets('arrows pass a box with suggestions, which OK opens', (
    tester,
  ) async {
    final model = await remote(
      tester,
      obj({
        'before': text,
        'host': {
          'type': 'string',
          'examples': ['alpha', 'beta', 'gamma'],
        },
        'after': text,
      }),
    );
    boxNode(tester, field('before')).requestFocus();
    await tester.pumpAndSettle();

    await press(tester, down);
    expect(at(), isAt('form-field-host'));
    expect(find.text('alpha'), findsNothing);
    await press(tester, down);
    expect(at(), isAt('form-field-after'));
    await press(tester, up);
    expect(at(), isAt('form-field-host'));

    // Open, the arrows go through what it offers, and OK takes one.
    await press(tester, ok);
    expect(find.text('alpha'), findsOneWidget);
    await press(tester, down);
    expect(at(), isAt('form-field-host'));
    await press(tester, ok);
    expect(model.read('host'), 'beta');
    expect(find.text('gamma'), findsNothing);
    expect(at(), isAt('form-field-host'));

    // Up from the first one closes it, and goes on only then.
    await tester.enterText(textIn('host'), '');
    await tester.pumpAndSettle();
    expect(find.text('alpha'), findsOneWidget);
    while (find.text('alpha').evaluate().isNotEmpty) {
      expect(at(), isAt('form-field-host'));
      await press(tester, up);
    }
    expect(at(), isAt('form-field-host'));
    await press(tester, up);
    expect(at(), isAt('form-field-before'));

    // Tab and a tap open it, as ever.
    await press(tester, LogicalKeyboardKey.tab);
    expect(find.text('alpha'), findsOneWidget);
    await press(tester, LogicalKeyboardKey.escape);
    expect(find.text('alpha'), findsNothing);
    await tester.tap(textIn('host'));
    await tester.pumpAndSettle();
    expect(find.text('alpha'), findsOneWidget);
    await tester.tap(find.text('gamma'));
    await tester.pumpAndSettle();
    expect(model.read('host'), 'gamma');
    expect(find.text('alpha'), findsNothing);
  });

  testWidgets('OK and Up take nothing from suggestions not on screen', (
    tester,
  ) async {
    final model = await remote(
      tester,
      obj({
        'before': text,
        'host': {
          'type': 'string',
          'examples': ['alpha', 'beta'],
        },
      }),
    );
    await tester.tap(textIn('host'));
    await tester.pumpAndSettle();
    expect(find.text('alpha'), findsOneWidget);

    // Nothing offered matches, so OK leaves what was typed.
    await tester.enterText(textIn('host'), 'other');
    await tester.pumpAndSettle();
    expect(find.text('alpha'), findsNothing);
    await press(tester, ok);
    expect(model.read('host'), 'other');
    await press(tester, up);
    expect(at(), isAt('form-field-before'));
  });

  testWidgets('an arrow into a map lands in a box, not on + or delete', (
    tester,
  ) async {
    await remote(
      tester,
      obj({
        'before': text,
        'env': {'type': 'object', 'additionalProperties': text},
        'after': text,
      }),
      value: {
        'env': {'A': '1', 'B': '2'},
      },
    );
    boxNode(tester, field('before')).requestFocus();
    await tester.pumpAndSettle();
    for (final next in ['field-env[A]', 'field-env[B]', 'add-env']) {
      await press(tester, down);
      expect(at(), isAt('form-$next'));
    }
    await press(tester, down);
    expect(at(), isAt('form-field-after'));
    await press(tester, up);
    expect(at(), isAt('form-add-env'));

    // From inside its row, each button is reached; the next row is
    // entered at its box again, and so is this one coming back.
    await press(tester, right);
    expect(at(), 'Add');
    await press(tester, up);
    expect(at(), isAt('form-field-env[B]'));
    await press(tester, right);
    expect(at(), 'Remove B');
    await press(tester, up);
    expect(at(), isAt('form-field-env[A]'));
    await press(tester, down);
    expect(at(), isAt('form-field-env[B]'));
  });

  testWidgets('an arrow into a list of values lands in its box', (
    tester,
  ) async {
    await remote(
      tester,
      obj({
        'before': text,
        'tags': {'type': 'array', 'items': text},
        'after': text,
      }),
      value: {
        'tags': ['one', 'two'],
      },
    );
    boxNode(tester, field('before')).requestFocus();
    await tester.pumpAndSettle();
    await press(tester, down);
    expect(at(), isAt('form-add-tags'));
    await press(tester, down);
    expect(at(), isAt('form-field-after'));
    await press(tester, up);
    expect(at(), isAt('form-add-tags'));
    // An entry is taken out from in there.
    await press(tester, up);
    expect(at(), startsWith('Remove '));
  });

  testWidgets('an arrow into a list of groups lands in an entry', (
    tester,
  ) async {
    final model = await remote(
      tester,
      obj({
        'before': text,
        'agents': {
          'type': 'array',
          'items': obj({'name': text}),
        },
        'after': text,
      }),
      value: {
        'agents': [
          {'name': 'a'},
          {'name': 'b'},
        ],
      },
    );
    boxNode(tester, field('before')).requestFocus();
    await tester.pumpAndSettle();
    await press(tester, down);
    expect(at(), isAt('form-field-agents[0].name'));
    await press(tester, down);
    expect(at(), isAt('form-field-agents[1].name'));
    // From inside, its buttons are reached.
    await press(tester, down);
    expect(at(), isAt('form-add-agents'));
    await press(tester, down);
    expect(at(), isAt('form-field-after'));
    await press(tester, up);
    expect(at(), isAt('form-field-agents[1].name'));
    await press(tester, up);
    expect(at(), startsWith('Move '));
    await press(tester, up);
    expect(at(), isAt('form-field-agents[0].name'));

    // With no entry, the button is all there is to land on.
    model.setValue('agents', <Object?>[]);
    await tester.pumpAndSettle();
    boxNode(tester, field('before')).requestFocus();
    await tester.pumpAndSettle();
    await press(tester, down);
    expect(at(), isAt('form-add-agents'));
  });

  testWidgets('an empty box lets Left through', (tester) async {
    final model = FormModel(schema: obj({'name': text}));
    addTearDown(model.dispose);
    final beside = FocusNode();
    addTearDown(beside.dispose);
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: Row(
            children: [
              TextButton(
                focusNode: beside,
                onPressed: () {},
                child: const Text('beside'),
              ),
              Expanded(child: IntakeFormView(model: model)),
            ],
          ),
        ),
      ),
    );
    await tester.enterText(textIn('name'), 'ab');
    await press(tester, left);
    expect(beside.hasPrimaryFocus, isFalse, reason: 'the caret moves');
    // In a page it is the browser that moves it.
    if (!kIsWeb) {
      expect(
        tester.widget<EditableText>(textIn('name')).controller.selection,
        const TextSelection.collapsed(offset: 1),
      );
    }
    await tester.enterText(textIn('name'), '');
    await press(tester, left);
    expect(beside.hasPrimaryFocus, isTrue);
  });

  for (final (what, values, first) in [
    ('a text', text, ''),
    ('a switch', {'type': 'boolean'}, ''),
    (
      'a group',
      obj({
        'on': {'type': 'boolean'},
        'rate': {'type': 'integer'},
      }),
      '.on',
    ),
  ]) {
    testWidgets('a picked name takes the keys to its entry, $what', (
      tester,
    ) async {
      final model = await remote(
        tester,
        obj({
          'before': text,
          'levels': {
            'type': 'object',
            'propertyNames': {
              'enum': ['low', 'mid', 'high'],
            },
            'additionalProperties': values,
          },
          'after': text,
        }),
      );
      final choice = add('levels');
      Finder entry(String name) => field('levels[$name]$first');
      boxNode(tester, field('before')).requestFocus();
      await tester.pumpAndSettle();
      await press(tester, down);
      expect(inside(choice), isTrue);

      // Two names are left after this one.
      await press(tester, activate);
      await press(tester, activate);
      expect(model.mapKeys('levels'), ['low']);
      expect(inside(entry('low')), isTrue);
      await press(tester, up);
      // A group's own button stands over its first control.
      if (first.isNotEmpty) {
        expect(at(), 'Remove low');
        await press(tester, up);
      }
      expect(at(), isAt('form-field-before'));

      // From below, one is left after it: Down from the new entry goes on
      // to the choice, not back to where the choice was come to from.
      boxNode(tester, field('after')).requestFocus();
      await tester.pumpAndSettle();
      await press(tester, up);
      expect(inside(choice), isTrue);
      await press(tester, activate);
      await press(tester, activate);
      expect(model.mapKeys('levels'), ['low', 'mid']);
      expect(inside(entry('mid')), isTrue);
      await press(tester, down);
      if (first.isNotEmpty) {
        expect(inside(field('levels[mid].rate')), isTrue);
        await press(tester, down);
      }
      expect(inside(choice), isTrue);

      // The last name takes the choice away.
      await press(tester, activate);
      await press(tester, activate);
      expect(model.mapKeys('levels'), ['low', 'mid', 'high']);
      expect(choice, findsNothing);
      expect(inside(entry('high')), isTrue);
    });
  }

  testWidgets('an add box keeps the focus after Done', (tester) async {
    final model = await remote(
      tester,
      obj({
        'tags': {'type': 'array', 'items': text},
        'env': {'type': 'object', 'additionalProperties': text},
      }),
    );
    for (final path in ['tags', 'env']) {
      await tester.tap(add(path));
      await tester.enterText(add(path), 'one');
      expect(tester.testTextInput.isVisible, isTrue);
      await tester.testTextInput.receiveAction(TextInputAction.done);
      await tester.pumpAndSettle();
      expect(at(), isAt('form-add-$path'));
      expect(
        tester.testTextInput.isVisible,
        kIsWeb,
        reason: 'Done still closes the keyboard, except in a page',
      );
    }
    expect(model.read('tags'), ['one']);
    expect(model.mapKeys('env'), ['one']);
  }, variant: TargetPlatformVariant.only(TargetPlatform.android));
}
