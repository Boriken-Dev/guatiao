// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Words given to the view: changed in one rebuild, they are drawn in that
// frame, open dialogs and menus too; and two views of one model speak each
// its own language. `Marked` marks every text it answers with `«»`.
import 'package:flutter/foundation.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';
import 'words_marked_test.dart' show Marked;

final _schema = obj({
  'count': {'type': 'integer', 'title': 'Count'},
  'numbers': {
    'type': 'array',
    'title': 'Numbers',
    'items': {'type': 'integer'},
  },
  'more': {
    ...obj({
      'size': {'type': 'integer', 'title': 'Size'},
      'mode': {
        'type': 'string',
        'title': 'Mode',
        'enum': ['1', '2'],
      },
    }),
    'title': 'More',
  },
});

final _form = {
  'fields': {
    'more': {'widget': 'dialog'},
  },
};

/// A language that words the place of an entry's problem too.
class _Other extends Marked {
  _Other() : super({});

  @override
  String entryProblem(int position, String message) =>
      '«entry $position» $message';
}

/// One view of [model] per entry of [words], under one another.
Future<void> _views(
  WidgetTester tester,
  FormModel model,
  List<ValueListenable<FormWords?>> words, {
  Map<String, String> problems = const {},
  List<FieldBuilder?> builders = const [],
}) async {
  tester.view.physicalSize = const Size(900, 3000);
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  await tester.pumpWidget(
    MaterialApp(
      home: Scaffold(
        body: SingleChildScrollView(
          child: Column(
            children: [
              for (var at = 0; at < words.length; at++)
                ValueListenableBuilder(
                  valueListenable: words[at],
                  builder: (context, said, _) => IntakeFormView(
                    model: model,
                    words: said,
                    problems: problems,
                    fieldBuilder: at < builders.length ? builders[at] : null,
                  ),
                ),
            ],
          ),
        ),
      ),
    ),
  );
}

FormModel _model({Object? value}) {
  final model = FormModel(schema: _schema, form: _form, value: value);
  addTearDown(model.dispose);
  return model;
}

/// The texts on the screen, or told to a screen reader, not in the new words.
List<String> _old(WidgetTester tester) =>
    unmarked(shownTexts(tester), frameworkTexts(tester));

