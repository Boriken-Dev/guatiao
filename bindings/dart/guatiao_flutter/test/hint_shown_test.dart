// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// What stands for an empty box is drawn without the focus.

import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

/// The box keyed [key].
Finder boxOf(String key) => find.descendant(
  of: find.byKey(Key(key)),
  matching: find.byType(InputDecorator),
  matchRoot: true,
);

/// How opaque [text] is drawn in the box keyed [key].
double opacityIn(WidgetTester tester, String key, String text) {
  final drawn = find.descendant(of: boxOf(key), matching: find.text(text));
  var opacity = 1.0;
  tester.element(drawn).visitAncestorElements((element) {
    final widget = element.widget;
    if (widget is Opacity) opacity *= widget.opacity;
    if (widget is FadeTransition) opacity *= widget.opacity.value;
    return widget is! InputDecorator;
  });
  return opacity;
}

/// Whether the label of the box keyed [key] stands over its content, where
/// it is drawn smaller than it is laid out.
bool labelOver(WidgetTester tester, String key, String label) {
  final drawn = find.descendant(of: boxOf(key), matching: find.text(label));
  return tester.getRect(drawn).height < tester.getSize(drawn).height * 0.9;
}

class _SecretWords extends FormWords {
  const _SecretWords();

  @override
  FieldText? textOf(String path, String fieldPath, FieldSchema field) =>
      path == 'custom' ? const FieldText(unset: 'Managed') : null;
}

void main() {
  setUpAll(setUpGuatiao);

  testWidgets('every empty box with something to show draws it', (
    tester,
  ) async {
    await show(
      tester,
      obj({
        'port': {'type': 'integer', 'title': 'Port', 'default': 8080},
        'note': {'type': 'string', 'title': 'Note', 'default': 'hello'},
        'town': {
          'type': 'string',
          'title': 'Town',
          'default': 'ponce',
          'examples': ['ponce', 'lares'],
        },
        'dir': {'type': 'string', 'title': 'Dir'},
        'limit': {
          'title': 'Limit',
          'default': 1234.5,
          'anyOf': [
            {'type': 'number'},
            {
              'enum': ['none'],
            },
          ],
        },
        'tags': {
          'type': 'array',
          'title': 'Tags',
          'items': {'type': 'string'},
        },
        'auth': {
          'title': 'Auth',
          'x-variant-tag': 'kind',
          'oneOf': [
            obj({
              'kind': {'const': 'key'},
              'file': {'type': 'string', 'title': 'File', 'default': 'id'},
            }),
          ],
        },
      }),
      form: {
        'fields': {
          'note': {'widget': 'textarea'},
          'dir': {'widget': 'folder', 'placeholder': '/srv'},
          'tags': {'placeholder': 'one tag'},
        },
      },
      value: {
        'auth': {'kind': 'key'},
      },
    );
    await tester.pumpAndSettle();
    expect(FocusManager.instance.primaryFocus, isA<FocusScopeNode>());
    for (final (key, label, hint) in [
      ('form-field-port', 'Port', 'Default: 8080'),
      ('form-field-note', 'Note', 'Default: hello'),
      ('form-field-town', 'Town', 'Default: ponce'),
      ('form-field-dir', 'Dir', '/srv'),
      ('form-field-limit', 'Limit', 'Default: 1234.5'),
      ('form-add-tags', 'Add to Tags', 'one tag'),
      ('form-field-auth.file', 'File', 'Default: id'),
    ]) {
      expect(opacityIn(tester, key, hint), 1, reason: key);
      expect(labelOver(tester, key, label), isTrue, reason: key);
    }
  });

  testWidgets('secret defaults have a fixed mask in controls and semantics', (
    tester,
  ) async {
    const secret = {'type': 'string', 'x-sensitive': true};
    const expected = 'Default: ••••••••';
    await show(
      tester,
      obj({
        'password': {'type': 'string', 'default': 'long-password'},
        'readOnly': {...secret, 'readOnly': true, 'default': 'tiny'},
        'choice': {
          ...secret,
          'enum': ['closed-secret', 'other'],
          'default': 'closed-secret',
        },
        'radio': {
          ...secret,
          'enum': ['radio-secret', 'other'],
          'default': 'radio-secret',
        },
        'picker': {...secret, 'default': 'picker-secret'},
        'list': {
          'type': 'array',
          'items': secret,
          'default': ['list-secret'],
        },
        'nested': {
          'type': 'array',
          'items': {
            'anyOf': [
              {'type': 'string'},
              obj({'key': secret}),
            ],
          },
          'default': [
            {'key': 'nested-secret'},
          ],
        },
        'custom': {...secret, 'readOnly': true, 'default': 'custom-secret'},
        'blank': {...secret, 'default': ''},
        'unset': {
          ...secret,
          'type': ['string', 'null'],
          'default': null,
        },
      }),
      form: {
        'fields': {
          'password': {'widget': 'password'},
          'radio': {'widget': 'radio'},
        },
      },
      choicesFor: (slot) =>
          slot.path == 'picker' ? FieldChoices(const ['other']) : null,
      words: const _SecretWords(),
    );
    await tester.pumpAndSettle();
    for (final path in [
      'password',
      'readOnly',
      'choice',
      'radio',
      'picker',
      'list',
      'nested',
    ]) {
      expect(
        find.descendant(of: field(path), matching: find.text(expected)),
        findsWidgets,
        reason: path,
      );
    }
    // A default that is nothing is not masked into something.
    for (final path in ['blank', 'unset']) {
      expect(
        find.descendant(
          of: field(path),
          matching: find.textContaining('Default'),
        ),
        findsNothing,
        reason: path,
      );
    }
    expect(find.text('Managed'), findsOneWidget);
    expect(
      shownTexts(tester).where((text) => text.contains('Default:')),
      everyElement(contains(expected)),
    );
  });

  testWidgets('a box with no hint keeps its label inside', (tester) async {
    await show(
      tester,
      obj({
        'name': {'type': 'string', 'title': 'Name'},
        'tags': {
          'type': 'array',
          'title': 'Tags',
          'items': {'type': 'string'},
        },
        'env': {
          'type': 'object',
          'title': 'Env',
          'additionalProperties': {'type': 'string'},
        },
        'limit': {
          'title': 'Limit',
          'default': 10,
          'anyOf': [
            {'type': 'integer'},
            {
              'enum': ['none'],
            },
          ],
        },
      }),
      // The word is chosen: the box stands for nothing.
      value: {'limit': 'none'},
    );
    await tester.pumpAndSettle();
    for (final (key, label) in [
      ('form-field-name', 'Name'),
      ('form-add-tags', 'Add to Tags'),
      ('form-add-env', 'Add to Env: name'),
      ('form-field-limit', 'Limit'),
    ]) {
      expect(labelOver(tester, key, label), isFalse, reason: key);
    }
  });

  testWidgets('a bare box draws its hint', (tester) async {
    await show(
      tester,
      obj({
        'port': {'type': 'integer', 'title': 'Port', 'default': 5},
      }),
      frame: (context, slot, control) => control,
    );
    await tester.pumpAndSettle();
    expect(opacityIn(tester, 'form-field-port', 'Default: 5'), 1);
  });
}
