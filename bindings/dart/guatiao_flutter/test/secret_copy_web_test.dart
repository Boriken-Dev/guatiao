// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// `copySecret` in a browser, where Flutter leaves copy and cut to its input
// element's own events. `flutter test` puts no input element in the page, so
// the test makes one and raises the events on it; an event a script raises
// writes no clipboard.
@TestOn('browser')
library;

import 'dart:js_interop';

import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';
import 'package:web/web.dart' as web;

import 'harness.dart';

const _text = 'test-secret-text';

const _secret = {'type': 'string', 'x-sensitive': true};

/// What the app's callback was handed.
final _handed = <String>[];

Future<bool> _copy(BuildContext context, String text) async {
  _handed.add(text);
  return true;
}

Future<bool> _refuse(BuildContext context, String text) async {
  _handed.add(text);
  return false;
}

Future<bool> _fail(BuildContext context, String text) async {
  _handed.add(text);
  throw StateError('no clipboard today');
}

/// An element of the page, taken away when the test ends.
T _inPage<T extends web.HTMLElement>(T element) {
  web.document.body!.append(element);
  addTearDown(() => element.remove());
  return element;
}

web.HTMLInputElement _input([String type = 'text']) =>
    _inPage(web.HTMLInputElement()..type = type);

/// Raises a `copy` or `cut` event on [target], and answers whether the
/// browser was kept from doing its own.
bool _raise(web.EventTarget target, String type) {
  final event = web.ClipboardEvent(
    type,
    web.ClipboardEventInit(bubbles: true, cancelable: true, composed: true),
  );
  target.dispatchEvent(event);
  return event.defaultPrevented;
}

/// Presses [key] on [target] with Ctrl or what is given, and answers as
/// [_raise] does.
bool _press(
  web.EventTarget target,
  String key, {
  bool ctrl = true,
  bool meta = false,
  bool shift = false,
  bool alt = false,
}) {
  web.KeyboardEvent event(String type) => web.KeyboardEvent(
    type,
    web.KeyboardEventInit(
      key: key,
      ctrlKey: ctrl,
      metaKey: meta,
      shiftKey: shift,
      altKey: alt,
      bubbles: true,
      cancelable: true,
      composed: true,
    ),
  );
  final down = event('keydown');
  target.dispatchEvent(down);
  target.dispatchEvent(event('keyup'));
  return down.defaultPrevented;
}

EditableTextState _editable(WidgetTester tester, [String path = 'token']) =>
    tester.state<EditableTextState>(textIn(path));

String _held(WidgetTester tester) => _editable(tester).textEditingValue.text;

/// Draws a secret holding [_text], focused with its first four characters
/// selected, shown where [revealed].
Future<FormModel> _open(
  WidgetTester tester, {
  CopySecret? copy,
  bool revealed = true,
  bool readOnly = false,
}) async {
  final model = await show(
    tester,
    obj({
      'token': {..._secret, 'readOnly': readOnly},
      'host': {'type': 'string'},
    }),
    value: {if (readOnly) 'token': _text},
    copySecret: copy,
  );
  if (revealed) {
    await tester.tap(find.byKey(const Key('form-reveal-token')));
    await tester.pump();
  }
  await tester.showKeyboard(textIn('token'));
  if (!readOnly) await tester.enterText(textIn('token'), _text);
  await tester.pump();
  await _select(tester);
  return model;
}

Future<void> _select(WidgetTester tester, [String path = 'token']) async {
  final editable = _editable(tester, path);
  editable.userUpdateTextEditingValue(
    editable.textEditingValue.copyWith(
      selection: const TextSelection(baseOffset: 0, extentOffset: 4),
    ),
    SelectionChangedCause.keyboard,
  );
  await tester.pump();
}

