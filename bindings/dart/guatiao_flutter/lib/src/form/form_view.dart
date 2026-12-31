// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/foundation.dart'
    show TargetPlatform, ValueListenable, defaultTargetPlatform, kIsWeb;
import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:guatiao/guatiao.dart' as guatiao;
import 'package:material_ui/material_ui.dart' hide Step;

import 'field_schema.dart';
import 'form_model.dart';
import 'paths.dart';
import 'prose.dart';
import 'secret_copy.dart';
import 'words.dart';

part 'arrows.dart';
part 'controls.dart';
part 'focus.dart';
part 'problems.dart';

/// What a field that names something may hold: what to offer, and whether
/// a value not offered is taken too.
class FieldChoices {
  const FieldChoices(
    this.values, {
    this.open = false,
    this.labels = const {},
    this.details = const {},
  });

  final List<String> values;

  /// A list that cannot be complete, so a typed value is taken.
  final bool open;

  /// What a person is shown for a value, when not the value itself.
  final Map<String, String> labels;

  /// A second line shown under a value's label, by value.
  final Map<String, String> details;
}

/// Answers the choices for the field [slot] describes (its `format`, its
/// form's `widget`, what its neighbours hold); `null` when it offers none.
/// It is asked again each time anything in the record changes.
typedef ChoicesFor = FieldChoices? Function(FormFieldSlot slot);

/// Draws the field [slot] describes: [standard], the form's own control
/// for it, as it is, wrapped, or something else in its place.
typedef FieldBuilder = Widget Function(
  BuildContext context,
  FormFieldSlot slot,
  Widget standard,
);

/// Draws around [control], drawn bare, the field's title, help, note and
/// problem, which [slot] holds. A screen reader hears those from [control]:
/// what the frame draws of them goes in an [ExcludeSemantics], or it is
/// heard twice.
typedef FieldFrame = Widget Function(
  BuildContext context,
  FormFieldSlot slot,
  Widget control,
);

/// Whether the field [field] describes is drawn bare inside the view's
/// `frame`. It is called while drawing: it changes nothing. A field whose
/// answer changes draws its control anew.
typedef FieldFramed = bool Function(FormFieldSlot field);

/// Whether the optional boolean [field] describes is a choice of on, off or
/// not set, in place of a switch. It is called while drawing: it changes
/// nothing.
typedef UnsetChoice = bool Function(FormFieldSlot field);

/// Draws the entry of a list or a map of groups or of variants [entry]
/// describes:
/// [standard], the form's own entry, as it is, wrapped, or another drawing
/// of [FormEntrySlot.members] and [FormEntrySlot.buttons].
typedef EntryBuilder = Widget Function(
  BuildContext context,
  FormEntrySlot entry,
  Widget standard,
);

/// Answers the map a new entry of the list or map of groups or of variants
/// [field] describes begins with, or `null` for what the schema says: for
/// groups an empty map; for variants the entries' `default`, else the tag of
/// their only arm, else an empty map, which holds no arm. A key not given
/// takes its schema's default, as in an empty entry; a key given is written,
/// and stays when it is the default.
typedef NewEntry = Object? Function(FormFieldSlot field);

/// One entry of a list or a map of groups or of variants, as the form would
/// draw it.
///
/// It holds no value: what the entry holds is read through [model] at
/// [path], and a secret in it only through its members' controls.
class FormEntrySlot {
  const FormEntrySlot._({
    required this.model,
    required this.path,
    required this.ownerPath,
    required this.schema,
    required this.position,
    required this.entryKey,
    required this.title,
    required this.enabled,
    required this.reason,
    required this.lock,
    required this.members,
    required this.advanced,
    required this.moveUp,
    required this.moveDown,
    required this.remove,
    required this.buttons,
    required this.sought,
  });

  final FormModel model;

  /// The entry's path (`agents[1]`, `env[PATH]`), and its list's or map's.
  final String path;
  final String ownerPath;

  /// The schema each entry has.
  final FieldSchema schema;

  /// Where it stands in its list, or its key in its map; the other is
  /// `null`.
  final int? position;
  final String? entryKey;

  /// What the entry is called (`FormWords.entryOf`, else `Agent 2` or its key).
  final String title;

  /// Whether a person may change it now.
  final bool enabled;

  /// Why it may not be changed, as `unavailable` names it; `null` when it
  /// may.
  final String? reason;

  /// Why it may not be taken out: it, or something in it or after it in
  /// its list, is unavailable; `null` when it may.
  final String? lock;

  /// The controls of its shown members, by key, in the order the form lays
  /// them out, each drawn as anywhere else (`fieldBuilder` and `frame`
  /// apply); a part's members standing beside its field are among them. Of
  /// an entry of variants: its choice, by the tag, whose slot has the
  /// entry's [path], then the fields of the arm it holds.
  final Map<String, Widget> members;

  /// The shown members folded behind "more settings", which [members]
  /// leaves out.
  final Map<String, Widget> advanced;

  /// Move it one place up or down in its list, and take it out; `null`
  /// where the form's own button is disabled or absent.
  final VoidCallback? moveUp;
  final VoidCallback? moveDown;
  final VoidCallback? remove;

  /// The form's own buttons for it, with their keys
  /// (`form-up-<list>-<i>`, `form-down-<list>-<i>`, `form-remove-<list>-<i>`,
  /// `form-remove-<map>-<key>`) and tooltips.
  final List<Widget> buttons;

  /// Whether the form is going to this entry or to something in it: a
  /// drawing that folds entries opens this one, and leaves it open when this
  /// turns `false` again.
  final bool sought;

  @override
  String toString() => 'FormEntrySlot($path)';
}

/// Hears Enter pressed in the one-line field at [path].
typedef FieldSubmitted = void Function(String path);

/// Hears that the person added an entry, reached by [path].
/// [pressed] is true for an explicit add and false when leaving an add box.
typedef EntryAdded = void Function(String path, {required bool pressed});

/// Asks the person for the bytes of the field at [path], whose schema is
/// [field] (its `contentMediaType` says what they are); `null` when they
/// chose nothing.
typedef PickBytes = Future<Uint8List?> Function(String path, FieldSchema field);

