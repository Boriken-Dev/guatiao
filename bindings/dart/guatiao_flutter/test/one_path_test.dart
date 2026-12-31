// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// A view of what is under one path, over and beside a view of the record.

import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

const _text = {'type': 'string'};

final _source = {
  ...obj({
    'name': {'type': 'string', 'title': 'Name'},
    'port': {'type': 'integer'},
    'kind': _text,
    'settings': {
      'type': 'object',
      'title': 'Settings',
      'format': 'settings-of:kind',
    },
    'tags': {'type': 'array', 'title': 'Tags', 'items': _text},
    'env': {'type': 'object', 'additionalProperties': _text},
    'login': obj({'user': _text}),
    'mode': {
      'type': 'string',
      'enum': ['fast', 'slow'],
    },
    'on': {'type': 'boolean', 'title': 'On'},
  }),
  'required': ['name'],
};

final _schema = obj({
  'title': {'type': 'string', 'title': 'Heading'},
  'sources': {'type': 'array', 'title': 'Sources', 'items': _source},
});

Map<String, Object?> _value() => {
  'title': 'Mine',
  'sources': [
    {
      'name': 'one',
      'kind': 'a',
      'env': {'PATH': '/bin'},
    },
    {'name': 'two', 'kind': 'b'},
  ],
};

/// The parts of `settings`, by the `kind` beside it; `b` is asked for still.
final _known = <String, Map<String, Object?>>{};

FormPart? _part(FormFieldSlot field) {
  if (field.schema.format != 'settings-of:kind') return null;
  final kind = field.holder?.asMap()['kind']?.toDart();
  if (kind is! String) return null;
  final schema = _known[kind];
  return schema == null
      ? FormPartPending(kind)
      : FormPartReady(kind, schema: schema);
}

Widget _page(Widget view) => Scaffold(body: SingleChildScrollView(child: view));

/// Opens a page over what is shown, holding a view of [at].
Future<void> _open(
  WidgetTester tester,
  FormModel model,
  String at, {
  Map<String, String> problems = const {},
  FormFocusController? focus,
  String? initial,
  ValueChanged<bool>? onInitial,
  FieldFrame? frame,
}) async {
  Navigator.of(tester.element(find.byType(IntakeFormView).first)).push(
    MaterialPageRoute<void>(
      builder: (context) => _page(
        IntakeFormView(
          model: model,
          at: at,
          problems: problems,
          focusController: focus,
          initialFocusPath: initial,
          onInitialFocusResult: onInitial,
          frame: frame,
        ),
      ),
    ),
  );
  await tester.pumpAndSettle();
}

Future<void> _back(WidgetTester tester) async {
  Navigator.of(tester.element(find.byType(IntakeFormView).first)).pop();
  await tester.pumpAndSettle();
}

/// The record's own view, as the first route.
Future<FormModel> _record(
  WidgetTester tester, {
  Map<String, String> problems = const {},
  Object? value,
}) => show(
  tester,
  _schema,
  value: value ?? _value(),
  problems: problems,
  partFor: _part,
);

/// The text in the box at [path], in the view on top.
String _in(WidgetTester tester, String path) =>
    tester.widget<EditableText>(textIn(path)).controller.text;

Finder _key(String key) => find.byKey(Key(key));

