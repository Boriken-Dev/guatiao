// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Which problems still hold, and where each is said: on its own control,
// else on the nearest field above it that is drawn, else at the top.

part of 'form_view.dart';

/// The problems of one view: those not mended yet, and where each is said.
class _Problems {
  _Problems(this.given, this.model);

  /// The host's, by path.
  Map<String, String> given;
  FormModel model;

  /// Kept until the model or what was given changes, while somebody tells.
  Map<String, String>? _live;
  _Placed? _placed;
  var keeps = true;

  void forget() {
    _live = null;
    _placed = null;
  }

  /// The problems not mended, by where each is now.
  Map<String, String> live() {
    if (_live case final live?) return live;
    final live = given.isEmpty || model.isClosed
        ? const <String, String>{}
        : judgementOf(model, given).live(given);
    if (keeps) _live = live;
    return live;
  }

  /// Where the problem given for [path] is now, its entry having moved, else
  /// [path] itself.
  String nowAt(String path) => given.isEmpty || model.isClosed
      ? path
      : judgementOf(model, given).nowAt(path);

  _Placed placed(_FormContext form) {
    final kept = _placed;
    if (kept != null) return kept;
    final placed = _Placed.of(form, live());
    if (keeps) _placed = placed;
    return placed;
  }
}

/// The problems by path, and those with no control of their own, moved to
/// where they are said.
class _Placed {
  _Placed._(this.given);

  factory _Placed.of(_FormContext form, Map<String, String> given) {
    // [given] holds what is not mended alone.
    final model = form.model;
    final placed = _Placed._(given);
    final at = form.view.widget.at;
    final shape = at.isEmpty ? null : shapeAt(model, at);
    // A view of one path where nothing stands draws nothing.
    if (at.isNotEmpty && shape == null) return placed;
    var drawn = fieldsDrawn(model);
    if (at.isNotEmpty) {
      // A group whose members alone are drawn has no control of its own.
      drawn = {
        for (final MapEntry(:key, :value) in drawn.entries)
          if (isAtOrUnder(key, at) && (key != at || shape!.members == null))
            key: value,
      };
    }
    void place(String path, String message) {
      // One outside what a view of one path draws is not shown.
      if (!isAtOrUnder(path, at)) return;
      if (drawn.containsKey(path)) {
        placed.saidOn[path] = path;
        return;
      }
      final String owner;
      final String line;
      try {
        var above = path == at ? at : ownerPath(path);
        while (above.length > at.length && !drawn.containsKey(above)) {
          above = ownerPath(above);
        }
        // What no control says is at the top, named from [at] down.
        owner = drawn.containsKey(above) ? above : '';
        line = _about(
          form,
          above,
          drawn[above] ?? shape?.members ?? shape?.field?.schema,
          path,
          message,
        );
      } on FormatException {
        placed.saidOn[path] = '';
        placed.top.add(form.words.namedProblem(path, message));
        return;
      }
      placed.saidOn[path] = owner;
      (owner.isEmpty ? placed.top : placed.below[owner] ??= []).add(line);
    }

    for (final MapEntry(:key, :value) in given.entries) {
      place(key, value);
    }
    for (final MapEntry(:key, :value) in issuesIn(model, form.words).entries) {
      // The host's problem stands for the model's of the same path.
      if (!given.containsKey(key)) place(key, value);
    }
    return placed;
  }

  final Map<String, String> given;

  /// The field each problem is said on, by its path; `''` the top of the form.
  final saidOn = <String, String>{};
  final below = <String, List<String>>{};
  final top = <String>[];
}

/// [message], about [path], as said on [owner], a field above it whose schema
/// is [schema] (`''`, and no schema, for the top of the form): each step
/// between them named, the outermost first. Nothing held is read.
String _about(
  _FormContext form,
  String owner,
  FieldSchema? schema,
  String path,
  String message,
) {
  final between = <String>[];
  for (var at = path; at != owner && at.isNotEmpty; at = ownerPath(at)) {
    between.add(at);
  }
  final model = form.model;
  var at = owner.isEmpty ? model.schema : schema;
  final named = <String Function(String)>[];
  for (final here in between.reversed) {
    final holder = ownerPath(here);
    final step = parsePath(here).last;
    final key = switch (step) {
      KeyStep(:final key) => key,
      PositionStep(:final key) => key,
    };
    if (at != null && at.isOpenMap) {
      final values = at.values;
      final name = _mapEntryName(
        form,
        holder,
        at,
        values ?? FieldSchema(const {}),
        key,
      );
      named.add((said) => form.words.namedProblem(name, said));
      at = values;
    } else if (step is PositionStep) {
      final position = step.position + 1;
      at = at == null ? null : entriesOf(at) ?? at.oneOrManyArm?.items;
      final name = form.entryName(here, at ?? FieldSchema(const {}));
      named.add(
        (said) => name == null
            ? form.words.entryProblem(position, said)
            : form.words.namedProblem(name, said),
      );
    } else {
      final member = at == null ? null : _memberNamed(model, holder, at, key);
      final name = member == null
          ? key
          : nameOfField(model, here, member, form.words);
      named.add((said) => form.words.namedProblem(name, said));
      at = member;
    }
  }
  return named.reversed.fold(message, (said, name) => name(said));
}

/// The schema of the member [key] of what is at [path], whose schema is [at],
/// by the arm chosen there, else one of an arm not chosen, or `null`.
FieldSchema? _memberNamed(
  FormModel model,
  String path,
  FieldSchema at,
  String key,
) {
  final members = at.hasMembers ? at : at.memberArm ?? at;
  final found = memberAt(model, path, members, key)?.schema;
  if (found != null) return found;
  final chosen = at.variantArm(model.variantName(path, at));
  if (chosen?.schema.member(key) case final member?) return member;
  for (final arm in at.variantArms) {
    if (arm.schema.member(key) case final member?) return member;
  }
  return null;
}

/// What no field says, over the first one, announced as a box's error is, and
/// gone to by the path `''`.
class _TopProblems extends StatelessWidget {
  const _TopProblems(this.form);

  final _FormContext form;

  @override
  Widget build(BuildContext context) {
    final lines = form.view._problems.placed(form).top;
    if (lines.isEmpty) return const SizedBox.shrink();
    final theme = Theme.of(context);
    return form.focusAt(
      '',
      Padding(
        padding: const EdgeInsets.only(bottom: 16),
        child: Semantics(
          container: true,
          liveRegion: true,
          child: Text(
            lines.join('\n'),
            key: const Key('form-problems'),
            style: theme.textTheme.bodySmall?.copyWith(
              color: theme.colorScheme.error,
            ),
          ),
        ),
      ),
    );
  }
}
