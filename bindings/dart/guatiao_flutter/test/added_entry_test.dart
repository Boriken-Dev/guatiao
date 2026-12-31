// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// What an add answers, and what a view tells of it.
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

const _text = {'type': 'string'};

final _oneOrMany = {
  'anyOf': [
    _text,
    {'type': 'array', 'items': _text},
  ],
};

final _schema = obj({
  'sources': {
    'type': 'array',
    'items': obj({'name': _text}),
  },
  'tags': {'type': 'array', 'items': _text},
  'counts': {
    'type': 'array',
    'items': {'type': 'integer'},
  },
  'colors': {
    'type': 'array',
    'items': {
      'enum': ['red', 'green'],
    },
  },
  'one': _oneOrMany,
  'env': {'type': 'object', 'additionalProperties': _text},
  'named': {
    'type': 'object',
    'additionalProperties': obj({'name': _text}),
  },
  'fixed': {
    'type': 'object',
    'propertyNames': {
      'enum': ['a', 'b'],
    },
    'additionalProperties': _text,
  },
});

Finder _addBox(String path) => find.byKey(Key('form-add-$path'));

Future<void> _enter(WidgetTester tester, String path, String text) async {
  await tester.enterText(_addBox(path), text);
  await tester.testTextInput.receiveAction(TextInputAction.done);
  await tester.pump();
}

void main() {
  setUpAll(setUpGuatiao);

  testWidgets('onAdded hears what each control adds', (tester) async {
    final added = <(String, bool)>[];
    // Whether the entry was there, and listeners told, at each call.
    var told = 0;
    final seen = <bool>[];
    late final FormModel model;
    model = await show(
      tester,
      _schema,
      onAdded: (path, {required pressed}) {
        added.add((path, pressed));
        seen.add(model.read(path) != null && told > 0);
        told = 0;
      },
    );
    model.addListener(() => told++);

    await tester.tap(_addBox('sources'));
    await _enter(tester, 'tags', 'a');
    await _enter(tester, 'counts', '4');
    await tester.tap(find.byKey(const Key('form-offer-colors-red')));
    await tester.pump();
    await _enter(tester, 'one', 'x');
    await _enter(tester, 'one', 'y');
    await _enter(tester, 'env', 'PATH');
    await _enter(tester, 'named', 'first');
    await tester.tap(_addBox('fixed'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('b').last);
    await tester.pumpAndSettle();

    expect(added, [
      ('sources[0]', true),
      ('tags[0]', true),
      ('counts[0]', true),
      ('colors[0]', true),
      ('one', true),
      ('one[1]', true),
      ('env[PATH]', true),
      ('named[first]', true),
      ('fixed[b]', true),
    ]);
    expect(seen, everyElement(isTrue));
  });

  testWidgets('onAdded hears an add box left for another field', (
    tester,
  ) async {
    final added = <(String, bool)>[];
    await show(
      tester,
      _schema,
      onAdded: (path, {required pressed}) => added.add((path, pressed)),
    );
    await tester.enterText(_addBox('tags'), 'a');
    await tester.tap(_addBox('env'));
    await tester.pumpAndSettle();
    expect(added, [('tags[0]', false)]);
    await tester.enterText(_addBox('env'), 'HOME');
    await tester.tap(_addBox('counts'));
    await tester.pumpAndSettle();
    expect(added, [('tags[0]', false), ('env[HOME]', false)]);
    // The box's own button is asking.
    added.clear();
    await tester.enterText(_addBox('tags'), 'b');
    await tester.pump();
    await tester.tap(
      find.descendant(of: _addBox('tags'), matching: find.byIcon(Icons.add)),
    );
    await tester.pumpAndSettle();
    expect(added, [('tags[1]', true)]);
  });

  testWidgets('onAdded is not told of a refused add, or of the app\'s own', (
    tester,
  ) async {
    final added = <String>[];
    final model = await show(
      tester,
      _schema,
      value: {
        'env': {'PATH': 'kept'},
      },
      onAdded: (path, {required pressed}) => added.add(path),
    );
    await _enter(tester, 'env', 'PATH');
    await _enter(tester, 'counts', 'many');
    model.addToList('tags', 'a');
    model.addToMap('env', 'HOME', '/h');
    expect(model.addTextToList('tags', 'b'), isNull);
    await tester.pump();
    await tester.enterText(_addBox('tags'), 'c');
    expect(model.commitPendingEntries().keys, ['counts', 'env']);
    await tester.pump();
    expect(model.read('tags'), ['a', 'b', 'c']);
    expect(added, isEmpty);
  });

  testWidgets('a page pushed in onAdded comes in one frame', (tester) async {
    for (final group in [false, true]) {
      final navigator = GlobalKey<NavigatorState>();
      final list = {
        'type': 'array',
        'items': obj({'name': _text}),
      };
      final model = FormModel(
        schema: obj({
          'group': obj({'list': list}),
        }),
        form: {
          'fields': {
            if (group) 'group': {'widget': 'dialog'},
          },
        },
      );
      addTearDown(model.dispose);
      await tester.pumpWidget(
        MaterialApp(
          key: UniqueKey(),
          navigatorKey: navigator,
          home: Scaffold(
            body: IntakeFormView(
              model: model,
              onAdded: (path, {required pressed}) {
                if (!pressed) return;
                navigator.currentState!.push(
                  PageRouteBuilder<void>(
                    pageBuilder: (_, _, _) => Scaffold(
                      body: IntakeFormView(model: model, at: path),
                    ),
                    transitionDuration: Duration.zero,
                  ),
                );
              },
            ),
          ),
        ),
      );
      if (group) {
        await tester.tap(find.byKey(const Key('form-open-group')));
        await tester.pumpAndSettle();
      }
      await tester.tap(_addBox('group.list'));
      await tester.pump();
      expect(field('group.list[0].name'), findsOneWidget, reason: '$group');
    }
  });

  test('addToList answers the path of what it added', () {
    final model = FormModel(
      schema: obj({
        'tags': {'type': 'array', 'items': _text},
        'nested': obj({
          'tags': {'type': 'array', 'items': _text},
        }),
        'one': _oneOrMany,
      }),
    );
    addTearDown(model.close);
    expect(model.addToList('tags', 'a'), 'tags[0]');
    expect(model.addToList('tags', 'b'), 'tags[1]');
    expect(model.addToList('nested.tags', 'a'), 'nested.tags[0]');
    // One entry is the value itself.
    expect(model.addToList('one', 'a'), 'one');
    expect(model.read('one'), 'a');
    expect(model.addToList('one', 'b'), 'one[1]');
    expect(model.addToList('one', 'c'), 'one[2]');
    expect(model.read('one[2]'), 'c');
  });
}
