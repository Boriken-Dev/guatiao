// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// `copySecret`: what is copied or cut out of a secret's box goes to the
// app, by every box a secret is typed or shown in. The platform's channel is
// faked, so nothing reaches a clipboard.
//
// A browser copies by events of its own, which secret_copy_web_test.dart
// drives.
@TestOn('vm')
library;

import 'dart:async';
import 'dart:ui' show SemanticsAction;

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

/// One box that holds a secret: what draws it, and how it is reached.
class Box {
  const Box(
    this.name,
    this.schema, {
    required this.box,
    this.reveal,
    this.form,
    this.value,
    this.text = 'test-secret-text',
    this.readOnly = false,
  });

  final String name;
  final Map<String, Object?> schema;
  final Map<String, Object?>? form;
  final Map<String, Object?>? value;

  /// The widget key of the field, and of its reveal button: none where the
  /// box always shows what it holds.
  final String box;
  final String? reveal;

  /// What it is given to hold.
  final String text;
  final bool readOnly;
}

const _secret = {'type': 'string', 'x-sensitive': true};

final _boxes = [
  Box(
    'a text field',
    obj({'token': _secret}),
    box: 'form-field-token',
    reveal: 'form-reveal-token',
  ),
  Box(
    'a password of the form',
    obj({
      'token': {'type': 'string'},
    }),
    form: {
      'fields': {
        'token': {'widget': 'password'},
      },
    },
    box: 'form-field-token',
    reveal: 'form-reveal-token',
  ),
  Box(
    "a variant's field",
    obj({
      'auth': {
        'type': 'object',
        'x-variant-tag': 'kind',
        'oneOf': [
          obj({
            'kind': {'const': 'token'},
            'token': _secret,
          }),
        ],
      },
    }),
    value: {
      'auth': {'kind': 'token'},
    },
    box: 'form-field-auth.token',
    reveal: 'form-reveal-auth.token',
  ),
  Box(
    "a union's text arm",
    obj({
      'token': {
        'anyOf': [
          {'type': 'string'},
          {'type': 'null'},
        ],
        'x-sensitive': true,
      },
    }),
    box: 'form-field-token',
    reveal: 'form-reveal-token',
  ),
  Box(
    'a field of a group in a list',
    obj({
      'servers': {
        'type': 'array',
        'items': obj({'pin': _secret}),
      },
    }),
    value: {
      'servers': [<String, Object?>{}],
    },
    box: 'form-field-servers[0].pin',
    reveal: 'form-reveal-servers[0].pin',
  ),
  Box(
    'a read-only field',
    obj({
      'token': {..._secret, 'readOnly': true},
    }),
    value: {'token': 'test-secret-text'},
    box: 'form-field-token',
    reveal: 'form-reveal-token',
    readOnly: true,
  ),
  Box(
    "a list's add box",
    obj({
      'tokens': {'type': 'array', 'items': _secret},
    }),
    box: 'form-add-tokens',
    reveal: 'form-reveal-tokens',
  ),
  Box(
    "a one-or-many field's add box",
    obj({
      'tokens': {
        'anyOf': [
          {'type': 'string'},
          {
            'type': 'array',
            'items': {'type': 'string'},
          },
        ],
        'x-sensitive': true,
      },
    }),
    box: 'form-add-tokens',
    reveal: 'form-reveal-tokens',
  ),
  Box(
    "a map's entry",
    obj({
      'env': {'type': 'object', 'additionalProperties': _secret},
    }),
    value: {
      'env': {'TOKEN': ''},
    },
    box: 'form-field-env[TOKEN]',
    reveal: 'form-reveal-env[TOKEN]',
  ),
  Box(
    'a box with suggestions',
    obj({
      'token': {
        ..._secret,
        'examples': ['alpha', 'beta'],
      },
    }),
    box: 'form-field-token',
  ),
  Box(
    'a number-or-word box',
    obj({
      'token': {
        'anyOf': [
          {'type': 'integer'},
          {
            'type': 'string',
            'enum': ['none'],
          },
        ],
        'x-sensitive': true,
      },
    }),
    text: '1234567890',
    box: 'form-field-token',
  ),
];

/// What reached the clipboard, through the faked platform channel.
final _clipboard = <String>[];

/// What the app's callback was handed.
final _handed = <String>[];

Future<bool> _copy(BuildContext context, String text) async {
  expect(context.mounted, isTrue);
  _handed.add(text);
  return true;
}

Future<bool> _fail(BuildContext context, String text) async {
  _handed.add(text);
  throw StateError('no clipboard today');
}

final _inBox = find.byType(EditableText);

