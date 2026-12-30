// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// An add box left for a route above adds nothing; left for anything else,
// the form's own windows included, it adds.
import 'package:flutter/foundation.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

const _text = {'type': 'string'};

final _schema = obj({
  'tags': {'type': 'array', 'items': _text},
  'count': {
    'type': 'array',
    'items': {'type': 'integer'},
  },
  'env': {'type': 'object', 'additionalProperties': _text},
  'other': _text,
  'mode': {
    'type': 'string',
    'enum': ['a', 'b'],
  },
  'login': obj({
    'roles': {'type': 'array', 'items': _text},
    'user': _text,
  }),
});

const _form = {
  'fields': {
    'login': {'widget': 'dialog'},
  },
};

Finder _add(String path) => find.byKey(Key('form-add-$path'));

const _ask = Key('ask');
const _hide = Key('hide');

/// A page with the form, a button that opens a dialog, one that asks to
/// leave the page, and one that takes the form away.
class _Page extends StatefulWidget {
  const _Page(this.model);

  final FormModel model;

  @override
  State<_Page> createState() => _PageState();
}

class _PageState extends State<_Page> {
  var _shown = true;

  Future<void> _question() => showDialog<void>(
    context: context,
    builder: (context) => const AlertDialog(content: Text('sure?')),
  );

  @override
  Widget build(BuildContext context) => PopScope(
    canPop: false,
    onPopInvokedWithResult: (popped, _) {
      if (!popped) _question();
    },
    child: Scaffold(
      body: SingleChildScrollView(
        child: Column(
          children: [
            TextButton(
              key: _ask,
              onPressed: _question,
              child: const Text('ask'),
            ),
            TextButton(
              key: const Key('leave'),
              onPressed: () => Navigator.of(context).maybePop(),
              child: const Text('leave'),
            ),
            TextButton(
              key: _hide,
              onPressed: () => setState(() => _shown = false),
              child: const Text('hide'),
            ),
            if (_shown) IntakeFormView(model: widget.model),
          ],
        ),
      ),
    ),
  );
}

const _touch = PointerDeviceKind.touch;
const _mouse = PointerDeviceKind.mouse;

