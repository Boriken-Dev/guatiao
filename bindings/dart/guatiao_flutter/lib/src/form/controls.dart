// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

part of 'form_view.dart';

/// Lines enough for every message a box says.
const _everyLine = 1000;

InputDecoration _decoration(
  _FormContext form,
  String path,
  FieldSchema schema, {
  bool required = false,
  String? hint,
  String? suffix,
  Widget? suffixIcon,
  bool saysIssue = true,
}) {
  final title = form.titleOf(path, schema);
  final help = form.helpOf(path, schema);
  final problem = form.problemAt(path, issue: saysIssue);
  if (form.bare) {
    // A frame draws the texts; the error border stays.
    return InputDecoration(
      error: problem == null ? null : const SizedBox.shrink(),
      hintText: hint,
      suffixText: suffix,
      suffixIcon: suffixIcon,
      border: const OutlineInputBorder(),
    );
  }
  final drawn = form.drawsProse(help);
  return InputDecoration(
    labelText: required ? form.words.requiredTitle(title) : title,
    floatingLabelBehavior: _labelOver(hint),
    helperText: help.isEmpty || drawn ? null : help,
    helper: drawn ? _Helper(form, help) : null,
    helperMaxLines: 6,
    errorMaxLines: _everyLine,
    errorText: problem,
    hintText: hint,
    suffixText: suffix,
    suffixIcon: suffixIcon,
    border: const OutlineInputBorder(),
  );
}

/// Where the label of a box stands: over it while the box has a [hint] to
/// show, since a label in the box hides it until the box is focused.
FloatingLabelBehavior? _labelOver(String? hint) =>
    hint == null || hint.isEmpty ? null : FloatingLabelBehavior.always;

/// A field a host holds whole and gives no value for, whatever its kind:
/// that it is set, and a button that clears it.
class _HeldWhole extends StatelessWidget {
  const _HeldWhole(this.form, this.path, this.schema);

  final _FormContext form;
  final String path;
  final FieldSchema schema;

  @override
  Widget build(BuildContext context) => _Titled(
    key: form.keyAt('form-field-', path),
    form: form,
    path: path,
    schema: schema,
    problem: form.problemAt(path),
    children: [
      Row(
        children: [
          Text(form.words.held, key: form.keyAt('form-held-', path)),
          if (form.canEdit(path, schema))
            IconButton(
              key: form.keyAt('form-clear-', path),
              tooltip: form.words.clearSecret,
              icon: const Icon(Icons.backspace_outlined),
              onPressed: () => form.model.clearSecret(path),
            ),
        ],
      ),
    ],
  );
}

/// [control] for a new value in place of one a host held whole, with a
/// button that keeps the one held.
class _HeldCleared extends StatelessWidget {
  const _HeldCleared(this.form, this.path, this.schema, this.control);

  final _FormContext form;
  final String path;
  final FieldSchema schema;
  final Widget control;

  @override
  Widget build(BuildContext context) => Column(
    crossAxisAlignment: CrossAxisAlignment.stretch,
    children: [
      control,
      if (form.canEdit(path, schema))
        Align(
          alignment: AlignmentDirectional.centerStart,
          child: TextButton.icon(
            key: form.keyAt('form-keep-', path),
            icon: const Icon(Icons.undo),
            label: Text(form.words.keepSecret),
            onPressed: () => form.model.keepSecret(path),
          ),
        ),
    ],
  );
}

/// A secret's box, telling a screen reader that it is held ([held], or
/// `null`): a box with a label tells its hint only while it is focused.
class _HeldHeard extends StatefulWidget {
  const _HeldHeard({required this.held, required this.child});

  final String? held;
  final Widget child;

  @override
  State<_HeldHeard> createState() => _HeldHeardState();
}

class _HeldHeardState extends State<_HeldHeard> {
  var _focused = false;

  @override
  Widget build(BuildContext context) => Focus(
    canRequestFocus: false,
    skipTraversal: true,
    includeSemantics: false,
    onFocusChange: (focused) => setState(() => _focused = focused),
    child: Semantics(hint: _focused ? null : widget.held, child: widget.child),
  );
}

String? _plain(String? text) => text == null ? null : FormProse.plain(text);

/// The text under a box, drawn with its code where an [InputDecoration]
/// takes a plain one only, in the style that one would have.
class _Helper extends StatelessWidget {
  const _Helper(this.form, this.text);

  final _FormContext form;
  final String text;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final own = theme.inputDecorationTheme.helperStyle;
    final style = theme.textTheme.bodySmall
        ?.copyWith(color: theme.colorScheme.onSurfaceVariant)
        .merge(own is WidgetStateTextStyle ? own.resolve(const {}) : own);
    return form.prose(context, text, style, maxLines: 6);
  }
}

/// What the empty box of the field at [path] shows for its default: the
/// app's word for it holding nothing, else the default's text; `null` with
/// no default.
String? _defaultHint(
  _FormContext form,
  String path,
  FieldSchema schema, {
  bool secret = false,
}) {
  final shown = _defaultText(form, path, schema, secret: secret);
  return shown == null ? null : form.unsetOf(path, schema) ?? shown;
}

/// What the empty box of the field at [path] shows: the placeholder of the
/// app or the form, else what it shows for its default.
String? _boxHint(
  _FormContext form,
  String path,
  FieldSchema schema,
  FieldHints hints, {
  required bool secret,
}) =>
    form.placeholderOf(path, schema, hints) ??
    _defaultHint(form, path, schema, secret: secret);

/// How a field's default reads in an empty box.
String? _defaultText(
  _FormContext form,
  String path,
  FieldSchema schema, {
  bool secret = false,
  String Function(Object? value)? choiceLabel,
}) {
  final words = form.words;
  if (!schema.hasDefault) return null;
  final shown = choiceLabel != null
      ? choiceLabel(schema.defaultValue)
      : switch (schema.defaultValue) {
          null => null,
          final String text when text.isEmpty => null,
          final String text => form.choiceLabel(path, schema, text),
          final num number when schema.choices?.contains(number) ?? false =>
            form.choiceLabel(path, schema, number),
          final num number => number.toString(),
          final BigInt number => number.toString(),
          final bool on => on ? words.switchedOn : words.switchedOff,
          final List<Object?> list when list.isNotEmpty => words.several([
            for (final item in list)
              form.choiceLabel(
                path,
                schema,
                item,
                from: entriesOf(schema) ?? FieldSchema(const {}),
              ),
          ]),
          _ => null,
        };
  if (shown == null) return null;
  final hidden = secret || marksSecret(schema, const FieldHints({}));
  return words.defaultIs(hidden ? _mask : shown);
}

/// A field the person may not change: greyed, its reason under it and in
/// a tooltip.
class _Greyed extends StatelessWidget {
  const _Greyed(this.form, this.path, this.reason, this.child);

  final _FormContext form;
  final String path;
  final String reason;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Tooltip(
      key: form.keyAt('form-unavailable-', path),
      message: FormProse.plain(reason),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          child,
          Padding(
            padding: const EdgeInsets.only(top: 4, left: 12),
            child: form.prose(
              context,
              reason,
              theme.textTheme.bodySmall?.copyWith(color: theme.disabledColor),
            ),
          ),
        ],
      ),
    );
  }
}

/// One entry of a dropdown's menu, as high as its text: a menu with an
/// `itemHeight` of `null` gives an entry no space of its own. A menu keeps
/// the entries it was opened with, so [child] is asked again for new words.
Widget _inMenu(_FormContext form, WidgetBuilder child) => _Reworded(
  form,
  (context) => Padding(
    padding: const EdgeInsets.symmetric(vertical: 8),
    child: child(context),
  ),
);

/// A dialog or a menu entry of the view: a route of its own, which the view's
/// build does not reach. A `LayoutBuilder` marked while a frame is built is
/// built again in that frame's layout, so it is never drawn in the words
/// before.
class _Reworded extends StatefulWidget {
  const _Reworded(this.form, this.builder);

  final _FormContext form;
  final WidgetBuilder builder;

  @override
  State<_Reworded> createState() => _RewordedState();
}

class _RewordedState extends State<_Reworded> {
  final _built = GlobalKey();
  late final ValueListenable<int> _changes = widget.form.view._reworded;

  @override
  void initState() {
    super.initState();
    _changes.addListener(_redraw);
  }

  @override
  void dispose() {
    _changes.removeListener(_redraw);
    super.dispose();
  }

  void _redraw() => (_built.currentContext as Element?)?.markNeedsBuild();

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    key: _built,
    builder: (context, _) => widget.builder(context),
  );
}

/// What a closed dropdown of [entries] shows, for its `selectedItemBuilder`:
/// the label chosen, on as many lines as it takes. The others are blank,
/// since the closed box is as high as the highest of them. The [empty] entry
/// reads as a hint; a dropdown not [enabled] greys all of them alike.
List<Widget> _closedOn<T>(
  BuildContext context,
  Map<T, String> entries, {
  T? empty,
  bool enabled = true,
}) {
  final chosen = context.findAncestorStateOfType<FormFieldState<T>>()?.value;
  final theme = Theme.of(context);
  final hint = TextStyle(color: theme.hintColor).merge(
    WidgetStateProperty.resolveAs(
      InputDecorationTheme.of(context).hintStyle,
      {},
    ),
  );
  return [
    for (final MapEntry(:key, :value) in entries.entries)
      key == chosen
          ? Text(value, style: key == empty && enabled ? hint : null)
          : const SizedBox(height: 24),
  ];
}

/// One choice's words, greyed with its reason under them when it may not
/// be picked.
Widget _choiceLabel(
  _FormContext form,
  BuildContext context,
  String label,
  String? reason,
) {
  if (reason == null) return Text(label);
  final theme = Theme.of(context);
  return Tooltip(
    message: FormProse.plain(reason),
    child: Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(label, style: TextStyle(color: theme.disabledColor)),
        form.prose(
          context,
          reason,
          theme.textTheme.bodySmall?.copyWith(color: theme.disabledColor),
        ),
      ],
    ),
  );
}

/// One choice as a menu lists it: its label, why it may not be picked and
/// its detail under them.
Widget _option(
  _FormContext form,
  BuildContext context,
  String label,
  String? reason,
  String? detail,
) {
  final main = _choiceLabel(form, context, label, reason);
  if (detail == null) return main;
  return Column(
    mainAxisSize: MainAxisSize.min,
    crossAxisAlignment: CrossAxisAlignment.start,
    children: [
      main,
      Text(detail, style: Theme.of(context).textTheme.bodySmall),
    ],
  );
}

/// The lines under a choice's label in a tile, or `null` with none.
Widget? _under(Widget? reason, String? detail) {
  if (detail == null) return reason;
  if (reason == null) return Text(detail);
  return Column(
    mainAxisSize: MainAxisSize.min,
    crossAxisAlignment: CrossAxisAlignment.start,
    children: [reason, Text(detail)],
  );
}

/// What a hidden secret shows in its box: a fixed mask, never its length.
const _mask = '\u2022\u2022\u2022\u2022\u2022\u2022\u2022\u2022';

/// Keeps a text box in step with the model when the app changes the value
/// under it, and leaves alone what the person typed: a number half typed
/// (`1.`) stays as it is, though the model shows it as another text.
class _TextSync {
  _TextSync(this.controller, this.shown) : _seen = controller.text;

  final TextEditingController controller;

  /// What the model shows for the box now.
  final String Function() shown;
  String _seen;

  /// Call from the box's `onChanged`: [hear] tells [model] the text. What
  /// the model then shows is the typing's; anything after it, a listener's
  /// change in the same moment included, is the app's.
  void typed(FormModel model, void Function() hear) =>
      hearTyping(model, () => _seen = shown(), hear);

  /// Call from `build`.
  void sync() {
    final current = shown();
    if (current == _seen) return;
    _seen = current;
    if (controller.text == current) return;
    final caret = controller.selection.extentOffset;
    controller.value = TextEditingValue(
      text: current,
      selection: TextSelection.collapsed(
        offset: caret < 0 ? caret : math.min(caret, current.length),
      ),
    );
  }
}

