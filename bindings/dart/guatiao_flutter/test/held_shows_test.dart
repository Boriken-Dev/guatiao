// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// A held secret is seen and heard to be held before anybody touches it.
import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

const _held = FormWords();

/// Whether [text] is drawn where a person sees it: not faded out by what
/// hides a hint behind its label.
bool seen(WidgetTester tester, String text) {
  final found = find.text(text);
  if (found.evaluate().isEmpty) return false;
  final fades = tester.widgetList<AnimatedOpacity>(
    find.ancestor(of: found.first, matching: find.byType(AnimatedOpacity)),
  );
  return fades.every((fade) => fade.opacity == 1);
}

String heard(WidgetTester tester) {
  final all = <String>[];
  void visit(SemanticsNode node) {
    all.add('${node.label}|${node.hint}|${node.value}');
    node.visitChildren((child) {
      visit(child);
      return true;
    });
  }

  var root = tester.getSemantics(find.byType(IntakeFormView));
  while (root.parent != null) {
    root = root.parent!;
  }
  visit(root);
  return all.join('\n');
}

void main() {
  setUpAll(setUpGuatiao);

  final schema = {
    ...obj({
      'secret': {
        'type': 'string',
        'x-sensitive': true,
        'title': 'Client secret',
      },
      'env': {
        'type': 'object',
        'title': 'Environment',
        'additionalProperties': {'type': 'string', 'x-sensitive': true},
      },
    }),
    'required': ['secret'],
  };

  for (final how in ['stored', 'named as held']) {
    for (final framed in [false, true]) {
      testWidgets('a secret $how is seen to be set before it is touched, '
          '${framed ? 'in a frame' : 'with its label'}', (tester) async {
        final handle = tester.ensureSemantics();
        final m = await show(
          tester,
          schema,
          value: how == 'stored' ? {'secret': 'x-stored'} : null,
          held: how == 'stored' ? const [] : const ['secret'],
          frame: framed
              ? (context, slot, control) => Column(
                  children: [
                    ExcludeSemantics(child: Text(slot.title)),
                    control,
                  ],
                )
              : null,
        );
        await tester.pumpAndSettle();
        expect(seen(tester, _held.secretHeld), isTrue);
        expect(heard(tester), contains(_held.secretHeld));
        expect(heard(tester), isNot(contains('x-stored')));
        if (!framed) {
          // The label stands over the box, not in it.
          final label = tester.getTopLeft(
            find.text('Client secret (required)'),
          );
          final box = tester.getRect(field('secret'));
          expect(label.dy, lessThan(box.top + box.height / 4));
        }

        // Focused, the box tells it by itself: once, not twice.
        await tester.tap(textIn('secret'));
        await tester.pumpAndSettle();
        expect(
          _held.secretHeld.allMatches(heard(tester)),
          hasLength(1),
          reason: heard(tester),
        );

        m.clearSecret('secret');
        await tester.pumpAndSettle();
        expect(seen(tester, _held.secretHeld), isFalse);
        expect(heard(tester), isNot(contains(_held.secretHeld)));

        m.keepSecret('secret');
        await tester.pumpAndSettle();
        expect(seen(tester, _held.secretHeld), isTrue);
        handle.dispose();
      });
    }
  }

  testWidgets('an empty secret looks empty', (tester) async {
    await show(tester, schema);
    await tester.pumpAndSettle();
    expect(find.text(_held.secretHeld), findsNothing);
    final label = tester.getCenter(find.text('Client secret (required)'));
    final box = tester.getRect(field('secret'));
    expect((label.dy - box.center.dy).abs(), lessThan(4));
  });

  testWidgets("a map's held secret is seen to be set too", (tester) async {
    final handle = tester.ensureSemantics();
    await show(
      tester,
      schema,
      value: {
        'env': {'TOKEN': 'x-stored'},
      },
    );
    await tester.pumpAndSettle();
    expect(seen(tester, _held.secretHeld), isTrue);
    expect(heard(tester), contains(_held.secretHeld));
    handle.dispose();
  });
}