/// Asks the person for the path the field at [path], whose schema is
/// [field], holds: one of the computer the program with these settings runs
/// on. `null` when they chose none.
typedef PickPath = Future<String?> Function(
  String path,
  FieldSchema field,
  PathKind kind,
);

/// Hands the bytes the field at [path] holds to the person, to keep.
typedef SaveBytes = Future<void> Function(
  String path,
  Uint8List bytes,
  FieldSchema field,
);

/// Draws a [FormModel]: its sections in order, each control by what the
/// schema says the field holds, the fields the form hides left out, and
/// what is rarely changed (`x-advanced`) folded away.
class IntakeFormView extends StatefulWidget {
  const IntakeFormView({
    required this.model,
    this.words,
    this.at = '',
    this.choicesFor,
    this.problems = const {},
    this.notes = const {},
    this.enabled = true,
    this.unavailable = const {},
    this.unavailableChoices = const {},
    this.onPickBytes,
    this.onPickPath,
    this.onSaveBytes,
    this.copySecret,
    this.fieldBuilder,
    this.entryBuilder,
    this.newEntry,
    this.frame,
    this.framed,
    this.unsetChoice,
    this.onSubmitted,
    this.onAdded,
    this.prose,
    this.initialFocusPath,
    this.onInitialFocusResult,
    this.focusController,
    super.key,
  });

  final FormModel model;

  /// What this view draws and says, what a screen reader hears, its dialogs
  /// and its menus included; the model's [FormModel.words] while `null`.
  /// Others given on a later build are drawn in that same frame. What the
  /// model answers itself stays in its own.
  final FormWords? words;

  /// The one path this view draws, `''` for the whole record: the members of
  /// a group or of an entry, a list or a map with its entries and its add
  /// box, or one field. It draws no title of what is there, nothing while
  /// nothing is, and no problem of a path outside it. Paths stay those of the
  /// record, and it does not follow an entry that moves. A path off the
  /// grammar throws [FormatException].
  final String at;

  /// Choices for a field that names something, from the app.
  final ChoicesFor? choicesFor;

  /// What is wrong with a field, by its path; shown before the model's
  /// own [FormModel.issues]. One no control says is said by the nearest
  /// field above it, naming what it is about ([FormWords.entryProblem],
  /// [FormWords.namedProblem]), else at the top of the form.
  ///
  /// One goes once what it was about changes; another map is a new
  /// judgement and shows all of it.
  final Map<String, String> problems;

  /// What the app says of a field, by its path: shown with it, and
  /// refusing nothing.
  final Map<String, String> notes;

  /// `false` shows every control disabled.
  final bool enabled;

  /// Fields the person may not change, by path, with the reason: each is
  /// disabled and greyed with its reason shown, and keeps its value. A
  /// field with members takes everything under it along.
  final Map<String, String> unavailable;

  /// Choices the person may not pick, by the field's path and then the
  /// choice's value, with the reason: each is disabled and greyed with its
  /// reason shown. A field holding one keeps it.
  final Map<String, Map<Object, String>> unavailableChoices;

  /// Fills a bytes field; without it a bytes field cannot be filled.
  final PickBytes? onPickBytes;

  /// Fills the path of a field drawn as `file`, `new_file` or `folder` from
  /// a button in its box, which stays a box to type in; without it there is
  /// no button.
  final PickPath? onPickPath;

  /// Hands a bytes field's content out; without it there is no save.
  final SaveBytes? onSaveBytes;

  /// Takes what a person copies or cuts out of a secret's field, in place of
  /// the clipboard: the copy button of a read-only secret and, while one is
  /// revealed, the keys, the menu, a screen reader's actions and a browser's
  /// own events. A cut takes the text out once it answers `true`, and leaves
  /// it on `false` and when it fails, which [FlutterError.onError] hears.
  /// Without it a secret is copied as any text is.
  final CopySecret? copySecret;

  /// Draws each field in the app's way, given the form's own control.
  final FieldBuilder? fieldBuilder;

  /// Draws each entry of a list or a map of groups or of variants in the
  /// app's way, given the form's own entry.
  final EntryBuilder? entryBuilder;

  /// What an entry the person adds to a list or a map of groups or of
  /// variants begins with; without it, what its schema says (see
  /// [NewEntry]).
  final NewEntry? newEntry;

  /// Draws each field's title, help, note and problem around its control,
  /// which is then drawn bare but tells a screen reader all of them.
  final FieldFrame? frame;

  /// Answers which fields [frame] draws around; a field it refuses is drawn
  /// as in a view with no [frame]. Without it, every field. Called while
  /// drawing, and only with a [frame].
  final FieldFramed? framed;

  /// Answers which optional booleans are drawn as a choice of on, off or
  /// not set, for when a value not given means something of its own; without
  /// it each is a switch. Called while drawing, for an optional boolean only.
  final UnsetChoice? unsetChoice;

  /// Hears Enter in a one-line field; a text area takes Enter as a new
  /// line, and the box adding an entry adds it.
  final FieldSubmitted? onSubmitted;

  /// Called with the path of each entry the person adds in this view (a
  /// list's Add, an add box, an offered chip, a new key). The flag is true
  /// for an explicit add and false when leaving an add box. The model
  /// tells its listeners first, and the callback runs outside build: a
  /// page pushed in it comes in the same frame as the entry. Not called for
  /// a refused add, nor for what the app adds through the model. For a
  /// one-or-many field, the first entry's path is the field's own.
  final EntryAdded? onAdded;

  /// Draws the helps, notes and reasons, which may hold code between
  /// backticks; without it each is a [FormProse]. A problem is drawn as it
  /// is written, since a backtick may be part of what it names.
  final FormProseBuilder? prose;

  /// The path of a field or entry to go to, as [FormFocusController] does,
  /// once, when the view opens on [model]. It does not take the focus from
  /// a text box.
  final String? initialFocusPath;

  /// Hears whether [initialFocusPath] was reached.
  final ValueChanged<bool>? onInitialFocusResult;

  /// Goes to a field later.
  final FormFocusController? focusController;

  @override
  State<IntakeFormView> createState() => _IntakeFormViewState();
}

