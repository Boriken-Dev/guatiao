// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao/guatiao.dart' as guatiao;
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

void main() {
  late final bool patternsEnforced;
  setUpAll(() async {
    await setUpGuatiao();
    final schema = guatiao.Value.fromDart({
      'type': 'string',
      'pattern': r'^[a-z]+$',
    });
    final bad = guatiao.Value.fromDart('123');
    try {
      patternsEnforced = guatiao.validate(schema, bad) != null;
    } finally {
      schema.close();
      bad.close();
    }
  });

  group('FieldSchema.oneOrManyArm', () {
    test('recognizes single and array arms in either order, null aside', () {
      final forward = FieldSchema({
        'anyOf': [
          {'type': 'string'},
          {
            'type': 'array',
            'items': {'type': 'string'},
          },
        ],
      });
      expect(forward.oneOrManyArm, isNotNull);
      expect(forward.oneOrManyArm!.isList, isTrue);

      final reversed = FieldSchema({
        'anyOf': [
          {
            'type': 'array',
            'items': {'type': 'string'},
          },
          {'type': 'string'},
        ],
      });
      expect(reversed.oneOrManyArm, isNotNull);

      final nullable = FieldSchema({
        'anyOf': [
          {'type': 'string'},
          {
            'type': 'array',
            'items': {'type': 'string'},
          },
          {'type': 'null'},
        ],
      });
      expect(nullable.oneOrManyArm, isNotNull);

      final minOne = FieldSchema({
        'anyOf': [
          {'type': 'string'},
          {
            'type': 'array',
            'minItems': 1,
            'items': {'type': 'string'},
          },
        ],
      });
      expect(minOne.oneOrManyArm, isNotNull);

      final intOrNumList = FieldSchema({
        'anyOf': [
          {'type': 'integer'},
          {
            'type': 'array',
            'items': {'type': 'number'},
          },
        ],
      });
      expect(intOrNumList.oneOrManyArm, isNotNull);
    });

    test(
      'rejects minItems over 1, mismatched kinds, and non-matching shapes',
      () {
        expect(
          FieldSchema({
            'anyOf': [
              {'type': 'string'},
              {
                'type': 'array',
                'minItems': 2,
                'items': {'type': 'string'},
              },
            ],
          }).oneOrManyArm,
          isNull,
        );

        expect(
          FieldSchema({
            'anyOf': [
              {'type': 'string'},
              {
                'type': 'array',
                'items': {'type': 'integer'},
              },
            ],
          }).oneOrManyArm,
          isNull,
        );

        expect(
          FieldSchema({
            'anyOf': [
              {'type': 'number'},
              {
                'type': 'array',
                'items': {'type': 'integer'},
              },
            ],
          }).oneOrManyArm,
          isNull,
        );

        expect(
          FieldSchema({
            'anyOf': [
              {'type': 'string'},
              {'type': 'integer'},
              {
                'type': 'array',
                'items': {'type': 'string'},
              },
            ],
          }).oneOrManyArm,
          isNull,
        );

        expect(
          FieldSchema({
            'anyOf': [
              {'type': 'string'},
              {'type': 'array'},
            ],
          }).oneOrManyArm,
          isNull,
        );
      },
    );
  });

  group('one-or-many text control', () {
    final schema = obj({
      'tags': {
        'title': 'Tags',
        'description': 'One or more tags',
        'anyOf': [
          {'type': 'string'},
          {
            'type': 'array',
            'items': {'type': 'string'},
          },
        ],
      },
    });

    final reversedSchema = obj({
      'tags': {
        'title': 'Tags',
        'anyOf': [
          {
            'type': 'array',
            'items': {'type': 'string'},
          },
          {'type': 'string'},
        ],
      },
    });

    testWidgets('shows a held string as one entry without changing it', (
      tester,
    ) async {
      final m = await show(tester, schema, value: {'tags': 'alpha'});
      expect(find.byKey(const Key('form-entry-tags-0')), findsOneWidget);
      expect(find.byKey(const Key('form-entry-tags-1')), findsNothing);
      expect(find.text('alpha'), findsOneWidget);
      expect(find.byKey(const Key('form-add-tags')), findsOneWidget);
      expect(m.read('tags'), 'alpha');
    });

    testWidgets('shows a held list as its entries and keeps ["a"] untouched', (
      tester,
    ) async {
      final m = await show(
        tester,
        schema,
        value: {
          'tags': ['a'],
        },
      );
      expect(find.byKey(const Key('form-entry-tags-0')), findsOneWidget);
      expect(find.text('a'), findsOneWidget);
      expect(m.read('tags'), ['a']);

      final m2 = await show(
        tester,
        reversedSchema,
        value: {
          'tags': ['x', 'y'],
        },
      );
      expect(find.byKey(const Key('form-entry-tags-0')), findsOneWidget);
      expect(find.byKey(const Key('form-entry-tags-1')), findsOneWidget);
      expect(m2.read('tags'), ['x', 'y']);
    });

    testWidgets('shows nothing as no entry and leaves absent unset', (
      tester,
    ) async {
      final m = await show(tester, schema);
      expect(find.byKey(const Key('form-entry-tags-0')), findsNothing);
      expect(find.byKey(const Key('form-add-tags')), findsOneWidget);
      expect(m.read('tags'), isA<guatiao.Absent>());
    });

    testWidgets('writes 1 entry as value, >1 as list, 0 as emptied list', (
      tester,
    ) async {
      final m = await show(tester, schema);

      // Adding first entry writes the single string.
      await tester.enterText(find.byKey(const Key('form-add-tags')), 'first');
      await tester.testTextInput.receiveAction(TextInputAction.done);
      await tester.pump();
      expect(m.read('tags'), 'first');

      // Adding second entry writes a list.
      await tester.enterText(find.byKey(const Key('form-add-tags')), 'second');
      await tester.testTextInput.receiveAction(TextInputAction.done);
      await tester.pump();
      expect(m.read('tags'), ['first', 'second']);

      // Removing first leaves one entry, written as the value itself.
      await tester.tap(
        find.descendant(
          of: find.byKey(const Key('form-entry-tags-0')),
          matching: find.byTooltip('Remove first'),
        ),
      );
      await tester.pump();
      expect(m.read('tags'), 'second');

      // Removing the last entry writes what the plain list control writes ([]).
      await tester.tap(
        find.descendant(
          of: find.byKey(const Key('form-entry-tags-0')),
          matching: find.byTooltip('Remove second'),
        ),
      );
      await tester.pump();
      expect(m.read('tags'), <Object?>[]);
    });

    testWidgets(
      'editing a held ["a"] list collapses one remaining entry to scalar',
      (tester) async {
        final m = await show(
          tester,
          schema,
          value: {
            'tags': ['a'],
          },
        );
        expect(m.read('tags'), ['a']);

        await tester.enterText(find.byKey(const Key('form-add-tags')), 'b');
        await tester.testTextInput.receiveAction(TextInputAction.done);
        await tester.pump();
        expect(m.read('tags'), ['a', 'b']);

        await tester.tap(
          find.descendant(
            of: find.byKey(const Key('form-entry-tags-1')),
            matching: find.byTooltip('Remove b'),
          ),
        );
        await tester.pump();
        expect(m.read('tags'), 'a');
      },
    );
  });

  group('one-or-many numbers, enum, format, pattern, and hints', () {
    testWidgets(
      'numbers read and write as integers/numbers and reject non-numbers',
      (tester) async {
        final schema = obj({
          'ports': {
            'title': 'Ports',
            'anyOf': [
              {'type': 'integer', 'minimum': 1},
              {
                'type': 'array',
                'items': {'type': 'integer', 'minimum': 1},
              },
            ],
          },
        });
        final m = await show(tester, schema);

        await tester.enterText(find.byKey(const Key('form-add-ports')), 'bad');
        await tester.testTextInput.receiveAction(TextInputAction.done);
        await tester.pump();
        expect(m.read('ports'), isA<guatiao.Absent>());
        expect(find.text('A whole number, please.'), findsOneWidget);

        await tester.enterText(find.byKey(const Key('form-add-ports')), '80');
        await tester.testTextInput.receiveAction(TextInputAction.done);
        await tester.pump();
        expect(m.read('ports'), 80);

        await tester.enterText(find.byKey(const Key('form-add-ports')), '443');
        await tester.testTextInput.receiveAction(TextInputAction.done);
        await tester.pump();
        expect(m.read('ports'), [80, 443]);

        await tester.tap(
          find.descendant(
            of: find.byKey(const Key('form-entry-ports-0')),
            matching: find.byTooltip('Remove 80'),
          ),
        );
        await tester.pump();
        expect(m.read('ports'), 443);
      },
    );

    testWidgets('large integers keep exact digits across transitions', (
      tester,
    ) async {
      final schema = obj({
        'ids': {
          'title': 'IDs',
          'anyOf': [
            {'type': 'integer'},
            {
              'type': 'array',
              'items': {'type': 'integer'},
            },
          ],
        },
      });
      final m = await show(tester, schema);
      await tester.enterText(
        find.byKey(const Key('form-add-ids')),
        '9007199254740993',
      );
      await tester.testTextInput.receiveAction(TextInputAction.done);
      await tester.pump();
      expect(find.text('9007199254740993'), findsOneWidget);
      expect(m.text('ids'), '9007199254740993');

      await tester.enterText(find.byKey(const Key('form-add-ids')), '42');
      await tester.testTextInput.receiveAction(TextInputAction.done);
      await tester.pump();
      expect(find.text('9007199254740993'), findsOneWidget);
      expect(find.text('42'), findsOneWidget);
      expect(m.read('ids', numbers: guatiao.Numbers.text), [
        '9007199254740993',
        '42',
      ]);

      await tester.tap(
        find.descendant(
          of: find.byKey(const Key('form-entry-ids-1')),
          matching: find.byTooltip('Remove 42'),
        ),
      );
      await tester.pump();
      expect(m.text('ids'), '9007199254740993');
    });

    testWidgets('items enum draws choice chips with labels', (tester) async {
      final schema = obj({
        'modes': {
          'title': 'Modes',
          'anyOf': [
            {
              'type': 'string',
              'enum': ['a', 'b'],
            },
            {
              'type': 'array',
              'items': {
                'type': 'string',
                'enum': ['a', 'b'],
                'x-enum-labels': {'a': 'Alpha', 'b': 'Beta'},
              },
            },
          ],
        },
      });
      final m = await show(tester, schema);
      expect(find.byKey(const Key('form-add-modes')), findsNothing);
      await tester.tap(find.byKey(const Key('form-offer-modes-Alpha')));
      await tester.pump();
      expect(m.read('modes'), 'a');

      await tester.tap(find.byKey(const Key('form-offer-modes-Beta')));
      await tester.pump();
      expect(m.read('modes'), ['a', 'b']);
    });

    testWidgets('items format uses choicesFor', (tester) async {
      final schema = obj({
        'hosts': {
          'title': 'Hosts',
          'anyOf': [
            {'type': 'string', 'format': 'host'},
            {
              'type': 'array',
              'items': {'type': 'string', 'format': 'host'},
            },
          ],
        },
      });
      final m = await show(
        tester,
        schema,
        choicesFor: (slot) => slot.format == 'host'
            ? const FieldChoices(['h1', 'h2'], open: false)
            : null,
      );
      expect(find.byKey(const Key('form-add-hosts')), findsNothing);
      await tester.tap(find.byKey(const Key('form-offer-hosts-h1')));
      await tester.pump();
      expect(m.read('hosts'), 'h1');
    });

    testWidgets('items pattern refuses non-matching entry at the entry box', (
      tester,
    ) async {
      final schema = obj({
        'codes': {
          'title': 'Codes',
          'anyOf': [
            {'type': 'string', 'pattern': r'^[a-z]+$'},
            {
              'type': 'array',
              'items': {'type': 'string', 'pattern': r'^[a-z]+$'},
            },
          ],
        },
      });
      final m = await show(tester, schema);
      await tester.enterText(find.byKey(const Key('form-add-codes')), '123');
      await tester.testTextInput.receiveAction(TextInputAction.done);
      await tester.pump();
      if (patternsEnforced) {
        expect(m.read('codes'), isA<guatiao.Absent>());
        expect(find.text(r'Expects text matching ^[a-z]+$.'), findsOneWidget);
      } else {
        expect(m.read('codes'), '123');
      }

      await tester.enterText(find.byKey(const Key('form-add-codes')), 'abc');
      await tester.testTextInput.receiveAction(TextInputAction.done);
      await tester.pump();
      expect(m.read('codes'), patternsEnforced ? 'abc' : ['123', 'abc']);
    });

    testWidgets('items constraints use the library refusal at the entry box', (
      tester,
    ) async {
      final schema = obj({
        'ports': {
          'title': 'Ports',
          'anyOf': [
            {'type': 'integer', 'minimum': 1},
            {
              'type': 'array',
              'items': {'type': 'integer', 'minimum': 1},
            },
          ],
        },
        'codes': {
          'title': 'Codes',
          'anyOf': [
            {'type': 'string', 'minLength': 3},
            {
              'type': 'array',
              'items': {'type': 'string', 'minLength': 3},
            },
          ],
        },
      });
      final m = await show(tester, schema);

      await tester.enterText(find.byKey(const Key('form-add-ports')), '0');
      await tester.testTextInput.receiveAction(TextInputAction.done);
      await tester.pump();
      expect(m.read('ports'), isA<guatiao.Absent>());
      expect(find.text('Expects a number no less than 1.'), findsOneWidget);

      await tester.enterText(find.byKey(const Key('form-add-codes')), 'ab');
      await tester.testTextInput.receiveAction(TextInputAction.done);
      await tester.pump();
      expect(m.read('codes'), isA<guatiao.Absent>());
      expect(
        find.text('Expects text of at least 3 characters.'),
        findsOneWidget,
      );
    });

    testWidgets('widget hint keeps list control and passes placeholder/unit', (
      tester,
    ) async {
      final schema = obj({
        'delays': {
          'title': 'Delays',
          'anyOf': [
            {'type': 'integer'},
            {
              'type': 'array',
              'items': {'type': 'integer'},
            },
          ],
        },
      });
      final m = await show(
        tester,
        schema,
        form: {
          'fields': {
            'delays': {
              'widget': 'textarea',
              'placeholder': 'Enter ms',
              'unit': 'ms',
            },
          },
        },
      );
      expect(find.byKey(const Key('form-add-delays')), findsOneWidget);
      expect(find.text('Enter ms'), findsOneWidget);
      expect(find.text('ms'), findsOneWidget);
      await tester.enterText(find.byKey(const Key('form-add-delays')), '50');
      await tester.testTextInput.receiveAction(TextInputAction.done);
      await tester.pump();
      expect(m.read('delays'), 50);
    });

    testWidgets('differing arms check whole value and report at the field', (
      tester,
    ) async {
      final schema = obj({
        'ports': {
          'title': 'Ports',
          'anyOf': [
            {'type': 'integer', 'minimum': 10},
            {
              'type': 'array',
              'items': {'type': 'integer', 'minimum': 0},
            },
          ],
        },
      });
      final m = await show(tester, schema);

      // 5 is accepted by items (>= 0) but rejected by single arm (>= 10).
      await tester.enterText(find.byKey(const Key('form-add-ports')), '5');
      await tester.testTextInput.receiveAction(TextInputAction.done);
      await tester.pump();
      expect(m.read('ports'), 5);
      expect(m.issues['ports'], 'Expects one of the accepted forms.');
      expect(find.text('Expects one of the accepted forms.'), findsOneWidget);

      // Adding 20 makes it [5, 20], accepted by the array arm.
      await tester.enterText(find.byKey(const Key('form-add-ports')), '20');
      await tester.testTextInput.receiveAction(TextInputAction.done);
      await tester.pump();
      expect(m.read('ports'), [5, 20]);
      expect(m.issues, isEmpty);
      expect(find.text('Expects one of the accepted forms.'), findsNothing);
    });

    testWidgets('array maxItems is checked on whole value at the field', (
      tester,
    ) async {
      final schema = obj({
        'tags': {
          'title': 'Tags',
          'anyOf': [
            {'type': 'string'},
            {
              'type': 'array',
              'maxItems': 2,
              'items': {'type': 'string'},
            },
          ],
        },
      });
      final m = await show(
        tester,
        schema,
        value: {
          'tags': ['a', 'b'],
        },
      );
      await tester.enterText(find.byKey(const Key('form-add-tags')), 'c');
      await tester.testTextInput.receiveAction(TextInputAction.done);
      await tester.pump();
      expect(m.read('tags'), ['a', 'b', 'c']);
      expect(m.issues['tags'], isNotNull);
    });

    testWidgets(
      'differing single-arm pattern checks whole value and clears on list',
      (tester) async {
        final schema = obj({
          'names': {
            'title': 'Names',
            'anyOf': [
              {'type': 'string', 'pattern': r'^a'},
              {
                'type': 'array',
                'uniqueItems': true,
                'items': {'type': 'string'},
              },
            ],
          },
        });
        final m = await show(tester, schema);
        await tester.enterText(find.byKey(const Key('form-add-names')), 'beta');
        await tester.testTextInput.receiveAction(TextInputAction.done);
        await tester.pump();
        expect(m.read('names'), 'beta');
        if (patternsEnforced) {
          expect(m.issues['names'], 'Expects one of the accepted forms.');
          expect(
            find.text('Expects one of the accepted forms.'),
            findsOneWidget,
          );
        } else {
          expect(m.issues, isEmpty);
        }

        await tester.enterText(
          find.byKey(const Key('form-add-names')),
          'gamma',
        );
        await tester.testTextInput.receiveAction(TextInputAction.done);
        await tester.pump();
        expect(m.read('names'), ['beta', 'gamma']);
        expect(m.issues, isEmpty);

        // Duplicate entry triggers uniqueItems check at the field.
        await tester.enterText(find.byKey(const Key('form-add-names')), 'beta');
        await tester.testTextInput.receiveAction(TextInputAction.done);
        await tester.pump();
        expect(m.issues['names'], 'Expects one of the accepted forms.');
      },
    );
  });

  group('one-or-many secrets', () {
    testWidgets('a held single secret is masked and never leaks plaintext', (
      tester,
    ) async {
      final schema = obj({
        'token': {
          'title': 'Token',
          'x-sensitive': true,
          'anyOf': [
            {'type': 'string'},
            {
              'type': 'array',
              'items': {'type': 'string'},
            },
          ],
        },
      });
      final m = await show(tester, schema, value: {'token': 'only-secret'});
      expect(m.tree.isSensitive, isTrue);
      expect(find.text('only-secret'), findsNothing);
      expect(
        find.text('\u2022\u2022\u2022\u2022\u2022\u2022\u2022\u2022'),
        findsOneWidget,
      );
      expect(find.byTooltip('Remove only-secret'), findsNothing);
      expect(find.byTooltip('Remove entry 1'), findsOneWidget);
    });
    testWidgets('writeOnly masks every entry and obscures add box', (
      tester,
    ) async {
      final schema = obj({
        'tokens': {
          'title': 'Tokens',
          'writeOnly': true,
          'anyOf': [
            {'type': 'string'},
            {
              'type': 'array',
              'items': {'type': 'string'},
            },
          ],
        },
      });
      final m = await show(
        tester,
        schema,
        value: {
          'tokens': ['secret-one', 'secret-two'],
        },
      );
      expect(m.tree.isSensitive, isTrue);
      expect(find.text('secret-one'), findsNothing);
      expect(find.text('secret-two'), findsNothing);
      expect(
        find.text('\u2022\u2022\u2022\u2022\u2022\u2022\u2022\u2022'),
        findsNWidgets(2),
      );

      final box = tester.widget<EditableText>(
        find.descendant(
          of: find.byKey(const Key('form-add-tokens')),
          matching: find.byType(EditableText),
        ),
      );
      expect(box.obscureText, isTrue);
      expect(box.enableSuggestions, isFalse);
      expect(box.autocorrect, isFalse);

      // Revealing shows only what is typed in the add box, never stored secrets.
      await tester.enterText(
        find.byKey(const Key('form-add-tokens')),
        'typed-new',
      );
      await tester.tap(find.byKey(const Key('form-reveal-tokens')));
      await tester.pump();
      final revealed = tester.widget<EditableText>(
        find.descendant(
          of: find.byKey(const Key('form-add-tokens')),
          matching: find.byType(EditableText),
        ),
      );
      expect(revealed.obscureText, isFalse);
      expect(revealed.controller.text, 'typed-new');
      expect(find.text('secret-one'), findsNothing);
    });
  });

  group('unsupported anyOf with an array arm', () {
    testWidgets(
      'held list is not drawn as an editable text field and stays intact',
      (tester) async {
        final minTwoSchema = obj({
          'items': {
            'title': 'Items',
            'anyOf': [
              {'type': 'string'},
              {
                'type': 'array',
                'minItems': 2,
                'items': {'type': 'string'},
              },
            ],
          },
        });
        final m1 = await show(
          tester,
          minTwoSchema,
          value: {
            'items': ['one', 'two'],
          },
        );
        expect(textIn('items'), findsNothing);
        expect(m1.read('items'), ['one', 'two']);

        final mismatchSchema = obj({
          'mixed': {
            'title': 'Mixed',
            'anyOf': [
              {'type': 'integer'},
              {
                'type': 'array',
                'items': {'type': 'string'},
              },
            ],
          },
        });
        final m2 = await show(
          tester,
          mismatchSchema,
          value: {
            'mixed': ['a', 'b'],
          },
        );
        expect(textIn('mixed'), findsNothing);
        expect(m2.read('mixed'), ['a', 'b']);
      },
    );
  });

  group('labels, unavailable, and keyboard', () {
    final schema = obj({
      'tags': {
        'title': 'Tags',
        'description': 'Tag list',
        'anyOf': [
          {'type': 'string'},
          {
            'type': 'array',
            'items': {'type': 'string'},
          },
        ],
      },
    });

    testWidgets('shows title, description, unavailable locks, and add button', (
      tester,
    ) async {
      await show(
        tester,
        schema,
        value: {
          'tags': ['a', 'b'],
        },
        unavailable: {'tags[0]': 'Pinned'},
      );
      expect(find.text('Tags'), findsOneWidget);
      expect(find.text('Tag list'), findsOneWidget);
      expect(find.text('Pinned'), findsOneWidget);
      expect(
        tester
            .widget<InputChip>(find.byKey(const Key('form-entry-tags-0')))
            .onDeleted,
        isNull,
      );
      expect(
        tester
            .widget<InputChip>(find.byKey(const Key('form-entry-tags-1')))
            .onDeleted,
        isNotNull,
      );
      expect(find.byTooltip('Add'), findsOneWidget);
      final semantics = tester.getSemantics(
        find.byKey(const Key('form-entry-tags-0')),
      );
      expect(semantics.label, contains('a'));
    });

    testWidgets('described widget tree matches the list control structure', (
      tester,
    ) async {
      await show(
        tester,
        obj({
          'tags': {
            'title': 'Tags',
            'anyOf': [
              {'type': 'string'},
              {
                'type': 'array',
                'items': {'type': 'string'},
              },
            ],
          },
          'other': {
            'title': 'Other',
            'anyOf': [
              {'type': 'string'},
              {
                'type': 'array',
                'minItems': 2,
                'items': {'type': 'string'},
              },
            ],
          },
        }),
        value: {
          'tags': 'one',
          'other': ['x', 'y'],
        },
      );
      final tagsTree = find
          .byKey(const Key('form-field-tags'))
          .evaluate()
          .single
          .toStringDeep();
      final otherTree = find
          .byKey(const Key('form-field-other'))
          .evaluate()
          .single
          .toStringDeep();
      expect(tagsTree, contains('InputChip'));
      expect(tagsTree, contains('form-entry-tags-0'));
      expect(tagsTree, contains('form-add-tags'));
      expect(tagsTree, contains('TextField'));
      expect(otherTree, contains('InputChip'));
      expect(otherTree, isNot(contains('TextField')));
    });
  });

  group('plain fields keep main behaviour', () {
    testWidgets('a plain text field checks its own schema while typing', (
      tester,
    ) async {
      final schema = obj({
        'code': {
          'title': 'Code',
          'type': 'string',
          'pattern': r'^[a-z]+$',
          'minLength': 4,
        },
      });
      final m = await show(tester, schema);
      await tester.enterText(textIn('code'), '1');
      await tester.pump();
      // Held, and named in the issues, as a number past its bound is.
      expect(m.read('code'), '1');
      expect(m.issues.keys, ['code']);
      expect(find.text(m.issues['code']!), findsOneWidget);
      await tester.enterText(textIn('code'), 'abcd');
      await tester.pump();
      expect(m.issues, isEmpty);

      final withEnum = FormModel(
        schema: obj({
          'mode': {
            'type': 'string',
            'enum': ['alpha', 'beta'],
          },
        }),
      );
      addTearDown(withEnum.dispose);
      withEnum.setText('mode', '1');
      expect(withEnum.read('mode'), '1');
      expect(withEnum.issues.keys, ['mode']);
    });

    testWidgets('plain list of texts with items pattern behaves as on main', (
      tester,
    ) async {
      final schema = obj({
        'tags': {
          'title': 'Tags',
          'type': 'array',
          'items': {'type': 'string', 'pattern': r'^[a-z]+$'},
        },
      });
      final m = await show(tester, schema);
      await tester.enterText(find.byKey(const Key('form-add-tags')), '123');
      await tester.testTextInput.receiveAction(TextInputAction.done);
      await tester.pump();
      expect(m.read('tags'), ['123']);
      expect(m.issues, isEmpty);
    });
  });

  test(
    'two arms of a variant with a field of one name check it by their own',
    () {
      Map<String, Object?> arm(String name, int most) => {
        'type': 'object',
        'properties': {
          'kind': {'const': name},
          'tags': {
            'anyOf': [
              {'type': 'string'},
              {
                'type': 'array',
                'maxItems': most,
                'items': {'type': 'string', 'maxLength': most},
              },
            ],
          },
        },
      };
      final variant = {
        'type': 'object',
        'x-variant-tag': 'kind',
        'oneOf': [arm('short', 2), arm('long', 5)],
      };
      final at = FieldSchema(variant);
      final model = FormModel(schema: obj({'rule': variant}));
      addTearDown(model.dispose);
      // As the control adds: with the schema of the arm chosen.
      String? add(String arm, String text) {
        final tags = at.variantArm(arm)!.schema.member('tags')!;
        return model.addTextToList(
          'rule.tags',
          text,
          at: tags.oneOrManyArm!.items,
          schema: tags,
        );
      }

      model.chooseVariant('rule', at, 'short');
      expect(add('short', 'abcd'), isNotNull);
      for (final each in ['a', 'b', 'c']) {
        expect(add('short', each), isNull);
      }
      expect(model.issues['rule.tags'], isNotNull);
      model.chooseVariant('rule', at, 'long');
      expect(add('long', 'abcd'), isNull);
      expect(add('long', 'e'), isNull);
      expect(model.issues['rule.tags'], isNull);
    },
  );
}