/// A field's title, its description and its problem, above what it holds.
class _Titled extends StatelessWidget {
  const _Titled({
    required this.form,
    required this.path,
    required this.schema,
    required this.children,
    this.problem,
    this.required = false,
    super.key,
  });

  final _FormContext form;
  final String path;
  final FieldSchema schema;
  final String? problem;
  final bool required;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final help = form.helpOf(path, schema);
    // A view of this one path draws no title, and no frame to draw the rest.
    final untitled = form.untitled(path);
    if (form.bare && !untitled) {
      return Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: children,
      );
    }
    final title = form.titleOf(path, schema);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (!untitled)
          Text(
            required ? form.words.requiredTitle(title) : title,
            style: theme.textTheme.bodyMedium,
          ),
        if (help.isNotEmpty)
          form.prose(context, help, theme.textTheme.bodySmall),
        if (problem case final problem?)
          Text(
            problem,
            style: theme.textTheme.bodySmall?.copyWith(
              color: theme.colorScheme.error,
            ),
          ),
        if (!untitled || help.isNotEmpty || problem != null)
          const SizedBox(height: 6),
        ...children,
      ],
    );
  }
}

class _TextControl extends StatefulWidget {
  const _TextControl(
    this.form,
    this.path,
    this.schema,
    this.hints,
    this.required, {
    required this.pathKind,
  });

  final _FormContext form;
  final String path;
  final FieldSchema schema;
  final FieldHints hints;
  final bool required;

  /// The field's [FormFieldSlot.pathKind].
  final PathKind? pathKind;

  @override
  State<_TextControl> createState() => _TextControlState();
}

class _TextControlState extends State<_TextControl> {
  late final _sensitive =
      marksSecret(widget.schema, widget.hints) ||
      isHeldPath(widget.form.model, widget.path);

  // Made as the control appears: `dispose` may run once the model is closed,
  // which nothing made only then could read.
  late final TextEditingController _controller;
  late final _sync = _TextSync(
    _controller,
    () => _sensitive ? '' : widget.form.model.text(widget.path) ?? '',
  );

  // The second typing of a new password. What is in it is compared and goes
  // nowhere else.
  late final TextEditingController? _again;

  // Reveals what is typed in this box and nothing else: a held secret is
  // never in the controller, so there is nothing of it to show.
  var _revealed = false;

  @override
  void initState() {
    super.initState();
    // A secret is never put back in a box: an empty one keeps what is held,
    // which the model keeps until it is cleared.
    _controller = TextEditingController(
      text: _sensitive ? '' : widget.form.model.text(widget.path) ?? '',
    );
    _again = widget.hints.widget == 'new_password'
        ? TextEditingController()
        : null;
  }

  @override
  void dispose() {
    _controller.dispose();
    _again?.dispose();
    super.dispose();
  }

  Future<void> _pick(PickPath pick, PathKind kind) async {
    final chosen = await pick(widget.path, widget.schema, kind);
    // The field may have gone, moved or closed meanwhile.
    if (chosen == null || !mounted) return;
    if (!widget.form.canEdit(widget.path, widget.schema)) return;
    widget.form.model.setText(widget.path, chosen, at: widget.schema);
  }

  @override
  Widget build(BuildContext context) {
    final schema = widget.schema;
    final model = widget.form.model;
    final words = widget.form.words;
    final path = widget.path;
    final isNumber = schema.isInteger || schema.isNumber;
    final multiline = widget.hints.widget == 'textarea' && !_sensitive;
    final held = _sensitive && _controller.text.isEmpty && model.holds(path);
    final hint = held
        ? words.secretHeld
        : _boxHint(widget.form, path, schema, widget.hints, secret: _sensitive);
    final editable = widget.form.canEdit(widget.path, schema);
    if (!_sensitive) _sync.sync();
    final again = _again;
    final unrepeated = isUnrepeated(model, path);
    final kind = widget.pathKind;
    final pick = widget.form.onPickPath;
    final box = SecretBox(
      secret: _sensitive,
      copy: _sensitive ? widget.form.copySecret : null,
      builder: (menu, controls) => TextField(
        contextMenuBuilder: menu,
        selectionControls: controls,
        key: widget.form.keyAt('form-field-', widget.path),
        controller: _controller,
        enabled:
            widget.form.enabled &&
            widget.form.unavailableReason(widget.path) == null,
        readOnly: schema.readOnly,
        obscureText: _sensitive && !_revealed,
        enableSuggestions: !_sensitive,
        autocorrect: !_sensitive,
        minLines: multiline ? 3 : 1,
        maxLines: multiline ? 8 : 1,
        keyboardType: isNumber
            ? const TextInputType.numberWithOptions(decimal: true, signed: true)
            : multiline
            ? TextInputType.multiline
            : switch (schema.format) {
                'email' => TextInputType.emailAddress,
                'uri' || 'url' || 'iri' => TextInputType.url,
                _ => TextInputType.text,
              },
        decoration: _decoration(
          widget.form,
          widget.path,
          schema,
          required: widget.required,
          hint: hint,
          saysIssue: !unrepeated,
          suffix: isNumber
              ? widget.form.unitOf(path, schema, widget.hints)
              : null,
          suffixIcon: _sensitive
              ? Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    _RevealButton(
                      form: widget.form,
                      path: path,
                      revealed: _revealed,
                      onToggle: () => setState(() => _revealed = !_revealed),
                    ),
                    if (editable && held)
                      IconButton(
                        key: widget.form.keyAt('form-clear-', path),
                        tooltip: words.clearSecret,
                        icon: const Icon(Icons.backspace_outlined),
                        onPressed: () => model.clearSecret(path),
                      )
                    else if (editable && model.isSecretCleared(path))
                      IconButton(
                        key: widget.form.keyAt('form-keep-', path),
                        tooltip: words.keepSecret,
                        icon: const Icon(Icons.undo),
                        onPressed: () {
                          _controller.clear();
                          again?.clear();
                          model.keepSecret(path);
                        },
                      ),
                  ],
                )
              : kind != null && pick != null && editable
              ? IconButton(
                  key: widget.form.keyAt('form-pick-', path),
                  tooltip: switch (kind) {
                    PathKind.file => words.chooseFile,
                    PathKind.newFile => words.chooseNewFile,
                    PathKind.folder => words.chooseFolder,
                  },
                  icon: Icon(
                    kind == PathKind.folder
                        ? Icons.folder_open
                        : Icons.insert_drive_file_outlined,
                  ),
                  onPressed: () => unawaited(_pick(pick, kind)),
                )
              : null,
        ),
        onChanged: editable
            ? (text) => _sync.typed(model, () {
                if (_sensitive && text.isEmpty) {
                  again?.clear();
                  if (model.isSecretCleared(path) || !model.keepSecret(path)) {
                    model.remove(path);
                  }
                } else {
                  model.setText(path, text, at: schema);
                  if (again != null) {
                    model.compareTyped(path, text, again.text);
                  }
                }
              })
            : null,
        onSubmitted: multiline ? null : widget.form.submitted(path),
      ),
    );
    if (!_sensitive) return box;
    final first = _HeldHeard(
      held: held && !widget.form.bare ? hint : null,
      child: box,
    );
    if (again == null) return first;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        first,
        // One that is held and left alone is not typed once more.
        if (editable &&
            (_controller.text.isNotEmpty || !model.holds(path) || unrepeated))
          Padding(
            padding: const EdgeInsets.only(top: 12),
            child: _repeat(again, unrepeated),
          ),
      ],
    );
  }

  Widget _repeat(TextEditingController again, bool unrepeated) {
    final form = widget.form;
    final path = widget.path;
    final schema = widget.schema;
    return SecretBox(
      secret: true,
      copy: form.copySecret,
      builder: (menu, controls) => TextField(
        contextMenuBuilder: menu,
        selectionControls: controls,
        key: form.keyAt('form-again-', path),
        controller: again,
        obscureText: !_revealed,
        enableSuggestions: false,
        autocorrect: false,
        decoration: InputDecoration(
          labelText: form.words.again(form.titleOf(path, schema)),
          errorText: unrepeated && again.text.isNotEmpty
              ? form.words.notRepeated
              : null,
          errorMaxLines: 6,
          border: const OutlineInputBorder(),
        ),
        // A box drawn anew no longer has the first typing, which the model
        // holds.
        onChanged: (text) => form.model.compareTyped(
          path,
          _controller.text.isEmpty
              ? form.model.text(path) ?? ''
              : _controller.text,
          text,
        ),
        onSubmitted: form.submitted(path),
      ),
    );
  }
}

/// The eye of a secret's box: shows or hides what the box itself holds.
class _RevealButton extends StatelessWidget {
  const _RevealButton({
    required this.form,
    required this.path,
    required this.revealed,
    required this.onToggle,
  });

  final _FormContext form;
  final String path;
  final bool revealed;
  final VoidCallback onToggle;

  @override
  Widget build(BuildContext context) => IconButton(
    key: form.keyAt('form-reveal-', path),
    tooltip: revealed ? form.words.conceal : form.words.reveal,
    icon: Icon(revealed ? Icons.visibility_off : Icons.visibility),
    onPressed: onToggle,
  );
}

/// A secret that is only shown: masked, with a reveal and a copy.
class _SecretView extends StatefulWidget {
  const _SecretView(this.form, this.path, this.schema, this.hints);

  final _FormContext form;
  final String path;
  final FieldSchema schema;
  final FieldHints hints;

  @override
  State<_SecretView> createState() => _SecretViewState();
}

class _SecretViewState extends State<_SecretView> {
  var _revealed = false;
  final _controller = TextEditingController();

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final model = widget.form.model;
    final held = model.holds(widget.path);
    // The plaintext is read only to show it on a reveal: hidden, the box
    // holds a fixed mask.
    final shown = !held
        ? ''
        : _revealed
        ? model.text(widget.path) ?? ''
        : _mask;
    if (_controller.text != shown) _controller.text = shown;
    return SecretBox(
      secret: true,
      copy: widget.form.copySecret,
      builder: (menu, controls) => TextField(
        contextMenuBuilder: menu,
        selectionControls: controls,
        key: widget.form.keyAt('form-field-', widget.path),
        controller: _controller,
        readOnly: true,
        obscureText: !_revealed,
        enableSuggestions: false,
        autocorrect: false,
        decoration: _decoration(
          widget.form,
          widget.path,
          widget.schema,
          hint: !held
              ? widget.form.unsetOf(widget.path, widget.schema) ??
                    _defaultText(widget.form, widget.path, widget.schema) ??
                    widget.form.words.notSet
              : null,
          suffixIcon: !held
              ? null
              : Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    IconButton(
                      key: widget.form.keyAt('form-reveal-', widget.path),
                      tooltip: _revealed
                          ? widget.form.words.conceal
                          : widget.form.words.reveal,
                      icon: Icon(
                        _revealed ? Icons.visibility_off : Icons.visibility,
                      ),
                      onPressed: () => setState(() => _revealed = !_revealed),
                    ),
                    IconButton(
                      key: widget.form.keyAt('form-copy-', widget.path),
                      tooltip: widget.form.words.copy,
                      icon: const Icon(Icons.copy),
                      onPressed: () {
                        final text = model.text(widget.path) ?? '';
                        if (widget.form.copySecret case final copy?) {
                          unawaited(handOverSecret(copy, this.context, text));
                        } else {
                          Clipboard.setData(ClipboardData(text: text));
                        }
                      },
                    ),
                  ],
                ),
        ),
      ),
    );
  }
}

/// A number between its `minimum` and `maximum`, by a slider.
class _SliderControl extends StatelessWidget {
  const _SliderControl(
    this.form,
    this.path,
    this.schema,
    this.hints, {
    required this.required,
  });

  final _FormContext form;
  final String path;
  final FieldSchema schema;
  final FieldHints hints;
  final bool required;