class _IntakeFormViewState extends State<IntakeFormView> {
  /// The path being gone to: what folds around it opens.
  final _seeking = ValueNotifier<String?>(null);
  final _targets = <_FieldFocusState>{};

  /// The pointers down, anywhere.
  final _pressed = <int>{};

  /// The add box with the focus, or left by a press not yet let go.
  _AddEntryState? _addBox;

  void _onPointer(PointerEvent event) {
    if (event is PointerDownEvent) {
      _pressed.add(event.pointer);
    } else if (event is PointerUpEvent || event is PointerCancelEvent) {
      _pressed.remove(event.pointer);
      if (_pressed.isEmpty) _addBox?._released();
    }
  }

  var _request = 0;

  /// Runs an add the form makes itself while it is going to a path.
  void Function(VoidCallback add)? _ownAdd;
  late final _problems = _Problems(widget.problems, widget.model);

  /// Counts the changes of words, for the dialogs and menus, which the
  /// view's build does not reach. Never disposed: a dialog left open may
  /// still open a menu once the view is gone.
  final _reworded = ValueNotifier(0);

  /// The words last drawn with.
  late FormWords _drawn;

  /// The words a view of [model] draws with.
  FormWords _wordsOf(FormModel model) => widget.words ?? model.words;

  void _hearWords() {
    final words = _wordsOf(widget.model);
    if (identical(words, _drawn)) return;
    _drawn = words;
    _reworded.value++;
  }

  void _modelChanged() {
    _problems.forget();
    _hearWords();
  }

  @override
  void initState() {
    super.initState();
    _drawn = _wordsOf(widget.model);
    widget.model.addListener(_modelChanged);
    GestureBinding.instance.pointerRouter.addGlobalRoute(_onPointer);
    // What stands is taken as the problems are given.
    _problems.live();
    widget.focusController?._view = this;
    _focusInitially();
  }

  @override
  void didUpdateWidget(covariant IntakeFormView oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (widget.focusController != oldWidget.focusController) {
      _detach(oldWidget.focusController);
      widget.focusController?._view = this;
    }
    if (widget.model != oldWidget.model) {
      oldWidget.model.removeListener(_modelChanged);
      widget.model.addListener(_modelChanged);
      _focusInitially();
    }
    _problems
      ..given = widget.problems
      ..model = widget.model
      ..forget()
      ..live();
    _hearWords();
  }

  @override
  void dispose() {
    GestureBinding.instance.pointerRouter.removeGlobalRoute(_onPointer);
    widget.model.removeListener(_modelChanged);
    // A dialog still open asks anew each time from here on.
    _problems
      ..keeps = false
      ..forget();
    _detach(widget.focusController);
    _seeking.dispose();
    super.dispose();
  }

  void _detach(FormFocusController? controller) {
    if (controller?._view == this) controller?._view = null;
  }

  void _focusInitially() {
    final path = widget.initialFocusPath;
    if (path == null) return;
    final model = widget.model;
    unawaited(
      _focusField(path, initial: true).then((focused) {
        if (mounted && widget.model == model) {
          widget.onInitialFocusResult?.call(focused);
        }
      }),
    );
  }

  /// Whether this view draws something at [path], in a part closed or not.
  bool _draws(String path) =>
      isAtOrUnder(path, widget.at) && drawsAt(widget.model, path);

  Future<bool> _focusField(String path, {bool initial = false}) =>
      _goTo(() => _draws(path) ? path : null, (target, _) async {
        target.showAndFocus();
        return true;
      }, initial: initial);

  Future<bool> _focusProblem(String path) {
    // Set as [path] is found: only an add box's refusal is shown there.
    var refusedBox = false;
    return _goTo(
      () {
        final said = _problems
            .placed(_formContext())
            .saidOn[_problems.nowAt(path)];
        refusedBox =
            said == null &&
            hasRefusedAddBox(widget.model, path) &&
            _draws(path);
        return refusedBox ? path : said;
      },
      (target, interrupted) async {
        if (!refusedBox) return target.showProblem(interrupted);
        target.showAndFocus();
        return true;
      },
    );
  }

  /// Goes to the path [find] names, asked once the frame is done: opens what
  /// is folded around it and hands what is drawn there to [show].
  Future<bool> _goTo(
    String? Function() find,
    Future<bool> Function(_FieldFocusState target, bool Function() interrupted)
    show, {
    bool initial = false,
  }) async {
    final request = ++_request;
    final model = widget.model;
    bool superseded() =>
        !mounted || request != _request || model != widget.model;

    await WidgetsBinding.instance.endOfFrame;
    if (superseded()) return false;
    final path = find();
    if (path == null) return false;
    final manager = FocusManager.instance;
    final before = manager.primaryFocus;
    var typed = _typedIn(before);
    // Opening takes the focus from no text box of the route shown.
    if (initial &&
        typed != null &&
        ModalRoute.of(before!.context!)?.isCurrent != false) {
      return false;
    }
    // A scope takes the focus as a route or a dialog opens; anything else
    // that does, or more text, is the person's doing.
    bool interrupted() =>
        superseded() ||
        (manager.primaryFocus != before &&
            manager.primaryFocus is! FocusScopeNode) ||
        (typed != null && _typedIn(before) != typed);

    // A window opening takes the add box's text, which empties the box: no
    // typing of the person's, unless they typed before it.
    _ownAdd = (add) {
      final untouched = _typedIn(before) == typed;
      add();
      if (untouched) typed = _typedIn(before);
    };
    _seeking.value = path;
    try {
      final target = await _settled(path, interrupted);
      return target != null && await show(target, interrupted);
    } finally {
      if (mounted && request == _request) {
        _seeking.value = null;
        _ownAdd = null;
      }
    }
  }

  _FieldFocusState? _target(String path) {
    for (final target in _targets) {
      if (target.widget.path == path && target.shownAt != null) return target;
    }
    return null;
  }

  /// The target for [path] once what was opening around it has stopped
  /// moving it, or `null`.
  Future<_FieldFocusState?> _settled(
    String path,
    bool Function() interrupted,
  ) async {
    Rect? last;
    var still = 0;
    for (var frame = 0; frame < 120; frame++) {
      await WidgetsBinding.instance.endOfFrame;
      if (interrupted()) return null;
      final at = _target(path)?.shownAt;
      still = at != null && at == last ? still + 1 : 0;
      last = at;
      if (still == 3) break;
    }
    return _target(path);
  }