void main() {
  setUpAll(setUpGuatiao);
  setUp(() {
    _known
      ..clear()
      ..['a'] = obj({'url': _text});
  });

  testWidgets('a list is a page over the form, an entry a page over that', (
    tester,
  ) async {
    final model = await _record(tester);
    await _open(tester, model, 'sources');
    expect(find.text('Sources'), findsNothing);
    expect(field('title'), findsNothing);
    expect(_in(tester, 'sources[0].name'), 'one');
    expect(_in(tester, 'sources[0].settings.url'), '');
    expect(_key('form-remove-sources-0'), findsOneWidget);
    expect(_key('form-add-sources'), findsOneWidget);

    await _open(tester, model, 'sources[1]');
    expect(_in(tester, 'sources[1].name'), 'two');
    expect(field('sources[0].name'), findsNothing);
    // No title, no buttons and no add button of the list: the page's own.
    expect(find.text('Sources 2'), findsNothing);
    expect(_key('form-remove-sources-1'), findsNothing);
    expect(_key('form-add-sources'), findsNothing);
    await tester.enterText(textIn('sources[1].name'), 'second');
    await tester.pump();
    expect(model.read('sources[1].name'), 'second');

    await _back(tester);
    expect(_in(tester, 'sources[1].name'), 'second');
    await _back(tester);
    expect(_in(tester, 'sources[1].name'), 'second');
    expect(field('title'), findsOneWidget);
  });

  testWidgets('a part that arrives while its page is open is drawn there', (
    tester,
  ) async {
    final model = await _record(tester);
    await _open(tester, model, 'sources[1]');
    expect(_key('form-part-pending-sources[1].settings'), findsOneWidget);
    await _open(tester, model, 'sources[1].settings');
    expect(_key('form-part-pending-sources[1].settings'), findsOneWidget);
    expect(find.text('Settings'), findsNothing);

    _known['b'] = obj({'host': _text});
    model.partsChanged();
    await tester.pump();
    expect(field('sources[1].settings.host'), findsOneWidget);
    expect(find.text('Settings'), findsNothing);
    expect(_key('form-part-pending-sources[1].settings'), findsNothing);
    await tester.enterText(textIn('sources[1].settings.host'), 'h');
    expect(model.read('sources[1].settings.host'), 'h');

    await _back(tester);
    expect(_in(tester, 'sources[1].settings.host'), 'h');
    expect(find.text('Settings'), findsOneWidget);
  });

  testWidgets('Add on a page adds, to a list of groups and of values', (
    tester,
  ) async {
    final model = await _record(tester);
    await _open(tester, model, 'sources');
    await tester.tap(_key('form-add-sources'));
    await tester.pump();
    expect(model.lengthOf('sources'), 3);
    expect(field('sources[2].name'), findsOneWidget);

    await _open(tester, model, 'sources[2].tags');
    expect(find.text('Tags'), findsNothing);
    await tester.enterText(_key('form-add-sources[2].tags'), 'red');
    await tester.testTextInput.receiveAction(TextInputAction.done);
    await tester.pump();
    expect(model.read('sources[2].tags'), ['red']);
    expect(_key('form-entry-sources[2].tags-0'), findsOneWidget);
    await _back(tester);
    await _back(tester);
    expect(_key('form-entry-sources[2].tags-0'), findsOneWidget);
  });

  testWidgets('text typed in an add box of a page is added as it is left', (
    tester,
  ) async {
    final model = await _record(tester);
    await _open(tester, model, 'sources[0].tags');
    await tester.enterText(_key('form-add-sources[0].tags'), 'blue');
    await _back(tester);
    expect(model.read('sources[0].tags'), ['blue']);
    expect(model.pendingEntries, isEmpty);
  });

  testWidgets('a problem mended on a page is mended in every view', (
    tester,
  ) async {
    final problems = {'sources[0].name': 'taken', 'title': 'too short'};
    final model = await _record(tester, problems: problems);
    expect(model.problemsIn('sources', problems), {'sources[0].name': 'taken'});
    expect(model.problemsIn('sources[0]', problems), {
      'sources[0].name': 'taken',
    });
    expect(model.problemsIn('', problems), problems);
    expect(model.problemsIn('sources[1]', problems), isEmpty);

    var heard = 0;
    model.addListener(() => heard++);
    await _open(tester, model, 'sources[0]', problems: problems);
    expect(find.text('taken'), findsOneWidget);
    expect(find.text('too short'), findsNothing);
    await tester.enterText(textIn('sources[0].name'), 'uno');
    await tester.pump();
    expect(find.text('taken'), findsNothing);
    expect(heard, greaterThan(0));
    expect(model.problemsIn('sources', problems), isEmpty);
    // Taken back, it stays mended.
    await tester.enterText(textIn('sources[0].name'), 'one');
    await tester.pump();
    expect(find.text('taken'), findsNothing);
    expect(model.problemsIn('sources', problems), isEmpty);

    await _back(tester);
    expect(find.text('taken'), findsNothing);
    expect(find.text('too short'), findsOneWidget);
    // Nor does a view opened after show it.
    await _open(tester, model, 'sources', problems: problems);
    expect(find.text('taken'), findsNothing);
    await _back(tester);
    // Another map is another judgement.
    expect(model.problemsIn('sources', Map.of(problems)), {
      'sources[0].name': 'taken',
    });
  });

  test('problemsIn works with no view, issues and moved entries too', () {
    final model = FormModel(schema: _schema, value: _value());
    addTearDown(model.dispose);
    final problems = {'sources[1].name': 'taken'};
    expect(model.problemsIn('sources', problems), problems);
    model.removeFromList('sources', 0);
    expect(model.problemsIn('sources', problems), {'sources[0].name': 'taken'});
    model.setText('sources[0].port', 'x');
    final issue = model.issues['sources[0].port']!;
    expect(model.problemsIn('sources[0]', problems), {
      'sources[0].name': 'taken',
      'sources[0].port': issue,
    });
    expect(model.problemsIn('sources[0].port'), {'sources[0].port': issue});
    expect(model.problemsIn('title', problems), isEmpty);
    // Changed and changed back between two calls, it is mended.
    model
      ..setValue('sources[0].name', 'x')
      ..setValue('sources[0].name', 'two');
    expect(model.problemsIn('sources[0].name', problems), isEmpty);
    expect(() => model.problemsIn('sources[', problems), throwsFormatException);
    model.close();
    expect(model.problemsIn('', problems), model.issues);
  });

  testWidgets('a problem of the path no control says is at the top of its '
      'view, one outside is not shown', (tester) async {
    final problems = {
      'sources[0]': 'whole',
      'sources[0].nope': 'no such',
      'sources[1].name': 'other',
      'title': 'bad',
      'sources': 'list',
    };
    final model = await _record(tester);
    await _open(tester, model, 'sources[0]', problems: problems);
    final top = tester.widget<Text>(_key('form-problems')).data!;
    expect(top.split('\n'), ['whole', 'nope: no such']);
    for (final outside in ['other', 'bad', 'list']) {
      expect(find.textContaining(outside), findsNothing);
    }
    await _back(tester);
    await _open(tester, model, 'sources', problems: problems);
    // The list has a control, which says its own.
    expect(_key('form-problems'), findsNothing);
    expect(find.textContaining('list'), findsOneWidget);
    expect(find.text('other'), findsOneWidget);
    expect(find.textContaining('bad'), findsNothing);
  });

  testWidgets('focus reaches what the view draws, and nothing else', (
    tester,
  ) async {
    final problems = {'sources[0].port': 'closed', 'title': 'bad'};
    final model = await _record(tester);
    final focus = FormFocusController();
    bool? initial;
    await _open(
      tester,
      model,
      'sources[0]',
      problems: problems,
      focus: focus,
      initial: 'sources[0].name',
      onInitial: (arrived) => initial = arrived,
    );
    expect(initial, isTrue);

    Future<bool> go(Future<bool> answer) async {
      await tester.pumpAndSettle();
      return answer;
    }

    bool focused(String path) =>
        tester.widget<EditableText>(textIn(path)).focusNode.hasFocus;

    expect(await go(focus.focusField('sources[0].port')), isTrue);
    expect(focused('sources[0].port'), isTrue);
    expect(await go(focus.focusField('sources[0].login.user')), isTrue);
    expect(focused('sources[0].login.user'), isTrue);
    expect(await go(focus.focusField('sources[0]')), isTrue);
    expect(await go(focus.focusField('title')), isFalse);
    expect(await go(focus.focusField('sources')), isFalse);
    expect(await go(focus.focusField('sources[1].name')), isFalse);
    expect(await go(focus.focusProblem('sources[0].port')), isTrue);
    expect(focused('sources[0].port'), isTrue);
    expect(await go(focus.focusProblem('title')), isFalse);

    await _back(tester);
    initial = null;
    await _open(
      tester,
      model,
      'sources[0]',
      initial: 'title',
      onInitial: (arrived) => initial = arrived,
    );
    expect(initial, isFalse);
  });

  testWidgets('an entry removed under its page leaves the next one, then '
      'nothing, and what comes is drawn', (tester) async {
    final model = await _record(tester);
    await _open(tester, model, 'sources[0]');
    await tester.enterText(textIn('sources[0].port'), '1x');
    model.removeFromList('sources', 0);
    await tester.pump();
    expect(_in(tester, 'sources[0].name'), 'two');
    expect(_in(tester, 'sources[0].port'), '');
    model.removeFromList('sources', 0);
    await tester.pump();
    expect(field('sources[0].name'), findsNothing);
    expect(find.byType(EditableText), findsNothing);
    expect(tester.takeException(), isNull);
    model.addToList('sources', {'name': 'new'});
    await tester.pump();
    expect(_in(tester, 'sources[0].name'), 'new');
    await _back(tester);
    expect(tester.takeException(), isNull);
  });

  testWidgets('two views side by side draw what either changes', (
    tester,
  ) async {
    final model = FormModel(schema: _schema, value: _value(), partFor: _part);
    addTearDown(model.dispose);
    tester.view.physicalSize = const Size(1800, 3000);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    const left = Key('left');
    const right = Key('right');
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: SingleChildScrollView(
            child: Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Expanded(
                  child: IntakeFormView(key: left, model: model),
                ),
                Expanded(
                  child: IntakeFormView(
                    key: right,
                    model: model,
                    at: 'sources[0]',
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
    Finder on(Key side, Finder what) =>
        find.descendant(of: find.byKey(side), matching: what);
    EditableText box(Key side, Finder what) => tester.widget<EditableText>(
      on(side, find.descendant(of: what, matching: find.byType(EditableText))),
    );

    // A choice and a switch turned in one show turned in the other.
    await tester.tap(on(right, field('sources[0].mode')));
    await tester.pumpAndSettle();
    await tester.tap(find.text('slow').last);
    await tester.pumpAndSettle();
    expect(on(left, find.text('slow')), findsOneWidget);
    await tester.tap(on(left, field('sources[0].on')));
    await tester.pump();
    expect(
      tester.widget<SwitchListTile>(on(right, field('sources[0].on'))).value,
      isTrue,
    );

    await tester.enterText(on(right, textIn('sources[0].name')), 'uno');
    await tester.pump();
    expect(box(left, field('sources[0].name')).controller.text, 'uno');
    expect(box(right, field('sources[0].name')).focusNode.hasFocus, isTrue);
    expect(box(left, field('sources[0].name')).focusNode.hasFocus, isFalse);

    // Text that does not read is shown in both, and so is why.
    await tester.enterText(on(left, textIn('sources[0].port')), '1x');
    await tester.pump();
    expect(box(right, field('sources[0].port')).controller.text, '1x');
    expect(find.text(model.issues['sources[0].port']!), findsNWidgets(2));

    // Text in an add box not taken yet.
    await tester.enterText(
      on(right, _key('form-add-sources[0].tags')),
      'green',
    );
    await tester.pump();
    final other = tester.widget<TextField>(
      on(left, _key('form-add-sources[0].tags')),
    );
    expect(other.controller!.text, 'green');
    expect(model.pendingEntries, ['sources[0].tags']);
    expect(model.commitPendingEntries(), isEmpty);
    await tester.pump();
    expect(model.read('sources[0].tags'), ['green']);
    expect(on(left, _key('form-entry-sources[0].tags-0')), findsOneWidget);
    expect(on(right, _key('form-entry-sources[0].tags-0')), findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  testWidgets('one plain field, a map and its entry, and a group', (
    tester,
  ) async {
    final model = await _record(tester);
    await _open(tester, model, 'title');
    expect(find.text('Heading'), findsOneWidget);
    expect(_in(tester, 'title'), 'Mine');
    expect(find.byType(EditableText), findsOneWidget);
    await _back(tester);

    await _open(tester, model, 'sources[0].env');
    expect(_in(tester, 'sources[0].env[PATH]'), '/bin');
    expect(_key('form-add-sources[0].env'), findsOneWidget);
    await _back(tester);

    await _open(tester, model, 'sources[0].env[PATH]');
    expect(_in(tester, 'sources[0].env[PATH]'), '/bin');
    expect(_key('form-add-sources[0].env'), findsNothing);
    await _back(tester);

    await _open(tester, model, 'sources[0].login');
    expect(find.text('Login'), findsNothing);
    await tester.enterText(textIn('sources[0].login.user'), 'me');
    expect(model.read('sources[0].login.user'), 'me');
  });

  testWidgets('a frame draws around the fields, not around what the view is '
      'of', (tester) async {
    final model = await _record(tester);
    Widget frame(BuildContext context, FormFieldSlot slot, Widget control) =>
        Column(children: [Text('frame ${slot.path}'), control]);
    await _open(tester, model, 'sources[0].tags', frame: frame);
    expect(find.text('frame sources[0].tags'), findsNothing);
    expect(find.text('Tags'), findsNothing);
    await _back(tester);
    await _open(tester, model, 'sources', frame: frame);
    expect(find.text('frame sources'), findsNothing);
    expect(find.text('frame sources[0].name'), findsOneWidget);
    await _back(tester);
    await _open(tester, model, 'title', frame: frame);
    expect(find.text('frame title'), findsOneWidget);
  });

  testWidgets('a view draws nothing where nothing stands, and what comes', (
    tester,
  ) async {
    final model = await _record(tester);
    for (final at in ['sources[5]', 'nothing', 'sources[0].tags[0]']) {
      await _open(tester, model, at, problems: {at: 'gone'});
      expect(find.byType(EditableText), findsNothing, reason: at);
      expect(find.text('gone'), findsNothing, reason: at);
      expect(tester.takeException(), isNull, reason: at);
      await _back(tester);
    }
    await _open(tester, model, 'sources[2]');
    expect(find.byType(EditableText), findsNothing);
    model.addToList('sources', {'name': 'third'});
    await tester.pump();
    expect(_in(tester, 'sources[2].name'), 'third');
  });

  testWidgets('a view whose path changes is another place', (tester) async {
    final model = FormModel(schema: _schema, value: _value(), partFor: _part);
    addTearDown(model.dispose);
    tester.view.physicalSize = const Size(900, 3000);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    Future<void> at(String path) => tester.pumpWidget(
      MaterialApp(
        home: _page(IntakeFormView(model: model, at: path)),
      ),
    );
    await at('sources[0]');
    await tester.enterText(_key('form-add-sources[0].tags'), 'kept');
    await at('sources[1]');
    await tester.pump();
    expect(_in(tester, 'sources[1].name'), 'two');
    expect(
      tester
          .widget<TextField>(_key('form-add-sources[1].tags'))
          .controller!
          .text,
      '',
    );
    // As when a view goes: the model holds it, and it is there again.
    expect(model.pendingEntries, ['sources[0].tags']);
    await at('sources[0]');
    await tester.pump();
    expect(
      tester
          .widget<TextField>(_key('form-add-sources[0].tags'))
          .controller!
          .text,
      'kept',
    );
    await at('');
    expect(field('title'), findsOneWidget);
  });

  testWidgets('a path off the grammar throws', (tester) async {
    final model = FormModel(schema: _schema);
    addTearDown(model.dispose);
    await tester.pumpWidget(
      MaterialApp(
        home: _page(IntakeFormView(model: model, at: 'sources[')),
      ),
    );
    expect(tester.takeException(), isFormatException);
  });
}