void main() {
  setUpAll(setUpGuatiao);
  setUp(_handed.clear);

  testWidgets('a copy event hands the selection to the app at once', (
    tester,
  ) async {
    await _open(tester, copy: _copy);
    for (final target in [_input(), _inPage(web.HTMLTextAreaElement())]) {
      _handed.clear();
      expect(_raise(target, 'copy'), isTrue);
      // Before anything is awaited: the browser allows the clipboard only
      // while the event is handled.
      expect(_handed, ['test']);
    }
    expect(_held(tester), _text);
  });

  testWidgets('a cut event takes the text out once the app has it', (
    tester,
  ) async {
    final model = await _open(tester, copy: _copy);
    expect(_raise(_input(), 'cut'), isTrue);
    expect(_handed, ['test']);
    await tester.pump();
    expect(_held(tester), '-secret-text');
    expect(model.read('token'), '-secret-text');
  });

  testWidgets('a cut the app did not copy leaves the text', (tester) async {
    await _open(tester, copy: _refuse);
    expect(_raise(_input(), 'cut'), isTrue);
    await tester.pump();
    expect(_handed, hasLength(1));
    expect(_held(tester), _text);
  });

  testWidgets('a cut the app fails to copy leaves the text', (tester) async {
    await _open(tester, copy: _fail);
    final errors = <FlutterErrorDetails>[];
    final before = FlutterError.onError;
    FlutterError.onError = errors.add;
    try {
      expect(_raise(_input(), 'cut'), isTrue);
      await tester.pump();
    } finally {
      FlutterError.onError = before;
    }
    expect(errors.single.library, 'guatiao_flutter');
    expect(_held(tester), _text);
  });

  testWidgets('an event out of a shadow root is heard', (tester) async {
    await _open(tester, copy: _copy);
    final host = _inPage(web.HTMLDivElement());
    final input = web.HTMLInputElement();
    host.attachShadow(web.ShadowRootInit(mode: 'open')).append(input);
    expect(_raise(input, 'copy'), isTrue);
    expect(_handed, ['test']);
  });

  testWidgets('a hidden secret gives the browser nothing to write', (
    tester,
  ) async {
    await _open(tester, copy: _copy, revealed: false);
    final password = _input('password');
    expect(_raise(_input(), 'copy'), isTrue);
    expect(_raise(_input(), 'cut'), isTrue);
    _press(password, 'c');
    _press(password, 'x');
    await tester.pump();
    expect(_handed, isEmpty);
    expect(_held(tester), _text);
  });

  testWidgets('a password input of a shown secret is heard by its keys', (
    tester,
  ) async {
    await _open(tester, copy: _copy);
    final password = _input('password');
    expect(_press(password, 'c'), isTrue);
    expect(_handed, ['test']);
    expect(_press(password, 'X'), isTrue);
    expect(_handed, ['test', 'test']);
    await tester.pump();
    expect(_held(tester), '-secret-text');
  });

  testWidgets('no other key is taken, nor a key an event follows', (
    tester,
  ) async {
    await _open(tester, copy: _copy);
    final password = _input('password');
    expect(_press(password, 'c', ctrl: false), isFalse);
    expect(_press(password, 'c', ctrl: false, meta: true), isFalse);
    expect(_press(password, 'c', shift: true), isFalse);
    expect(_press(password, 'c', alt: true), isFalse);
    expect(_press(password, 'v'), isFalse);
    // A text input raises its own event.
    expect(_press(_input(), 'c'), isFalse);
    expect(_press(_inPage(web.HTMLTextAreaElement()), 'c'), isFalse);
    expect(_handed, isEmpty);
  });

  testWidgets('the keys are the command key on a Mac', (tester) async {
    await _open(tester, copy: _copy);
    final password = _input('password');
    expect(_press(password, 'c'), isFalse);
    expect(_press(password, 'c', ctrl: false, meta: true), isTrue);
    expect(_handed, ['test']);
  }, variant: TargetPlatformVariant.only(TargetPlatform.macOS));

  testWidgets('a read-only secret is copied and not cut', (tester) async {
    await _open(tester, copy: _copy, readOnly: true);
    expect(_raise(_input(), 'copy'), isTrue);
    expect(_raise(_input(), 'cut'), isTrue);
    await tester.pump();
    expect(_handed, ['test']);
    expect(_held(tester), _text);
  });

  testWidgets('what is not an input is left to the browser', (tester) async {
    await _open(tester, copy: _copy);
    expect(_raise(_inPage(web.HTMLDivElement()), 'copy'), isFalse);
    expect(_handed, isEmpty);
  });

  testWidgets('the events are left alone where the app takes none', (
    tester,
  ) async {
    await _open(tester);
    expect(_raise(_input(), 'copy'), isFalse);
    expect(_raise(_input(), 'cut'), isFalse);
    expect(_press(_input('password'), 'c'), isFalse);
  });

  testWidgets('a field that is no secret is left to the browser', (
    tester,
  ) async {
    await _open(tester, copy: _copy);
    await tester.showKeyboard(textIn('host'));
    await tester.enterText(textIn('host'), _text);
    await _select(tester, 'host');
    expect(_raise(_input(), 'copy'), isFalse);
    expect(_raise(_input(), 'cut'), isFalse);
    expect(_handed, isEmpty);
  });

  testWidgets('nothing is heard once the form is gone', (tester) async {
    await _open(tester, copy: _copy);
    await tester.pumpWidget(const SizedBox());
    // A listener left behind asks a box that is gone, and throws to the page.
    final thrown = <web.Event>[];
    final heard = ((web.Event event) {
      event.preventDefault();
      thrown.add(event);
    }).toJS;
    web.window.addEventListener('error', heard);
    addTearDown(() => web.window.removeEventListener('error', heard));
    expect(_raise(_input(), 'copy'), isFalse);
    expect(_press(_input('password'), 'c'), isFalse);
    expect(thrown, isEmpty);
    expect(_handed, isEmpty);
  });

  testWidgets('a callback given or taken away later is heeded', (tester) async {
    final model = await _open(tester);
    Future<void> draw(CopySecret? copy) => tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: SingleChildScrollView(
            child: IntakeFormView(model: model, copySecret: copy),
          ),
        ),
      ),
    );
    for (final (copy, taken) in [(_copy, true), (null, false), (_copy, true)]) {
      _handed.clear();
      await draw(copy);
      await tester.showKeyboard(textIn('token'));
      await _select(tester);
      expect(_raise(_input(), 'copy'), taken);
      expect(_handed, taken ? ['test'] : isEmpty);
    }
  });
}