  /// What the form is drawn from now.
  _FormContext _formContext() => _FormContext(
    view: this,
    model: widget.model,
    choicesFor: widget.choicesFor,
    notes: widget.notes,
    enabled: widget.enabled,
    unavailable: widget.unavailable,
    unavailableChoices: widget.unavailableChoices,
    onPickBytes: widget.onPickBytes,
    onPickPath: widget.onPickPath,
    onSaveBytes: widget.onSaveBytes,
    copySecret: widget.copySecret,
    fieldBuilder: widget.fieldBuilder,
    entryBuilder: widget.entryBuilder,
    newEntry: widget.newEntry,
    frame: widget.frame,
    framed: widget.framed,
    unsetChoice: widget.unsetChoice,
    onSubmitted: widget.onSubmitted,
    proseBuilder: widget.prose,
  );

  @override
  Widget build(BuildContext context) {
    final at = widget.at;
    if (at.isNotEmpty) parsePath(at);
    return ListenableBuilder(
      listenable: widget.model,
      builder: (context, _) => ValueListenableBuilder(
        valueListenable: _seeking,
        builder: (context, _, _) {
          final form = _formContext();
          // The top one is always there, so the fields keep their state as it
          // comes and goes.
          return _LeftOut(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                _TopProblems(form),
                if (at.isEmpty)
                  _Fields(form: form, path: '', schema: widget.model.schema)
                else
                  _At(form, at),
              ],
            ),
          );
        },
      ),
    );
  }
}

class _FormContext {
  const _FormContext({
    required this.view,
    required this.model,
    required this.choicesFor,
    required this.notes,
    required this.enabled,
    required this.unavailable,
    required this.unavailableChoices,
    required this.onPickBytes,
    required this.onPickPath,
    required this.onSaveBytes,
    required this.copySecret,
    required this.fieldBuilder,
    required this.entryBuilder,
    required this.newEntry,
    required this.frame,
    required this.framed,
    required this.unsetChoice,
    required this.onSubmitted,
    required this.proseBuilder,
    this.bare = false,
  });

  final _IntakeFormViewState view;
  final FormModel model;
  final ChoicesFor? choicesFor;
  final Map<String, String> notes;
  final bool enabled;
  final Map<String, String> unavailable;
  final Map<String, Map<Object, String>> unavailableChoices;
  final PickBytes? onPickBytes;
  final PickPath? onPickPath;
  final SaveBytes? onSaveBytes;
  final CopySecret? copySecret;
  final FieldBuilder? fieldBuilder;
  final EntryBuilder? entryBuilder;
  final NewEntry? newEntry;
  final FieldFrame? frame;
  final FieldFramed? framed;
  final UnsetChoice? unsetChoice;
  final FieldSubmitted? onSubmitted;

  /// The key named [prefix], [path] and [suffix], matched from one build
  /// to the next by where the field stands rather than by its position, so
  /// an entry keeps its controls' state and focus when it moves. [same] is
  /// what is matched in place of a [suffix] that is in the app's words.
  Key keyAt(String prefix, String path, [String suffix = '', String? same]) =>
      _PlaceKey(
        '$prefix$path$suffix',
        '$prefix${entryPlace(path, model.entryIds)}${same ?? suffix}',
      );

  /// What a new entry of the list or map [field] describes, each of
  /// [entry], begins with: [newEntry]'s answer. Else, of variants, [entry]'s
  /// `default` or the tag of its only arm; else an empty map, which of
  /// variants holds no arm yet.
  Map<String, Object?> entryBegun(FormFieldSlot field, FieldSchema entry) {
    final begun = newEntry?.call(field);
    if (begun == null) {
      final tag = entry.variantTag;
      if (tag == null) return <String, Object?>{};
      if (entry.defaultValue case final Map<Object?, Object?> said) {
        return Map<String, Object?>.from(said);
      }
      final arms = entry.variantArms;
      return {if (arms.length == 1) tag: arms.single.name};
    }
    // The value is not named: it may hold a secret.
    if (begun is! Map || begun.keys.any((key) => key is! String)) {
      final what = begun.runtimeType;
      throw ArgumentError(
        'newEntry answered a $what, not a map with text keys',
      );
    }
    return Map<String, Object?>.from(begun);
  }

  final FormProseBuilder? proseBuilder;

  /// The path being gone to.
  ValueListenable<String?> get seeking => view._seeking;

  /// The app's name for the entry at [path], of [schema], or `null`.
  String? entryName(String path, FieldSchema schema) =>
      words.entryOf(path, fieldPath(path), schema);

  /// Runs [add] on [model] and tells the view's `onAdded` of the entry it added.
  T adds<T>(FormModel model, T Function() add, {required bool pressed}) {
    final (answer, path) = addedBy(model, add);
    // Read now: a dialog keeps the context it was opened with.
    if (path != null && view.mounted) {
      view.widget.onAdded?.call(path, pressed: pressed);
    }
    return answer;
  }

  /// [child], as where [path] is gone to.
  /// A window of the form's own is opening, a dialog group or a menu: the add
  /// box being left for it adds, as for any other field.
  void leaveAddBox() {
    final box = view._addBox;
    if (box == null || !box.mounted || !box.canAdd) return;
    if (view._ownAdd case final own?) {
      own(() => box._commit(pressed: false));
    } else {
      box._commit(pressed: false);
    }
  }

  Widget focusAt(String path, Widget child, {bool entry = false, Key? key}) =>
      _FieldFocus(view, path, child, entry: entry, key: key);

  /// Whether [text] is drawn by [prose] where a plain string would do too.
  bool drawsProse(String text) =>
      text.isNotEmpty &&
      (proseBuilder != null || FormProse.plain(text) != text);

  /// A help, a note or a reason, drawn by the app or as a [FormProse].
  Widget prose(
    BuildContext context,
    String text,
    TextStyle? style, {
    int? maxLines,
    TextOverflow? overflow,
  }) =>
      proseBuilder?.call(context, text, style) ??
      FormProse(text, style: style, maxLines: maxLines, overflow: overflow);

