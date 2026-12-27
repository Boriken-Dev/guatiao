// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/// In a browser, Flutter leaves the copy and cut keys and the browser's own
/// menu to its hidden input element, which raises `copy` and `cut` events.
library;

import 'dart:js_interop';

import 'package:flutter/foundation.dart';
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
