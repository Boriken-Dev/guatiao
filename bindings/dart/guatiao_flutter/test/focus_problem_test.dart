// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Going to a problem: to where it is shown, with its message in view.
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

const _text = {'type': 'string'};

final _schema = obj({
  'first': _text,
  'tags': {'type': 'array', 'items': _text},
  for (var at = 0; at < 15; at++) 'extra$at': _text,
  'agents': {
    'type': 'array',
    'items': obj({
      'n': {'type': 'string', 'x-advanced': true},
      'code': {'type': 'integer', 'x-advanced': true},
    }),
  },
  'login': obj({'user': _text, 'pass': _text}),
});

const _form = {
  'fields': {
    'login': {'widget': 'dialog'},
  },
};

const _screen = Rect.fromLTWH(0, 0, 800, 600);

Finder get _top => find.byKey(const Key('form-problems'));

Finder _add(String path) => find.byKey(Key('form-add-$path'));

/// Whether all of what [finder] finds is on the screen.
bool _inView(WidgetTester tester, Finder finder) {
  final at = tester.getRect(finder);
  return _screen.top <= at.top && at.bottom <= _screen.bottom;
}

/// Whether the box that is, or is in, what [finder] finds has the focus.
bool _focused(WidgetTester tester, Finder finder) => tester
    .widget<EditableText>(
      find.descendant(
        of: finder,
        matching: find.byType(EditableText),
        matchRoot: true,
      ),
    )
    .focusNode
    .hasPrimaryFocus;