  /// Whether the control being drawn is bare, its texts left to a frame.
  /// Each field's control sets it for itself.
  final bool bare;

  /// This, drawing a control [bare] or not.
  _FormContext asBare(bool bare) => bare == this.bare
      ? this
      : _FormContext(
          view: view,
          model: model,
          choicesFor: choicesFor,
          notes: notes,
          enabled: enabled,
          unavailable: unavailable,
          unavailableChoices: unavailableChoices,
          onPickBytes: onPickBytes,
          onPickPath: onPickPath,
          onSaveBytes: onSaveBytes,
          copySecret: copySecret,
          fieldBuilder: fieldBuilder,
          entryBuilder: entryBuilder,
          newEntry: newEntry,
          frame: frame,
          framed: framed,
          unsetChoice: unsetChoice,
          onSubmitted: onSubmitted,
          proseBuilder: proseBuilder,
          bare: bare,
        );

  /// Whether [path] is what a view of one path is of and draws whole, with
  /// no title: a table, a list, a map or a part. One plain field keeps its
  /// label.
  bool untitled(String path) {
    if (path.isEmpty || path != view.widget.at) return false;
    final schema = fieldAt(model, path)?.schema;
    return schema != null &&
        (partAt(model, path) != null ||
            schema.hasMembers ||
            schema.isList ||
            schema.isOpenMap ||
            schema.arms.any((arm) => arm.isList));
  }

  /// What [onSubmitted] hears for [path], or `null` without one.
  ValueChanged<String>? submitted(String path) {
    final heard = onSubmitted;
    return heard == null ? null : (_) => heard(path);
  }

  /// The words everything is drawn with, read as it is drawn: the view's,
  /// else the model's.
  FormWords get words => view._wordsOf(model);

  /// What [FormWords] takes as the `fieldPath` of [path].
  String fieldPath(String path) => model.fieldPath(path);

  /// The app's words for the field at [path].
  FieldText? textOf(String path, FieldSchema schema) =>
      words.textOf(path, fieldPath(path), schema);

  /// What the choice [value] of the field at [path], whose schema is
  /// [schema], is called: the app's label, else that of [from], the schema
  /// listing it where [schema] itself does not.
  String choiceLabel(
    String path,
    FieldSchema schema,
    Object? value, {
    FieldSchema? from,
  }) =>
      words.choiceOf(path, fieldPath(path), schema, value)?.label ??
      _schemaLabel(from ?? schema, value);

  /// The app's second line for that choice.
  String? choiceDetail(String path, FieldSchema schema, Object? value) =>
      words.choiceOf(path, fieldPath(path), schema, value)?.detail;

  /// What the field at [path] is called over its control: [nameOf], marked
  /// while it is deprecated.
  String titleOf(String path, FieldSchema schema) =>
      titleOfField(model, path, schema, words);

  /// What the field at [path] is called: the app's title for it, else its
  /// schema's, else its property's name written for a person.
  String nameOf(String path, FieldSchema schema) =>
      nameOfField(model, path, schema, words);

  /// How the field at [path] is explained: the app's help for it, else
  /// its schema's `description`.
  String helpOf(String path, FieldSchema schema) =>
      textOf(path, schema)?.help ?? schema.description;

  /// The unit the field at [path] is in: the app's, else its form's.
  String? unitOf(String path, FieldSchema schema, FieldHints? hints) =>
      textOf(path, schema)?.unit ?? hints?.unit;

  /// What the empty box of the field at [path] shows: the app's, else its
  /// form's `placeholder`.
  String? placeholderOf(String path, FieldSchema schema, FieldHints? hints) =>
      textOf(path, schema)?.placeholder ?? hints?.placeholder;

  /// What the field at [path] is called while it holds nothing, by the app,
  /// or `null` to keep the form's words.
  String? unsetOf(String path, FieldSchema schema) =>
      textOf(path, schema)?.unset;

  /// What the control of [path] says: the host's problem with it, else the
  /// model's own (left out with [issue] `false`), then what is below it and
  /// has no control, a line each.
  String? problemAt(String path, {bool issue = true}) {
    final placed = view._problems.placed(this);
    final own =
        placed.given[path] ?? (issue ? issueAt(model, path, words) : null);
    final lines = [?own, ...?placed.below[path]];
    return lines.isEmpty ? null : lines.join('\n');
  }

  bool hasProblemIn(String path) =>
      view._problems.live().keys.any((key) => isAtOrUnder(key, path)) ||
      hasIssueIn(model, path);

  /// Why [path] may not be changed: its own entry in [unavailable], else
  /// the nearest field above it that has one.
  String? unavailableReason(String path) {
    String? found;
    var longest = -1;
    for (final MapEntry(:key, :value) in unavailable.entries) {
      if (key.isNotEmpty && isAtOrUnder(path, key) && key.length > longest) {
        found = value;
        longest = key.length;
      }
    }
    return found;
  }

  /// Why something under [path] may not be changed (the first of its
  /// entries in [unavailable]), or `null`.
  String? unavailableUnder(String path) {
    for (final MapEntry(:key, :value) in unavailable.entries) {
      if (key != path && isAtOrUnder(key, path)) return value;
    }
    return null;
  }

  /// Why [path] may not be replaced or taken out as a whole: it is
  /// unavailable, or something under it is, and a replacement would drop
  /// that.
  String? lockReason(String path) =>
      unavailableReason(path) ?? unavailableUnder(path);

  /// Why the entry at position [at] of the [length] entries of the list at
  /// [path] may not be taken out: taking it out moves each later entry up
  /// one, so an unavailable path at or under any of them holds it.
  String? removeLock(String path, int at, int length) {
    for (var next = at; next < length; next++) {
      final reason = lockReason(entryPath(path, next));
      if (reason != null) return reason;
    }
    return null;
  }

  /// Why the choice [value] of [path] may not be picked, or `null`.
  String? choiceReason(String path, Object? value) =>
      value == null ? null : unavailableChoices[path]?[value];

