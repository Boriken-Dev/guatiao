// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/// Where a person copies out of a secret's box: the application's callback
/// in place of the clipboard.
library;

import 'dart:async';

import 'package:cupertino_ui/cupertino_ui.dart'
    show
        cupertinoDesktopTextSelectionHandleControls,
        cupertinoTextSelectionHandleControls;
import 'package:material_ui/material_ui.dart';

import 'browser_copies_none.dart'
    if (dart.library.js_interop) 'browser_copies_web.dart';

/// Copies [text], which a person copied or cut out of a secret's field, as
/// the application wants a secret kept, and answers whether it was copied:
/// a cut takes the text out on `true` alone. [context] is the field's.
typedef CopySecret = Future<bool> Function(BuildContext context, String text);

/// Calls [copy] with [text] before returning, as a browser allows the
/// clipboard only while it handles the person's action, and answers what it
/// does. A failure is `false` and goes to [FlutterError.onError], without
/// [text].
Future<bool> handOverSecret(
  CopySecret copy,
  BuildContext context,
  String text,
) async {
  try {
    return await copy(context, text);
  } catch (error, stack) {
    FlutterError.reportError(
      FlutterErrorDetails(
        exception: error,
        stack: stack,
        library: 'guatiao_flutter',
        context: ErrorDescription('while copying a secret'),
      ),
    );
    return false;
  }
}

/// The box of a secret, whose copies and cuts go to [copy]: by the keys,
/// the menu, a screen reader's actions and, in a browser, the input
/// element's own events. With [copy] null the box is as Flutter makes it.
class SecretBox extends StatefulWidget {
  const SecretBox({required this.copy, required this.builder, super.key});

  final CopySecret? copy;

  /// Builds the text field, which takes [menu] as its `contextMenuBuilder`
  /// and [controls] as its `selectionControls`.
  final Widget Function(
    EditableTextContextMenuBuilder menu,
    TextSelectionControls? controls,
  )
  builder;

  @override
  State<SecretBox> createState() => _SecretBoxState();
}

class _SecretBoxState extends State<SecretBox> {
  static final _asFlutter = const TextField().contextMenuBuilder;

  _Controls? _controls;
  VoidCallback? _stopHearing;

  /// How many cuts have taken their text out.
  var _cuts = 0;

  @override
  void initState() {
    super.initState();
    _hear();
  }

  @override
  void didUpdateWidget(covariant SecretBox oldWidget) {
    super.didUpdateWidget(oldWidget);
    _hear();
  }

  @override
  void dispose() {
    _stopHearing?.call();
    super.dispose();
  }

  void _hear() {
    if (widget.copy == null) {
      _stopHearing?.call();
      _stopHearing = null;
    } else {
      _stopHearing ??= hearBrowserCopies(_fromBrowser);
    }
  }

  /// The field's editable, whether or not it has the focus.
  EditableTextState? get _editable {
    EditableTextState? found;
    void visit(Element element) {
      if (found != null) return;
      if (element case StatefulElement(:final EditableTextState state)) {
        found = state;
      } else {
        element.visitChildren(visit);
      }
    }

    context.visitChildElements(visit);
    return found;
  }

  EditableTextState? get _focused {
    final box = _editable;
    return box != null && box.widget.focusNode.hasPrimaryFocus ? box : null;
  }

  bool _fromBrowser(bool cut) {
    final box = _focused;
    if (widget.copy == null || box == null) return false;
    _take(box, cut: cut);
    // A hidden or empty selection gives the browser nothing to write either.
    return true;
  }

  void _take(EditableTextState box, {required bool cut}) {
    final copy = widget.copy;
    final begun = box.textEditingValue;
    final selection = begun.selection;
    if (copy == null ||
        box.widget.obscureText ||
        !selection.isValid ||
        selection.isCollapsed ||
        (cut && box.widget.readOnly)) {
      return;
    }
    final cuts = _cuts;
    final controller = box.widget.controller;
    final done = handOverSecret(
      copy,
      context,
      selection.textInside(begun.text),
    );
    if (!cut) {
      unawaited(done);
      return;
    }
    unawaited(
      done.then((copied) {
        if (!copied ||
            !mounted ||
            !box.mounted ||
            box.widget.controller != controller ||
            box.widget.readOnly ||
            cuts != _cuts) {
          return;
        }
        final now = box.textEditingValue;
        // Only while all that stood up to the selection's end still does:
        // otherwise its place may hold other text.
        if (!now.text.startsWith(begun.text.substring(0, selection.end))) {
          return;
        }
        _cuts++;
        box.userUpdateTextEditingValue(
          now.replaced(selection, ''),
          SelectionChangedCause.keyboard,
        );
      }),
    );
  }

