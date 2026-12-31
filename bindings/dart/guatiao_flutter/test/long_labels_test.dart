// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// A dropdown's labels are shown whole.
import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

const long =
    'Keep every recording until the disk is almost full, then take the '
    'oldest one that has been watched to the end';

/// Whether each text [found] is shown whole, on more than one line.
void expectWhole(WidgetTester tester, Finder found) {
  expect(found, findsWidgets);
  for (final element in found.evaluate()) {
    RenderParagraph? paragraph;
    void look(Element at) {
      final render = at.renderObject;
      if (render is RenderParagraph) paragraph ??= render;
      at.visitChildElements(look);
    }

    look(element);
    final drawn = paragraph!;
    expect(drawn.didExceedMaxLines, isFalse);
    final wanted = drawn.getMaxIntrinsicHeight(drawn.size.width);
    expect(drawn.size.height, wanted);
    expect(wanted, greaterThan(30), reason: 'it takes more than one line');
  }
}

void main() {
  setUpAll(setUpGuatiao);

  final fields = <String, Map<String, Object?>>{
    'an enum': {
      'type': 'string',
      'enum': ['a', 'b'],
      'x-enum-labels': {'a': 'Short', 'b': long},
    },
    'choices from the app': {'type': 'string', 'format': 'named'},
    'a union': {
      'anyOf': [
        {
          'enum': ['a', 'b'],
          'x-enum-labels': {'a': 'Short', 'b': long},
        },
        obj({
          'x': {'type': 'string'},
        }),
      ],
    },
    'a variant': {
      'type': 'object',
      'x-variant-tag': 'kind',
      'oneOf': [
        {
          ...obj({
            'kind': {'const': 'a'},
          }),
          'title': 'Short',
        },
        {
          ...obj({
            'kind': {'const': 'b'},
          }),
          'title': long,
        },
      ],
    },
  };
  for (final MapEntry(key: what, value: schema) in fields.entries) {
    testWidgets('a long label of $what wraps, open and closed', (tester) async {
      const hint = TextStyle(color: Colors.purple, fontStyle: FontStyle.italic);
      await show(
        tester,
        obj({'pick': schema}),
        theme: ThemeData(
          inputDecorationTheme: const InputDecorationThemeData(hintStyle: hint),
        ),
        choicesFor: (slot) => slot.schema.format == 'named'
            ? const FieldChoices(
                ['a', 'b'],
                labels: {'a': 'Short', 'b': long},
                details: {'b': long},
              )
            : null,
      );
      tester.view.physicalSize = const Size(360, 640);
      await tester.pumpAndSettle();
      final closed = tester.getSize(field('pick')).height;
      final empty = switch (what) {
        'choices from the app' => 'None',
        'a union' => 'Default',
        _ => 'Not set',
      };
      final closedEmpty = find.descendant(
        of: field('pick'),
        matching: find.text(empty),
      );
      expect(tester.widget<Text>(closedEmpty).style?.color, hint.color);
      expect(tester.widget<Text>(closedEmpty).style?.fontStyle, hint.fontStyle);

      await tester.tap(field('pick'));
      await tester.pumpAndSettle();
      expect(tester.widget<Text>(find.text(empty).last).style, isNull);
      expect(tester.takeException(), isNull);
      expectWhole(tester, find.text(long));
      await tester.tap(find.text(long).first);
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
      final shown = find.descendant(
        of: field('pick'),
        matching: find.text(long),
      );
      expectWhole(tester, shown);
      expect(tester.widget<Text>(shown).style, isNull);
      expect(tester.getSize(field('pick')).height, greaterThan(closed));

      // A short one takes the one line it took.
      await tester.tap(field('pick'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Short').last);
      await tester.pumpAndSettle();
      expect(tester.getSize(field('pick')).height, closed);
      expect(closed, 56);
    });
  }
}
