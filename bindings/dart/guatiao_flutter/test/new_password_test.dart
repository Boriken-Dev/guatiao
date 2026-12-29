// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// A new password is typed twice, and says so while the two differ.
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

const _words = FormWords();

Finder _again(String path) => find.descendant(
  of: find.byKey(Key('form-again-$path')),
  matching: find.byType(EditableText),
  matchRoot: true,
);

void main() {
  setUpAll(setUpGuatiao);

  final schema = {
    ...obj({
      'password': {
        'type': 'string',
        'title': 'Password',
        'format': 'new-password',
      },
    }),
    'required': ['password'],
  };
  const drawn = {
    'fields': {
      'password': {'widget': 'new_password'},
    },
  };

  testWidgets(
    'a form made from the schema asks twice, masked though unmarked',
    (tester) async {
      final m = await show(tester, schema);
      for (final box in [textIn('password'), _again('password')]) {
        expect(tester.widget<EditableText>(box).obscureText, isTrue);
      }
      expect(m.check(), {'password': _words.needed(m.field('password')!)});

      await tester.enterText(textIn('password'), 'one-marker');
      await tester.pump();
      expect(m.check(), {'password': _words.notRepeated});
      // Nothing is wrong yet: the second box was not come to.
      expect(find.text(_words.notRepeated), findsNothing);

      await tester.enterText(_again('password'), 'two-marker');
      await tester.pump();
      expect(find.text(_words.notRepeated), findsOneWidget);
      expect(m.issues.values.join(), isNot(contains('marker')));
      expect('${m.value()}', isNot(contains('two-marker')));

      await tester.enterText(_again('password'), 'one-marker');
      await tester.pump();
      expect(m.check(), isEmpty);
      expect(m.value(), {'password': 'one-marker'});

      // The first one changed after the second.
      await tester.enterText(textIn('password'), 'other-marker');
      await tester.pump();
      expect(m.check(), {'password': _words.notRepeated});
    },
  );

  testWidgets('one that is held is not typed again until it is replaced', (
    tester,
  ) async {
    final m = await show(
      tester,
      schema,
      form: drawn,
      value: {'password': 'held-marker'},
    );
    expect(_again('password'), findsNothing);
    expect(m.check(), isEmpty);

    await tester.enterText(textIn('password'), 'new-marker');
    await tester.pump();
    expect(m.check(), {'password': _words.notRepeated});
    await tester.enterText(_again('password'), 'new-marker');
    await tester.pump();
    expect(m.check(), isEmpty);

    await tester.enterText(textIn('password'), '');
    await tester.pump();
    expect(_again('password'), findsNothing);
    expect(m.check(), isEmpty);
    expect(m.value(), {'password': 'held-marker'});
  });

  testWidgets('the focus stays in the first box as the second appears', (
    tester,
  ) async {
    await show(tester, schema, form: drawn, value: {'password': 'held-marker'});
    await tester.showKeyboard(textIn('password'));
    tester.testTextInput.enterText('n');
    await tester.pump();
    expect(_again('password'), findsOneWidget);
    expect(
      tester.widget<EditableText>(textIn('password')).focusNode.hasFocus,
      isTrue,
    );
  });

  testWidgets('a box drawn anew still waits for the same typed again', (
    tester,
  ) async {
    var there = true;
    late StateSetter redraw;
    final m = await show(
      tester,
      schema,
      form: drawn,
      fieldBuilder: (context, slot, standard) => StatefulBuilder(
        builder: (context, set) {
          redraw = set;
          return there ? standard : const SizedBox();
        },
      ),
    );
    await tester.enterText(textIn('password'), 'one-marker');
    redraw(() => there = false);
    await tester.pump();
    redraw(() => there = true);
    await tester.pump();
    expect(m.check(), {'password': _words.notRepeated});
    await tester.enterText(_again('password'), 'one-marker');
    await tester.pump();
    expect(m.check(), isEmpty);
    expect(m.value(), {'password': 'one-marker'});
  });

  testWidgets('what the schema refuses is said before the second typing', (
    tester,
  ) async {
    final m = await show(
      tester,
      obj({
        'password': {'type': 'string', 'minLength': 8},
      }),
      form: drawn,
    );
    await tester.enterText(textIn('password'), 'short');
    await tester.pump();
    expect(m.issues['password'], isNot(_words.notRepeated));
    await tester.enterText(textIn('password'), 'long enough');
    await tester.pump();
    expect(m.issues['password'], _words.notRepeated);
  });

  testWidgets('a widget nobody knows is the box of its kind', (tester) async {
    final m = await show(
      tester,
      schema,
      form: {
        'fields': {
          'password': {'widget': 'twice_and_backwards'},
        },
      },
    );
    await tester.enterText(textIn('password'), 'typed');
    expect(_again('password'), findsNothing);
    expect(m.check(), isEmpty);
  });
}