  /// Flutter's menu with its copy and cut taken, and nothing that hands the
  /// selection to something else (share, search, look up, another app).
  Widget _menu(BuildContext context, EditableTextState box) =>
      AdaptiveTextSelectionToolbar.buttonItems(
        anchors: box.contextMenuAnchors,
        buttonItems: [
          for (final item in box.contextMenuButtonItems)
            if (item.type
                case ContextMenuButtonType.paste ||
                    ContextMenuButtonType.selectAll)
              item
            else if (item.type
                case ContextMenuButtonType.copy || ContextMenuButtonType.cut)
              item.copyWith(
                onPressed: () {
                  final cut = item.type == ContextMenuButtonType.cut;
                  box.hideToolbar(cut);
                  _take(box, cut: cut);
                },
              ),
        ],
      );

  @override
  Widget build(BuildContext context) {
    final taken = widget.copy != null;
    TextSelectionControls? controls;
    if (taken) {
      final handles = _handlesOf(Theme.of(context).platform);
      if (_controls?.handles != handles) _controls = _Controls(handles, _take);
      controls = _controls;
    }
    return Actions(
      actions: {if (taken) CopySelectionTextIntent: _CopyKeys(this)},
      child: widget.builder(taken ? _menu : _asFlutter!, controls),
    );
  }
}

/// The copy and cut keys, in place of the editable's own.
class _CopyKeys extends Action<CopySelectionTextIntent> {
  _CopyKeys(this.box);

  final _SecretBoxState box;

  @override
  bool isEnabled(CopySelectionTextIntent intent) => box._focused != null;

  @override
  void invoke(CopySelectionTextIntent intent) {
    final editable = box._focused;
    if (editable != null) box._take(editable, cut: intent.collapseSelection);
  }
}

/// The handles a text field has on [platform] without being told.
TextSelectionControls _handlesOf(TargetPlatform platform) => switch (platform) {
  TargetPlatform.iOS => cupertinoTextSelectionHandleControls,
  TargetPlatform.macOS => cupertinoDesktopTextSelectionHandleControls,
  TargetPlatform.android ||
  TargetPlatform.fuchsia => materialTextSelectionHandleControls,
  TargetPlatform.linux ||
  TargetPlatform.windows => desktopTextSelectionHandleControls,
};

/// The platform's handles, asked by a screen reader's copy and cut before
/// Flutter writes the clipboard: the selection is collapsed once taken, so
/// Flutter finds nothing to write.
class _Controls extends TextSelectionControls with TextSelectionHandleControls {
  _Controls(this.handles, this.take);

  final TextSelectionControls handles;
  final void Function(EditableTextState box, {required bool cut}) take;

  void _taken(TextSelectionDelegate delegate, {required bool cut}) {
    if (delegate is! EditableTextState) return;
    take(delegate, cut: cut);
    final value = delegate.textEditingValue;
    delegate.userUpdateTextEditingValue(
      value.copyWith(
        selection: TextSelection.collapsed(offset: value.selection.end),
      ),
      SelectionChangedCause.toolbar,
    );
  }

  @override
  void handleCopy(
    TextSelectionDelegate delegate, [
    ClipboardStatusNotifier? clipboardStatus,
  ]) => _taken(delegate, cut: false);

  @override
  void handleCut(
    TextSelectionDelegate delegate, [
    ClipboardStatusNotifier? clipboardStatus,
  ]) => _taken(delegate, cut: true);

  @override
  Widget buildHandle(
    BuildContext context,
    TextSelectionHandleType type,
    double textLineHeight, [
    VoidCallback? onTap,
  ]) => handles.buildHandle(context, type, textLineHeight, onTap);

  @override
  Offset getHandleAnchor(TextSelectionHandleType type, double textLineHeight) =>
      handles.getHandleAnchor(type, textLineHeight);

  @override
  Size getHandleSize(double textLineHeight) =>
      handles.getHandleSize(textLineHeight);
}
