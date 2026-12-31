// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// What stands for an empty box is drawn without the focus.

import 'package:flutter_test/flutter_test.dart';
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

void main() {
  setUpAll(setUpGuatiao);

  testWidgets('every empty box with something to show draws it', (
    tester,
  ) async {
    await show(
      tester,
      obj({
        'port': {'type': 'integer', 'title': 'Port', 'default': 5},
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
          'default': 10,
          'anyOf': [
            {'type': 'integer'},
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
      ('form-field-port', 'Port', 'Default: 5'),
      ('form-field-note', 'Note', 'Default: hello'),
      ('form-field-town', 'Town', 'Default: ponce'),
      ('form-field-dir', 'Dir', '/srv'),
      ('form-field-limit', 'Limit', 'Default: 10'),
      ('form-add-tags', 'Add to Tags', 'one tag'),
      ('form-field-auth.file', 'File', 'Default: id'),
    ]) {
      expect(opacityIn(tester, key, hint), 1, reason: key);
      expect(labelOver(tester, key, label), isTrue, reason: key);
    }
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
