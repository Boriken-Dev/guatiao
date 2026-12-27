// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Moving through the form with arrows and OK alone, as a remote does.

part of 'form_view.dart';

const _arrows = [
  LogicalKeyboardKey.arrowUp,
  LogicalKeyboardKey.arrowDown,
  LogicalKeyboardKey.arrowLeft,
  LogicalKeyboardKey.arrowRight,
];

/// Lets Left out of an empty text box in [child]: with no text to move in,
/// the box would swallow it.
class _LeftOut extends StatelessWidget {
  const _LeftOut({required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) => Focus(
    canRequestFocus: false,
    skipTraversal: true,
    includeSemantics: false,
    onKeyEvent: (_, event) {
      final keys = HardwareKeyboard.instance;
      if (event is! KeyDownEvent ||
          event.logicalKey != LogicalKeyboardKey.arrowLeft ||
          keys.isShiftPressed ||
          keys.isControlPressed ||
          keys.isAltPressed ||
          keys.isMetaPressed ||
          _typedIn(FocusManager.instance.primaryFocus) != '') {
        return KeyEventResult.ignored;
      }
      // Asked from out here, the action is the one a button's arrow takes,
      // not the box's own.
      Actions.maybeInvoke(
        context,
        const DirectionalFocusIntent(TraversalDirection.left),
      );
      return KeyEventResult.handled;
    },
    child: child,
  );
}

/// One row of a map, or an add box with its button: an [_Aside] in it waits
/// for the focus to be in it.
class _Row extends StatefulWidget {
  const _Row({required this.child});

  final Widget child;

  @override
  State<_Row> createState() => _RowState();
}

class _RowNode extends FocusNode {
  _RowNode() : super(canRequestFocus: false, skipTraversal: true);
}

class _RowState extends State<_Row> {
  final _node = _RowNode();

  @override
  void dispose() {
    _node.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) =>
      Focus(focusNode: _node, includeSemantics: false, child: widget.child);
}

/// A button that adds, moves or removes: an arrow reaches it from inside
/// the row, entry or list it belongs to, and from outside lands beside it.
class _Aside extends StatefulWidget {
  const _Aside({required this.child, super.key});

  final Widget child;

  @override
  State<_Aside> createState() => _AsideState();
}

class _AsideNode extends FocusNode {
  _AsideNode() : super(canRequestFocus: false, skipTraversal: true);

  @override
  bool get descendantsAreTraversable {
    if (!super.descendantsAreTraversable) return false;
    if (!_arrows.any(HardwareKeyboard.instance.isLogicalKeyPressed)) {
      return true;
    }
    final owner = this.owner;
    // Alone in there, the button is where the arrow lands.
    return owner == null || owner.hasFocus || !owner.descendants.any(_isPlace);
  }

  /// The row, entry or list the button belongs to.
  FocusNode? get owner {
    for (final above in ancestors) {
      if (above is _RowNode || above is _AnchorNode) return above;
    }
    return null;
  }

  /// Has an arrow up or down leave from the box of the button's row: at the
  /// row's end, nothing of the rows beside it is straight above or below.
  KeyEventResult leave(KeyEvent event) {
    final owner = this.owner;
    if (event is! KeyUpEvent &&
        owner is _RowNode &&
        (event.logicalKey == LogicalKeyboardKey.arrowUp ||
            event.logicalKey == LogicalKeyboardKey.arrowDown)) {
      owner.descendants.where(_isPlace).firstOrNull?.requestFocus();
    }
    return KeyEventResult.ignored;
  }

  static bool _isPlace(FocusNode node) =>
      node is! FocusScopeNode &&
      !node.ancestors.any((above) => above is _AsideNode) &&
      node.canRequestFocus &&
      !node.skipTraversal;
}

/// Has the next arrow from [node] go by where things are. An arrow turning
/// back would retrace its way, past the buttons it passed by or onto one.
void _forgetWay(FocusNode node) {
  final scope = node.nearestScope;
  final context = node.context;
  if (scope == null || context == null) return;
  FocusTraversalGroup.maybeOf(context)?.invalidateScopeData(scope);
}

/// An [IconButton] that is an [_Aside], for where a button is asked for.
class _AsideButton extends IconButton {
  const _AsideButton({
    required super.onPressed,
    required super.icon,
    super.tooltip,
    super.key,
  });