Finder _textOf(Box box) =>
    find.descendant(of: find.byKey(Key(box.box)), matching: _inBox);

EditableTextState _editable(WidgetTester tester, Box box) =>
    tester.state<EditableTextState>(_textOf(box));

String _textIn(WidgetTester tester, Box box) =>
    _editable(tester, box).textEditingValue.text;

/// Draws [box] holding its text, focused, shown where [revealed].
Future<FormModel> _open(
  WidgetTester tester,
  Box box, {
  CopySecret? copy,
  bool revealed = true,
}) async {
  final model = await show(
    tester,
    box.schema,
    form: box.form,
    value: box.value,
    copySecret: copy,
  );
  if (revealed && box.reveal != null) {
    await tester.tap(find.byKey(Key(box.reveal!)));
    await tester.pump();
  }
  await tester.showKeyboard(_textOf(box));
  if (!box.readOnly) {
    await tester.enterText(_textOf(box), box.text);
  }
  await tester.pump();
  return model;
}

Future<void> _select(
  WidgetTester tester,
  Box box, [
  int start = 0,
  int? end,
]) async {
  final editable = _editable(tester, box);
  final value = editable.textEditingValue;
  editable.userUpdateTextEditingValue(
    value.copyWith(
      selection: TextSelection(
        baseOffset: start,
        extentOffset: end ?? value.text.length,
      ),
    ),
    SelectionChangedCause.keyboard,
  );
  await tester.pump();
}

bool get _apple =>
    defaultTargetPlatform == TargetPlatform.iOS ||
    defaultTargetPlatform == TargetPlatform.macOS;

Future<void> _press(WidgetTester tester, LogicalKeyboardKey key) async {
  final held = _apple
      ? LogicalKeyboardKey.metaLeft
      : LogicalKeyboardKey.controlLeft;
  await tester.sendKeyDownEvent(held);
  await tester.sendKeyEvent(key);
  await tester.sendKeyUpEvent(held);
  await tester.pump();
}

/// The menu's entries, which it leaves open.
Future<List<ContextMenuButtonType>> _menu(WidgetTester tester, Box box) async {
  _editable(tester, box).showToolbar();
  await tester.pumpAndSettle();
  final bars = tester.widgetList<AdaptiveTextSelectionToolbar>(
    find.byType(AdaptiveTextSelectionToolbar),
  );
  return [
    for (final bar in bars)
      for (final item in bar.buttonItems!) item.type,
  ];
}

Future<void> _pick(WidgetTester tester, String entry) async {
  await tester.tap(find.text(entry));
  await tester.pumpAndSettle();
}

/// What `FlutterError.onError` hears while [act] runs.
Future<List<FlutterErrorDetails>> _heard(Future<void> Function() act) async {
  final got = <FlutterErrorDetails>[];
  final before = FlutterError.onError;
  FlutterError.onError = got.add;
  try {
    await act();
  } finally {
    FlutterError.onError = before;
  }
  return got;
}

final _copyOrCut = {ContextMenuButtonType.copy, ContextMenuButtonType.cut};