  /// Why the switch at [path], showing [on], may not be turned over: a held
  /// unavailable choice is locked, and an unavailable one is not newly
  /// chosen. `null` when it may.
  String? switchLocked(String path, {required bool on}) {
    final held = model.read(path);
    return choiceReason(path, !on) ??
        (held is bool ? choiceReason(path, held) : null);
  }

  /// Whether the yes-or-no field at [path] shows as on.
  bool isOn(String path, FieldSchema schema) {
    final held = model.read(path);
    return held is bool ? held : schema.defaultValue == true;
  }

  /// What turns the yes-or-no field at [path] over, or `null` when it is
  /// another kind of field, holds what is not shown, or may not change.
  void Function()? toggleOf(String path, FieldSchema schema) {
    if (!schema.isBool || schema.arms.isNotEmpty || !canEdit(path, schema)) {
      return null;
    }
    if (isHeldPath(model, path) ||
        isHeldWhole(model, path) ||
        switchLocked(path, on: isOn(path, schema)) != null) {
      return null;
    }
    return () => model.setValue(path, !isOn(path, schema));
  }

  /// Whether a person may change [path] now.
  bool canEdit(String path, FieldSchema schema) =>
      enabled && !schema.readOnly && unavailableReason(path) == null;
}

/// What [schema] calls the choice [value]: a union's word by the arm that
/// lists it.
String _schemaLabel(FieldSchema schema, Object? value) {
  final word = schema.wordArm;
  if (word != null && word.choices!.contains(value)) return word.labelOf(value);
  // `labelOf` writes it as JSON, which has no integer past 64 bits.
  return value is BigInt ? '$value' : schema.labelOf(value);
}

/// A key that a finder matches by [name], the path it is drawn at, and
/// that a rebuild matches by [place], that path with each list position
/// spelled as its entry's identity: a widget keeps its element, and its
/// state and focus, while its entry moves or one before it is taken out.
///
/// Equal to a `ValueKey<String>` of [name] one way only, so that
/// `find.byKey(Key('form-field-<path>'))` finds it; two of them are equal
/// by [place], and hash by it.
final class _PlaceKey extends LocalKey {
  const _PlaceKey(this.name, this.place);

  final String name;
  final String place;

  @override
  bool operator ==(Object other) => other is _PlaceKey
      ? other.place == place
      : other is ValueKey<String> && other.value == name;

  @override
  int get hashCode => place.hashCode;

  @override
  String toString() => "[<'$name'>]";
}

/// What stands at the one path a view draws, with no title of its own.
class _At extends StatelessWidget {
  const _At(this.form, this.path);

  final _FormContext form;
  final String path;

  @override
  Widget build(BuildContext context) {
    final model = form.model;
    final shape = shapeAt(model, path);
    if (shape == null) return const SizedBox.shrink();
    Widget shown;
    if (shape.field case final field?) {
      shown = _Control(
        form: form,
        scopePath: field.scopePath,
        scopeSchema: field.scopeSchema,
        relativeKey: field.relative,
        path: path,
        schema: field.schema,
        hints: model.hints(field.scopePath, field.relative, field.scopeSchema),
        required: field.required,
        entry: field.entry,
      );
      // An entry of variants, drawn as a place and greyed as one.
      if (field.entry) {
        final reason = form.unavailableReason(path);
        shown = form.focusAt(
          path,
          reason == null ? shown : _Greyed(form, path, reason, shown),
          entry: true,
        );
      }
    } else if (shape.value case final values?) {
      final owner = ownerPath(path);
      final schema = fieldAt(model, owner)!.schema;
      final key = model
          .mapKeys(owner)
          .firstWhere((key) => keyedPath(owner, key) == path);
      shown = _EntryText(
        form: form,
        path: path,
        name: _mapEntryName(form, owner, schema, values, key),
        schema: values,
        editable: form.canEdit(owner, schema) && form.canEdit(path, values),
        reason: form.unavailable[path],
      );
    } else {
      final fields = _Fields(form: form, path: path, schema: shape.members!);
      final reason = form.unavailableReason(path);
      shown = form.focusAt(
        path,
        reason == null ? fields : _Greyed(form, path, reason, fields),
        entry: true,
      );
    }
    // Another path, or another entry come to this one, is another place: new
    // controls, and what was typed and not taken is left as when a view goes.
    return KeyedSubtree(
      key: ValueKey('form-at-${model.placeOf(path)}'),
      child: shown,
    );
  }
}

/// The shown members of one section, in order: each control by its key,
/// and whether it is folded behind "more settings".
typedef _Members = ({FormGroup group, List<(String, _Control, bool)> members});

/// The sections of what is at [path] with their shown members' controls.
List<_Members> _membersOf(_FormContext form, String path, FieldSchema schema) {
  final model = form.model;
  final sections = <_Members>[];
  for (final group in layoutIn(model, form.words, path, schema)) {
    final members = <(String, _Control, bool)>[];
    for (final key in group.fields) {
      if (!model.isVisible(path, key, schema)) continue;
      final member = memberAt(model, path, schema, key);
      if (member == null) continue;
      final field = member.schema;
      final full = memberPath(path, key);
      // A member of a part beside its field is a new control per id; the
      // field it stands beside draws nothing.
      final id = member.partId;
      final control = _Control(
        key: ValueKey('form-control-$key${id == null ? '' : '#$id'}'),
        form: form,
        scopePath: path,
        scopeSchema: schema,
        relativeKey: key,
        path: full,
        schema: field,
        hints: model.hints(path, key, schema),
        required: member.required,
      );
      members.add((key, control, field.advanced));
    }
    sections.add((group: group, members: members));
  }
  return sections;
}

/// Whether the field at [path] draws nothing: a part ready beside it
/// stands in its place.
bool _standsAside(FormModel model, String path) {
  final part = partAt(model, path);
  final answer = part?.answer;
  return answer is FormPartReady && answer.beside && part?.schema != null;
}

/// The members of what is at [path]: the record, a group, an entry.
class _Fields extends StatelessWidget {
  const _Fields({
    required this.form,
    required this.path,
    required this.schema,
    this.sections,
  });

  final _FormContext form;
  final String path;
  final FieldSchema schema;

  /// Its sections, when its caller has them already.
  final List<_Members>? sections;

  @override
  Widget build(BuildContext context) {
    final children = <Widget>[];
    for (final (:group, :members)
        in sections ?? _membersOf(form, path, schema)) {
      final basic = <Widget>[];
      final advanced = <Widget>[];
      final advancedPaths = <String>[];
      final advancedFields = <(String, FieldSchema)>[];
      var advancedProblem = false;
      for (final (key, control, folded) in members) {
        if (folded) {
          advanced.add(control);
          advancedPaths.add(memberPath(path, key));
          advancedFields.add((control.path, control.schema));
          advancedProblem =
              advancedProblem || form.hasProblemIn(memberPath(path, key));
        } else {
          basic.add(control);
        }
      }
      if (basic.isEmpty && advanced.isEmpty) continue;
      children.add(
        _Section(
          key: ValueKey(group.id),
          form: form,
          id: group.id,
          title: group.title,
          help: group.help,
          basic: basic,
          advanced: advanced,
          advancedPaths: advancedPaths,
          showAdvanced: advancedProblem,
          advancedSet: () => advancedFields.any(
            (field) => isSetAt(form.model, field.$1, field.$2),
          ),
        ),
      );
    }
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: children,
    );
  }
}

