// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// A button pressed beside a secret's box, in a page with semantics on. The
// engine does the text editing here, `flutter test` having it ignore the
// framework's messages otherwise: the box is its semantics input element,
// which the test types into as a browser does.
//
// The engine keeps the text editing strategy it first chose, and semantics
// stay on once turned on: the test without them runs first and types through
// the faked channel.
@TestOn('browser')
library;

import 'dart:js_interop';
import 'dart:ui_web' as ui_web;

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:web/web.dart' as web;

import 'harness.dart';

const _secret = {'type': 'string', 'x-sensitive': true};

/// What the page's listeners threw.
final _thrown = <String>[];

web.Element get _view => web.document.querySelector('flutter-view')!;

/// The page's CSS pixels to one of the framework's: the test draws at its own
/// pixel ratio, not the browser's.
double _css(WidgetTester tester) =>
    tester.view.devicePixelRatio / web.window.devicePixelRatio;

/// Lets the engine's own timers and the channel between it and the framework
/// run.
Future<void> _settle(WidgetTester tester) async {
  for (var turn = 0; turn < 4; turn++) {
    await tester.pump(const Duration(milliseconds: 100));
    await tester.runAsync(
      () => Future<void>.delayed(const Duration(milliseconds: 20)),
    );
  }
}

/// Turns the engine's semantics on as a screen reader does, and lets the
/// engine hear the framework's text input.
Future<void> _semanticsOn(WidgetTester tester) async {
  const test = ui_web.TestEnvironment.flutterTester();
  ui_web.TestEnvironment.setUp(
    ui_web.TestEnvironment(
      forceTestFonts: test.forceTestFonts,
      disableFontFallbacks: test.disableFontFallbacks,
      keepSemanticsDisabledOnUpdate: test.keepSemanticsDisabledOnUpdate,
      defaultToTestUrlStrategy: test.defaultToTestUrlStrategy,
    ),
  );
  addTearDown(() => ui_web.TestEnvironment.setUp(test));
  // Semantics actions arrive within a frame here, where a change of the
  // highlight mode may not rebuild.
  final highlight = FocusManager.instance.highlightStrategy;
  FocusManager.instance.highlightStrategy =
      FocusHighlightStrategy.alwaysTraditional;
  addTearDown(() => FocusManager.instance.highlightStrategy = highlight);
  final placeholder = web.document.querySelector('flt-semantics-placeholder');
  (placeholder as web.HTMLElement?)?.click();
  await _settle(tester);
  addTearDown(tester.testTextInput.register);
  tester.testTextInput.unregister();
}

/// The box that has the browser's focus.
web.HTMLInputElement _box() {
  final focused = web.document.activeElement!;
  expect(
    focused.getAttribute('data-semantics-role'),
    'text-field',
    reason: 'the focus is on ${focused.tagName} ${focused.textContent}',
  );
  return focused as web.HTMLInputElement;
}

Future<void> _focus(WidgetTester tester, String key) async {
  await tester.tap(
    find.descendant(
      of: find.byKey(Key(key)),
      matching: find.byType(EditableText),
    ),
  );
  await _settle(tester);
}

/// Types [text] at the end of the focused box.
Future<void> _type(WidgetTester tester, String text) async {
  final box = _box();
  box.value = '${box.value}$text';
  box.setSelectionRange(box.value.length, box.value.length);
  box.dispatchEvent(
    web.InputEvent(
      'input',
      web.InputEventInit(inputType: 'insertText', data: text, bubbles: true),
    ),
  );
  await _settle(tester);
}

/// The engine's element of the button drawn at [button].
web.HTMLElement _node(WidgetTester tester, Finder button) {
  final drawnAt = tester.getRect(button);
  final area = Rect.fromPoints(
    drawnAt.topLeft * _css(tester),
    drawnAt.bottomRight * _css(tester),
  );
  final view = _view.getBoundingClientRect();
  final nodes = web.document.querySelectorAll('flt-semantics[role="button"]');
  final found = [
    for (var at = 0; at < nodes.length; at++)
      if (nodes.item(at)! case final web.HTMLElement node)
        if (node.getBoundingClientRect() case final drawn
            when area.contains(
              Offset(
                drawn.left + drawn.width / 2 - view.left,
                drawn.top + drawn.height / 2 - view.top,
              ),
            ))
          node,
  ];
  expect(found, hasLength(1), reason: 'buttons drawn at $area');
  return found.single;
}

