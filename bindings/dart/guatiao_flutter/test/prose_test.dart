// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Helps, notes and reasons with code in them: drawn as code, heard and
// found without the marks.
import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

const _help = 'The `bw` program, found on the `PATH`';
const _plain = 'The bw program, found on the PATH';

/// The texts drawn as code, in order.
List<String> codeIn(WidgetTester tester) => [
  for (final text in tester.widgetList<RichText>(find.byType(RichText)))
    ..._code(text.text),
];

Iterable<String> _code(InlineSpan span) sync* {
  if (span is! TextSpan) return;
  if (span.style?.backgroundColor != null) yield span.text!;
  for (final child in span.children ?? const <InlineSpan>[]) {
    yield* _code(child);
  }
}

void main() {
  setUpAll(setUpGuatiao);

  test('code is between runs of backticks of the same length', () {
    List<(String, bool)> parts(String text) => [
      for (final part in FormProse.partsOf(text)) (part.text, part.code),
    ];
    expect(parts('plain'), [('plain', false)]);
    expect(parts(''), isEmpty);
    expect(parts(_help), [
      ('The ', false),
      ('bw', true),
      (' program, found on the ', false),
      ('PATH', true),
    ]);
    expect(parts('one ` alone'), [('one ` alone', false)]);
    expect(parts('``a`b`` c'), [('a`b', true), (' c', false)]);
    expect(parts('`` ` ``'), [('`', true)]);
    expect(parts('empty `` here'), [('empty `` here', false)]);
    expect(parts('`a` and ``b`'), [('a', true), (' and ``b`', false)]);
    expect(parts('  `x`'), [('  ', false), ('x', true)]);
    expect(FormProse.plain(_help), _plain);
    expect(FormProse.plain('one ` alone'), 'one ` alone');
  });

  final schema = {
    ...obj({
      'path': {'type': 'string', 'description': _help},
      'on': {'type': 'boolean', 'description': 'Runs `on`'},
      'level': {
        'type': 'string',
        'enum': ['a', 'b'],
        'description': 'One of `level`',
      },
      'group': {
        ...obj({
          'in': {'type': 'string'},
        }),
        'description': 'A `group`',
      },
      'tags': {
        'type': 'array',
        'items': {'type': 'string'},
        'description': 'Some `tags`',
      },
      'late': {'type': 'string', 'x-section': 's'},
    }),
  };

  testWidgets('every help, note and reason draws its code as code', (
    tester,
  ) async {
    await show(
      tester,
      schema,
      form: {
        'sections': [
          {'id': 's', 'title': 'S', 'description': 'Section `help`'},
        ],
      },
      notes: {'path': 'Note `one`'},
      unavailable: {'late': 'Set by `POLICY`'},
      unavailableChoices: {
        'on': {true: 'Not `allowed`'},
      },
    );
    expect(
      codeIn(tester),
      unorderedEquals([
        'bw',
        'PATH',
        'one',
        'allowed',
        'level',
        'group',
        'tags',
        'help',
        'POLICY',
      ]),
    );
    expect(find.text(_plain), findsOneWidget);
    expect(find.textContaining('`'), findsNothing);
    final tips = tester.widgetList<Tooltip>(find.byType(Tooltip));
    expect(
      tips.map((tip) => tip.message ?? ''),
      everyElement(isNot(contains('`'))),
    );
  });

  testWidgets('switch and checkbox subtitles match boxes or the tile theme', (
    tester,
  ) async {
    // The tile theme's subtitle size, and the size the theme gives under boxes.
    for (final (size, under) in [(null, null), (23.0, null), (null, 9.0)]) {
      final boxes = under == null ? null : TextStyle(fontSize: under);
      final theme = ThemeData(
        listTileTheme: ListTileThemeData(
          subtitleTextStyle: size == null ? null : TextStyle(fontSize: size),
        ),
        inputDecorationTheme: InputDecorationThemeData(
          helperStyle: boxes,
          errorStyle: boxes,
        ),
      );
      final form = {
        'fields': {
          for (final key in ['checkHelp', 'checkProblem', 'checkLocked'])
            key: {'widget': 'checkbox'},
        },
      };
      const boolean = {'type': 'boolean', 'title': 'Toggle'};
      await show(
        tester,
        obj({
          'box': {'type': 'string', 'description': 'Box help'},
          'switchHelp': {...boolean, 'description': 'Switch help'},
          'checkHelp': {...boolean, 'description': 'Check help'},
          'switchProblem': boolean,
          'checkProblem': boolean,
          'switchLocked': boolean,
          'checkLocked': boolean,
        }),
        theme: theme,
        form: form,
        problems: {
          'switchProblem': 'Switch problem',
          'checkProblem': 'Check problem',
        },
        unavailableChoices: {
          'switchLocked': {true: 'Switch locked'},
          'checkLocked': {true: 'Check locked'},
        },
      );
      await tester.pumpAndSettle();
      double? fontSizeOf(String text) {
        final found = find.byWidgetPredicate(
          (widget) => widget is RichText && widget.text.toPlainText() == text,
        );
        return tester.widget<RichText>(found).text.style?.fontSize;
      }

      final expected = size ?? under ?? fontSizeOf('Box help');
      expect(expected, isNotNull);
      for (final control in ['Switch', 'Check']) {
        for (final message in ['help', 'problem', 'locked']) {
          final text = '$control $message';
          expect(fontSizeOf(text), expected, reason: text);
        }
      }
      await tester.pumpWidget(const SizedBox.shrink());
    }
  });

  testWidgets('code asks for no font but the one around it', (tester) async {
    Future<TextStyle?> codeStyle(FormProse prose) async {
      await tester.pumpWidget(MaterialApp(home: prose));
      final whole = tester.widget<RichText>(find.byType(RichText)).text;
      TextStyle? found;
      whole.visitChildren((span) {
        if (span is TextSpan && span.text == 'bw') found = span.style;
        return true;
      });
      return found;
    }

    final own = await codeStyle(const FormProse(_help));
    expect(own?.fontFamily, isNull);
    expect(own?.backgroundColor, isNotNull);
    final given = await codeStyle(
      const FormProse(_help, codeStyle: TextStyle(fontFamily: 'app-mono')),
    );
    expect(given?.fontFamily, 'app-mono');
    expect(given?.backgroundColor, isNull);
  });

  testWidgets('a refusal is drawn as it is written', (tester) async {
    await show(
      tester,
      obj({
        'path': {'type': 'string', 'description': _help},
      }),
      problems: {'path': 'text matching ^`[a-z]`'},
    );
    expect(find.text('text matching ^`[a-z]`'), findsOneWidget);
  });

  testWidgets('a text with no code in it is drawn as before', (tester) async {
    await show(
      tester,
      obj({
        'path': {'type': 'string', 'description': 'Where it is'},
      }),
    );
    final box = tester.widget<TextField>(find.byType(TextField));
    expect(box.decoration!.helperText, 'Where it is');
    expect(box.decoration!.helper, isNull);
  });

  testWidgets('a screen reader hears no mark, with a frame or without', (
    tester,
  ) async {
    final handle = tester.ensureSemantics();
    for (final framed in [false, true]) {
      await show(
        tester,
        obj({
          'path': {'type': 'string', 'description': _help},
        }),
        notes: {'path': 'Note `one`'},
        frame: framed ? (context, slot, control) => control : null,
      );
      final heard = <String>[];
      void visit(SemanticsNode node) {
        heard.add('${node.label}|${node.hint}|${node.value}');
        node.visitChildren((child) {
          visit(child);
          return true;
        });
      }

      visit(
        tester.binding.rootPipelineOwner.semanticsOwner?.rootSemanticsNode ??
            tester.getSemantics(find.byType(IntakeFormView)),
      );
      expect(heard.join(), contains(_plain), reason: 'framed $framed');
      expect(heard.join(), contains('Note one'), reason: 'framed $framed');
      expect(heard.join(), isNot(contains('`')), reason: 'framed $framed');
    }
    handle.dispose();
  });

  testWidgets("an app draws these texts its own way, in a dialog too", (
    tester,
  ) async {
    final asked = <String>[];
    await show(
      tester,
      obj({
        'path': {'type': 'string', 'description': _help},
        'group': {
          ...obj({
            'in': {'type': 'string', 'description': 'Inner `x`'},
          }),
          'title': 'Group',
        },
      }),
      form: {
        'fields': {
          'group': {'widget': 'dialog'},
        },
      },
      prose: (context, text, style) {
        asked.add(text);
        return Text('<$text>', style: style);
      },
    );
    expect(find.text('<$_help>'), findsOneWidget);
    await tester.tap(find.byKey(const Key('form-open-group')));
    await tester.pumpAndSettle();
    expect(find.text('<Inner `x`>'), findsOneWidget);
    expect(asked.toSet(), {_help, 'Inner `x`'});
  });
}
