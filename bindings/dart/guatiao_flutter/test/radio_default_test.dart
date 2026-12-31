// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Radio buttons say which choice is the default in that choice's own row.
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

const _proto = {
  'type': 'string',
  'title': 'Proto',
  'enum': ['tcp', 'udp'],
  'x-enum-labels': {'tcp': 'TCP', 'udp': 'UDP'},
  'default': 'tcp',
};

const _radio = {
  'fields': {
    'proto': {'widget': 'radio'},
  },
};

/// The app's own word for the field holding nothing.
class _Unset extends FormWords {
  const _Unset();

  @override
  FieldText? textOf(String path, String fieldPath, FieldSchema field) =>
      const FieldText(unset: 'Automatic');
}

class _Words extends FormWords {
  const _Words();

  @override
  String defaultChoice(String label) => '$label, por omisión';
}

Future<FormModel> _show(
  WidgetTester tester, {
  Map<String, Object?> schema = _proto,
  bool required = false,
  Object? value,
  FormWords words = const FormWords(),
  Map<String, Map<Object, String>> unavailableChoices = const {},
  Map<String, String> unavailable = const {},
}) => show(
  tester,
  {
    ...obj({'proto': schema}),
    if (required) 'required': ['proto'],
  },
  form: _radio,
  value: value,
  words: words,
  unavailableChoices: unavailableChoices,
  unavailable: unavailable,
);

/// The title of each radio button, in order.
List<String> _rows(WidgetTester tester) => [
  for (final tile in tester.widgetList<RadioListTile<int>>(
    find.byType(RadioListTile<int>),
  ))
    (tile.title! as Text).data!,
];

/// The titles of the radio buttons drawn chosen.
List<String> _chosen(WidgetTester tester) => [
  for (final element in find.byType(RadioListTile<int>).evaluate())
    if (element.widget case final RadioListTile<int> tile
        when tile.value == RadioGroup.maybeOf<int>(element)?.groupValue)
      (tile.title! as Text).data!,
];

RadioListTile<int> _tile(WidgetTester tester, String key) =>
    tester.widget<RadioListTile<int>>(find.byKey(Key(key)));

Future<void> _press(WidgetTester tester, String key) async {
  await tester.tap(find.byKey(Key(key)));
  await tester.pumpAndSettle();
}

void main() {
  setUpAll(setUpGuatiao);

  for (final required in [false, true]) {
    final kind = required ? 'a required field' : 'an optional field';
    testWidgets('$kind: the default row stands for nothing', (tester) async {
      final model = await _show(tester, required: required);
      expect(_rows(tester), ['TCP (default)', 'UDP']);
      expect(_chosen(tester), ['TCP (default)']);
      expect(find.byKey(const Key('form-choice-proto-none')), findsNothing);
      expect(find.text('Proto'), findsOneWidget);
      expect(find.text('Proto (required)'), findsNothing);
      expect(model.value(), isEmpty);

      await _press(tester, 'form-choice-proto-1');
      expect(model.value(), {'proto': 'udp'});
      expect(_chosen(tester), ['UDP']);
      await _press(tester, 'form-choice-proto-0');
      expect(model.value(), isEmpty);
      expect(_chosen(tester), ['TCP (default)']);
    });
  }

  testWidgets('the default held as a value is chosen in the same row', (
    tester,
  ) async {
    final model = await _show(tester, value: {'proto': 'tcp'});
    expect(_rows(tester), ['TCP (default)', 'UDP']);
    expect(_chosen(tester), ['TCP (default)']);
    expect(model.value(), {'proto': 'tcp'});
  });

  testWidgets('the app words the default\'s row', (tester) async {
    await _show(tester, words: const _Words());
    expect(_rows(tester), ['TCP, por omisión', 'UDP']);
  });

  testWidgets('a default that is not a choice keeps the row for nothing', (
    tester,
  ) async {
    await _show(tester, schema: {..._proto, 'default': 'quic'});
    expect(_rows(tester), ['Default: quic', 'TCP', 'UDP']);
    expect(_chosen(tester), ['Default: quic']);
  });

  testWidgets('no default keeps the row for nothing', (tester) async {
    await _show(tester, schema: {..._proto}..remove('default'));
    expect(_rows(tester), ['Not set', 'TCP', 'UDP']);
  });

  testWidgets('the app\'s word for nothing keeps its row', (tester) async {
    final model = await _show(tester, words: const _Unset());
    expect(_rows(tester), ['Automatic', 'TCP', 'UDP']);
    expect(_chosen(tester), ['Automatic']);
    await _press(tester, 'form-choice-proto-0');
    expect(model.value(), {'proto': 'tcp'});
  });

  testWidgets('a secret does not tell its default', (tester) async {
    final model = await _show(tester, schema: {..._proto, 'x-sensitive': true});
    expect(_rows(tester), ['Default: ••••••••', 'TCP', 'UDP']);
    expect(_chosen(tester), ['Default: ••••••••']);
    await _press(tester, 'form-choice-proto-0');
    expect(model.value(), {'proto': 'tcp'});
  });

  testWidgets('a held value that is not offered stays', (tester) async {
    final model = await _show(tester, value: {'proto': 'sctp'});
    expect(_rows(tester), ['TCP (default)', 'UDP', 'sctp (not offered now)']);
    expect(_chosen(tester), ['sctp (not offered now)']);
    await _press(tester, 'form-choice-proto-0');
    expect(model.value(), isEmpty);
  });

  testWidgets('an unavailable default is shown chosen and not chosen anew', (
    tester,
  ) async {
    final model = await _show(
      tester,
      unavailableChoices: {
        'proto': {'tcp': 'Not here'},
      },
    );
    expect(_rows(tester), ['TCP (default)', 'UDP']);
    expect(_chosen(tester), ['TCP (default)']);
    expect(_tile(tester, 'form-choice-proto-0').enabled, isFalse);
    expect(find.text('Not here'), findsOneWidget);

    // Tab reaches the other choices.
    await tester.sendKeyEvent(LogicalKeyboardKey.tab);
    await tester.pump();
    await tester.sendKeyEvent(LogicalKeyboardKey.space);
    await tester.pumpAndSettle();
    expect(model.value(), {'proto': 'udp'});
    expect(_chosen(tester), ['UDP']);
    await _press(tester, 'form-choice-proto-0');
    expect(model.value(), {'proto': 'udp'});
  });

  testWidgets('a field that cannot be edited shows the default chosen', (
    tester,
  ) async {
    final model = await _show(tester, unavailable: {'proto': 'Locked'});
    expect(_chosen(tester), ['TCP (default)']);
    expect(_tile(tester, 'form-choice-proto-0').enabled, isFalse);
    expect(_tile(tester, 'form-choice-proto-1').enabled, isFalse);
    await _press(tester, 'form-choice-proto-1');
    expect(model.value(), isEmpty);
  });
}