  @override
  Widget build(BuildContext context) {
    final low = FieldSchema.boundToDouble(schema.minimum!);
    final high = FieldSchema.boundToDouble(schema.maximum!);
    final held = num.tryParse(form.model.text(path) ?? '');
    final fallback = schema.defaultValue;
    final shown = (held ?? (fallback is num ? fallback : low)).toDouble().clamp(
      low,
      high,
    );
    final steps = high - low;
    final whole = schema.isInteger;
    final unit = form.unitOf(path, schema, hints);
    final words = whole ? _wholeText(shown, schema) : shown.toStringAsFixed(2);
    final problem = form.problemAt(path);
    return _Titled(
      form: form,
      path: path,
      schema: schema,
      problem: problem,
      // The knob stands somewhere while nothing is held.
      required:
          !form.model.holds(path) &&
          needsFormInput(form.model, path, schema, required: required),
      children: [
        Row(
          children: [
            Expanded(
              child: Slider(
                key: form.keyAt('form-field-', path),
                min: low,
                max: high,
                divisions: whole && steps <= 1000 ? steps.round() : null,
                value: shown,
                label: unit == null ? words : '$words $unit',
                onChanged: form.canEdit(path, schema)
                    ? (value) => form.model.setText(
                        path,
                        whole ? _wholeText(value, schema) : '$value',
                        at: schema,
                      )
                    : null,
              ),
            ),
            Text(unit == null ? words : '$words $unit'),
          ],
        ),
      ],
    );
  }
}

/// A slider's position as the exact whole number it stands for, within the
/// field's bounds: a double cannot name every integer past 2^53, and its
/// `round()` is not exact past 2^63.
String _wholeText(double value, FieldSchema schema) {
  var whole = BigInt.from(value.roundToDouble());
  final low = schema.minimumWhole;
  final high = schema.maximumWhole;
  if (low != null && whole < low) whole = low;
  if (high != null && whole > high) whole = high;
  return whole.toString();
}

class _Switch extends StatelessWidget {
  const _Switch(this.form, this.path, this.schema, {required this.checkbox});

  final _FormContext form;
  final String path;
  final FieldSchema schema;
  final bool checkbox;

  @override
  Widget build(BuildContext context) {
    final on = form.isOn(path, schema);
    final problem = form.problemAt(path);
    final locked = form.switchLocked(path, on: on);
    final editable = form.canEdit(path, schema) && locked == null;
    final theme = Theme.of(context);
    final size = _tileSubtitleSize(context);
    final help = form.helpOf(path, schema);
    final subtitle = problem != null
        ? Text(
            problem,
            style: TextStyle(color: theme.colorScheme.error)
                .merge(_tileSubtitleSize(context, problem: true)),
          )
        : locked != null
        ? form.prose(
            context,
            locked,
            TextStyle(color: theme.disabledColor).merge(size),
          )
        : help.isEmpty
        ? null
        : form.prose(context, help, size);
    void set(bool? value) => form.model.setValue(path, value == true);
    if (form.bare) {
      final Widget bare = checkbox
          ? Checkbox(value: on, onChanged: editable ? set : null)
          : Switch(value: on, onChanged: editable ? set : null);
      final toggle = form.toggleOf(path, schema);
      // The whole place answers a press, as wide as a frame gives it: that
      // is the place a screen reader is told, whatever the switch draws.
      return MouseRegion(
        key: form.keyAt('form-field-', path),
        cursor: toggle == null ? MouseCursor.defer : SystemMouseCursors.click,
        child: GestureDetector(
          behavior: HitTestBehavior.opaque,
          excludeFromSemantics: true,
          onTap: toggle,
          child: Align(
            alignment: AlignmentDirectional.centerStart,
            child: locked == null
                ? bare
                : Tooltip(message: FormProse.plain(locked), child: bare),
          ),
        ),
      );
    }
    final Widget tile = checkbox
        ? CheckboxListTile(
            key: form.keyAt('form-field-', path),
            contentPadding: EdgeInsets.zero,
            controlAffinity: ListTileControlAffinity.leading,
            title: Text(form.titleOf(path, schema)),
            subtitle: subtitle,
            value: on,
            onChanged: editable ? set : null,
          )
        : SwitchListTile(
            key: form.keyAt('form-field-', path),
            contentPadding: EdgeInsets.zero,
            title: Text(form.titleOf(path, schema)),
            subtitle: subtitle,
            value: on,
            onChanged: editable ? set : null,
          );
    return locked == null
        ? tile
        : Tooltip(message: FormProse.plain(locked), child: tile);
  }
}

/// The size of a switch's or a checkbox's subtitle, that of the text under a
/// box; `null` where the app's tile theme styles subtitles. Only the size: the
/// colors stay the tile's.
TextStyle? _tileSubtitleSize(BuildContext context, {bool problem = false}) {
  if (ListTileTheme.of(context).subtitleTextStyle != null) return null;
  final boxes = InputDecorationTheme.of(context);
  final own = WidgetStateProperty.resolveAs(
    problem ? boxes.errorStyle : boxes.helperStyle,
    const <WidgetState>{},
  );
  return TextStyle(
    fontSize: own?.fontSize ?? Theme.of(context).textTheme.bodySmall!.fontSize,
  );
}

/// The position of what [path] holds among [values], or `null`.
int? _heldIndex(Object? held, List<Object?> values) {
  if (held is guatiao.Absent) return null;
  for (var at = 0; at < values.length; at++) {
    if (values[at] == held) return at;
  }
  return null;
}

/// One of a closed set of values (`enum`, `const`, a `oneOf` of `const`s),
/// as a dropdown.
class _Choice extends StatelessWidget {
  const _Choice(
    this.form,
    this.path,
    this.schema,
    this.required, {
    this.values,
    this.labelOf,
    this.secret = false,
  });

  final _FormContext form;
  final String path;
  final FieldSchema schema;
  final bool required;

  /// The values offered, when not the schema's own choices.
  final List<Object?>? values;

  /// How a value is shown, when not by the schema's labels.
  final String Function(Object? value)? labelOf;
  final bool secret;

  @override
  Widget build(BuildContext context) {
    final values = [...?this.values ?? schema.choices];
    final offered = values.length;
    final held = form.model.read(path);
    var current = _heldIndex(held, values);
    if (current == null && held is! guatiao.Absent) {
      values.add(held);
      current = values.length - 1;
    }
    final heldReason = current == null
        ? null
        : form.choiceReason(path, values[current]);
    final editable = form.canEdit(path, schema) && heldReason == null;
    String label(int at) {
      final shown =
          labelOf?.call(values[at]) ??
          form.choiceLabel(path, schema, values[at]);
      // A held value not offered stays, marked as such.
      return at < offered ? shown : form.words.notOffered(shown);
    }

    String? detail(int at) =>
        labelOf == null ? form.choiceDetail(path, schema, values[at]) : null;

    String unchosen() =>
        form.unsetOf(path, schema) ??
        _defaultText(
          form,
          path,
          schema,
          secret: secret,
          choiceLabel:
              labelOf ?? (value) => form.choiceLabel(path, schema, value),
        ) ??
        form.words.notSet;
    final dropdown = DropdownButtonFormField<int>(
      onTap: form.leaveAddBox,
      key: form.keyAt('form-field-', path),
      isExpanded: true,
      isDense: false,
      itemHeight: null,
      initialValue: current ?? (required ? null : -1),
      decoration: _decoration(form, path, schema, required: required),
      selectedItemBuilder: (context) => _closedOn(
        context,
        {
          if (!required) -1: unchosen(),
          for (var at = 0; at < values.length; at++) at: label(at),
        },
        empty: -1,
        enabled: editable,
      ),
      items: [
        if (!required)
          DropdownMenuItem(
            value: -1,
            child: _inMenu(form, (_) => Text(unchosen())),
          ),
        for (var at = 0; at < values.length; at++)
          () {
            final reason = form.choiceReason(path, values[at]);
            return DropdownMenuItem(
              value: at,
              enabled: reason == null,
              child: _inMenu(
                form,
                (context) =>
                    _option(form, context, label(at), reason, detail(at)),
              ),
            );
          }(),
      ],
      onChanged: editable
          ? (at) {
              if (at == null || at < 0) {
                form.model.remove(path);
              } else {
                form.model.setValue(path, values[at]);
              }
            }
          : null,
    );
    if (heldReason == null) return dropdown;
    return Tooltip(
      message: heldReason,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          dropdown,
          Padding(
            padding: const EdgeInsets.only(top: 4, left: 12),
            child: Text(
              heldReason,
              style: Theme.of(context).textTheme.bodySmall
                  ?.copyWith(color: Theme.of(context).disabledColor),
            ),
          ),
        ],
      ),
    );
  }
}

/// One of a closed set of values, as radio buttons (`widget: radio`).
class _RadioChoice extends StatelessWidget {
  const _RadioChoice(
    this.form,
    this.path,
    this.schema,
    this.required, {
    required this.secret,
  });

  final _FormContext form;
  final String path;
  final FieldSchema schema;
  final bool required;
  final bool secret;

  @override
  Widget build(BuildContext context) {
    final values = [...schema.choices!];
    final offered = values.length;
    final held = form.model.read(path);
    var current = _heldIndex(held, values);
    if (current == null && held is! guatiao.Absent) {
      values.add(held);
      current = values.length - 1;
    }
    final heldReason = current == null
        ? null
        : form.choiceReason(path, values[current]);
    final editable = form.canEdit(path, schema) && heldReason == null;
    String label(int at) {
      final shown = form.choiceLabel(path, schema, values[at]);
      return at < offered ? shown : form.words.notOffered(shown);
    }

    final unset = form.unsetOf(path, schema);
    // The choice that stands while nothing is held: its own row says so, and
    // no row for nothing is drawn. Not where the app names that state with a
    // word of its own, nor for a secret, whose default is not told.
    final standing = schema.hasDefault && unset == null && !secret
        ? _heldIndex(schema.defaultValue, schema.choices!)
        : null;

    return _Titled(
      key: form.keyAt('form-field-', path),
      form: form,
      path: path,
      schema: schema,
      problem: form.problemAt(path),
      required:
          current == null &&
          needsFormInput(form.model, path, schema, required: required),
      children: [
        RadioGroup<int>(
          groupValue: current ?? standing ?? -1,
          onChanged: (at) {
            if (!editable) return;
            if (at == null || at < 0 || at == standing) {
              form.model.remove(path);
            } else {
              form.model.setValue(path, values[at]);
            }
          },
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              if (!required && standing == null)
                RadioListTile<int>(
                  key: form.keyAt('form-choice-', path, '-none'),
                  value: -1,
                  enabled: editable,
                  dense: true,
                  contentPadding: EdgeInsets.zero,
                  title: Text(
                    unset ??
                        _defaultText(
                          form,
                          path,
                          schema,
                          secret: secret,
                          choiceLabel: (value) =>
                              form.choiceLabel(path, schema, value),
                        ) ??
                        form.words.notSet,
                  ),
                ),
              for (var at = 0; at < values.length; at++)
                () {
                  final reason = form.choiceReason(path, values[at]);
                  final tile = RadioListTile<int>(
                    key: form.keyAt('form-choice-', path, '-$at'),
                    value: at,
                    enabled: editable && reason == null,
                    dense: true,
                    contentPadding: EdgeInsets.zero,
                    title: Text(
                      at == standing
                          ? form.words.defaultChoice(label(at))
                          : label(at),
                    ),
                    subtitle: _under(
                      reason == null ? null : form.prose(context, reason, null),
                      form.choiceDetail(path, schema, values[at]),
                    ),
                  );
                  if (reason == null) return tile;
                  final greyed = Tooltip(
                    message: FormProse.plain(reason),
                    child: tile,
                  );
                  // A group lets Tab reach its chosen button alone, which here
                  // takes no focus: it is shown chosen in a group of its own,
                  // so Tab reaches the others.
                  return current == null && at == standing
                      ? RadioGroup<int>(
                          groupValue: at,
                          onChanged: (_) {},
                          child: greyed,
                        )
                      : greyed;
                }(),
            ],
          ),
        ),
      ],
    );
  }
}

/// A field that names something from a list the app supplies, or that
/// the schema offers (`examples`): a choice when the list is complete, a
/// box with suggestions when it cannot be.
class _Picker extends StatefulWidget {
  const _Picker(
    this.form,
    this.path,
    this.schema,
    this.choices,
    this.required, {
    required this.hints,
    required this.secret,
  });

  final _FormContext form;
  final String path;
  final FieldSchema schema;
  final FieldChoices choices;
  final bool required;
  final FieldHints hints;
  final bool secret;

