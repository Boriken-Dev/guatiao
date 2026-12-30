// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// A path has a button that chooses it where the app gives a chooser.
import 'dart:async';

import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

Finder _button(String path) => find.byKey(Key('form-pick-$path'));

void main() {
  setUpAll(setUpGuatiao);

  final schema = obj({
    'file': {'type': 'string', 'format': 'file-path'},
    'made': {'type': 'string', 'format': 'new-file-path'},
    'folder': {'type': 'string', 'format': 'folder-path'},
    'hidden': {'type': 'string', 'format': 'file-path', 'x-sensitive': true},
    'fixed': {'type': 'string', 'format': 'file-path', 'readOnly': true},
    'name': {'type': 'string'},
  });

  testWidgets('each asks for its kind and stays a box to type in', (
    tester,
  ) async {
    final asked = <(String, PathKind)>[];
    String? answer;
    final m = await show(
      tester,
      schema,
      onPickPath: (path, field, kind) async {
        asked.add((path, kind));
        return answer;
      },
    );
    for (final path in ['hidden', 'fixed', 'name']) {
      expect(_button(path), findsNothing, reason: path);
    }
    await tester.enterText(textIn('file'), '/typed');
    await tester.tap(_button('file'));
    await tester.pumpAndSettle();
    expect(m.read('file'), '/typed', reason: 'nothing was chosen');

    answer = '/chosen';
    for (final path in ['file', 'made', 'folder']) {
      await tester.tap(_button(path));
      await tester.pumpAndSettle();
      expect(m.read(path), '/chosen');
      expect(tester.widget<EditableText>(textIn(path)).controller.text, answer);
    }
    expect(asked, [
      ('file', PathKind.file),
      ('file', PathKind.file),
      ('made', PathKind.newFile),
      ('folder', PathKind.folder),
    ]);
  });

  testWidgets('a slot says the kind of path, chooser or none', (tester) async {
    final kinds = <String, PathKind?>{};
    await show(
      tester,
      schema,
      form: {
        'fields': {
          'file': {'widget': 'file'},
          'made': {'widget': 'new_file'},
          'folder': {'widget': 'folder'},
          'hidden': {'widget': 'file'},
          'name': {'widget': 'textarea'},
        },
      },
      fieldBuilder: (context, slot, standard) {
        kinds[slot.path] = slot.pathKind;
        return standard;
      },
    );
    expect(kinds, {
      'file': PathKind.file,
      'made': PathKind.newFile,
      'folder': PathKind.folder,
      'hidden': null,
      'fixed': null,
      'name': null,
    });
  });

  testWidgets('only a field drawn as a box has a kind of path', (tester) async {
    const text = {'type': 'string'};
    final m = await show(
      tester,
      obj({
        'box': text,
        'many': {'type': 'array', 'items': text},
        'one': {
          'anyOf': [
            text,
            {'type': 'array', 'items': text},
          ],
        },
        'picked': {
          'enum': ['/a', '/b'],
        },
        'offered': {
          ...text,
          'examples': ['/a'],
        },
        'fixed': {...text, 'readOnly': true},
        'flag': {'type': 'boolean'},
        'open': {'type': 'object', 'additionalProperties': text},
        'group': obj({'inside': text}),
        'later': text,
        'code': {'type': 'bytes'},
      }),
      form: {
        'fields': {
          for (final key in [
            'box',
            'many',
            'one',
            'picked',
            'offered',
            'fixed',
            'flag',
            'open',
            'group',
            'later',
            'code',
          ])
            key: {'widget': 'file'},
        },
      },
      onPickPath: (path, field, kind) async => null,
      partFor: (slot) =>
          slot.path == 'later' ? const FormPartPending('p') : null,
    );
    final kinds = {for (final slot in m.fields()) slot.path: slot.pathKind};
    expect(kinds.length, 12);
    for (final MapEntry(key: path, value: kind) in kinds.entries) {
      expect(kind, path == 'box' ? PathKind.file : null, reason: path);
      expect(
        _button(path),
        kind == null ? findsNothing : findsOneWidget,
        reason: path,
      );
    }
  });

  testWidgets('without a chooser it is the box it always was', (tester) async {
    final m = await show(tester, schema);
    expect(_button('file'), findsNothing);
    await tester.enterText(textIn('file'), '/typed');
    expect(m.read('file'), '/typed');
  });

  testWidgets('a choice that comes once the field is gone is dropped', (
    tester,
  ) async {
    final chosen = Completer<String?>();
    final m = await show(
      tester,
      schema,
      onPickPath: (path, field, kind) => chosen.future,
    );
    await tester.tap(_button('file'));
    await tester.pumpWidget(const SizedBox());
    chosen.complete('/late');
    await tester.pumpAndSettle();
    expect(m.holds('file'), isFalse);
  });
}