void main() {
  setUpAll(setUpGuatiao);

  setUp(() {
    _clipboard.clear();
    _handed.clear();
    final messenger =
        TestWidgetsFlutterBinding.ensureInitialized().defaultBinaryMessenger;
    messenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
      switch (call.method) {
        case 'Clipboard.setData':
          _clipboard.add((call.arguments as Map)['text'] as String);
        case 'Clipboard.getData':
          return {'text': 'pasted'};
        case 'Clipboard.hasStrings':
          return {'value': true};
      }
      return null;
    });
    // Android offers what other apps do with a selection.
    messenger.setMockMethodCallHandler(SystemChannels.processText, (
      call,
    ) async {
      return call.method == 'ProcessText.queryTextActions'
          ? {'other.app': 'Translate'}
          : null;
    });
    addTearDown(() {
      messenger.setMockMethodCallHandler(SystemChannels.platform, null);
      messenger.setMockMethodCallHandler(SystemChannels.processText, null);
    });
  });

  for (final box in _boxes) {
    group(box.name, () {
      if (box.reveal != null) {
        for (final (name, copy) in [('the app', _copy), ('no app', null)]) {
          testWidgets(
            'hidden, gives nothing to $name by keys, menu or reader',
            (tester) async {
              final semantics = tester.ensureSemantics();
              await _open(tester, box, copy: copy, revealed: false);
              await _select(tester, box);
              expect(_editable(tester, box).widget.obscureText, isTrue);
              final before = _textIn(tester, box);
              await _press(tester, LogicalKeyboardKey.keyC);
              await _press(tester, LogicalKeyboardKey.keyX);
              expect(
                (await _menu(tester, box)).toSet().intersection(_copyOrCut),
                isEmpty,
              );
              expect(
                find.semantics.byAction(SemanticsAction.copy),
                findsNothing,
              );
              expect(
                find.semantics.byAction(SemanticsAction.cut),
                findsNothing,
              );
              expect(_handed, isEmpty);
              expect(_clipboard, isEmpty);
              expect(_textIn(tester, box), before);
              semantics.dispose();
            },
          );
        }
      }

      testWidgets('shown, hands a copy to the app', (tester) async {
        final semantics = tester.ensureSemantics();
        await _open(tester, box, copy: _copy);
        await _select(tester, box, 0, 4);
        final part = box.text.substring(0, 4);

        await _press(tester, LogicalKeyboardKey.keyC);
        expect(_handed, [part], reason: 'the keys');

        expect(await _menu(tester, box), [
          if (!box.readOnly) ContextMenuButtonType.cut,
          ContextMenuButtonType.copy,
          if (!box.readOnly) ContextMenuButtonType.paste,
          ContextMenuButtonType.selectAll,
        ]);
        await _pick(tester, 'Copy');
        expect(_handed, [part, part], reason: 'the menu');

        await _select(tester, box, 0, 4);
        tester.semantics.copy(find.semantics.byAction(SemanticsAction.copy));
        await tester.pump();
        expect(_handed, [part, part, part], reason: "a screen reader's copy");

        expect(_clipboard, isEmpty);
        expect(_textIn(tester, box), box.text);
        semantics.dispose();
      });

      testWidgets('shown, hands a cut to the app and takes the text out', (
        tester,
      ) async {
        final semantics = tester.ensureSemantics();
        await _open(tester, box, copy: _copy);
        final part = box.text.substring(0, 4);
        final rest = box.text.substring(4);

        Future<void> fill() async {
          if (!box.readOnly) {
            await tester.enterText(_textOf(box), box.text);
          }
          await _select(tester, box, 0, 4);
        }

        final ways = <String, Future<void> Function()>{
          'the keys': () => _press(tester, LogicalKeyboardKey.keyX),
          if (!box.readOnly)
            'the menu': () async {
              await _menu(tester, box);
              await _pick(tester, 'Cut');
            },
          if (!box.readOnly)
            "a screen reader's cut": () async {
              tester.semantics.cut(
                find.semantics.byAction(SemanticsAction.cut),
              );
              await tester.pump();
            },
        };
        for (final MapEntry(key: way, value: cut) in ways.entries) {
          _handed.clear();
          await fill();
          await cut();
          await tester.pump();
          // A read-only box lets nothing be cut.
          expect(_handed, box.readOnly ? isEmpty : [part], reason: way);
          expect(
            _textIn(tester, box),
            box.readOnly ? box.text : rest,
            reason: way,
          );
        }
        expect(_clipboard, isEmpty);
        semantics.dispose();
      });

      testWidgets('shown, keeps the text when the app fails to copy it', (
        tester,
      ) async {
        final semantics = tester.ensureSemantics();
        await _open(tester, box, copy: _fail);
        final ways = <String, Future<void> Function()>{
          'copy keys': () => _press(tester, LogicalKeyboardKey.keyC),
          'cut keys': () => _press(tester, LogicalKeyboardKey.keyX),
          'copy in the menu': () async {
            await _menu(tester, box);
            await _pick(tester, 'Copy');
          },
          if (!box.readOnly)
            'cut in the menu': () async {
              await _menu(tester, box);
              await _pick(tester, 'Cut');
            },
          "a screen reader's copy": () async {
            tester.semantics.copy(
              find.semantics.byAction(SemanticsAction.copy),
            );
          },
          if (!box.readOnly)
            "a screen reader's cut": () async {
              tester.semantics.cut(
                find.semantics.byAction(SemanticsAction.cut),
              );
            },
        };
        for (final MapEntry(key: way, value: act) in ways.entries) {
          _handed.clear();
          await _select(tester, box);
          final errors = await _heard(() async {
            await act();
            await tester.pump();
          });
          final refused = box.readOnly && way == 'cut keys';
          expect(_handed, refused ? isEmpty : [box.text], reason: way);
          expect(errors, hasLength(refused ? 0 : 1), reason: way);
          for (final error in errors) {
            expect(error.library, 'guatiao_flutter');
            expect(error.toString(), isNot(contains(box.text)), reason: way);
          }
          expect(_textIn(tester, box), box.text, reason: way);
          expect(_clipboard, isEmpty, reason: way);
        }
        semantics.dispose();
      });

      testWidgets('shown, is copied as any text where the app takes none', (
        tester,
      ) async {
        await _open(tester, box);
        await _select(tester, box, 0, 4);
        final part = box.text.substring(0, 4);
        await _press(tester, LogicalKeyboardKey.keyC);
        await _menu(tester, box);
        await _pick(tester, 'Copy');
        expect(_clipboard, [part, part]);
        await _select(tester, box, 0, 4);
        await _press(tester, LogicalKeyboardKey.keyX);
        expect(_clipboard, [part, part, if (!box.readOnly) part]);
        expect(
          _textIn(tester, box),
          box.readOnly ? box.text : box.text.substring(4),
        );
      });

      testWidgets('takes no suggestions from the keyboard', (tester) async {
        for (final copy in [_copy, null]) {
          await _open(tester, box, copy: copy);
          final editable = _editable(tester, box).widget;
          expect(editable.enableSuggestions, isFalse);
          expect(editable.autocorrect, isFalse);
          await tester.pumpWidget(const SizedBox());
        }
      });
    });
  }

  group("a read-only secret's button", () {
    final box = _boxes.firstWhere((box) => box.readOnly);
    final button = find.byKey(const Key('form-copy-token'));

    for (final revealed in [false, true]) {
      final state = revealed ? 'shown' : 'hidden';

      testWidgets('$state, hands the secret to the app', (tester) async {
        await _open(tester, box, copy: _copy, revealed: revealed);
        await tester.tap(button);
        await tester.pump();
        expect(_handed, [box.text]);
        expect(_clipboard, isEmpty);
      });

      testWidgets('$state, puts nothing elsewhere when the app fails', (
        tester,
      ) async {
        await _open(tester, box, copy: _fail, revealed: revealed);
        final errors = await _heard(() async {
          await tester.tap(button);
          await tester.pump();
        });
        expect(errors.single.library, 'guatiao_flutter');
        expect(_clipboard, isEmpty);
      });

      testWidgets('$state, copies as ever where the app takes none', (
        tester,
      ) async {
        await _open(tester, box, revealed: revealed);
        await tester.tap(button);
        await tester.pump();
        expect(_clipboard, [box.text]);
      });
    }
  });

  group('a cut', () {
    final box = _boxes.first;
    late Completer<bool> done;

    Future<bool> slow(BuildContext context, String text) {
      _handed.add(text);
      return (done = Completer<bool>()).future;
    }

    testWidgets('takes the text out once the app has it, and no sooner', (
      tester,
    ) async {
      final model = await _open(tester, box, copy: slow);
      await _select(tester, box, 0, 5);
      await _press(tester, LogicalKeyboardKey.keyX);
      expect(_handed, ['test-']);
      expect(_textIn(tester, box), 'test-secret-text');
      done.complete(true);
      await tester.pump();
      expect(_textIn(tester, box), 'secret-text');
      expect(model.read('token'), 'secret-text');
    });

    testWidgets('leaves the text the app says it did not copy', (tester) async {
      final model = await _open(tester, box, copy: slow);
      await _select(tester, box, 0, 5);
      final errors = await _heard(() async {
        await _press(tester, LogicalKeyboardKey.keyX);
        done.complete(false);
        await tester.pump();
      });
      expect(_handed, ['test-']);
      expect(errors, isEmpty, reason: 'a refusal is an answer, no fault');
      expect(_textIn(tester, box), 'test-secret-text');
      expect(model.read('token'), 'test-secret-text');
      expect(_clipboard, isEmpty);
    });

    testWidgets('takes only what was selected when it began', (tester) async {
      await _open(tester, box, copy: slow);
      await _select(tester, box, 0, 5);
      await _press(tester, LogicalKeyboardKey.keyX);
      // Typed after it, and another selection made, while the app copies.
      await tester.enterText(_textOf(box), 'test-secret-text and more');
      await _select(tester, box, 12, 16);
      done.complete(true);
      await tester.pump();
      expect(_textIn(tester, box), 'secret-text and more');
      expect(_handed, ['test-']);
    });

    testWidgets('takes nothing where what was selected has moved', (
      tester,
    ) async {
      await _open(tester, box, copy: slow);
      await _select(tester, box, 5, 11);
      await _press(tester, LogicalKeyboardKey.keyX);
      await tester.enterText(_textOf(box), 'my test-secret-text');
      done.complete(true);
      await tester.pump();
      expect(_textIn(tester, box), 'my test-secret-text');
    });

    testWidgets('asked twice takes the text out once', (tester) async {
      final waiting = <Completer<bool>>[];
      await _open(
        tester,
        box,
        copy: (context, text) {
          waiting.add(Completer<bool>());
          return waiting.last.future;
        },
      );
      await tester.enterText(_textOf(box), 'abababab');
      await _select(tester, box, 0, 2);
      await _press(tester, LogicalKeyboardKey.keyX);
      await _press(tester, LogicalKeyboardKey.keyX);
      for (final each in waiting) {
        each.complete(true);
      }
      await tester.pump();
      expect(waiting, hasLength(2));
      expect(_textIn(tester, box), 'ababab');
    });

    testWidgets('outliving its field does nothing', (tester) async {
      await _open(tester, box, copy: slow);
      await _select(tester, box);
      await _press(tester, LogicalKeyboardKey.keyX);
      await tester.pumpWidget(const SizedBox());
      done.complete(true);
      await tester.pump();
      expect(tester.takeException(), isNull);
    });
  });

  group('the menu of a shown secret', () {
    final box = _boxes.first;
    const phones = TargetPlatformVariant({
      TargetPlatform.android,
      TargetPlatform.iOS,
    });

    testWidgets('offers to hand it to nothing else where the app copies it', (
      tester,
    ) async {
      await _open(tester, box, copy: _copy);
      await _select(tester, box, 0, 4);
      expect(await _menu(tester, box), [
        ContextMenuButtonType.cut,
        ContextMenuButtonType.copy,
        ContextMenuButtonType.paste,
        // Flutter offers no select all over a selection on iOS.
        if (defaultTargetPlatform != TargetPlatform.iOS)
          ContextMenuButtonType.selectAll,
      ]);
      expect(find.text('Translate'), findsNothing);
    }, variant: phones);

    // What the test above would let through.
    testWidgets('is the system\'s where the app takes none', (tester) async {
      await _open(tester, box);
      await _select(tester, box, 0, 4);
      expect((await _menu(tester, box)).length, greaterThan(4));
    }, variant: phones);
  });

  group('every platform', () {
    final box = _boxes.first;

    testWidgets('hands over by its own keys', (tester) async {
      await _open(tester, box, copy: _copy);
      await _select(tester, box, 0, 4);
      await _press(tester, LogicalKeyboardKey.keyC);
      await _press(tester, LogicalKeyboardKey.keyX);
      expect(_handed, ['test', 'test']);
      expect(_clipboard, isEmpty);
      expect(_textIn(tester, box), '-secret-text');
    }, variant: TargetPlatformVariant.all());

    testWidgets('keeps the handles a text field has there', (tester) async {
      await _open(tester, box);
      final flutters = _editable(tester, box).widget.selectionControls!;
      await tester.pumpWidget(const SizedBox());
      await _open(tester, box, copy: _copy);
      final ours = _editable(tester, box).widget.selectionControls!;
      expect(ours, isNot(same(flutters)));
      expect(ours.getHandleSize(20), flutters.getHandleSize(20));
      for (final type in TextSelectionHandleType.values) {
        expect(
          ours.getHandleAnchor(type, 20),
          flutters.getHandleAnchor(type, 20),
        );
      }
      final context = tester.element(_textOf(box));
      expect(
        ours.buildHandle(context, TextSelectionHandleType.left, 20).runtimeType,
        flutters
            .buildHandle(context, TextSelectionHandleType.left, 20)
            .runtimeType,
      );
    }, variant: TargetPlatformVariant.all());
  });

  group('a field that is no secret', () {
    const box = Box('', {
      'type': 'object',
      'properties': {
        'host': {'type': 'string'},
        'token': _secret,
      },
    }, box: 'form-field-host');

    testWidgets(
      'is copied and offered as ever, its suggestions kept',
      (tester) async {
        await _open(tester, box);
        await _select(tester, box, 0, 4);
        final offered = await _menu(tester, box);
        await tester.pumpWidget(const SizedBox());

        await _open(tester, box, copy: _copy);
        await _select(tester, box, 0, 4);
        expect(await _menu(tester, box), offered);
        await _press(tester, LogicalKeyboardKey.keyC);
        await _press(tester, LogicalKeyboardKey.keyX);
        expect(_handed, isEmpty);
        expect(_clipboard, ['test', 'test']);
        expect(_textIn(tester, box), '-secret-text');
        expect(_editable(tester, box).widget.enableSuggestions, isTrue);
      },
      variant: const TargetPlatformVariant({
        TargetPlatform.android,
        TargetPlatform.iOS,
        TargetPlatform.windows,
      }),
    );
  });
}