/// A press with a mouse, at whole pixels. A script's event has no default
/// action, so what the browser does on `mousedown` is done here.
void _mouse(web.HTMLElement node) {
  final drawn = node.getBoundingClientRect();
  final at = web.MouseEventInit(
    bubbles: true,
    cancelable: true,
    composed: true,
    clientX: (drawn.left + drawn.width / 2).round(),
    clientY: (drawn.top + drawn.height / 2).round(),
  );
  if (node.dispatchEvent(web.MouseEvent('mousedown', at))) node.focus();
  node.dispatchEvent(web.MouseEvent('mouseup', at));
  node.dispatchEvent(web.MouseEvent('click', at));
}

/// A screen reader's click: no pointer, so no `mousedown` and no place.
void _reader(web.HTMLElement node) => node.click();

const _ways = {'a mouse': _mouse, 'a click with no pointer': _reader};

typedef _Press = void Function(web.HTMLElement node);

Future<void> _pressed(WidgetTester tester, _Press press, Finder button) async {
  final node = _node(tester, button);
  final index = node.getAttribute('tabindex');
  final box = _box();
  var left = false;
  final heard = ((web.Event _) => left = true).toJS;
  box.addEventListener('blur', heard);
  press(node);
  await _settle(tester);
  box.removeEventListener('blur', heard);
  expect(left, isFalse, reason: 'the box lost the focus');
  if (node.isConnected) expect(node.getAttribute('tabindex'), index);
}

/// Types, reveals, types, hides and types again in the box under [key], whose
/// reveal button is that of [path].
Future<void> _revealAndHide(
  WidgetTester tester,
  _Press press,
  String key,
  String path,
) async {
  final reveal = find.byKey(Key('form-reveal-$path'));
  await _focus(tester, key);
  await _type(tester, 'abc');
  expect(_box().type, 'password');
  await _pressed(tester, press, reveal);
  expect(_box().type, 'text');
  await _type(tester, 'def');
  await _pressed(tester, press, reveal);
  expect(_box().type, 'password');
  await _type(tester, 'ghi');
  expect(_box().value, 'abcdefghi');
}

/// Takes the form away, lets the engine's timers run out, and answers that
/// no listener threw.
Future<void> _done(WidgetTester tester) async {
  await tester.pumpWidget(const SizedBox());
  await _settle(tester);
  // The framework holds a semantics handle while the page asks for them,
  // which a test may not end with.
  tester.platformDispatcher.semanticsEnabledTestValue = false;
  addTearDown(tester.platformDispatcher.clearSemanticsEnabledTestValue);
  expect(_thrown, isEmpty);
}