  @override
  State<_Picker> createState() => _PickerState();
}

class _PickerState extends State<_Picker> {
  // Made as the control appears, box or none: `dispose` may run once the
  // model is closed, which nothing made only then could read.
  late final TextEditingController _controller;
  late final _sync = _TextSync(_controller, _held);
  final _focus = FocusNode();
  final _offer = _OfferNode();

  /// On what draws the suggestions: in the tree while they are on screen.
  final _drawn = GlobalKey();

  /// The suggestions drawn, which of them OK picks, and what picks one.
  var _offers = const <String>[];
  var _highlighted = 0;
  ValueChanged<String>? _pick;

  String _held() => widget.form.model.text(widget.path) ?? '';

  @override
  void initState() {
    super.initState();
    _controller = TextEditingController(text: _held());
    _focus.addListener(_focusChanged);
  }

  @override
  void dispose() {
    _focus.dispose();
    _offer.dispose();
    _controller.dispose();
    super.dispose();
  }

  void _focusChanged() {
    // Tab comes to a box to fill it in; an arrow may be on its way past.
    _offer.open =
        _focus.hasFocus &&
        (_offer.open ||
            HardwareKeyboard.instance.isLogicalKeyPressed(
              LogicalKeyboardKey.tab,
            ));
  }

  KeyEventResult _onKey(FocusNode _, KeyEvent event) {
    if (event is! KeyDownEvent) return KeyEventResult.ignored;
    final key = event.logicalKey;
    final ok =
        key == LogicalKeyboardKey.select ||
        key == LogicalKeyboardKey.gameButtonA;
    if (!_offer.open || _drawn.currentContext == null) {
      // Not taken: OK may begin the typing too.
      if (ok) _offer.open = true;
      return KeyEventResult.ignored;
    }
    if (ok) {
      _pick?.call(_offers[_highlighted]);
      return KeyEventResult.handled;
    }
    if (key == LogicalKeyboardKey.escape ||
        (key == LogicalKeyboardKey.arrowUp && _highlighted == 0)) {
      _offer.open = false;
      return KeyEventResult.handled;
    }
    return KeyEventResult.ignored;
  }

  @override
  Widget build(BuildContext context) {
    final form = widget.form;
    final path = widget.path;
    final schema = widget.schema;
    final choices = widget.choices;
    final stored = form.model.text(path);
    final editable = form.canEdit(path, schema);
    // What is held, not what was typed and refused.
    final held = form.model.read(path);
    final heldReason = held is String ? form.choiceReason(path, held) : null;
    final offered = {...choices.values, ...?schema.suggestions};
    String label(String value) {
      final shown =
          choices.labels[value] ??
          (schema.suggestions?.contains(value) ?? false
              ? form.choiceLabel(path, schema, value)
              : value);
      // A held value not offered stays, marked as such.
      return offered.contains(value) ? shown : form.words.notOffered(shown);
    }

    Widget option(BuildContext context, String value) => _option(
      form,
      context,
      label(value),
      form.choiceReason(path, value),
      choices.details[value],
    );

    if (!choices.open) {
      final values = <String>[
        ...{...offered, ?stored}..remove(''),
      ];
      String none() =>
          form.unsetOf(path, schema) ??
          _defaultText(form, path, schema, secret: widget.secret) ??
          form.words.none;
      return DropdownButtonFormField<String>(
        onTap: form.leaveAddBox,
        key: form.keyAt('form-field-', path),
        isExpanded: true,
        isDense: false,
        itemHeight: null,
        initialValue: stored ?? '',
        decoration: _decoration(form, path, schema, required: widget.required),
        selectedItemBuilder: (context) => _closedOn(
          context,
          {'': none(), for (final value in values) value: label(value)},
          empty: '',
          enabled: editable && heldReason == null,
        ),
        items: [
          DropdownMenuItem(
            value: '',
            child: _inMenu(form, (_) => Text(none())),
          ),
          for (final value in values)
            DropdownMenuItem(
              value: value,
              enabled: form.choiceReason(path, value) == null,
              child: _inMenu(form, (context) => option(context, value)),
            ),
        ],
        onChanged: editable && heldReason == null
            ? (value) => form.model.setText(path, value, at: schema)
            : null,
      );
    }
    return Autocomplete<String>(
      key: form.keyAt('form-field-', path),
      textEditingController: _controller,
      focusNode: _offer,
      optionsBuilder: (value) {
        // Nothing is offered where nothing may be picked.
        if (!editable || heldReason != null) return const <String>[];
        final text = value.text.toLowerCase();
        return choices.values.where(
          (choice) =>
              form.choiceReason(path, choice) == null &&
              (choice.toLowerCase().contains(text) ||
                  (choices.labels[choice]?.toLowerCase().contains(text) ??
                      false)),
        );
      },
      displayStringForOption: (value) => value,
      onSelected: editable && heldReason == null
          ? (value) => form.model.setText(path, value, at: schema)
          : null,
      optionsViewBuilder: (context, onSelected, options) {
        void pick(String value) {
          onSelected(value);
          _offer.open = false;
        }

        _offers = options.toList();
        _highlighted = math.min(
          AutocompleteHighlightedOption.of(context),
          math.max(0, _offers.length - 1),
        );
        _pick = pick;
        return _Offers(
          key: _drawn,
          options: _offers,
          highlighted: _highlighted,
          choices: choices,
          onSelected: pick,
        );
      },
      fieldViewBuilder: (context, controller, _, onSubmitted) =>
          ValueListenableBuilder<TextEditingValue>(
            valueListenable: controller,
            builder: (context, typed, _) {
              // The box follows a value the app sets, not what is typed.
              _sync.sync();
              final refused = form.choiceReason(path, typed.text);
              final hint = _boxHint(
                form,
                path,
                schema,
                widget.hints,
                secret: widget.secret,
              );
              return Focus(
                canRequestFocus: false,
                skipTraversal: true,
                includeSemantics: false,
                onKeyEvent: _onKey,
                child: SecretBox(
                  secret: widget.secret,
                  copy: widget.secret ? form.copySecret : null,
                  builder: (menu, controls) => TextField(
                    contextMenuBuilder: menu,
                    selectionControls: controls,
                    enableSuggestions: !widget.secret,
                    autocorrect: !widget.secret,
                    controller: controller,
                    focusNode: _focus,
                    onTap: () => _offer.open = true,
                    enabled:
                        form.enabled && form.unavailableReason(path) == null,
                    readOnly: schema.readOnly || heldReason != null,
                    decoration: refused == null || form.bare
                        ? _decoration(
                            form,
                            path,
                            schema,
                            required: widget.required,
                            hint: hint,
                          )
                        : _decoration(
                            form,
                            path,
                            schema,
                            required: widget.required,
                            hint: hint,
                          ).copyWith(
                            errorText: _alsoRefused(
                              form.problemAt(path),
                              refused,
                            ),
                          ),
                    // A held unavailable choice is locked, and an unavailable
                    // one typed in is not taken.
                    onChanged: editable && heldReason == null
                        ? (text) {
                            _offer.open = true;
                            _sync.typed(form.model, () {
                              final reason = form.choiceReason(path, text);
                              if (reason == null) {
                                form.model.setText(path, text, at: schema);
                              } else {
                                form.model.refuse(path, text, reason);
                              }
                            });
                          }
                        : null,
                    onSubmitted: (text) {
                      onSubmitted();
                      form.submitted(path)?.call(text);
                    },
                  ),
                ),
              );
            },
          ),
    );
  }
}

/// [problem] and then [refused], the reason a typed choice is not taken,
/// unless [problem] says it already.
String _alsoRefused(String? problem, String refused) {
  if (problem == null) return refused;
  return problem.split('\n').contains(refused) ? problem : '$problem\n$refused';
}

/// A number, or a word that takes its place, such as no limit at all.
class _NumberOrWord extends StatefulWidget {
  const _NumberOrWord(this.form, this.path, this.schema, this.hints);

  final _FormContext form;
  final String path;
  final FieldSchema schema;
  final FieldHints hints;

  @override
  State<_NumberOrWord> createState() => _NumberOrWordState();
}

class _NumberOrWordState extends State<_NumberOrWord> {
  late final Object? _word = widget.schema.wordArm!.choices!.first;
  late final TextEditingController _controller;
  late final _sync = _TextSync(_controller, _boxText);

  /// Whether the field takes the word: it holds it, or holds `null` where
  /// the schema's default is the word, `null` being a key not given.
  bool _lifted() {
    final held = widget.form.model.read(widget.path);
    return held == _word ||
        (held == null && widget.schema.defaultValue == _word);
  }

  /// What the number box shows: nothing for the word or for `null`.
  String _boxText() {
    final held = widget.form.model.read(widget.path);
    if (held == null || held == _word) return '';
    return widget.form.model.text(widget.path) ?? '';
  }

  // The box's text is read as the control appears: `dispose` may run once
  // the model is closed.
  @override
  void initState() {
    super.initState();
    _controller = TextEditingController(text: _boxText());
  }

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final model = widget.form.model;
    final schema = widget.schema;
    final lifted = _lifted();
    final editable = widget.form.canEdit(widget.path, schema);
    // The word is a choice like any other: held unavailable, it is
    // locked; unavailable, it is not newly chosen.
    final wordReason = widget.form.choiceReason(widget.path, _word);
    final subtitle = _under(
      wordReason == null ? null : Text(wordReason),
      widget.form.choiceDetail(widget.path, schema, _word),
    );
    _sync.sync();
    final secret = schema.sensitive || widget.hints.masks;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        SecretBox(
          secret: secret,
          copy: secret ? widget.form.copySecret : null,
          builder: (menu, controls) => TextField(
            contextMenuBuilder: menu,
            selectionControls: controls,
            enableSuggestions: !secret,
            autocorrect: !secret,
            key: widget.form.keyAt('form-field-', widget.path),
            controller: _controller,
            enabled: editable && !lifted,
            keyboardType: const TextInputType.numberWithOptions(decimal: true),
            decoration: _decoration(
              widget.form,
              widget.path,
              schema,
              // With the word chosen the box stands for nothing.
              hint: lifted
                  ? null
                  : _boxHint(
                      widget.form,
                      widget.path,
                      schema,
                      widget.hints,
                      secret: secret,
                    ),
              suffix: widget.form.unitOf(widget.path, schema, widget.hints),
            ),
            onSubmitted: widget.form.submitted(widget.path),
            onChanged: (text) => _sync.typed(model, () {
              // A word typed in is the choice it names: one the person lacks
              // is not taken.
              final reason = widget.form.choiceReason(widget.path, text.trim());
              if (reason != null) {
                model.refuse(widget.path, text, reason);
              } else {
                model.setText(widget.path, text, at: schema);
              }
            }),
          ),
        ),
        CheckboxListTile(
          key: widget.form.keyAt('form-word-', widget.path),
          contentPadding: EdgeInsets.zero,
          controlAffinity: ListTileControlAffinity.leading,
          dense: true,
          title: Text(widget.form.choiceLabel(widget.path, schema, _word)),
          subtitle: subtitle == null
              ? null
              : DefaultTextStyle.merge(
                  style: _tileSubtitleSize(context),
                  child: subtitle,
                ),
          value: lifted,
          onChanged: editable && wordReason == null
              ? (value) => value == true
                    ? model.setValue(widget.path, _word)
                    : model.setText(widget.path, _controller.text, at: schema)
              : null,
        ),
      ],
    );
  }
}

/// One of several kinds (`anyOf`): a few words, or a group of fields of
/// its own.
class _ArmChoice extends StatelessWidget {
  const _ArmChoice(this.form, this.path, this.schema);

  final _FormContext form;
  final String path;
  final FieldSchema schema;

  static const _memberValue = '\u0000members';