void main() {
  setUpAll(setUpGuatiao);

  for (final given in [true, false]) {
    final how = given ? 'the view\'s `words`' : 'the model\'s words';
    testWidgets('a change of $how is drawn in one frame, dialog and menu too', (
      tester,
    ) async {
      final semantics = tester.ensureSemantics();
      final model = _model();
      final words = ValueNotifier<FormWords?>(null);
      addTearDown(words.dispose);
      final marked = Marked({});
      var told = 0;
      model.addListener(() => told++);
      void say(FormWords? said) {
        if (given) {
          words.value = said;
        } else {
          model.words = said ?? const FormWords();
        }
      }

      await _views(tester, model, [words]);
      await tester.enterText(textIn('count'), '1.5');
      await tester.tap(find.widgetWithText(TextButton, 'Edit'));
      await tester.pumpAndSettle();
      await tester.enterText(textIn('more.size'), '9.5');
      final box = tester.state<EditableTextState>(textIn('more.size'));
      box.widget.controller.selection = const TextSelection.collapsed(
        offset: 1,
      );
      await tester.pumpAndSettle();
      expect(find.text('A whole number, please.'), findsNWidgets(2));
      final focused = FocusManager.instance.primaryFocus;
      expect(box.widget.focusNode.hasFocus, isTrue);
      told = 0;

      say(marked);
      await tester.pump();

      expect(_old(tester), isEmpty);
      expect(find.text('«not whole»'), findsNWidgets(2));
      // The dialog's title, over the box it was opened from.
      expect(find.text('«title more»'), findsNWidgets(2));
      expect(find.widgetWithText(TextButton, '«close»'), findsOneWidget);
      expect(find.bySemanticsLabel('«close»'), findsOneWidget);
      expect(told, given ? 0 : 1);
      // What the person was doing stays.
      expect(tester.state<EditableTextState>(textIn('more.size')), same(box));
      expect(FocusManager.instance.primaryFocus, same(focused));
      expect(box.widget.controller.text, '9.5');
      expect(
        box.widget.controller.selection,
        const TextSelection.collapsed(offset: 1),
      );
      expect(model.issues.keys, {'count', 'more.size'});
      expect(
        model.issues['count'],
        given ? 'A whole number, please.' : '«not whole»',
      );

      // The menu of a dropdown in the dialog, open over it.
      await tester.tap(field('more.mode'));
      await tester.pumpAndSettle();
      expect(find.text('«choice more.mode 2»'), findsOneWidget);
      final chosen = FocusManager.instance.primaryFocus;
      say(null);
      await tester.pump();
      expect(find.textContaining('«', skipOffstage: false), findsNothing);
      expect(find.text('2'), findsOneWidget);
      expect(find.text('Not set'), findsWidgets);
      expect(find.widgetWithText(TextButton, 'Close'), findsOneWidget);
      say(marked);
      await tester.pump();
      expect(_old(tester), isEmpty);
      expect(find.text('«choice more.mode 2»'), findsOneWidget);
      expect(FocusManager.instance.primaryFocus, same(chosen));

      // And still picks.
      await tester.tap(find.text('«choice more.mode 2»'));
      await tester.pumpAndSettle();
      expect(model.read('more.mode'), '2');
      expect(_old(tester), isEmpty);
      semantics.dispose();
    });
  }

  testWidgets('open suggestions are drawn in the new words in one frame', (
    tester,
  ) async {
    final model = FormModel(
      schema: obj({
        'host': {
          'type': 'string',
          'title': 'Host',
          'examples': ['1', '2'],
        },
      }),
    );
    addTearDown(model.dispose);
    final words = ValueNotifier<FormWords?>(null);
    addTearDown(words.dispose);
    await _views(tester, model, [words]);
    await tester.tap(textIn('host'));
    await tester.pumpAndSettle();
    expect(find.text('2'), findsOneWidget);
    final focused = FocusManager.instance.primaryFocus;

    words.value = Marked({});
    await tester.pump();

    expect(find.text('«choice host 2»'), findsOneWidget);
    expect(find.text('2'), findsNothing);
    expect(_old(tester), isEmpty);
    expect(FocusManager.instance.primaryFocus, same(focused));
  });

  testWidgets('one model is shown in two languages at once', (tester) async {
    final semantics = tester.ensureSemantics();
    final model = _model(
      value: {
        'numbers': [1],
      },
    );
    final plain = ValueNotifier<FormWords?>(null);
    final other = ValueNotifier<FormWords?>(_Other());
    addTearDown(plain.dispose);
    addTearDown(other.dispose);
    final slots = [<String, FormFieldSlot>{}, <String, FormFieldSlot>{}];
    await _views(
      tester,
      model,
      [plain, other],
      problems: {'numbers[0]': '«taken»'},
      builders: [
        for (final seen in slots)
          (context, slot, standard) {
            seen[slot.path] = slot;
            return standard;
          },
      ],
    );
    final views = find.byType(IntakeFormView);
    Finder inView(int at, Finder what) =>
        find.descendant(of: views.at(at), matching: what);
    await tester.enterText(inView(0, textIn('count')), '1.5');
    await tester.enterText(
      inView(0, find.byKey(const Key('form-add-numbers'))),
      '2.5',
    );
    await tester.testTextInput.receiveAction(TextInputAction.done);
    await tester.pumpAndSettle();

    const whole = 'A whole number, please.';
    expect(inView(0, find.text(whole)), findsNWidgets(2));
    expect(inView(1, find.text('«not whole»')), findsNWidgets(2));
    expect(inView(0, find.text('«not whole»')), findsNothing);
    expect(inView(1, find.text(whole)), findsNothing);
    expect(inView(0, find.textContaining('1: «taken»')), findsOneWidget);
    expect(inView(1, find.textContaining('«entry 1» «taken»')), findsOneWidget);
    // A builder's slot speaks the view's words.
    expect(slots[0]['count']!.title, 'Count');
    expect(slots[0]['count']!.problem, whole);
    expect(slots[1]['count']!.title, '«title count»');
    expect(slots[1]['count']!.help, '«help count»');
    expect(slots[1]['count']!.problem, '«not whole»');

    // What the model answers, with no view asking, is in its own.
    expect(model.issues['count'], whole);
    expect(model.check()['count'], whole);
    expect(model.problemsIn('count'), {'count': whole});
    expect(model.commitPendingEntries(), {'numbers': whole});
    expect(model.addTextToList('numbers', 'x'), whole);
    expect(
      model.fields().firstWhere((slot) => slot.path == 'count').title,
      'Count',
    );

    // Each view's dialog is in that view's words.
    await tester.tap(inView(1, find.widgetWithText(TextButton, '«edit»')));
    await tester.pumpAndSettle();
    expect(find.widgetWithText(TextButton, '«close»'), findsOneWidget);
    expect(find.text('«title more.size»'), findsOneWidget);
    await tester.tap(find.widgetWithText(TextButton, '«close»'));
    await tester.pumpAndSettle();
    await tester.tap(inView(0, find.widgetWithText(TextButton, 'Edit')));
    await tester.pumpAndSettle();
    expect(find.widgetWithText(TextButton, 'Close'), findsOneWidget);
    expect(find.text('Size'), findsOneWidget);
    await tester.tap(find.widgetWithText(TextButton, 'Close'));
    await tester.pumpAndSettle();
    semantics.dispose();
  });
}