/// One section: what most people need, then what few do, folded. A section
/// of only the latter is folded whole.
class _Section extends StatefulWidget {
  const _Section({
    required this.form,
    required this.id,
    required this.title,
    required this.help,
    required this.basic,
    required this.advanced,
    required this.advancedPaths,
    required this.showAdvanced,
    required this.advancedSet,
    super.key,
  });

  final _FormContext form;
  final String id;
  final String title;
  final String help;
  final List<Widget> basic;
  final List<Widget> advanced;
  final List<String> advancedPaths;

  /// Whether what is folded has a problem to show.
  final bool showAdvanced;

  /// Whether what is folded holds something other than its defaults.
  final bool Function() advancedSet;

  @override
  State<_Section> createState() => _SectionState();
}

class _SectionState extends State<_Section> {
  final _expansion = ExpansibleController();

  /// Whether it began open for what is set in it. Asked once: a fold that
  /// followed the value would move while the person types in it.
  late bool _begunOpen;

  @override
  void initState() {
    super.initState();
    _begunOpen = widget.advancedSet();
    widget.form.seeking.addListener(_seek);
    _afterBuild(_seek);
  }

  @override
  void didUpdateWidget(covariant _Section oldWidget) {
    super.didUpdateWidget(oldWidget);
    // Opened for a problem as it appears, and left open once it is mended,
    // which is while the person is typing there.
    // Another model is another value, begun anew.
    final another = widget.form.model != oldWidget.form.model;
    if (another) _begunOpen = widget.advancedSet();
    if ((widget.showAdvanced && !oldWidget.showAdvanced) ||
        (another && _begunOpen)) {
      _afterBuild(_expansion.expand);
    }
  }

  @override
  void dispose() {
    widget.form.seeking.removeListener(_seek);
    _expansion.dispose();
    super.dispose();
  }

  void _afterBuild(VoidCallback then) {
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) then();
    });
  }

  void _seek() {
    final sought = widget.form.seeking.value;
    if (sought != null &&
        widget.advancedPaths.any((path) => isAtOrUnder(sought, path))) {
      _expansion.expand();
    }
  }

  @override
  Widget build(BuildContext context) {
    final _Section(
      :form,
      :id,
      :title,
      :help,
      :basic,
      :advanced,
      :showAdvanced,
    ) = widget;
    final theme = Theme.of(context);
    Widget folded(String label) => ExpansionTile(
      key: ValueKey('form-more-$id'),
      controller: _expansion,
      tilePadding: EdgeInsets.zero,
      initiallyExpanded: showAdvanced || _begunOpen,
      title: Text(label),
      subtitle: basic.isEmpty && help.isNotEmpty
          ? form.prose(context, help, null)
          : null,
      // The first field's label stands above its box, where the fold clips.
      childrenPadding: const EdgeInsets.symmetric(vertical: 8),
      children: advanced,
    );
    if (basic.isEmpty) {
      return folded(title.isEmpty ? form.words.moreSettings : title);
    }
    return Padding(
      key: ValueKey('form-section-$id'),
      padding: const EdgeInsets.only(bottom: 16),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          if (title.isNotEmpty)
            Semantics(
              header: true,
              child: Text(title, style: theme.textTheme.titleSmall),
            ),
          if (help.isNotEmpty)
            Padding(
              padding: const EdgeInsets.only(top: 2),
              child: form.prose(context, help, theme.textTheme.bodySmall),
            ),
          const SizedBox(height: 8),
          ...basic,
          if (advanced.isNotEmpty) folded(form.words.moreSettings),
        ],
      ),
    );
  }
}

/// Picks the control for one field, from what its schema says it holds.
class _Control extends StatelessWidget {
  const _Control({
    required this.form,
    required this.scopePath,
    required this.scopeSchema,
    required this.relativeKey,
    required this.path,
    required this.schema,
    required this.hints,
    required this.required,
    this.entry = false,
    this.choiceOnly = false,
    super.key,
  });

  final _FormContext form;

  /// Whether it is the choice and fields of an entry of variants, whose
  /// reason for being unavailable the entry says.
  final bool entry;

  /// Whether a variant draws its choice and leaves its fields out, as a
  /// caller placing them by itself wants.
  final bool choiceOnly;

  /// The record, group or entry the field is a member of, and its schema:
  /// where its hints and visibility are asked.
  final String scopePath;
  final FieldSchema scopeSchema;

  /// The field's key there: a member, or `owner.member` for a variant's.
  final String relativeKey;
  final String path;
  final FieldSchema schema;
  final FieldHints hints;
  final bool required;