  @override
  Widget build(BuildContext context) => _Aside(
    child: IconButton(onPressed: onPressed, icon: icon, tooltip: tooltip),
  );
}

class _AsideState extends State<_Aside> {
  final _node = _AsideNode();

  @override
  void dispose() {
    _node.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => Focus(
    focusNode: _node,
    includeSemantics: false,
    onKeyEvent: (_, event) => _node.leave(event),
    onFocusChange: (focused) {
      if (!focused) _forgetWay(_node);
    },
    child: widget.child,
  );
}

/// Ends the typing in an add box and keeps the focus there for the next
/// entry. The on-screen keyboard closes, as Done says.
void _stayInBox(TextEditingController controller) {
  controller.clearComposing();
  final onScreen =
      !kIsWeb &&
      (defaultTargetPlatform == TargetPlatform.android ||
          defaultTargetPlatform == TargetPlatform.iOS);
  if (!onScreen) return;
  // A box that keeps the focus shows the keyboard again, in a microtask
  // scheduled after this one: hide it after that.
  scheduleMicrotask(
    () => scheduleMicrotask(
      () => SystemChannels.textInput.invokeMethod<void>('TextInput.hide'),
    ),
  );
}

/// What stands in for the focus of a box with suggestions: they show while
/// it is [open], not whenever the box has the focus, so an arrow passes the
/// box by.
class _OfferNode extends FocusNode {
  var _open = false;

  bool get open => _open;
  set open(bool value) {
    if (_open == value) return;
    _open = value;
    notifyListeners();
  }

  @override
  bool get hasFocus => _open;
}

/// The suggestions under a box, the highlighted one kept in sight.
class _Offers extends StatefulWidget {
  const _Offers({
    required this.options,
    required this.highlighted,
    required this.choices,
    required this.onSelected,
    super.key,
  });

  final List<String> options;
  final int highlighted;
  final FieldChoices choices;
  final ValueChanged<String> onSelected;

  @override
  State<_Offers> createState() => _OffersState();
}

class _OffersState extends State<_Offers> {
  final _scroll = ScrollController();
  final _shown = GlobalKey();

  @override
  void didUpdateWidget(covariant _Offers oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (widget.highlighted == oldWidget.highlighted) return;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) return;
      final at = _shown.currentContext;
      if (at != null) {
        unawaited(Scrollable.ensureVisible(at, alignment: .5));
      } else if (_scroll.hasClients) {
        _scroll.jumpTo(
          widget.highlighted == 0 ? 0 : _scroll.position.maxScrollExtent,
        );
      }
    });
  }

  @override
  void dispose() {
    _scroll.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final _Offers(:options, :highlighted, :choices, :onSelected) = widget;
    final detailed = choices.details.isNotEmpty;
    return Align(
      alignment: AlignmentDirectional.topStart,
      child: Material(
        elevation: 4,
        child: ConstrainedBox(
          constraints: BoxConstraints(maxHeight: detailed ? 240 : 200),
          child: ListView.builder(
            controller: _scroll,
            padding: EdgeInsets.zero,
            shrinkWrap: true,
            itemCount: options.length,
            itemBuilder: (context, at) {
              final value = options[at];
              final label = choices.labels[value] ?? value;
              final detail = choices.details[value];
              final on = at == highlighted;
              final color = on ? Theme.of(context).focusColor : null;
              return Semantics(
                key: on ? _shown : null,
                button: true,
                selected: on,
                child: detailed
                    ? ListTile(
                        dense: true,
                        tileColor: color,
                        title: Text(label),
                        subtitle: detail == null ? null : Text(detail),
                        onTap: () => onSelected(value),
                      )
                    : InkWell(
                        onTap: () => onSelected(value),
                        child: Container(
                          color: color,
                          padding: const EdgeInsets.all(16),
                          child: Text(label),
                        ),
                      ),
              );
            },
          ),
        ),
      ),
    );
  }
}