  @override
  Widget build(BuildContext context) {
    final model = form.model;
    final member = schema.memberArm!;
    final words = [
      for (final word in schema.wordArm?.choices ?? const <Object?>[])
        if (word is String) word,
    ];
    final usesMembers = model.usesMemberArm(path);
    final current = usesMembers ? _memberValue : model.text(path) ?? '';
    final heldReason = usesMembers ? null : form.choiceReason(path, current);
    String memberLabel() =>
        form.words.armOf(path, form.fieldPath(path), schema, null) ??
        (member.title.isEmpty ? form.words.custom : member.title);
    String unchosen() => form.unsetOf(path, schema) ?? form.words.byDefault;
    String label(String word) => form.choiceLabel(path, schema, word);
    // What is held but not offered (a word the schema does not list, a
    // number) is listed too, so the box can show it.
    final unlisted =
        current.isEmpty || current == _memberValue || words.contains(current)
        ? null
        : current;
    // Switching arms drops what is under the fields, so it waits while
    // something under them is unavailable.
    final dropsLocked = usesMembers ? form.unavailableUnder(path) : null;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        DropdownButtonFormField<String>(
          onTap: form.leaveAddBox,
          key: form.keyAt('form-field-', path),
          isExpanded: true,
          isDense: false,
          itemHeight: null,
          initialValue: current,
          decoration: _decoration(form, path, schema),
          selectedItemBuilder: (context) => _closedOn(
            context,
            {
              '': unchosen(),
              for (final word in words) word: label(word),
              ?unlisted: unlisted,
              _memberValue: memberLabel(),
            },
            empty: '',
            enabled:
                form.canEdit(path, schema) &&
                heldReason == null &&
                dropsLocked == null,
          ),
          items: [
            DropdownMenuItem(
              value: '',
              child: _inMenu(form, (_) => Text(unchosen())),
            ),
            for (final word in words)
              DropdownMenuItem(
                value: word,
                enabled: form.choiceReason(path, word) == null,
                child: _inMenu(
                  form,
                  (context) => _option(
                    form,
                    context,
                    label(word),
                    form.choiceReason(path, word),
                    form.choiceDetail(path, schema, word),
                  ),
                ),
              ),
            if (unlisted != null)
              DropdownMenuItem(
                value: unlisted,
                child: _inMenu(form, (_) => Text(unlisted)),
              ),
            DropdownMenuItem(
              value: _memberValue,
              child: _inMenu(form, (_) => Text(memberLabel())),
            ),
          ],
          onChanged:
              form.canEdit(path, schema) &&
                  heldReason == null &&
                  dropsLocked == null
              ? (value) =>
                    model.chooseArm(path, value == _memberValue ? null : value)
              : null,
        ),
        if (dropsLocked != null)
          Padding(
            padding: const EdgeInsets.only(top: 4, left: 12),
            child: Text(
              dropsLocked,
              style: Theme.of(context).textTheme.bodySmall
                  ?.copyWith(color: Theme.of(context).disabledColor),
            ),
          ),
        if (usesMembers)
          Padding(
            padding: const EdgeInsets.only(top: 12),
            child: _Fields(form: form, path: path, schema: member),
          ),
      ],
    );
  }
}

/// A tagged variant (`x-variant-tag` and `oneOf`): which arm, then that
/// arm's fields.
class _VariantChoice extends StatelessWidget {
  const _VariantChoice(this.control, this.form);

  final _Control control;
  final _FormContext form;

  /// The controls of the shown fields of [arm], which [control]'s field
  /// holds, by key, in the arm's order.
  static List<(String, _Control)> armFields(
    _FormContext form,
    _Control control,
    VariantArm arm,
  ) {
    final model = form.model;
    final path = control.path;
    final fields = <(String, _Control)>[];
    for (final key in arm.memberKeys) {
      final relative = memberPath(control.relativeKey, key);
      if (!model.isVisible(control.scopePath, relative, control.scopeSchema)) {
        continue;
      }
      fields.add((
        key,
        _Control(
          key: ValueKey(
            'form-control-$key:${firstDeclaring(control.schema, arm, key)}',
          ),
          form: form,
          scopePath: control.scopePath,
          scopeSchema: control.scopeSchema,
          relativeKey: relative,
          path: memberPath(path, key),
          schema: arm.schema.member(key)!,
          hints: model.hints(control.scopePath, relative, control.scopeSchema),
          required: armRequiredAt(model, path, arm, key),
        ),
      ));
    }
    return fields;
  }

  @override
  Widget build(BuildContext context) {
    final path = control.path;
    final schema = control.schema;
    final model = form.model;
    final arms = schema.variantArms;
    final name = model.variantName(path, schema);
    final at = arms.indexWhere((arm) => arm.name == name);
    final current = at < 0 ? null : at;
    final heldReason = current == null
        ? null
        : form.choiceReason(path, arms[current].name);
    final editable = form.canEdit(path, schema) && heldReason == null;
    String unchosen() => form.unsetOf(path, schema) ?? form.words.notSet;
    String label(int i) =>
        form.words.armOf(path, form.fieldPath(path), schema, arms[i].name) ??
        arms[i].label;
    // A new arm drops the fields it does not declare, so the choice waits
    // while something under the variant is unavailable.
    final dropsLocked = form.unavailableUnder(path);
    final fields = <Widget>[
      if (current != null && !control.choiceOnly)
        for (final (_, field) in armFields(form, control, arms[current])) field,
    ];
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        DropdownButtonFormField<int>(
          onTap: form.leaveAddBox,
          key: form.keyAt('form-field-', path),
          isExpanded: true,
          isDense: false,
          itemHeight: null,
          initialValue: current ?? (control.required ? null : -1),
          decoration: _decoration(
            form,
            path,
            schema,
            required: control.required,
          ),
          selectedItemBuilder: (context) => _closedOn(
            context,
            {
              if (!control.required) -1: unchosen(),
              for (var i = 0; i < arms.length; i++) i: label(i),
            },
            empty: -1,
            enabled: editable && dropsLocked == null,
          ),
          items: [
            if (!control.required)
              DropdownMenuItem(
                value: -1,
                child: _inMenu(form, (_) => Text(unchosen())),
              ),
            for (var i = 0; i < arms.length; i++)
              DropdownMenuItem(
                value: i,
                enabled: form.choiceReason(path, arms[i].name) == null,
                child: _inMenu(
                  form,
                  (context) => _choiceLabel(
                    form,
                    context,
                    label(i),
                    form.choiceReason(path, arms[i].name),
                  ),
                ),
              ),
          ],
          onChanged: editable && dropsLocked == null
              ? (i) => model.chooseVariant(
                  path,
                  schema,
                  i == null || i < 0 ? null : arms[i].name,
                )
              : null,
        ),
        if ((heldReason ?? dropsLocked) case final reason?)
          Padding(
            padding: const EdgeInsets.only(top: 4, left: 12),
            child: form.prose(
              context,
              reason,
              Theme.of(context).textTheme.bodySmall
                  ?.copyWith(color: Theme.of(context).disabledColor),
            ),
          ),
        if (fields.isNotEmpty)
          Padding(
            padding: const EdgeInsets.only(top: 12, left: 12),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: fields,
            ),
          ),
      ],
    );
  }
}

/// A field with members of its own, inline.
class _Group extends StatelessWidget {
  const _Group(this.form, this.path, this.schema);

  final _FormContext form;
  final String path;
  final FieldSchema schema;

  @override
  Widget build(BuildContext context) => _Titled(
    key: form.keyAt('form-field-', path),
    form: form,
    path: path,
    schema: schema,
    problem: form.problemAt(path),
    children: [
      DecoratedBox(
        decoration: BoxDecoration(
          border: Border(
            left: BorderSide(color: Theme.of(context).dividerColor, width: 2),
          ),
        ),
        child: Padding(
          padding: const EdgeInsets.only(left: 12),
          child: _Fields(form: form, path: path, schema: schema),
        ),
      ),
    ],
  );
}

/// A field whose schema is its part's: the part's fields under the field's
/// title, a new set of controls for each id.
class _PartControl extends StatelessWidget {
  const _PartControl(this.form, this.path, this.schema, this.part, this.own);

  final _FormContext form;
  final String path;

  /// The field's schema, as its holder declares it.
  final FieldSchema schema;
  final FormPart part;

  /// The part's schema, while it is ready.
  final FieldSchema? own;

  @override
  Widget build(BuildContext context) {
    final own = this.own;
    return KeyedSubtree(
      key: form.keyAt('form-part-', path, '#${part.id}'),
      child: _Titled(
        key: form.keyAt('form-field-', path),
        form: form,
        path: path,
        schema: schema,
        problem: form.problemAt(path),
        children: [
          if (part case FormPartPending())
            Text(
              form.words.partPending,
              key: form.keyAt('form-part-pending-', path),
              style: Theme.of(context).textTheme.bodySmall,
            ),
          if (part case FormPartUnknown(:final why))
            Text(
              why,
              key: form.keyAt('form-part-unknown-', path),
              style: Theme.of(context).textTheme.bodySmall,
            ),
          if (own != null && form.untitled(path))
            _Fields(form: form, path: path, schema: own)
          else if (own != null)
            DecoratedBox(
              decoration: BoxDecoration(
                border: Border(
                  left: BorderSide(
                    color: Theme.of(context).dividerColor,
                    width: 2,
                  ),
                ),
              ),
              child: Padding(
                padding: const EdgeInsets.only(left: 12),
                child: _Fields(form: form, path: path, schema: own),
              ),
            ),
        ],
      ),
    );
  }
}

/// A field with members of its own, in a window of its own
/// (`widget: dialog`).
class _DialogGroup extends StatefulWidget {
  const _DialogGroup(this.form, this.path, this.schema);

  final _FormContext form;
  final String path;
  final FieldSchema schema;

  @override
  State<_DialogGroup> createState() => _DialogGroupState();
}

class _DialogGroupState extends State<_DialogGroup> {
  var _open = false;

  @override
  void initState() {
    super.initState();
    widget.form.seeking.addListener(_seek);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) _seek();
    });
  }

  @override
  void dispose() {
    widget.form.seeking.removeListener(_seek);
    super.dispose();
  }

  /// Opens for a field inside; the group itself is at the button.
  void _seek() {
    final sought = widget.form.seeking.value;
    if (sought != null &&
        sought != widget.path &&
        isAtOrUnder(sought, widget.path)) {
      _show();
    }
  }

  void _show() {
    if (_open) return;
    _open = true;
    final form = widget.form;
    final path = widget.path;
    final schema = widget.schema;
    form.leaveAddBox();
    final shown = showDialog<void>(
      context: context,
      // Above the dialog: what is under it is measured, which a
      // `LayoutBuilder` cannot be.
      builder: (_) => _Reworded(
        form,
        (context) => AlertDialog(
          title: Text(form.titleOf(path, schema)),
          content: SingleChildScrollView(
            child: ListenableBuilder(
              listenable: form.model,
              builder: (context, _) => ValueListenableBuilder(
                valueListenable: form.seeking,
                builder: (context, _, _) => _LeftOut(
                  child: _Fields(form: form, path: path, schema: schema),
                ),
              ),
            ),
          ),
          actions: [
            TextButton(
              key: form.keyAt('form-close-', path),
              onPressed: () => Navigator.of(context).pop(),
              child: Text(form.words.close),
            ),
          ],
        ),
      ),
    );
    unawaited(shown.whenComplete(() => _open = false));
  }

  @override
  Widget build(BuildContext context) {
    final form = widget.form;
    final path = widget.path;
    final schema = widget.schema;
    final problem = form.problemAt(path);
    final theme = Theme.of(context);
    final open = TextButton(
      key: form.keyAt('form-open-', path),
      onPressed: _show,
      child: Text(
        form.canEdit(path, schema) ? form.words.edit : form.words.view,
      ),
    );
    if (form.bare) {
      return Align(
        key: form.keyAt('form-field-', path),
        alignment: AlignmentDirectional.centerStart,
        child: open,
      );
    }
    return ListTile(
      key: form.keyAt('form-field-', path),
      contentPadding: EdgeInsets.zero,
      title: Text(form.titleOf(path, schema)),
      subtitle: problem != null
          ? Text(problem, style: TextStyle(color: theme.colorScheme.error))
          : form.helpOf(path, schema).isEmpty
          ? null
          : form.prose(context, form.helpOf(path, schema), null),
      trailing: open,
    );
  }
}

/// Bytes (`{"type": "bytes"}`): their length and media type, filled and
/// saved through the app's callbacks.
class _BytesControl extends StatelessWidget {
  const _BytesControl(this.form, this.path, this.schema, this.required);

