// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// A half-typed entry while the whole app loses the focus: nobody has left
// the box.
import 'dart:ui'
    show AppLifecycleState, ViewFocusDirection, ViewFocusEvent, ViewFocusState;

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

Finder addBox(String path) => find.byKey(Key('form-add-$path'));

EditableText editable(WidgetTester tester, String path) => tester.widget(
  find.descendant(of: addBox(path), matching: find.byType(EditableText)),
);

void main() {
  setUpAll(setUpGuatiao);

  final schema = obj({
    'tags': {
      'type': 'array',
      'items': {'type': 'string'},
    },
    'env': {
      'type': 'object',
      'additionalProperties': {'type': 'string'},
    },
  });

  for (final path in ['tags', 'env']) {
    final entry = path == 'tags' ? ['ne'] : {'ne': ''};

    testWidgets('$path keeps a half-typed entry while the app is away', (
      tester,
    ) async {
      // What a desktop and the web do; a phone keeps the focus.
      FocusManager.instance.lifecyclePolicy =
          FocusLifecyclePolicy.suspendAndRestore;
      addTearDown(
        () => FocusManager.instance.lifecyclePolicy =
            FocusLifecyclePolicy.automatic,
      );
      final model = await show(tester, schema);
      await tester.enterText(addBox(path), 'ne');
      await tester.pump();

      for (final state in [
        AppLifecycleState.inactive,
        AppLifecycleState.hidden,
        AppLifecycleState.paused,
      ]) {
        tester.binding.handleAppLifecycleStateChanged(state);
        await tester.pump();
        expect(editable(tester, path).focusNode.hasFocus, isFalse);
        expect(model.value().containsKey(path), isFalse, reason: '$state');
      }
      for (final state in [
        AppLifecycleState.hidden,
        AppLifecycleState.inactive,
        AppLifecycleState.resumed,
      ]) {
        tester.binding.handleAppLifecycleStateChanged(state);
        await tester.pump();
      }
      expect(editable(tester, path).focusNode.hasPrimaryFocus, isTrue);
      expect(editable(tester, path).controller.text, 'ne');
      expect(model.value().containsKey(path), isFalse);

      // Left inside the app, it is added.
      editable(tester, path).focusNode.unfocus();
      await tester.pump();
      expect(model.value()[path], entry);
    });

    testWidgets('$path keeps it while the view has no focus', (tester) async {
      final model = await show(tester, schema);
      await tester.enterText(addBox(path), 'ne');
      await tester.pump();
      tester.binding.handleViewFocusChanged(
        ViewFocusEvent(
          viewId: tester.view.viewId,
          state: ViewFocusState.unfocused,
          direction: ViewFocusDirection.undefined,
        ),
      );
      await tester.pump();
      expect(editable(tester, path).focusNode.hasFocus, isFalse);
      expect(model.value().containsKey(path), isFalse);
      expect(editable(tester, path).controller.text, 'ne');
      expect(model.commitPendingEntries(), isEmpty);
      expect(model.value()[path], entry);
    });
  }
}
