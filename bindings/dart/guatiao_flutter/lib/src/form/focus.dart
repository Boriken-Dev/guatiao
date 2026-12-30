// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Going to a field, or to where a problem is shown: what is folded around it
// is opened, it is scrolled into view and given the focus.

part of 'form_view.dart';

/// Moves an [IntakeFormView] to a field, as to the one an error names.
class FormFocusController {
  _IntakeFormViewState? _view;

  /// Opens what is folded around the field or entry at [path], scrolls to it
  /// and gives it the focus. Answers `false`, with nothing changed, for a
  /// path the form does not draw; also `false` where a later request, typing
  /// or a move of the focus came first, or the app's own drawing or an open
  /// dialog keeps it from being shown.
  Future<bool> focusField(String path) =>
      _view?._focusField(path) ?? Future.value(false);

  /// Goes to where the problem of [path] is shown: its own control, else the
  /// nearest field above that says it, as [focusField] does, else the top of
  /// the form, where the focus goes to the first thing that leaves the message
  /// in view. Answers `false`, with nothing changed, for a path with no
  /// problem shown; else `false` where [focusField] would.
  Future<bool> focusProblem(String path) =>
      _view?._focusProblem(path) ?? Future.value(false);
}

/// The text of the box [node] is, or `null` when it is no text box.
String? _typedIn(FocusNode? node) => node?.context
    ?.findAncestorStateOfType<EditableTextState>()
    ?.textEditingValue
    .text;

/// The form's own control, told apart from what the app draws around it.
class _Drawn extends StatelessWidget {
  const _Drawn(this.child);

  final Widget child;

  @override
  Widget build(BuildContext context) => child;
}

/// The room a text box given the focus scrolls to have under its caret.
const _scrollRoom = 20.0;

/// What of the screen the scrollables around [context] show.
Rect _window(BuildContext context) {
  var window = Offset.zero & MediaQuery.sizeOf(context);
  for (
    var at = Scrollable.maybeOf(context);
    at != null;
    at = Scrollable.maybeOf(at.context)
  ) {
    final box = at.context.findRenderObject()! as RenderBox;
    window = window.intersect(box.localToGlobal(Offset.zero) & box.size);
  }
  return window;
}

/// Whether what is at [at] takes the focus in [window] with nothing scrolled.
bool _showsIn(Rect window, Rect at) =>
    at.top >= window.top && at.bottom + _scrollRoom <= window.bottom;

int _topToBottom(Rect a, Rect b) {
  final down = a.top.compareTo(b.top);
  return down != 0 ? down : a.left.compareTo(b.left);
}

class _AnchorNode extends FocusNode {
  _AnchorNode() : super(skipTraversal: true);
}

/// Where the form can go: what is drawn for [path], a field or an entry.
class _FieldFocus extends StatefulWidget {
  const _FieldFocus(
    this.view,
    this.path,
    this.child, {
    this.entry = false,
    super.key,
  });

  final _IntakeFormViewState view;
  final String path;
  final Widget child;

  /// Whether [path] is an entry, entered at its first member.
  final bool entry;

  @override
  State<_FieldFocus> createState() => _FieldFocusState();
}

class _FieldFocusState extends State<_FieldFocus> {
  final _anchor = _AnchorNode();
  var _focused = false;
  var _within = false;

  @override
  void initState() {
    super.initState();
    widget.view._targets.add(this);
  }

  @override
  void activate() {
    super.activate();
    widget.view._targets.add(this);
  }

  @override
  void deactivate() {
    widget.view._targets.remove(this);
    super.deactivate();
  }

  @override
  void dispose() {
    _anchor.dispose();
    super.dispose();
  }

  /// Where it is on the screen, or `null` while it is not shown: not laid
  /// out, kept offstage, or under another route.
  Rect? get shownAt {
    final box = context.findRenderObject();
    if (box is! RenderBox || !box.hasSize || box.size.isEmpty) return null;
    var offstage = false;
    context.visitAncestorElements((ancestor) {
      if (ancestor.widget case Offstage(offstage: true)) offstage = true;
      return !offstage;
    });
    if (offstage || ModalRoute.of(context)?.isCurrent == false) return null;
    return box.localToGlobal(Offset.zero) & box.size;
  }

