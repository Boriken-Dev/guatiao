// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Words changed on an open form: what is drawn and what is refused is said
// anew, and what is typed, folded, focused and held stays.
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

/// The words of a second language, marked by `!`.
class Otras extends FormWords {
  const Otras();

  @override
  FieldText? textOf(String path, String fieldPath, FieldSchema field) =>
      FieldText(title: '!$fieldPath', help: '!help $fieldPath');

  @override
  SectionText? sectionOf(String path, String fieldPath, String id) =>
      SectionText(title: '!section $id');

  @override
  ChoiceText? choiceOf(
    String path,
    String fieldPath,
    FieldSchema field,
    Object? value,
  ) => ChoiceText(label: '!$value');

  @override
  String get moreSettings => '!more';
  @override
  String get notWhole => '!not whole';
  @override
  String get secretHeld => '!held';
  @override
  String get entryRefused => '!refused';
  @override
  String keyTaken(String key) => '!taken $key';
  @override
  String invalid(FieldSchema field, FormRefusal refusal) =>
      '!invalid ${refusal.keyword}';
}

final _schema = obj({
  'name': {'type': 'string', 'title': 'Name', 'x-section': 'net'},
  'count': {'type': 'integer', 'title': 'Count'},
  'port': {'type': 'integer', 'title': 'Port', 'maximum': 10},
  'whole': {
    'type': 'array',
    'title': 'Whole',
    'items': {'type': 'integer'},
  },
  'env': {
    'type': 'object',
    'title': 'Env',
    'additionalProperties': {'type': 'string'},
  },
  'token': {'type': 'string', 'title': 'Token', 'writeOnly': true},
  'rare': {'type': 'string', 'title': 'Rare', 'x-advanced': true},
});

final _form = {
  'sections': [
    {'id': 'net', 'title': 'Network'},
  ],
};

void main() {
  setUpAll(setUpGuatiao);

  testWidgets('a new language is drawn over what the person was doing', (
    tester,
  ) async {
    final model = await show(
      tester,
      _schema,
      form: _form,
      value: {
        'token': 'kept',
        'env': {'A': '1'},
      },
    );
    await tester.tap(find.byKey(const ValueKey('form-more-')));
    await tester.pumpAndSettle();
    await tester.enterText(textIn('rare'), 'typed');
    await tester.enterText(textIn('count'), 'four');
    await tester.enterText(textIn('port'), '99');
    await tester.enterText(find.byKey(const Key('form-add-whole')), '1.5');
    await tester.testTextInput.receiveAction(TextInputAction.done);
    await tester.enterText(find.byKey(const Key('form-add-env')), 'A');
    await tester.testTextInput.receiveAction(TextInputAction.done);
    await tester.enterText(textIn('name'), 'half');
    await tester.pumpAndSettle();
    expect(find.text('A whole number, please.'), findsNWidgets(2));
    expect(find.text('A is there already.'), findsOneWidget);
    final focused = FocusManager.instance.primaryFocus;
    final box = tester.state<EditableTextState>(textIn('name'));
    expect(box.widget.focusNode.hasFocus, isTrue);

    model.words = const Otras();
    await tester.pumpAndSettle();

    expect(find.text('!name'), findsOneWidget);
    expect(find.text('!section net'), findsOneWidget);
    expect(find.text('Network'), findsNothing);
    expect(find.text('!more'), findsOneWidget);
    expect(find.text('!not whole'), findsNWidgets(2));
    expect(find.text('!invalid maximum'), findsOneWidget);
    expect(find.text('!taken A'), findsOneWidget);
    expect(find.text('!held'), findsOneWidget);
    expect(find.textContaining('please'), findsNothing);
    expect(model.issues, {'count': '!not whole', 'port': '!invalid maximum'});
    // What was typed, refused or not, folded open, focused and held stays.
    expect(find.text('half'), findsOneWidget);
    expect(find.text('typed'), findsOneWidget);
    expect(find.text('four'), findsOneWidget);
    expect(find.text('99'), findsOneWidget);
    expect(find.text('1.5'), findsOneWidget);
    expect(FocusManager.instance.primaryFocus, same(focused));
    expect(tester.state<EditableTextState>(textIn('name')), same(box));
    expect(textIn('rare'), findsOneWidget);
    expect(model.holds('token'), isTrue);
    expect(model.read('name'), 'half');

    model.words = const FormWords();
    await tester.pumpAndSettle();
    expect(find.text('Network'), findsOneWidget);
    expect(find.text('A whole number, please.'), findsNWidgets(2));
    expect(find.text('A is there already.'), findsOneWidget);
    expect(model.issues['count'], 'A whole number, please.');
  });

  testWidgets('a refusal is said anew as its entry moves', (tester) async {
    final model = await show(
      tester,
      obj({
        'all': {
          'type': 'array',
          'title': 'All',
          'items': obj({
            'size': {'type': 'integer', 'title': 'Size'},
          }),
        },
      }),
      value: {
        'all': [<String, Object?>{}, <String, Object?>{}],
      },
    );
    await tester.enterText(textIn('all[1].size'), 'x');
    model.moveInList('all', 1, 0);
    model.words = const Otras();
    expect(model.issues, {'all[0].size': '!not whole'});
    await tester.pumpAndSettle();
    expect(find.text('!not whole'), findsOneWidget);
  });

  testWidgets('a focused offer keeps the focus as its label changes', (
    tester,
  ) async {
    final model = await show(
      tester,
      obj({
        'modes': {
          'type': 'array',
          'title': 'Modes',
          'items': {
            'type': 'string',
            'enum': ['a', 'b'],
            'x-enum-labels': {'a': 'Alpha', 'b': 'Beta'},
          },
        },
      }),
    );
    Focus.of(tester.element(find.text('Beta'))).requestFocus();
    await tester.pumpAndSettle();
    final focused = FocusManager.instance.primaryFocus;
    model.words = const Otras();
    await tester.pumpAndSettle();
    expect(FocusManager.instance.primaryFocus, same(focused));
    expect(focused?.context?.mounted, isTrue);
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pumpAndSettle();
    expect(model.read('modes'), ['b']);
  });
}