void main() {
  setUpAll(setUpGuatiao);

  Future<FormModel> open(WidgetTester tester, {bool nested = false}) async {
    tester.view.physicalSize = const Size(900, 2000);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final model = FormModel(schema: _schema, form: _form);
    addTearDown(model.dispose);
    final page = _Page(model);
    await tester.pumpWidget(
      MaterialApp(
        home: nested
            ? Navigator(
                onGenerateRoute: (_) =>
                    MaterialPageRoute<void>(builder: (_) => page),
              )
            : page,
      ),
    );
    await tester.pumpAndSettle();
    return model;
  }

  Future<void> type(WidgetTester tester, String path, String text) async {
    await tester.enterText(_add(path), text);
    await tester.pump();
  }

  Future<void> press(
    WidgetTester tester,
    Finder finder,
    PointerDeviceKind kind,
  ) async {
    await tester.tap(finder, kind: kind);
    await tester.pumpAndSettle();
  }

  Future<void> closeAbove(WidgetTester tester) async {
    Navigator.of(
      tester.element(find.byType(AlertDialog).last),
      rootNavigator: true,
    ).pop();
    await tester.pumpAndSettle();
  }

  /// The box still holds [text], and nothing came of it.
  void expectKept(
    WidgetTester tester,
    FormModel model,
    String path,
    String text,
  ) {
    expect(model.read(path), isNot(contains(text)));
    expect(model.pendingEntries, [path]);
    final box = tester.widget<TextField>(_add(path));
    expect(box.controller!.text, text);
    expect(box.decoration!.errorText, isNull);
  }

  for (final kind in [_touch, _mouse]) {
    group('by ${kind.name}', () {
      testWidgets('a dialog from a button adds nothing', (tester) async {
        final model = await open(tester);
        for (final (path, text) in [('tags', 'x'), ('env', 'k')]) {
          await type(tester, path, text);
          await press(tester, find.byKey(_ask), kind);
          expect(find.text('sure?'), findsOneWidget);
          await closeAbove(tester);
          expect(model.pendingEntries, contains(path));
          model.discardPendingEntries();
        }
        await type(tester, 'tags', 'x');
        await press(tester, find.byKey(_ask), kind);
        await closeAbove(tester);
        expectKept(tester, model, 'tags', 'x');
      });

      testWidgets('nor refuses anything', (tester) async {
        final model = await open(tester);
        await type(tester, 'count', 'many');
        await press(tester, find.byKey(_ask), kind);
        await closeAbove(tester);
        expectKept(tester, model, 'count', 'many');
      });

      testWidgets('a question on leaving adds nothing', (tester) async {
        final model = await open(tester);
        await type(tester, 'tags', 'x');
        await press(tester, find.byKey(const Key('leave')), kind);
        expect(find.text('sure?'), findsOneWidget);
        await closeAbove(tester);
        expectKept(tester, model, 'tags', 'x');
      });

      testWidgets('nor a dialog of a navigator around the form', (
        tester,
      ) async {
        final model = await open(tester, nested: true);
        await type(tester, 'tags', 'x');
        await press(tester, find.byKey(_ask), kind);
        expect(find.text('sure?'), findsOneWidget);
        await closeAbove(tester);
        expectKept(tester, model, 'tags', 'x');
      });

      testWidgets('another field adds', (tester) async {
        final model = await open(tester);
        await type(tester, 'tags', 'x');
        await press(tester, textIn('other'), kind);
        expect(model.read('tags'), ['x']);
      });

      testWidgets("the form's own menu adds", (tester) async {
        final model = await open(tester);
        await type(tester, 'tags', 'x');
        await press(tester, field('mode'), kind);
        expect(find.text('b'), findsWidgets);
        expect(model.read('tags'), ['x']);
      });

      testWidgets("the form's own dialog group adds, and a box in it is left "
          'as any other', (tester) async {
        final model = await open(tester);
        await type(tester, 'tags', 'x');
        await press(tester, find.byKey(const Key('form-open-login')), kind);
        expect(find.byType(AlertDialog), findsOneWidget);
        expect(model.read('tags'), ['x']);

        await type(tester, 'login.roles', 'admin');
        await press(tester, textIn('login.user'), kind);
        expect(model.read('login.roles'), ['admin']);

        // Closing the window is leaving the box, not covering it.
        await type(tester, 'login.roles', 'root');
        await press(tester, find.byKey(const Key('form-close-login')), kind);
        expect(model.read('login.roles'), ['admin', 'root']);
      });

      testWidgets("a dialog over the form's own adds nothing", (tester) async {
        final model = await open(tester);
        await press(tester, find.byKey(const Key('form-open-login')), kind);
        await type(tester, 'login.roles', 'admin');
        showDialog<void>(
          context: tester.element(find.byType(AlertDialog)),
          builder: (context) => const AlertDialog(content: Text('above')),
        );
        await tester.pumpAndSettle();
        await closeAbove(tester);
        expect(model.pendingEntries, ['login.roles']);
      });

      testWidgets('a button that takes the form away adds', (tester) async {
        final model = await open(tester);
        await type(tester, 'tags', 'x');
        await press(tester, find.byKey(_hide), kind);
        expect(find.byType(IntakeFormView), findsNothing);
        // A touch outside a browser leaves the focus in the box, which then
        // goes with the view.
        kind == _mouse || kIsWeb
            ? expect(model.read('tags'), ['x'])
            : expect(model.pendingEntries, ['tags']);
      });
    });
  }

  testWidgets('the system going back adds nothing', (tester) async {
    final model = await open(tester);
    await type(tester, 'tags', 'x');
    await tester.binding.handlePopRoute();
    await tester.pumpAndSettle();
    expect(find.text('sure?'), findsOneWidget);
    await closeAbove(tester);
    expectKept(tester, model, 'tags', 'x');
  });

  testWidgets('a press held adds nothing until it is let go', (tester) async {
    final model = await open(tester);
    await type(tester, 'tags', 'x');
    final gesture = await tester.startGesture(
      tester.getCenter(textIn('other')),
      kind: _mouse,
    );
    await tester.pump(const Duration(seconds: 1));
    expect(model.pendingEntries, ['tags']);
    await gesture.up();
    await tester.pumpAndSettle();
    expect(model.read('tags'), ['x']);
  });
}