  /// Whether [node] is on this already: in an entry, or on a field's own
  /// control rather than on a member of it.
  bool _isOn(FocusNode node) =>
      node.ancestors.contains(_anchor) && (widget.entry || !_nested(node));

  void showAndFocus() {
    final primary = FocusManager.instance.primaryFocus;
    // The focus stays where it is when it is on this already.
    final within = primary != null && _isOn(primary);
    final node = within ? primary : _pick();
    unawaited(Scrollable.ensureVisible(node.context ?? context, alignment: .5));
    if (!within) node.requestFocus();
  }

  /// Shows the problem said here: a field's, or the form's top for the path
  /// `''`. A box given the focus scrolls to itself, so it goes to what leaves
  /// the message in view. `false` when [interrupted] on the way there.
  Future<bool> showProblem(bool Function() interrupted) async {
    final top = widget.path.isEmpty;
    final fits = !top && context.size!.height <= _window(context).height;
    // What is taller than the window says its problem at its top.
    await Scrollable.ensureVisible(context, alignment: fits ? .5 : 0);
    await WidgetsBinding.instance.endOfFrame;
    if (!mounted || interrupted()) return false;
    final window = _window(context);
    final primary = FocusManager.instance.primaryFocus;
    if (primary != null &&
        _isOn(primary) &&
        (fits || _showsIn(window, primary.rect))) {
      return true;
    }
    (fits ? _pick() : _firstShownIn(window))?.requestFocus();
    return true;
  }

  /// The first thing, top to bottom, that takes the focus and shows in
  /// [window]: in this field, or anywhere in the form from the top's message.
  FocusNode? _firstShownIn(Rect window) {
    final fields = [
      for (final field in widget.view._targets)
        if (widget.path.isEmpty
            ? field != this
            : field == this || field._anchor.ancestors.contains(_anchor))
          if (field.shownAt case final at?) (field, at),
    ]..sort((a, b) => _topToBottom(a.$2, b.$2));
    for (final (field, _) in fields) {
      final node = field._pick();
      // An entry takes the focus itself where nothing in it does.
      if ((node != field._anchor || field.widget.entry) &&
          _showsIn(window, node.rect)) {
        return node;
      }
    }
    return null;
  }

  /// Whether [node] belongs to a member or an entry inside this one.
  bool _nested(FocusNode node) => node.ancestors
      .takeWhile((above) => above != _anchor)
      .any((above) => above is _AnchorNode);

  FocusNode _pick() {
    final nodes = [
      for (final node in _anchor.traversalDescendants)
        if (node.canRequestFocus) node,
    ]..sort((a, b) => _topToBottom(a.rect, b.rect));
    bool box(FocusNode node) =>
        node.context?.findAncestorWidgetOfExactType<EditableText>() != null;
    bool drawn(FocusNode node) =>
        node.context?.findAncestorWidgetOfExactType<_Drawn>() != null;
    final own = nodes.where((node) => !_nested(node));
    // An entry is entered at a member or a box, never at a button that
    // moves or removes it.
    final order = widget.entry
        ? [...nodes.where(_nested), ...own.where(box)]
        : [
            ...own.where((node) => box(node) && drawn(node)),
            ...own.where(box),
            ...own.where(drawn),
            ...nodes,
          ];
    // Where nothing takes the focus, the field itself does.
    return order.isEmpty ? _anchor : order.first;
  }

  @override
  Widget build(BuildContext context) => Focus(
    focusNode: _anchor,
    includeSemantics: false,
    onFocusChange: (_) {
      final focused = _anchor.hasPrimaryFocus;
      if (_focused != focused) setState(() => _focused = focused);
      final within = _anchor.hasFocus;
      if (within == _within) return;
      _within = within;
      if (within && _anchor.descendants.any((node) => node is _AsideNode)) {
        _forgetWay(_anchor);
      }
    },
    child: Semantics(
      container: _focused,
      focusable: _focused ? true : null,
      focused: _focused ? true : null,
      child: widget.child,
    ),
  );
}