  final _FormContext form;
  final String path;
  final FieldSchema schema;
  final bool required;

  @override
  Widget build(BuildContext context) {
    final secret = schema.sensitive;
    // A secret's bytes are copied out of the value only to hand them to
    // the save callback.
    final present = form.model.holds(path);
    final held = secret || !present ? null : form.model.read(path);
    final bytes = held is Uint8List ? held : null;
    final media =
        form.textOf(path, schema)?.mediaType ?? schema.contentMediaType;
    final editable = form.canEdit(path, schema);
    final pick = form.onPickBytes;
    final save = form.onSaveBytes;
    final words = form.words;
    final size = !present
        ? form.unsetOf(path, schema) ?? words.empty
        : secret
        ? words.held
        : words.bytes(bytes?.length ?? 0);
    return _Titled(
      key: form.keyAt('form-field-', path),
      form: form,
      path: path,
      schema: schema,
      problem: form.problemAt(path),
      required:
          !present &&
          needsFormInput(form.model, path, schema, required: required),
      children: [
        Wrap(
          spacing: 8,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            Text(size, key: form.keyAt('form-size-', path)),
            if (media != null)
              Text(media, style: Theme.of(context).textTheme.bodySmall),
            if (pick != null)
              TextButton.icon(
                key: form.keyAt('form-pick-', path),
                onPressed: editable
                    ? () async {
                        final chosen = await pick(path, schema);
                        if (chosen != null) {
                          form.model.setValue(path, chosen);
                        }
                      }
                    : null,
                icon: const Icon(Icons.upload_file),
                label: Text(words.choose),
              ),
            if (save != null && present)
              TextButton.icon(
                key: form.keyAt('form-save-', path),
                onPressed: () {
                  final now = form.model.read(path);
                  if (now is Uint8List) save(path, now, schema);
                },
                icon: const Icon(Icons.download),
                label: Text(words.save),
              ),
            if (present && editable)
              TextButton.icon(
                key: form.keyAt('form-clear-', path),
                onPressed: () => form.model.remove(path),
                icon: const Icon(Icons.clear),
                label: Text(words.clear),
              ),
          ],
        ),
      ],
    );
  }
}

/// Whether another route lies over [route], in its navigator or in one around
/// it. A route that was popped is not covered.
bool _covered(ModalRoute<Object?>? route) {
  var at = route;
  while (at != null && at.isActive) {
    if (!at.isCurrent) return true;
    final navigator = at.navigator;
    at = navigator == null ? null : ModalRoute.of(navigator.context);
  }
  return false;
}

/// A box that adds what is typed: on Enter, on its button, and as the focus
/// leaves it for anything but a route above.
abstract class _AddEntryState<W extends StatefulWidget> extends State<W> {
  final _focus = FocusNode();
  late FormModel _model;
  late TextEditingController _adding;
  ModalRoute<Object?>? _route;

  /// The focus was taken by a press not yet let go.
  var _waiting = false;

  _FormContext get form;
  String get path;
  bool get canAdd;

  /// Adds as this box would, from what it is drawn with now: the model
  /// calls it once the box is gone too, so it holds nothing of this state.
  Worded? Function(String path, String text) get take;

  String? get _refused => addBoxRefusal(_adding).value?.call(form.words);

  @override
  void initState() {
    super.initState();
    _open();
    _focus.addListener(_focusChanged);
  }

  void _open() {
    _model = form.model;
    _adding = openAddBox(_model, path);
    addBoxRefusal(_adding).addListener(_refusalChanged);
  }

  void _close() {
    addBoxRefusal(_adding).removeListener(_refusalChanged);
    closeAddBox(_model, _adding);
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _route = ModalRoute.of(context);
  }

  @override
  void didUpdateWidget(covariant W oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (_model == form.model && isAddBoxOf(_model, _adding, path)) return;
    _close();
    _open();
  }

  @override
  void dispose() {
    if (form.view._addBox == this) form.view._addBox = null;
    // Taken away by the press that left it: it adds once the tree is done.
    if (_waiting && !_model.isClosed && canAdd) {
      final model = _model;
      final adding = _adding;
      final route = _route;
      final form = this.form;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (!model.isClosed && !_covered(route)) {
          form.adds(model, () => takeAddBox(model, adding), pressed: false);
        }
      });
    }
    _focus.removeListener(_focusChanged);
    _focus.dispose();
    _close();
    super.dispose();
  }

  void _refusalChanged() => setState(() {});

  void _focusChanged() {
    if (_focus.hasFocus) {
      form.view._addBox = this;
      _waiting = false;
      return;
    }
    // An app that loses the focus (another window, put aside) parks it on the
    // root scope and hands it back: nobody has left the box.
    final manager = FocusManager.instance;
    if (manager.primaryFocus == manager.rootScope) return;
    // A click, and a touch in a browser, takes the focus as it goes down,
    // before what it presses has opened anything: see once it is let go.
    if (form.view._pressed.isEmpty) {
      _left();
    } else {
      _waiting = true;
    }
  }

  /// Every press is over. What it pressed runs first, and may open a route a
  /// moment later: the frame after is soon enough.
  void _released() {
    if (!_waiting) return;
    WidgetsBinding.instance
      ..addPostFrameCallback((_) {
        if (mounted && _waiting) _left();
      })
      ..scheduleFrame();
  }

  /// The box has been left: adds, unless it was for a route above.
  void _left() {
    _waiting = false;
    if (form.view._addBox == this) form.view._addBox = null;
    if (!_covered(_route) && canAdd) _commit(pressed: false);
  }

  void _edited(String _) => editedAddBox(_adding);

  void _commit({required bool pressed}) =>
      form.adds(_model, () => takeAddBox(_model, _adding), pressed: pressed);

  void _pressAdd() => _commit(pressed: true);
}

class _ListOfValues extends StatefulWidget {
  const _ListOfValues(
    this.form,
    this.path,
    this.schema,
    this.items,
    this.choices, {
    this.hints,
    required this.required,
    this.oneOrMany = false,
  });

  final _FormContext form;
  final String path;
  final FieldSchema schema;
  final FieldSchema items;
  final FieldChoices? choices;
  final FieldHints? hints;
  final bool required;
  final bool oneOrMany;

  @override
  State<_ListOfValues> createState() => _ListOfValuesState();
}

class _ListOfValuesState extends _AddEntryState<_ListOfValues> {
  var _revealed = false;

  @override
  _FormContext get form => widget.form;

  @override
  String get path => widget.path;

  bool get _hasAddBox =>
      widget.items.choices == null && (widget.choices?.open ?? true);

  @override
  bool get canAdd => _hasAddBox && form.canEdit(path, widget.schema);

  FieldHints get _hints => widget.hints ?? const FieldHints({});

  bool get _secret =>
      widget.schema.sensitive ||
      widget.items.sensitive ||
      widget.schema.arms.any((arm) => arm.sensitive) ||
      widget.hints?.masks == true;

  @override
  void didUpdateWidget(covariant _ListOfValues oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (_hasAddBox) return;
    _adding.clear();
    editedAddBox(_adding);
  }

  @override
  Worded? Function(String path, String text) get take {
    final form = this.form;
    final schema = widget.schema;
    final items = widget.items;
    final secret = _secret;
    final hasAddBox = _hasAddBox;
    return (path, value) {
      if (!hasAddBox || !form.canEdit(path, schema)) {
        return (words) => words.entryRefused;
      }
      final unavailable = form.choiceReason(path, value);
      if (unavailable != null) {
        return secret ? (words) => words.entryRefused : (_) => unavailable;
      }
      final said = form.model.addTextToList(
        path,
        value,
        at: items,
        schema: schema,
      );
      return said == null ? null : wordedRefusal(form.model, said);
    };
  }

  @override
  Widget build(BuildContext context) {
    drawnAddBox(_adding, take);
    final form = widget.form;
    final model = form.model;
    final path = widget.path;
    final items = widget.items;
    final secret = _secret;
    final closed = items.choices;
    final app = widget.choices;
    final useExactText = closed == null && app == null && !secret;
    final held = model.read(
      path,
      numbers: useExactText ? guatiao.Numbers.text : guatiao.Numbers.auto,
    );
    final entries = held is List
        ? held
        : widget.oneOrMany && held is! guatiao.Absent && held != null
        ? [held]
        : const <Object?>[];
    final open = !secret && marksSecret(widget.schema, _hints)
        ? openEntries(model, path)
        : null;
    final offeredValues = <Object?>[...?closed, ...?app?.values];
    String label(Object? value) => closed != null
        ? form.choiceLabel(path, widget.schema, value, from: items)
        : app?.labels[value] ?? (value is String ? value : '$value');
    String? detail(Object? value) =>
        closed == null ? null : form.choiceDetail(path, widget.schema, value);
    final theme = Theme.of(context);
    final offered = [
      for (final value in offeredValues)
        if (!entries.contains(value)) value,
    ];
    final words = form.words;
    final fallback =
        form.unsetOf(path, widget.schema) ??
        _defaultText(form, path, widget.schema, secret: secret);
    final editable = form.canEdit(path, widget.schema);
    final isNumber = items.isInteger || items.isNumber;
    final addHint = form.placeholderOf(path, items, widget.hints);
    Widget withReason(Widget chip, String? reason) => reason == null
        ? chip
        : Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              chip,
              form.prose(
                context,
                reason,
                theme.textTheme.bodySmall?.copyWith(color: theme.disabledColor),
              ),
            ],
          );
    return _Titled(
      key: form.keyAt('form-field-', path),
      form: form,
      path: path,
      schema: widget.schema,
      problem: form.problemAt(path),
      required: needsFormInput(
        model,
        path,
        widget.schema,
        required: widget.required,
        count: entries.length,
      ),
      children: [
        Wrap(
          spacing: 6,
          runSpacing: 6,
          children: [
            for (var at = 0; at < entries.length; at++)
              () {
                final reason =
                    form.choiceReason(path, entries[at]) ??
                    form.unavailable[entryPath(path, at)];
                final lock = form.removeLock(path, at, entries.length);
                final entry = open == null
                    ? entries[at]
                    : open.elementAtOrNull(at);
                final hidden =
                    secret ||
                    (open != null && entry == null) ||
                    isHeldWhole(model, entryPath(path, at));
                final shown = hidden ? _mask : label(entry);
                final named = form.entryName(entryPath(path, at), items);
                return _Aside(
                  key: form.keyAt('form-focus-', entryPath(path, at)),
                  child: form.focusAt(
                    entryPath(path, at),
                    entry: true,
                    withReason(
                      InputChip(
                        key: form.keyAt('form-entry-', path, '-$at'),
                        label: Text(shown),
                        tooltip:
                            _plain(reason ?? lock) ??
                            (hidden ? null : detail(entries[at])),
                        onDeleted: editable && reason == null && lock == null
                            ? () => model.removeFromList(
                                path,
                                at,
                                schema: widget.schema,
                              )
                            : null,
                        deleteButtonTooltipMessage: named != null
                            ? words.remove(named)
                            : hidden
                            ? words.removeEntry(at + 1)
                            : words.remove(shown),
                      ),
                      reason,
                    ),
                  ),
                );
              }(),
            for (final value in offered)
              () {
                final reason = form.choiceReason(path, value);
                return withReason(
                  ActionChip(
                    key: form.keyAt(
                      'form-offer-',
                      path,
                      '-${label(value)}',
                      '-$value',
                    ),
                    avatar: const Icon(Icons.add, size: 16),
                    label: Text(label(value)),
                    tooltip:
                        _plain(reason) ??
                        (closed == null ? app?.details[value] : detail(value)),
                    onPressed: editable && reason == null
                        ? () => form.adds(
                            model,
                            () => model.addToList(
                              path,
                              value,
                              schema: widget.schema,
                            ),
                            pressed: true,
                          )
                        : null,
                  ),
                  reason,
                );
              }(),
          ],
        ),
        if (entries.isEmpty && fallback != null)
          Padding(
            padding: const EdgeInsets.only(top: 4),
            child: Text(fallback, style: theme.textTheme.bodySmall),
          ),
        if (_hasAddBox)
          Padding(
            padding: const EdgeInsets.only(top: 6),
            child: _Row(
              child: SecretBox(
                secret: secret,
                copy: secret ? form.copySecret : null,
                builder: (menu, controls) => TextField(
                  contextMenuBuilder: menu,
                  selectionControls: controls,
                  key: form.keyAt('form-add-', path),
                  controller: _adding,
                  focusNode: _focus,
                  enabled: editable,
                  obscureText: secret && !_revealed,
                  enableSuggestions: !secret,
                  autocorrect: !secret,
                  keyboardType: isNumber
                      ? const TextInputType.numberWithOptions(
                          decimal: true,
                          signed: true,
                        )
                      : switch (items.format) {
                          'email' => TextInputType.emailAddress,
                          'uri' || 'url' || 'iri' => TextInputType.url,
                          _ => TextInputType.text,
                        },
                  decoration: InputDecoration(
                    isDense: true,
                    labelText: words.addTo(form.nameOf(path, widget.schema)),
                    hintText: addHint,
                    floatingLabelBehavior: _labelOver(addHint),
                    suffixText: isNumber
                        ? form.unitOf(path, items, widget.hints)
                        : null,
                    errorText: _refused,
                    suffixIcon: secret
                        ? Row(
                            mainAxisSize: MainAxisSize.min,
                            children: [
                              _RevealButton(
                                form: form,
                                path: path,
                                revealed: _revealed,
                                onToggle: () =>
                                    setState(() => _revealed = !_revealed),
                              ),
                              _AsideButton(
                                tooltip: words.add,
                                icon: const Icon(Icons.add),
                                onPressed: editable ? _pressAdd : null,
                              ),
                            ],
                          )
                        : _AsideButton(
                            tooltip: words.add,
                            icon: const Icon(Icons.add),
                            onPressed: editable ? _pressAdd : null,
                          ),
                  ),
                  onChanged: _edited,
                  onEditingComplete: () => _stayInBox(_adding),
                  onSubmitted: (_) => _pressAdd(),
                ),
              ),
            ),
          ),
      ],
    );
  }
}