  @override
  Widget build(BuildContext context) {
    final words = form.words;
    final widget = hints.widget;
    final slot = formFieldSlot(
      model: form.model,
      path: path,
      schema: schema,
      hints: hints,
      required: required,
      enabled: form.canEdit(path, schema),
      title: form.titleOf(path, schema),
      help: form.helpOf(path, schema),
      problem: form.problemAt(path),
      note: form.notes[path],
      sensitive:
          form.model.holdsSecret(scopePath, relativeKey, schema, scopeSchema) ||
          isHeldPath(form.model, path),
      toggle: form.toggleOf(path, schema),
    );
    final choices = form.choicesFor?.call(slot);
    final part = partAt(form.model, path);
    // A part standing beside the field is drawn by its holder.
    if (_standsAside(form.model, path)) {
      return SizedBox.shrink(key: form.keyAt('form-field-', path));
    }
    // Said before the control is drawn: a bare one leaves its texts out.
    final drawing = form.asBare(
      form.frame != null && (form.framed?.call(slot) ?? true),
    );
    Widget control;
    if (part != null) {
      control = _PartControl(drawing, path, schema, part.answer, part.schema);
    } else if (schema.isBytes) {
      control = _BytesControl(drawing, path, schema, required);
    } else if (schema.variantTag != null) {
      control = _VariantChoice(this, drawing);
    } else if (schema.memberArm != null) {
      control = _ArmChoice(drawing, path, schema);
    } else if (schema.oneOrManyArm case final arrayArm?) {
      final items = arrayArm.items ?? FieldSchema(const {});
      control = _ListOfValues(
        drawing,
        path,
        schema,
        items,
        choices,
        hints: hints,
        required: required,
        oneOrMany: true,
      );
    } else if (schema.numberArm != null &&
        schema.wordArm != null &&
        form.model.read(path) is! List) {
      control = _NumberOrWord(drawing, path, schema, hints);
    } else if (schema.hasMembers) {
      control = widget == 'dialog'
          ? _DialogGroup(drawing, path, schema)
          : _Group(drawing, path, schema);
    } else if (schema.isList) {
      final items = schema.items ?? FieldSchema(const {});
      control = items.hasMembers || items.variantTag != null
          ? _ListOfGroups(drawing, slot, items)
          : _ListOfValues(
              drawing,
              path,
              schema,
              items,
              choices,
              hints: hints,
              required: required,
            );
    } else if (schema.arms.any((arm) => arm.isList) &&
        (form.model.read(path) is List ||
            !schema.arms.any((arm) => !arm.isList))) {
      control = _ReadOnlyListUnion(drawing, path, schema, hints);
    } else if (schema.isOpenMap) {
      final values = schema.values ?? FieldSchema(const {});
      control = values.hasMembers || values.variantTag != null
          ? _MapOfGroups(drawing, slot, values)
          : _MapOfValues(drawing, path, schema, values, required: required);
    } else if (schema.isBool &&
        !required &&
        (form.unsetChoice?.call(slot) ?? false)) {
      control = _Choice(
        drawing,
        path,
        schema,
        required,
        secret: slot.sensitive,
        values: const [true, false],
        labelOf: (value) =>
            value == true ? form.words.trueChoice : form.words.falseChoice,
      );
    } else if (schema.isBool) {
      control = _Switch(drawing, path, schema, checkbox: widget == 'checkbox');
    } else if (schema.sensitive && schema.readOnly) {
      control = _SecretView(drawing, path, schema, hints);
    } else if (schema.choices != null) {
      control = widget == 'radio'
          ? _RadioChoice(
              drawing,
              path,
              schema,
              required,
              secret: slot.sensitive,
            )
          : _Choice(drawing, path, schema, required, secret: slot.sensitive);
    } else if (choices != null) {
      control = _Picker(
        drawing,
        path,
        schema,
        choices,
        required,
        hints: hints,
        secret: schema.sensitive || hints.masks,
      );
    } else if (schema.suggestions case final offered?) {
      control = _Picker(
        drawing,
        path,
        schema,
        FieldChoices(
          offered,
          open: true,
          labels: {
            for (final value in offered)
              value: form.choiceLabel(path, schema, value),
          },
          details: {
            for (final value in offered)
              value: ?form.choiceDetail(path, schema, value),
          },
        ),
        required,
        hints: hints,
        secret: schema.sensitive || hints.masks,
      );
    } else if (widget == 'slider' &&
        (schema.isInteger || schema.isNumber) &&
        schema.hasRange) {
      control = _SliderControl(
        drawing,
        path,
        schema,
        hints,
        required: required,
      );
    } else {
      control = _TextControl(
        drawing,
        path,
        schema,
        hints,
        required,
        pathKind: slot.pathKind,
      );
    }
    // A box says by itself that it is held; every other control would stand
    // there empty.
    if (control is! _TextControl &&
        control is! _BytesControl &&
        control is! _PartControl) {
      if (isHeldWhole(form.model, path)) {
        control = _HeldWhole(drawing, path, schema);
      } else if (isHeldCleared(form.model, path)) {
        control = _HeldCleared(drawing, path, schema, control);
      }
    }
    control = _Drawn(control);
    final Widget shown;
    // A frame draws a title: none around what is drawn untitled.
    if (drawing.bare && !form.untitled(path)) {
      final title = required ? words.requiredTitle(slot.title) : slot.title;
      final said = [
        FormProse.plain(slot.help),
        ?slot.problem,
        if (slot.note case final note?) FormProse.plain(note),
      ].where((text) => text.isNotEmpty).join('\n');
      shown = form.frame!(
        context,
        slot,
        Semantics(
          container: true,
          label: title,
          hint: said.isEmpty ? null : said,
          child: control,
        ),
      );
    } else if (slot.note case final note?) {
      shown = Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          control,
          Padding(
            padding: const EdgeInsets.only(top: 4, left: 12),
            child: KeyedSubtree(
              key: form.keyAt('form-note-', path),
              child: form.prose(
                context,
                note,
                Theme.of(context).textTheme.bodySmall,
              ),
            ),
          ),
        ],
      );
    } else {
      shown = control;
    }
    // The reason shows on the field it names; what is under it is only
    // disabled.
    final reason = entry ? null : form.unavailable[path];
    final standard = Padding(
      padding: const EdgeInsets.only(bottom: 12),
      child: reason == null ? shown : _Greyed(form, path, reason, shown),
    );
    return form.focusAt(
      path,
      form.fieldBuilder?.call(context, slot, standard) ?? standard,
    );
  }
}
