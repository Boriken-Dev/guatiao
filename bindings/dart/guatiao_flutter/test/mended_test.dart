// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

const _text = {'type': 'string'};
const _secret = {'type': 'string', 'writeOnly': true};

final _schema = obj({
  'name': _text,
  'other': _text,
  'token': _secret,
  'tags': {'type': 'array', 'items': _text},
  'pins': {'type': 'array', 'items': _secret},
  'env': {'type': 'object', 'additionalProperties': _text},
  'groups': {
    'type': 'array',
    'items': obj({'n': _text}),
  },
  'retries': {'type': 'integer'},
  'tls': obj({'port': _text}),
});

/// Draws [model] with [problems]; again with another call, the same view.
Future<void> _draw(
  WidgetTester tester,
  FormModel model,
  Map<String, String> problems, {
  bool enabled = true,
}) => tester.pumpWidget(
  MaterialApp(
    home: Scaffold(
      body: SingleChildScrollView(
        child: IntakeFormView(
          model: model,
          problems: problems,
          enabled: enabled,
        ),
      ),
    ),
  ),
);

Future<FormModel> _open(
  WidgetTester tester,
  Map<String, String> problems, {
  Map<String, Object?>? schema,
  Map<String, Object?>? form,
  Object? value,
  List<String> held = const [],
  PartFor? partFor,
}) async {
  tester.view.physicalSize = const Size(900, 3000);
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  final model = FormModel(
    schema: schema ?? _schema,
    form: form,
    value: value,
    held: held,
    partFor: partFor,
  );
  addTearDown(model.dispose);
  await _draw(tester, model, problems);
  await tester.pumpAndSettle();
  return model;
}

/// Whether [message] is on the screen, once.
Matcher get _once => findsOneWidget;
Finder _said(String message) => find.textContaining(message);