/// Shows a held list in an `anyOf` with an array arm that no editable
/// control fits, without drawing a text field that writes text over it.
class _ReadOnlyListUnion extends StatelessWidget {
  const _ReadOnlyListUnion(this.form, this.path, this.schema, this.hints);

  final _FormContext form;
  final String path;
  final FieldSchema schema;
  final FieldHints hints;

  @override
  Widget build(BuildContext context) {
    final secret =
        schema.sensitive ||
        schema.arms.any(
          (arm) => arm.sensitive || arm.items?.sensitive == true,
        ) ||
        hints.masks;
    final open = !secret && marksSecret(schema, hints)
        ? openEntries(form.model, path)
        : null;
    final items = entriesOf(schema) ?? FieldSchema(const {});
    // A listed number is looked up as a number, any other shown exactly.
    final held = form.model.read(
      path,
      numbers: items.choices == null
          ? guatiao.Numbers.text
          : guatiao.Numbers.auto,
    );
    final entries = held is List ? held : const <Object?>[];
    return _Titled(
      key: form.keyAt('form-field-', path),
      form: form,
      path: path,
      schema: schema,
      problem: form.problemAt(path),
      children: [
        if (entries.isEmpty)
          Text(
            form.unsetOf(path, schema) ?? form.words.notSet,
            style: Theme.of(context).textTheme.bodySmall,
          )
        else
          Wrap(
            spacing: 6,
            runSpacing: 6,
            children: [
              for (var at = 0; at < entries.length; at++)
                form.focusAt(
                  entryPath(path, at),
                  key: form.keyAt('form-focus-', entryPath(path, at)),
                  entry: true,
                  InputChip(
                    key: form.keyAt('form-entry-', path, '-$at'),
                    label: Text(
                      secret ||
                              (open != null && open.elementAtOrNull(at) == null)
                          ? _mask
                          : form.choiceLabel(
                              path,
                              schema,
                              open == null ? entries[at] : open[at],
                              from: items,
                            ),
                    ),
                    tooltip: secret || open != null
                        ? null
                        : form.choiceDetail(path, schema, entries[at]),
                  ),
                ),
            ],
          ),
      ],
    );
  }
}

class _ListOfGroups extends StatelessWidget {
  const _ListOfGroups(this.form, this.slot, this.items);

  final _FormContext form;
  final FormFieldSlot slot;
  final FieldSchema items;

  @override
  Widget build(BuildContext context) {
    final path = slot.path;
    final schema = slot.schema;
    final model = form.model;
    final ids = model.entryIds(path);
    final editable = form.canEdit(path, schema);
    bool lockedPair(int first, int second) =>
        form.lockReason(entryPath(path, first)) != null ||
        form.lockReason(entryPath(path, second)) != null;
    return _Titled(
      key: form.keyAt('form-field-', path),
      form: form,
      path: path,
      schema: schema,
      problem: form.problemAt(path),
      required: needsFormInput(
        model,
        path,
        schema,
        required: slot.required,
        count: ids.length,
      ),
      children: [
        for (var at = 0; at < ids.length; at++)
          _entry(
            context,
            form,
            key: form.keyAt('form-entry-', path, '-#${ids[at]}'),
            owner: path,
            schema: items,
            position: at,
            title:
                form.entryName(entryPath(path, at), items) ??
                form.words.entry(form.nameOf(path, schema), at + 1),
            lock: form.removeLock(path, at, ids.length),
            onRemove: editable ? () => model.removeFromList(path, at) : null,
            moves: ids.length > 1,
            buttonKey: (name) => form.keyAt('form-$name-', path, '-$at'),
            // A move changes both entries' paths, so it waits while
            // either holds something unavailable.
            onUp: editable && at > 0 && !lockedPair(at - 1, at)
                ? () => model.moveInList(path, at, at - 1)
                : null,
            onDown: editable && at + 1 < ids.length && !lockedPair(at, at + 1)
                ? () => model.moveInList(path, at, at + 1)
                : null,
          ),
        Align(
          alignment: Alignment.centerLeft,
          child: _Aside(
            child: TextButton.icon(
              key: form.keyAt('form-add-', path),
              onPressed: editable
                  ? () => form.adds(
                      model,
                      () => model.addToList(path, form.entryBegun(slot, items)),
                      pressed: true,
                    )
                  : null,
              icon: const Icon(Icons.add),
              label: Text(form.words.addTo(form.nameOf(path, schema))),
            ),
          ),
        ),
      ],
    );
  }
}

/// The choice and fields of the entry of variants at [path], whose schema is
/// [schema]: a variant field's own, with no holder to take hints or
/// visibility from.
_Control _variantEntry(
  _FormContext form,
  String path,
  FieldSchema schema, {
  bool choiceOnly = false,
}) => _Control(
  key: ValueKey('form-control-${schema.variantTag}'),
  form: form,
  scopePath: path,
  scopeSchema: schema,
  relativeKey: '',
  path: path,
  schema: schema,
  hints: form.model.hints(path, '', schema),
  required: entryRequiredAt(form.model, path, schema),
  entry: true,
  choiceOnly: choiceOnly,
);

/// One entry of a list or a map of groups or of variants: the form's own
/// drawing, or the app's from its [FormEntrySlot], under [key], which follows
/// the entry.
Widget _entry(
  BuildContext context,
  _FormContext form, {
  required Key key,
  required String owner,
  required FieldSchema schema,
  required String title,
  required String? lock,
  required VoidCallback? onRemove,
  required Key Function(String name) buttonKey,
  String? detail,
  int? position,
  String? entryKey,
  bool moves = false,
  VoidCallback? onUp,
  VoidCallback? onDown,
}) {
  final words = form.words;
  final path = position != null
      ? entryPath(owner, position)
      : keyedPath(owner, entryKey!);
  final remove = lock == null ? onRemove : null;
  final buttons = <Widget>[
    if (moves) ...[
      _AsideButton(
        key: buttonKey('up'),
        tooltip: words.moveUp(title),
        icon: const Icon(Icons.arrow_upward),
        onPressed: onUp,
      ),
      _AsideButton(
        key: buttonKey('down'),
        tooltip: words.moveDown(title),
        icon: const Icon(Icons.arrow_downward),
        onPressed: onDown,
      ),
    ],
    _AsideButton(
      key: buttonKey('remove'),
      tooltip: _plain(lock) ?? words.remove(title),
      icon: const Icon(Icons.delete_outline),
      onPressed: remove,
    ),
  ];
  final variant = schema.variantTag;
  final sections = variant == null
      ? _membersOf(form, path, schema)
      : const <_Members>[];
  final reason = form.unavailable[path];
  final standard = _Entry(
    form: form,
    title: title,
    detail: detail,
    reason: reason,
    buttons: buttons,
    child: variant == null
        ? _Fields(form: form, path: path, schema: schema, sections: sections)
        : _variantEntry(form, path, schema),
  );
  final builder = form.entryBuilder;
  if (builder == null) {
    return KeyedSubtree(
      key: key,
      child: form.focusAt(path, standard, entry: true),
    );
  }
  final members = <String, Widget>{};
  final advanced = <String, Widget>{};
  if (variant != null) {
    final choice = _variantEntry(form, path, schema, choiceOnly: true);
    members[variant] = choice;
    final arm = schema.variantArm(form.model.variantName(path, schema));
    if (arm != null) {
      for (final (name, control) in _VariantChoice.armFields(
        form,
        choice,
        arm,
      )) {
        if (_standsAside(form.model, control.path)) continue;
        members[name] = control;
      }
    }
  }
  for (final (group: _, members: shown) in sections) {
    for (final (name, control, folded) in shown) {
      if (_standsAside(form.model, memberPath(path, name))) continue;
      (folded ? advanced : members)[name] = control;
    }
  }
  final slot = FormEntrySlot._(
    model: form.model,
    path: path,
    ownerPath: owner,
    schema: schema,
    position: position,
    entryKey: entryKey,
    title: title,
    enabled: form.canEdit(path, schema),
    reason: reason,
    lock: lock,
    members: Map.unmodifiable(members),
    advanced: Map.unmodifiable(advanced),
    moveUp: moves ? onUp : null,
    moveDown: moves ? onDown : null,
    remove: remove,
    buttons: List.unmodifiable(buttons),
    sought: switch (form.seeking.value) {
      final sought? => isAtOrUnder(sought, path),
      null => false,
    },
  );
  return KeyedSubtree(
    key: key,
    child: form.focusAt(path, builder(context, slot, standard), entry: true),
  );
}

class _Entry extends StatelessWidget {
  const _Entry({
    required this.form,
    required this.title,
    required this.buttons,
    required this.child,
    this.detail,
    this.reason,
  });

  final _FormContext form;
  final String title;

  /// A second line for its title, in a tooltip.
  final String? detail;

  /// Its buttons: moving it, when it moves, and taking it out.
  final List<Widget> buttons;
  final Widget child;

  /// Why this entry may not be changed, shown with it.
  final String? reason;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.only(bottom: 8),
    child: DecoratedBox(
      decoration: BoxDecoration(
        border: Border(
          left: BorderSide(color: Theme.of(context).dividerColor, width: 2),
        ),
      ),
      child: Padding(
        padding: const EdgeInsets.only(left: 12),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Row(
              children: [
                Expanded(child: _detailed(detail, Text(title))),
                ...buttons,
              ],
            ),
            if (reason != null)
              KeyedSubtree(
                key: Key('form-entry-reason-$title'),
                child: form.prose(
                  context,
                  reason!,
                  Theme.of(context).textTheme.bodySmall
                      ?.copyWith(color: Theme.of(context).disabledColor),
                ),
              ),
            child,
          ],
        ),
      ),
    ),
  );
}

/// A box asking for a new key, for a map whose keys are data.
class _NewKey extends StatefulWidget {
  const _NewKey({
    required this.form,
    required this.path,
    required this.label,
    this.onAdd,
  });

  final _FormContext form;
  final String path;
  final String label;

  /// Adds the key; answers why it was refused, or `null` once added.
  final String? Function(String path, String key)? onAdd;

  @override
  State<_NewKey> createState() => _NewKeyState();
}

class _NewKeyState extends _AddEntryState<_NewKey> {
  @override
  _FormContext get form => widget.form;