void main() {
  setUpAll(setUpGuatiao);

  setUp(() {
    _thrown.clear();
    final heard = ((web.ErrorEvent event) {
      event.preventDefault();
      _thrown.add(event.message);
    }).toJS;
    web.window.addEventListener('error', heard);
    addTearDown(() => web.window.removeEventListener('error', heard));
  });

  testWidgets('with semantics off a press is left to the browser', (
    tester,
  ) async {
    final model = await show(tester, obj({'token': _secret}));
    await tester.enterText(textIn('token'), 'abc');
    await tester.pump();
    final reveal = find.byKey(const Key('form-reveal-token'));
    final input = web.HTMLInputElement();
    final over = web.HTMLDivElement();
    _view.append(input);
    _view.append(over);
    addTearDown(() => input.remove());
    addTearDown(() => over.remove());
    input.focus();
    final at = tester.getCenter(reveal) * _css(tester);
    final view = _view.getBoundingClientRect();
    final down = web.MouseEvent(
      'mousedown',
      web.MouseEventInit(
        bubbles: true,
        cancelable: true,
        clientX: (view.left + at.dx).round(),
        clientY: (view.top + at.dy).round(),
      ),
    );
    over.dispatchEvent(down);
    expect(down.defaultPrevented, isFalse);
    await tester.tap(reveal);
    await tester.pump();
    final editable = tester.widget<EditableText>(textIn('token'));
    expect(editable.obscureText, isFalse);
    expect(model.read('token'), 'abc');
    await _done(tester);
  });

  for (final MapEntry(key: way, value: press) in _ways.entries) {
    testWidgets('a field is revealed and hidden while typed in, by $way', (
      tester,
    ) async {
      await _semanticsOn(tester);
      final model = await show(tester, obj({'token': _secret}));
      await _revealAndHide(tester, press, 'form-field-token', 'token');
      expect(model.read('token'), 'abcdefghi');
      await _done(tester);
    });

    testWidgets("a union's text arm, by $way", (tester) async {
      await _semanticsOn(tester);
      final model = await show(
        tester,
        obj({
          'token': {
            'anyOf': [
              {'type': 'string'},
              {'type': 'null'},
            ],
            'x-sensitive': true,
          },
        }),
      );
      await _revealAndHide(tester, press, 'form-field-token', 'token');
      expect(model.read('token'), 'abcdefghi');
      await _done(tester);
    });

    testWidgets('a read-only secret is revealed, copied and hidden, by $way', (
      tester,
    ) async {
      final handed = <String>[];
      await _semanticsOn(tester);
      await show(
        tester,
        obj({
          'token': {..._secret, 'readOnly': true},
        }),
        value: {'token': 'held-value'},
        copySecret: (context, text) async {
          handed.add(text);
          return true;
        },
      );
      await _focus(tester, 'form-field-token');
      final reveal = find.byKey(const Key('form-reveal-token'));
      await _pressed(tester, press, reveal);
      expect(_box().type, 'text');
      await _pressed(tester, press, find.byKey(const Key('form-copy-token')));
      expect(handed, ['held-value']);
      _box();
      await _pressed(tester, press, reveal);
      expect(_box().type, 'password');
      await _done(tester);
    });

    testWidgets("a list's add box keeps the focus, by $way", (tester) async {
      await _semanticsOn(tester);
      final model = await show(
        tester,
        obj({
          'tokens': {'type': 'array', 'items': _secret},
        }),
      );
      await _revealAndHide(tester, press, 'form-add-tokens', 'tokens');
      await _pressed(
        tester,
        press,
        find.descendant(
          of: find.byKey(const Key('form-add-tokens')),
          matching: find.widgetWithIcon(IconButton, Icons.add),
        ),
      );
      expect(model.read('tokens'), ['abcdefghi']);
      await _type(tester, 'jkl');
      expect(_box().value, 'jkl');
      await _done(tester);
    });

    testWidgets("a map's entry, and its remove button, by $way", (
      tester,
    ) async {
      await _semanticsOn(tester);
      final model = await show(
        tester,
        obj({
          'env': {'type': 'object', 'additionalProperties': _secret},
        }),
        value: {
          'env': {'K': ''},
        },
      );
      await _revealAndHide(tester, press, 'form-field-env[K]', 'env[K]');
      expect(model.read('env[K]'), 'abcdefghi');
      final remove = find.descendant(
        of: find.byKey(const Key('form-entry-env-K')),
        matching: find.widgetWithIcon(IconButton, Icons.delete_outline),
      );
      final node = _node(tester, remove);
      node.addEventListener(
        'focus',
        ((web.Event _) => _thrown.add('the remove button took the focus')).toJS,
      );
      press(node);
      await _settle(tester);
      expect(model.read('env'), isEmpty);
      await _done(tester);
    });

    testWidgets('a held secret is cleared and kept, by $way', (tester) async {
      await _semanticsOn(tester);
      final model = await show(
        tester,
        obj({'token': _secret}),
        value: {'token': 'old-value'},
      );
      await _focus(tester, 'form-field-token');
      await _pressed(tester, press, find.byKey(const Key('form-clear-token')));
      expect(model.holds('token'), isFalse);
      _box();
      await _pressed(tester, press, find.byKey(const Key('form-keep-token')));
      expect(model.read('token'), 'old-value');
      await _type(tester, 'abc');
      expect(model.read('token'), 'abc');
      await _done(tester);
    });
  }

  testWidgets('a press in the box itself is left to the browser', (
    tester,
  ) async {
    await _semanticsOn(tester);
    await show(tester, obj({'token': _secret}));
    await _focus(tester, 'form-field-token');
    // The engine prevents a press at its input, so what counts is what had
    // been done to the event before it got there.
    final prevented = <bool>[];
    final heard = ((web.Event event) {
      prevented.add(event.defaultPrevented);
    }).toJS;
    web.document.addEventListener('mousedown', heard, true.toJS);
    addTearDown(
      () => web.document.removeEventListener('mousedown', heard, true.toJS),
    );
    _mouse(_box());
    _mouse(_node(tester, find.byKey(const Key('form-reveal-token'))));
    await _settle(tester);
    expect(prevented, [false, true]);
    await _done(tester);
  });

  testWidgets('an event a script sends to no element is let through', (
    tester,
  ) async {
    await _semanticsOn(tester);
    await show(tester, obj({'token': _secret}));
    await _focus(tester, 'form-field-token');
    final text = web.Text('of the view');
    _view.append(text);
    addTearDown(() => text.remove());
    for (final target in <web.EventTarget>[
      text,
      web.window,
      web.document,
      web.document.documentElement!,
      web.document.body!,
      _view,
    ]) {
      for (final type in ['mousedown', 'click']) {
        final event = web.MouseEvent(
          type,
          web.MouseEventInit(bubbles: true, cancelable: true),
        );
        target.dispatchEvent(event);
        expect(event.defaultPrevented, isFalse, reason: '$type at $target');
      }
    }
    await _settle(tester);
    await _done(tester);
  });
}