void main() {
  setUpAll(setUpGuatiao);

  testWidgets('a problem goes once what stands at its control changes, and a '
      'new map shows it again', (tester) async {
    final problems = {'name': 'is taken'};
    final model = await _open(tester, problems, value: {'name': 'a'});
    model.setText('other', 'x');
    await tester.pumpAndSettle();
    expect(_said('is taken'), _once);
    await tester.enterText(textIn('name'), 'ab');
    await tester.pumpAndSettle();
    expect(_said('is taken'), findsNothing);
    await tester.enterText(textIn('name'), 'a');
    await tester.pumpAndSettle();
    expect(_said('is taken'), findsNothing);
    await _draw(tester, model, problems, enabled: false);
    await tester.pumpAndSettle();
    expect(_said('is taken'), findsNothing);
    await _draw(tester, model, {...problems});
    await tester.pumpAndSettle();
    expect(_said('is taken'), _once);
  });

  testWidgets('a change taken back before the next frame counts too', (
    tester,
  ) async {
    final model = await _open(tester, {'name': 'is taken'});
    model.setText('name', 'b');
    model.setText('name', '');
    await tester.pumpAndSettle();
    expect(_said('is taken'), findsNothing);
  });

  testWidgets('one for an entry past the end goes once the list changes', (
    tester,
  ) async {
    final model = await _open(
      tester,
      {'tags[7]': 'no such tag'},
      value: {
        'tags': ['a'],
      },
    );
    model.setText('name', 'x');
    await tester.pumpAndSettle();
    expect(_said('8: no such tag'), _once);
    model.addToList('tags', 'b');
    await tester.pumpAndSettle();
    expect(_said('no such tag'), findsNothing);
  });

  testWidgets("one for a key a map lacks goes once the map changes", (
    tester,
  ) async {
    final model = await _open(
      tester,
      {'env[GONE]': 'must be set'},
      value: {
        'env': {'PATH': '/bin'},
      },
    );
    model.setText('name', 'x');
    await tester.pumpAndSettle();
    expect(_said('GONE: must be set'), _once);
    await tester.enterText(textIn('env[PATH]'), '/usr/bin');
    await tester.pumpAndSettle();
    expect(_said('must be set'), findsNothing);
  });

  testWidgets("a secret's goes once one is typed, whatever its text", (
    tester,
  ) async {
    final model = await _open(
      tester,
      {'token': 'has expired'},
      value: {'token': 'hunter2'},
    );
    model.setText('name', 'x');
    await tester.pumpAndSettle();
    expect(_said('has expired'), _once);
    await tester.enterText(textIn('token'), 'hunter2');
    await tester.pumpAndSettle();
    expect(_said('has expired'), findsNothing);
  });

  testWidgets("a held secret's goes once it is cleared", (tester) async {
    final model = await _open(
      tester,
      {'token': 'has expired'},
      held: ['token'],
    );
    model.setText('name', 'x');
    await tester.pumpAndSettle();
    expect(_said('has expired'), _once);
    model.clearSecret('token');
    await tester.pumpAndSettle();
    expect(_said('has expired'), findsNothing);
  });

  testWidgets("an entry's follows it, and goes with it", (tester) async {
    final model = await _open(
      tester,
      {'groups[1].n': 'is taken', 'pins[1]': 'is reused'},
      value: {
        'groups': [
          {'n': 'a'},
          {'n': 'b'},
        ],
        'pins': ['x', 'y'],
      },
    );
    expect(_said('2: is reused'), _once);
    model.moveInList('groups', 1, 0);
    model.moveInList('pins', 1, 0);
    await tester.pumpAndSettle();
    expect(
      find.descendant(of: field('groups[0].n'), matching: _said('is taken')),
      _once,
    );
    expect(_said('is taken'), _once);
    expect(_said('1: is reused'), _once);
    model.removeFromList('groups', 1);
    await tester.pumpAndSettle();
    expect(_said('is taken'), _once);
    model.removeFromList('groups', 0);
    model.removeFromList('pins', 0);
    await tester.pumpAndSettle();
    expect(_said('is taken'), findsNothing);
    expect(_said('is reused'), findsNothing);
  });

  testWidgets('one at the top goes with what it names, and no other', (
    tester,
  ) async {
    final model = await _open(tester, {
      '': 'the server said no',
      'nope': 'unknown setting',
      'a[': 'off the grammar',
    });
    model.setText('name', 'x');
    await tester.pumpAndSettle();
    expect(_said('the server said no'), findsNothing);
    expect(_said('unknown setting'), _once);
    expect(_said('off the grammar'), _once);
    model.setValue('nope', 1);
    await tester.pumpAndSettle();
    expect(_said('unknown setting'), findsNothing);
    expect(_said('off the grammar'), _once);
  });

  testWidgets("a mended one leaves the model's own issue of its path", (
    tester,
  ) async {
    await _open(tester, {'retries': 'is too many'}, value: {'retries': 9});
    await tester.enterText(textIn('retries'), '9x');
    await tester.pumpAndSettle();
    expect(_said('is too many'), findsNothing);
    expect(_said('A whole number, please.'), _once);
  });

  testWidgets('one goes while its dialog is open', (tester) async {
    await _open(
      tester,
      {'tls.port': 'is in use'},
      form: {
        'fields': {
          'tls': {'widget': 'dialog'},
        },
      },
    );
    await tester.tap(find.byKey(const Key('form-open-tls')));
    await tester.pumpAndSettle();
    expect(_said('is in use'), _once);
    await tester.enterText(textIn('tls.port'), '1');
    await tester.pumpAndSettle();
    expect(_said('is in use'), findsNothing);
  });

  testWidgets('a part that comes to be read is no change', (tester) async {
    var ready = false;
    final part = obj({'url': _text, 'key': _secret});
    final problems = {'settings': 'is wrong', 'settings.url': 'is down'};
    final model = await _open(
      tester,
      problems,
      schema: obj({
        'settings': {'type': 'object'},
      }),
      value: {
        'settings': {'url': 'x', 'key': 'hunter2'},
      },
      partFor: (field) => field.path != 'settings'
          ? null
          : ready
          ? FormPartReady('a', schema: part, held: const ['other'])
          : const FormPartPending('a'),
    );
    expect(_said('is wrong'), _once);
    ready = true;
    model.partsChanged();
    await tester.pumpAndSettle();
    expect(_said('is wrong'), _once);
    expect(
      find.descendant(of: field('settings.url'), matching: _said('is down')),
      _once,
    );
    model.setText('settings.url', 'y');
    await tester.pumpAndSettle();
    expect(_said('is wrong'), findsNothing);
    expect(_said('is down'), findsNothing);
  });
}
