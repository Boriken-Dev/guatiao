// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import 'package:flutter/foundation.dart' show kIsWeb;
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

Finder addBox(String path) => find.byKey(Key('form-add-$path'));

void main() {
  setUpAll(setUpGuatiao);

  final schema = obj({
    'tags': {
      'type': 'array',
      'items': {'type': 'string'},
    },
    'pins': {
      'type': 'array',
      'items': {'type': 'integer', 'writeOnly': true},
    },
    'env': {
      'type': 'object',
      'additionalProperties': {'type': 'string'},
    },
  });

  for (final path in ['tags', 'env']) {
    final entry = path == 'tags' ? ['new'] : {'new': ''};
    for (final keyboard in [false, true]) {
      testWidgets('$path is saved with ${keyboard ? 'keyboard' : 'pointer'}', (
        tester,
      ) async {
        final model = FormModel(schema: schema);
        addTearDown(model.dispose);
        Object? saved;
        bool? addBoxHadFocus;
        void save() {
          addBoxHadFocus = tester
              .widget<EditableText>(
                find.descendant(
                  of: addBox(path),
                  matching: find.byType(EditableText),
                ),
              )
              .focusNode
              .hasFocus;
          if (model.commitPendingEntries().isEmpty) saved = model.value()[path];
        }

        final saveFocus = FocusNode();
        addTearDown(saveFocus.dispose);
        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: Column(
                children: [
                  Expanded(
                    child: SingleChildScrollView(
                      child: IntakeFormView(model: model),
                    ),
                  ),
                  ExcludeFocus(
                    excluding: !keyboard,
                    child: TextButton(
                      focusNode: saveFocus,
                      onPressed: save,
                      child: const Text('Save'),
                    ),
                  ),
                ],
              ),
            ),
          ),
        );
        await tester.ensureVisible(addBox(path));
        await tester.enterText(addBox(path), 'new');
        await tester.pump();
        expect(model.value().containsKey(path), isFalse);
        if (keyboard) {
          saveFocus.requestFocus();
          await tester.pump();
          expect(model.value()[path], entry);
          await tester.sendKeyEvent(LogicalKeyboardKey.enter);
        } else {
          await tester.tap(find.text('Save'));
        }
        await tester.pump();
        // In a browser a press outside a text box takes its focus, which adds
        // the entry before the button hears of it.
        expect(addBoxHadFocus, !keyboard && !kIsWeb);
        expect(saved, entry);
        expect(model.value()[path], entry);
        expect(tester.widget<TextField>(addBox(path)).controller!.text, '');
      });
    }
  }

  testWidgets('a refused secret stays in its box and blocks saving', (
    tester,
  ) async {
    final model = await show(tester, schema);
    final box = addBox('pins');
    const secret = 'private text';
    await tester.enterText(box, secret);
    final refused = model.commitPendingEntries();
    expect(refused.keys, ['pins']);
    expect(refused.toString(), isNot(contains(secret)));
    await tester.pump();
    var input = tester.widget<TextField>(box);
    expect(input.controller!.text, secret);
    expect(input.decoration!.errorText, refused['pins']);
    expect(input.toString(), isNot(contains(secret)));
    expect(input.controller.toString(), isNot(contains(secret)));
    await tester.enterText(box, '');
    await tester.pump();
    input = tester.widget<TextField>(box);
    expect(input.decoration!.errorText, isNull);
    expect(model.commitPendingEntries(), isEmpty);
    expect(model.value(), isEmpty);
    await tester.enterText(box, '42');
    expect(model.commitPendingEntries(), isEmpty);
    expect(model.value()['pins'], [42]);
  });

  testWidgets('a duplicate map key is refused when leaving the box', (
    tester,
  ) async {
    final model = await show(
      tester,
      schema,
      value: {
        'env': {'PATH': 'kept'},
      },
    );
    final box = addBox('env');
    await tester.enterText(box, 'PATH');
    await tester.tap(addBox('tags'));
    await tester.pump();
    final input = tester.widget<TextField>(box);
    expect(input.controller!.text, 'PATH');
    expect(input.decoration!.errorText, model.words.keyTaken('PATH'));
    expect(model.commitPendingEntries(), {'env': model.words.keyTaken('PATH')});
    expect(model.value()['env'], {'PATH': 'kept'});
  });

  testWidgets('discard and replacement clear pending text', (tester) async {
    final model = await show(tester, schema);
    final box = addBox('tags');
    await tester.enterText(box, 'undo');
    model.discardPendingEntries();
    await tester.pump();
    expect(tester.widget<TextField>(box).controller!.text, '');
    await tester.enterText(box, 'stale');
    model.setValue('tags', ['loaded']);
    await tester.pump();
    expect(tester.widget<TextField>(box).controller!.text, '');
  });

  // Text put in a box without the focus, which leaving it would add.
  void type(WidgetTester tester, String path, String text) =>
      tester.widget<TextField>(addBox(path)).controller!.text = text;

  testWidgets('pendingEntries names the boxes in the order drawn, one in a '
      'folded part too', (tester) async {
    const list = {
      'type': 'array',
      'items': {'type': 'string'},
    };
    final model = await show(
      tester,
      obj({
        'rare': {...list, 'x-advanced': true},
        'tags': list,
        'agents': {
          'type': 'object',
          'additionalProperties': obj({'hosts': list}),
        },
        'env': {
          'type': 'object',
          'additionalProperties': {'type': 'string'},
        },
      }),
      value: {
        'agents': {'a': <String, Object?>{}, 'b': <String, Object?>{}},
      },
    );
    expect(model.pendingEntries, isEmpty);
    await tester.tap(find.text(model.words.moreSettings));
    await tester.pumpAndSettle();
    const drawn = [
      'tags',
      'agents[a].hosts',
      'agents[b].hosts',
      'agents',
      'env',
      'rare',
    ];
    for (final path in drawn.reversed) {
      type(tester, path, 'x');
    }
    final places = [
      for (final path in drawn) tester.getTopLeft(addBox(path)).dy,
    ];
    expect(places, [...places]..sort());
    expect(model.pendingEntries, drawn);
    await tester.tap(find.text(model.words.moreSettings));
    await tester.pumpAndSettle();
    expect(addBox('rare'), findsNothing);
    expect(model.pendingEntries, drawn);
    expect(model.commitPendingEntries(), isEmpty);
    expect(model.pendingEntries, isEmpty);
  });

  testWidgets('looking at pendingEntries changes nothing, tells no one and '
      'holds no text', (tester) async {
    final model = await show(
      tester,
      schema,
      value: {
        'env': {'PATH': 'kept'},
      },
    );
    type(tester, 'env', 'PATH');
    type(tester, 'pins', 'private text');
    type(tester, 'tags', '   ');
    var told = 0;
    model.addListener(() => told += 1);
    final found = model.pendingEntries;
    expect(found, ['pins', 'env']);
    expect(found.toString(), isNot(contains('private')));
    await tester.pump();
    expect(told, 0);
    expect(model.value(), {
      'env': {'PATH': 'kept'},
    });
    for (final (path, text) in [('env', 'PATH'), ('pins', 'private text')]) {
      final box = tester.widget<TextField>(addBox(path));
      expect(box.controller!.text, text);
      expect(box.decoration!.errorText, isNull);
    }
    // What is refused is still waiting.
    expect(model.commitPendingEntries().keys, containsAll(['env', 'pins']));
    expect(model.pendingEntries, ['pins', 'env']);
  });

  testWidgets('a field hidden now has no pending entry until it is shown', (
    tester,
  ) async {
    final model = await show(
      tester,
      obj({
        'more': {'type': 'boolean'},
        'tags': {
          'type': 'array',
          'items': {'type': 'string'},
        },
      }),
      form: {
        'fields': {
          'tags': {
            'visibleWhen': {'field': 'more', 'equals': true},
          },
        },
      },
      value: {'more': true},
    );
    type(tester, 'tags', 'x');
    expect(model.pendingEntries, ['tags']);
    model.setValue('more', false);
    await tester.pumpAndSettle();
    expect(model.pendingEntries, isEmpty);
    model.setValue('more', true);
    await tester.pumpAndSettle();
    expect(model.pendingEntries, ['tags']);
  });
}