  @override
  String get path => widget.path;

  @override
  bool get canAdd => widget.onAdd != null;

  @override
  Worded? Function(String path, String text) get take {
    final add = widget.onAdd;
    final form = this.form;
    return (path, key) {
      if (add == null) return (words) => words.entryRefused;
      final said = add(path, key);
      return said == null ? null : wordedRefusal(form.model, said);
    };
  }

  @override
  Widget build(BuildContext context) {
    drawnAddBox(_adding, take);
    return _Row(
      child: TextField(
        key: widget.form.keyAt('form-add-', widget.path),
        controller: _adding,
        focusNode: _focus,
        enabled: canAdd,
        decoration: InputDecoration(
          isDense: true,
          labelText: widget.label,
          errorText: _refused,
          suffixIcon: _AsideButton(
            tooltip: widget.form.words.add,
            icon: const Icon(Icons.add),
            onPressed: canAdd ? _pressAdd : null,
          ),
        ),
        onChanged: _edited,
        onEditingComplete: () => _stayInBox(_adding),
        onSubmitted: (_) => _pressAdd(),
      ),
    );
  }
}

/// What adds an entry to the map at [path]: a choice among the names not
/// used yet where the schema gives them all (`propertyNames`), else a box.
Widget _newKey(
  _FormContext form,
  String path,
  FieldSchema schema,
  String? Function(String path, String key)? onAdd,
) {
  final label = form.words.newKey(form.nameOf(path, schema));
  final names = schema.propertyNames;
  final all = names?.choices;
  if (names == null || all == null) {
    return _NewKey(form: form, path: path, label: label, onAdd: onAdd);
  }
  final used = form.model.mapKeys(path).toSet();
  final left = [
    for (final name in all)
      if (name is String && !used.contains(name)) name,
  ];
  if (left.isEmpty) return const SizedBox.shrink();
  return _NameChoice(form, path, schema, left, label, onAdd);
}

class _NameChoice extends StatefulWidget {
  const _NameChoice(
    this.form,
    this.path,
    this.schema,
    this.left,
    this.label,
    this.onAdd,
  );

  final _FormContext form;
  final String path;

  /// The map's.
  final FieldSchema schema;

  /// The names not used yet.
  final List<String> left;
  final String label;
  final String? Function(String path, String key)? onAdd;

  @override
  State<_NameChoice> createState() => _NameChoiceState();
}

class _NameChoiceState extends State<_NameChoice> {
  final _choice = GlobalKey<FormFieldState<String>>();

  void _picked(String? name) {
    if (name == null) return;
    final _NameChoice(:form, :path, :onAdd) = widget;
    final route = ModalRoute.of(context);
    final refused = form.adds(
      form.model,
      () => onAdd?.call(path, name),
      pressed: true,
    );
    // It holds nothing: the next name is picked from the same place.
    _choice.currentState?.reset();
    // What the person does next is in the new entry, and with the last name
    // this goes away besides. Not under a page `onAdded` opened.
    if (refused == null && route?.isCurrent != false) {
      unawaited(form.view._focusField(keyedPath(path, name)));
    }
  }

  @override
  Widget build(BuildContext context) {
    final _NameChoice(:form, :path, :schema, :left) = widget;
    String label(String name) => _keyLabel(form, path, schema, name);
    return KeyedSubtree(
      key: form.keyAt('form-add-', path),
      child: DropdownButtonFormField<String>(
        onTap: form.leaveAddBox,
        key: _choice,
        isExpanded: true,
        isDense: false,
        itemHeight: null,
        decoration: InputDecoration(isDense: true, labelText: widget.label),
        selectedItemBuilder: (context) =>
            _closedOn(context, {for (final name in left) name: label(name)}),
        items: [
          for (final name in left)
            DropdownMenuItem(
              value: name,
              child: _inMenu(
                form,
                (context) => _option(
                  form,
                  context,
                  label(name),
                  null,
                  _keyDetail(form, path, schema, name),
                ),
              ),
            ),
        ],
        onChanged: widget.onAdd == null ? null : _picked,
      ),
    );
  }
}

/// What the entry under [key] of the map at [path], holding [values], is
/// called: by the app, else by its key.
String _mapEntryName(
  _FormContext form,
  String path,
  FieldSchema schema,
  FieldSchema values,
  String key,
) =>
    form.entryName(keyedPath(path, key), values) ??
    _keyLabel(form, path, schema, key);

/// What the key [key] of the map at [path] is called.
String _keyLabel(
  _FormContext form,
  String path,
  FieldSchema schema,
  String key,
) {
  final names = schema.propertyNames;
  if (names == null) return key;
  return form.choiceLabel(path, schema, key, from: names);
}

/// The app's second line for that key, where the map says what it takes.
String? _keyDetail(
  _FormContext form,
  String path,
  FieldSchema schema,
  String key,
) => schema.propertyNames == null ? null : form.choiceDetail(path, schema, key);

/// [child], with [detail] in a tooltip when there is one.
Widget _detailed(String? detail, Widget child) =>
    detail == null ? child : Tooltip(message: detail, child: child);

/// What a new entry of a map of [values] starts as.
Object? _blank(FieldSchema values) {
  if (values.hasMembers || values.isOpenMap) return <String, Object?>{};
  if (values.isList) return <Object?>[];
  if (values.isBool) {
    return values.defaultValue is bool ? values.defaultValue : false;
  }
  if (values.hasDefault) return values.defaultValue;
  if (values.isText || values.isAny) return '';
  return null;
}

class _MapOfValues extends StatelessWidget {
  const _MapOfValues(
    this.form,
    this.path,
    this.schema,
    this.values, {
    required this.required,
  });

  final _FormContext form;
  final String path;
  final FieldSchema schema;
  final FieldSchema values;
  final bool required;

  @override
  Widget build(BuildContext context) {
    final model = form.model;
    final editable = form.canEdit(path, schema);
    return _Titled(
      key: form.keyAt('form-field-', path),
      form: form,
      path: path,
      schema: schema,
      problem: form.problemAt(path),
      required: needsFormInput(
        model,
        path,
        schema,
        required: required,
        count: model.mapKeys(path).length,
      ),
      children: [
        for (final key in model.mapKeys(path))
          Padding(
            key: form.keyAt('form-entry-', path, '-$key'),
            padding: const EdgeInsets.only(bottom: 8),
            child: SecretRow(
              child: _Row(
                child: Row(
                  children: [
                    Expanded(
                      child: _detailed(
                        _keyDetail(form, path, schema, key),
                        Text(
                          _mapEntryName(form, path, schema, values, key),
                          overflow: TextOverflow.ellipsis,
                        ),
                      ),
                    ),
                    const SizedBox(width: 8),
                    Expanded(
                      flex: 2,
                      child: _EntryText(
                        form: form,
                        path: keyedPath(path, key),
                        name: _mapEntryName(form, path, schema, values, key),
                        schema: values,
                        editable:
                            editable &&
                            form.canEdit(keyedPath(path, key), values),
                        reason: form.unavailable[keyedPath(path, key)],
                      ),
                    ),
                    _AsideButton(
                      tooltip:
                          _plain(form.lockReason(keyedPath(path, key))) ??
                          form.words.remove(
                            _mapEntryName(form, path, schema, values, key),
                          ),
                      icon: const Icon(Icons.delete_outline),
                      onPressed:
                          editable &&
                              form.lockReason(keyedPath(path, key)) == null
                          ? () => model.removeFromMap(path, key)
                          : null,
                    ),
                  ],
                ),
              ),
            ),
          ),
        _newKey(
          form,
          path,
          schema,
          editable
              ? (path, key) => model.addToMap(path, key, _blank(values))
              : null,
        ),
      ],
    );
  }
}

class _EntryText extends StatefulWidget {
  const _EntryText({
    required this.form,
    required this.path,
    required this.name,
    required this.schema,
    required this.editable,
    this.reason,
  });

  final _FormContext form;
  final String path;
  final String name;
  final FieldSchema schema;
  final bool editable;

  /// Why this entry may not be changed, shown under it.
  final String? reason;

  @override
  State<_EntryText> createState() => _EntryTextState();
}

class _EntryTextState extends State<_EntryText> {
  // A secret is never put back in a box: an empty one keeps what is held.
  late final bool _secret = marksSecret(widget.schema, const FieldHints({}));
  late final TextEditingController _controller;
  late final _sync = _TextSync(
    _controller,
    () => _secret ? '' : widget.form.model.text(widget.path) ?? '',
  );
  var _revealed = false;

  // The box's text is read as the control appears: `dispose` may run once
  // the model is closed.
  @override
  void initState() {
    super.initState();
    _controller = TextEditingController(
      text: _secret ? '' : widget.form.model.text(widget.path) ?? '',
    );
  }

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final model = widget.form.model;
    if (!_secret) _sync.sync();
    final helped = widget.form.drawsProse(widget.reason ?? '');
    final held =
        _secret && _controller.text.isEmpty && model.holds(widget.path);
    final hint = held ? widget.form.words.secretHeld : null;
    final box = SecretBox(
      secret: _secret,
      copy: _secret ? widget.form.copySecret : null,
      builder: (menu, controls) => TextField(
        contextMenuBuilder: menu,
        selectionControls: controls,
        key: widget.form.keyAt('form-field-', widget.path),
        controller: _controller,
        enabled: widget.editable,
        obscureText: _secret && !_revealed,
        enableSuggestions: !_secret,
        autocorrect: !_secret,
        decoration: InputDecoration(
          isDense: true,
          suffixIcon: _secret
              ? _RevealButton(
                  form: widget.form,
                  path: widget.path,
                  revealed: _revealed,
                  onToggle: () => setState(() => _revealed = !_revealed),
                )
              : null,
          labelText: widget.form.words.valueOf(widget.name),
          floatingLabelBehavior: _labelOver(hint),
          helperText: helped ? null : widget.reason,
          helper: helped ? _Helper(widget.form, widget.reason!) : null,
          hintText: hint,
          errorText: widget.form.problemAt(widget.path),
          errorMaxLines: _everyLine,
        ),
        onSubmitted: widget.form.submitted(widget.path),
        // An emptied entry is still an entry: it keeps its key.
        onChanged: (text) => _sync.typed(model, () {
          if (text.isNotEmpty) {
            model.setText(widget.path, text, at: widget.schema);
          } else if (!_secret ||
              model.isSecretCleared(widget.path) ||
              !model.keepSecret(widget.path)) {
            model.setValue(widget.path, _blank(widget.schema));
          }
        }),
      ),
    );
    return widget.form.focusAt(
      widget.path,
      _secret
          ? _HeldHeard(
              held: held ? widget.form.words.secretHeld : null,
              child: box,
            )
          : box,
    );
  }
}

class _MapOfGroups extends StatelessWidget {
  const _MapOfGroups(this.form, this.slot, this.values);

  final _FormContext form;
  final FormFieldSlot slot;
  final FieldSchema values;

  @override
  Widget build(BuildContext context) {
    final path = slot.path;
    final schema = slot.schema;
    final model = form.model;
    final editable = form.canEdit(path, schema);
    return _Titled(
      key: form.keyAt('form-field-', path),
      form: form,
      path: path,
      schema: schema,
      problem: form.problemAt(path),
      required: needsFormInput(
        model,
        path,
        schema,
        required: slot.required,
        count: model.mapKeys(path).length,
      ),
      children: [
        for (final key in model.mapKeys(path))
          _entry(
            context,
            form,
            key: form.keyAt('form-entry-', path, '-$key'),
            owner: path,
            schema: values,
            entryKey: key,
            title: _mapEntryName(form, path, schema, values, key),
            detail: _keyDetail(form, path, schema, key),
            lock: form.lockReason(keyedPath(path, key)),
            onRemove: editable ? () => model.removeFromMap(path, key) : null,
            buttonKey: (name) => form.keyAt('form-$name-', path, '-$key'),
          ),
        _newKey(
          form,
          path,
          schema,
          editable
              ? (path, key) => model.mapKeys(path).contains(key)
                    ? model.addToMap(path, key)
                    : model.addToMap(path, key, form.entryBegun(slot, values))
              : null,
        ),
      ],
    );
  }
}