void main() {
  setUpAll(setUpGuatiao);

  Future<(FormModel, FormFocusController)> open(
    WidgetTester tester, {
    Map<String, String> problems = const {},
    Map<String, String> unavailable = const {},
    bool enabled = true,
    int agents = 1,
  }) async {
    final model = FormModel(
      schema: _schema,
      form: _form,
      value: {
        'tags': ['a'],
        'agents': [
          for (var at = 0; at < agents; at++) {'n': 'n$at'},
        ],
      },
    );
    addTearDown(model.dispose);
    final focus = FormFocusController();
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: SingleChildScrollView(
            child: IntakeFormView(
              model: model,
              problems: problems,
              unavailable: unavailable,
              enabled: enabled,
              focusController: focus,
            ),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();
    return (model, focus);
  }

  Future<bool> go(
    WidgetTester tester,
    FormFocusController focus,
    String path,
  ) async {
    final reached = focus.focusProblem(path);
    await tester.pumpAndSettle();
    return reached;
  }

  Future<void> toTheEnd(WidgetTester tester) async {
    await tester.ensureVisible(find.byKey(const Key('form-open-login')));
    await tester.pumpAndSettle();
  }

  testWidgets('a problem with a control of its own is gone to there', (
    tester,
  ) async {
    final (_, focus) = await open(
      tester,
      problems: const {'agents[0].n': 'taken'},
    );
    expect(await go(tester, focus, 'agents[0].n'), isTrue);
    expect(_focused(tester, field('agents[0].n')), isTrue);
    expect(_inView(tester, find.text('taken')), isTrue);
  });

  testWidgets('one in a window of its own opens the window', (tester) async {
    final (_, focus) = await open(
      tester,
      problems: const {'login.pass': 'too short'},
    );
    expect(await go(tester, focus, 'login.pass'), isTrue);
    expect(find.byType(AlertDialog), findsOneWidget);
    expect(_focused(tester, field('login.pass')), isTrue);
    expect(find.text('too short'), findsOneWidget);
  });

  testWidgets('one in a window, asked from a typed add box, is reached', (
    tester,
  ) async {
    final (model, focus) = await open(
      tester,
      problems: {'login.pass': 'Wrong.'},
    );
    await tester.enterText(
      find.descendant(of: _add('tags'), matching: find.byType(EditableText)),
      'b',
    );
    await tester.pump();
    expect(await go(tester, focus, 'login.pass'), isTrue);
    expect(
      _focused(tester, find.byKey(const Key('form-field-login.pass'))),
      isTrue,
    );
    expect(model.read('tags'), ['a', 'b']);
  });

  testWidgets('what an add box refused is gone to at the box', (tester) async {
    final model = FormModel(
      schema: obj({
        'codes': {
          'type': 'array',
          'items': {'type': 'integer'},
        },
        'env': {'type': 'object', 'additionalProperties': _text},
        for (var at = 0; at < 15; at++) 'extra$at': _text,
      }),
      value: {
        'env': {'a': '1'},
      },
    );
    addTearDown(model.dispose);
    final focus = FormFocusController();
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: SingleChildScrollView(
            child: IntakeFormView(model: model, focusController: focus),
          ),
        ),
      ),
    );
    expect(await go(tester, focus, 'codes'), isFalse);

    for (final (path, typed) in [('codes', 'x'), ('env', 'a')]) {
      await tester.ensureVisible(_add(path));
      await tester.enterText(
        find.descendant(of: _add(path), matching: find.byType(EditableText)),
        typed,
      );
      await tester.testTextInput.receiveAction(TextInputAction.done);
      await tester.pumpAndSettle();
      await tester.ensureVisible(find.byKey(const Key('form-field-extra14')));
      await tester.tap(find.byKey(const Key('form-field-extra14')));
      await tester.pumpAndSettle();
      expect(await go(tester, focus, path), isTrue, reason: path);
      expect(_focused(tester, _add(path)), isTrue, reason: path);
      expect(_inView(tester, _add(path)), isTrue, reason: path);
    }
  });

  testWidgets('one with no control is gone to on the field that says it', (
    tester,
  ) async {
    final (_, focus) = await open(
      tester,
      problems: const {'tags[0]': 'too short', 'login.gone': 'no such'},
    );
    await toTheEnd(tester);
    expect(await go(tester, focus, 'tags[0]'), isTrue);
    expect(_focused(tester, _add('tags')), isTrue);
    expect(_inView(tester, find.text('1: too short')), isTrue);
    // Said on the button of a group in a window, which stays closed.
    expect(await go(tester, focus, 'login.gone'), isTrue);
    expect(find.byType(AlertDialog), findsNothing);
    expect(_inView(tester, find.text('gone: no such')), isTrue);
  });

  testWidgets('one at the top scrolls to its message and focuses the first '
      'field', (tester) async {
    final (_, focus) = await open(tester, problems: const {'nope': 'unknown'});
    await toTheEnd(tester);
    expect(_inView(tester, _top), isFalse);
    expect(await go(tester, focus, 'nope'), isTrue);
    expect(_focused(tester, field('first')), isTrue);
    expect(_inView(tester, _top), isTrue);
  });

  testWidgets('the focus passes over what cannot take it', (tester) async {
    final (_, focus) = await open(
      tester,
      problems: const {'nope': 'unknown'},
      unavailable: const {'first': 'not yours'},
    );
    expect(await go(tester, focus, 'nope'), isTrue);
    expect(_focused(tester, _add('tags')), isTrue);
    expect(_inView(tester, _top), isTrue);
  });

  testWidgets('a disabled form still shows the message', (tester) async {
    final (_, focus) = await open(
      tester,
      problems: const {'nope': 'unknown'},
      enabled: false,
    );
    await tester.drag(
      find.byType(SingleChildScrollView),
      const Offset(0, -900),
    );
    await tester.pumpAndSettle();
    expect(await go(tester, focus, 'nope'), isTrue);
    expect(_inView(tester, _top), isTrue);
  });

  testWidgets('a field taller than the screen shows its problem, and focuses '
      'what shows with it', (tester) async {
    final (_, focus) = await open(
      tester,
      problems: const {'agents': 'too many'},
      agents: 12,
    );
    await toTheEnd(tester);
    expect(await go(tester, focus, 'agents'), isTrue);
    expect(_inView(tester, find.text('too many')), isTrue);
    expect(_focused(tester, field('agents[0].n')), isTrue);
  });

  testWidgets("the model's own issue is gone to", (tester) async {
    final (model, focus) = await open(tester);
    model.setText('agents[0].code', 'x');
    await tester.pumpAndSettle();
    expect(await go(tester, focus, 'agents[0].code'), isTrue);
    expect(_focused(tester, field('agents[0].code')), isTrue);
  });

  testWidgets('a problem is found by the path it was given for once its entry '
      'has moved', (tester) async {
    final (model, focus) = await open(
      tester,
      problems: const {'agents[1].n': 'taken'},
      agents: 2,
    );
    model.moveInList('agents', 1, 0);
    await tester.pumpAndSettle();
    expect(await go(tester, focus, 'agents[1].n'), isTrue);
    expect(_focused(tester, field('agents[0].n')), isTrue);
  });

  testWidgets('a problem mended, or none, changes nothing', (tester) async {
    final (_, focus) = await open(
      tester,
      problems: const {'first': 'bad', 'agents[0].n': 'taken'},
    );
    await tester.enterText(textIn('first'), 'better');
    await tester.enterText(_add('tags'), 'b');
    await tester.pumpAndSettle();
    for (final path in ['first', 'tags', 'agents', 'nope', 'tags[', '']) {
      expect(await go(tester, focus, path), isFalse, reason: path);
      expect(_focused(tester, _add('tags')), isTrue, reason: path);
    }
  });

  testWidgets('a dialog above, or a later request, answers false', (
    tester,
  ) async {
    final (_, focus) = await open(
      tester,
      problems: const {'first': 'bad', 'nope': 'unknown'},
    );
    final earlier = focus.focusProblem('first');
    final later = focus.focusProblem('nope');
    await tester.pumpAndSettle();
    expect(await earlier, isFalse);
    expect(await later, isTrue);

    showDialog<void>(
      context: tester.element(find.byType(IntakeFormView)),
      builder: (context) => const AlertDialog(content: Text('above')),
    );
    await tester.pumpAndSettle();
    expect(await go(tester, focus, 'first'), isFalse);
    expect(await go(tester, focus, 'nope'), isFalse);
  });
}
