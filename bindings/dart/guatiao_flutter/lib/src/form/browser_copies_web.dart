// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/// What a secret's box hears from the browser. Flutter leaves the copy and cut
/// keys and the browser's own menu to its hidden input element, which raises
/// `copy` and `cut` events; and a button pressed takes the focus from that
/// element.
library;

import 'dart:async';
import 'dart:js_interop';
import 'dart:js_interop_unsafe';
import 'dart:ui_web' as ui_web;

import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart' show Offset;
import 'package:web/web.dart' as web;

/// Asks [take] about each copy and cut of a text input, inside the person's
/// own event and before the browser writes the clipboard: answering true
/// stops it writing and, for a cut, removing the text. Answers what stops
/// the hearing.
void Function() hearBrowserCopies(bool Function(bool cut) take) {
  final copied = ((web.Event event) {
    if (_inputOf(event) == null) return;
    if (take(event.type == 'cut')) event.preventDefault();
  }).toJS;
  // A password input raises no copy or cut event, and Flutter leaves a
  // focused input a password one when its secret is revealed: there, the
  // keys are what is heard.
  final pressed = ((web.KeyboardEvent event) {
    final apple =
        defaultTargetPlatform == TargetPlatform.macOS ||
        defaultTargetPlatform == TargetPlatform.iOS;
    final held = apple ? event.metaKey : event.ctrlKey;
    final key = event.key.toLowerCase();
    if (!held || event.altKey || event.shiftKey || (key != 'c' && key != 'x')) {
      return;
    }
    final input = _inputOf(event);
    if (input == null || !input.isA<web.HTMLInputElement>()) return;
    if ((input as web.HTMLInputElement).type != 'password') return;
    if (take(key == 'x')) event.preventDefault();
  }).toJS;
  final heard = {'copy': copied, 'cut': copied, 'keydown': pressed};
  for (final MapEntry(key: type, value: listener) in heard.entries) {
    web.document.addEventListener(type, listener, true.toJS);
  }
  return () {
    for (final MapEntry(key: type, value: listener) in heard.entries) {
      web.document.removeEventListener(type, listener, true.toJS);
    }
  };
}

/// The text input [event] happened in, if it did in one.
web.EventTarget? _inputOf(web.Event event) {
  // The target of an event out of a shadow root is its host.
  final path = event.composedPath().toDart;
  final target = path.isEmpty ? event.target : path.first;
  if (target == null) return null;
  return target.isA<web.HTMLInputElement>() ||
          target.isA<web.HTMLTextAreaElement>()
      ? target
      : null;
}

/// Keeps the browser's focus in a text field of the engine's semantics while
/// something in view [viewId] is pressed or clicked where [holds] answers
/// true, told the place in the view's physical pixels; a press whose target is
/// an input or a text area is left alone. Answers what stops it.
///
/// The web engine's semantics text field lets go of its element on `blur`:
/// what is typed next is then lost, or the next `obscureText` change throws in
/// `applyConfiguration`. A button takes the focus by the browser's `mousedown`
/// and, on a click it takes for a screen reader's (no pointer, or whole
/// pixels), by the engine's `_addNavigationFocusHandler`, which cannot focus
/// an element without a `tabindex`. This can go once the lowest Flutter the
/// package accepts keeps the field through both.
///
/// Not held: a button given the focus before its click, as Chrome's assistive
/// technology does, has it by then.
void Function() keepBrowserFocus(int viewId, bool Function(Offset at) holds) {
  final host = ui_web.views.getHostElement(viewId) as web.Element?;
  // The view may be in another window than this code's.
  final window = host?.ownerDocument?.defaultView ?? web.window;
  final pressed = ((web.Event event) {
    final view = _typingIn(event, viewId);
    if (view == null) return;
    // A press in a text field stays the browser's to answer.
    final target = event.composedPath().toDart.first as JSObject;
    final name = target.getProperty<JSString?>('localName'.toJS)?.toDart;
    if (name == 'input' || name == 'textarea') return;
    final bounds = view.getBoundingClientRect();
    final at = Offset(
      _number(event, 'clientX') - bounds.left,
      _number(event, 'clientY') - bounds.top,
    );
    if (holds(at * window.devicePixelRatio)) event.preventDefault();
  }).toJS;
  final clicked = ((web.Event event) {
    final view = _typingIn(event, viewId);
    if (view == null) return;
    final target = event.composedPath().toDart.first as JSObject;
    if (!target.has('closest')) return;
    final button = (target as web.Element).closest(
      r'[role="button"][tabindex]',
    );
    if (button == null) return;
    // A click with no pointer has no place of its own: the button's middle.
    final bounds = view.getBoundingClientRect();
    final drawn = button.getBoundingClientRect();
    final at = Offset(
      drawn.left + drawn.width / 2 - bounds.left,
      drawn.top + drawn.height / 2 - bounds.top,
    );
    if (!holds(at * window.devicePixelRatio)) return;
    // Heard before the engine's listener, which is the document's.
    final index = button.getAttribute('tabindex')!;
    button.removeAttribute('tabindex');
    Timer.run(() => button.setAttribute('tabindex', index));
  }).toJS;
  final heard = {'mousedown': pressed, 'click': clicked};
  for (final MapEntry(key: type, value: listener) in heard.entries) {
    window.addEventListener(type, listener, true.toJS);
  }
  return () {
    for (final MapEntry(key: type, value: listener) in heard.entries) {
      window.removeEventListener(type, listener, true.toJS);
    }
  };
}

/// The element of view [viewId] that [event] happened in, while a text field
/// of its semantics has the focus.
web.Element? _typingIn(web.Event event, int viewId) {
  // A script may send an event to the document or the window itself; and
  // `isA` is false for an element of another window.
  for (final target in event.composedPath().toDart) {
    final node = target as JSObject;
    if (!node.has('getAttribute')) continue;
    final element = node as web.Element;
    if (element.getAttribute('flt-view-id') != '$viewId') continue;
    final field = element.querySelector(
      r'[data-semantics-role="text-field"]:focus',
    );
    return field == null ? null : element;
  }
  return null;
}

double _number(web.Event event, String name) =>
    (event as JSObject).getProperty<JSNumber>(name.toJS).toDartDouble;
