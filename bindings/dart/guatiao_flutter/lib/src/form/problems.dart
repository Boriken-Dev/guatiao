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

  /// What was made of each of [given], for that map and that model.
  final _judged = <String, _Judged>{};
  Map<String, String>? _of;
  FormModel? _on;

  /// Kept until the model or what was given changes, while somebody tells.
  Map<String, String>? _live;
  _Placed? _placed;
  var keeps = true;

  void forget() {
    _live = null;
    _placed = null;
  }

  /// Looks at each change as it happens: one taken back before the next
  /// frame still counts.
  void heard() {
    forget();
    live();
  }

  /// The problems not mended, by where each is now.
  Map<String, String> live() {
    if (_live case final live?) return live;
    final live = _judge();
    if (keeps) _live = live;
    return live;
  }

  /// Where the problem given for [path] is now, its entry having moved, else
  /// [path] itself.
  String nowAt(String path) => _judged[path]?.at ?? path;

  _Placed placed(_FormContext form) {
    final kept = _placed;
    if (kept != null) return kept;
    final placed = _Placed.of(form, live());
    if (keeps) _placed = placed;
    return placed;
  }

  Map<String, String> _judge() {
    // Another map is another judgement, of what stands now.
    if (!identical(_of, given) || !identical(_on, model)) {
      _judged.clear();
      _of = given;
      _on = model;
    }
    _judged.removeWhere((path, _) => !given.containsKey(path));
    if (given.isEmpty || isClosedModel(model)) return const {};
    final now = standingOf(model);
    Map<String, FieldSchema>? drawn;
    final live = <String, String>{};
    for (final MapEntry(key: path, value: message) in given.entries) {
      var judged = _judged[path];
      if (judged == null || judged.message != message) {
        judged = _judged[path] = _Judged.of(
          model,
          now,
          drawn ??= fieldsDrawn(model),
          path,
          message,
        );
      }
      if (judged.mended) continue;
      final current = judged.follow(model, path);
      if (current == null || !judged.stands(now, current)) {
        judged
          ..mended = true
          ..at = null;
        continue;
      }
      judged.at = current;
      live.update(
        current,
        (said) => '$said\n$message',
        ifAbsent: () => message,
      );
    }
    return live;
  }
}

/// One problem as it was given: what it watches, and what stood there.
class _Judged {
  _Judged._(this.message, this.ids, this.above, this.was);

  /// Watches what stands at [path]; where nothing does and it has no control
  /// of its own, the nearest field drawn above it.
  factory _Judged.of(
    FormModel model,
    StandingNow now,
    Map<String, FieldSchema> drawn,
    String path,
    String message,
  ) {
    final List<Step> steps;
    try {
      steps = parsePath(path);
    } on FormatException {
      // A path off the grammar names nothing to mend.
      return _Judged._(message, const {}, 0, null);
    }
    final prefixes = _prefixes(path);
    var above = 0;
    if (!drawn.containsKey(path) && !now.has(path)) {
      for (var up = 1; up < steps.length; up++) {
        if (drawn.containsKey(prefixes[steps.length - up])) {
          above = up;
          break;
        }
      }
    }
    final ids = <int, int>{};
    for (var at = 0; at < steps.length; at++) {
      if (steps[at] case PositionStep(:final position)) {
        final list = model.entryIds(prefixes[at]);
        if (position < list.length) ids[at] = list[position];
      }
    }
    return _Judged._(
      message,
      ids,
      above,
      now.at(prefixes[steps.length - above]),
    );
  }

  final String message;

  /// The id of the entry at each step of the path that is one, by the step.
  final Map<int, int> ids;

  /// How many steps above the path what is watched lies.
  final int above;
  final Standing? was;
  var mended = false;

  /// Where it is now; `null` once mended.
  String? at;

  /// [path] cut after each of its steps, `''` first.
  static List<String> _prefixes(String path) {
    final prefixes = [path];
    while (prefixes.first.isNotEmpty) {
      prefixes.insert(0, ownerPath(prefixes.first));
    }
    return prefixes;
  }

  /// Where [path] is now, its entries having moved, or `null` when one of
  /// them is gone.
  String? follow(FormModel model, String path) {
    if (ids.isEmpty) return path;
    final prefixes = _prefixes(path);
    var out = '';
    for (var at = 0; at < prefixes.length - 1; at++) {
      final id = ids[at];
      if (id == null) {
        out = '$out${prefixes[at + 1].substring(prefixes[at].length)}';
        continue;
      }
      final position = model.entryIds(out).indexOf(id);
      if (position < 0) return null;
      out = entryPath(out, position);
    }
    return out;
  }

  /// Whether what is watched, [path] being where the problem is now, still
  /// stands as it did.
  bool stands(StandingNow now, String path) {
    final was = this.was;
    if (was == null) return true;
    var watched = path;
    for (var up = 0; up < above; up++) {
      watched = ownerPath(watched);
    }
    return now.stands(was, watched);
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
    final drawn = fieldsDrawn(model);
    void place(String path, String message) {
      if (drawn.containsKey(path)) {
        placed.saidOn[path] = path;
        return;
      }
      final String owner;
      final String line;
      try {
        var above = path.isEmpty ? '' : ownerPath(path);
        while (above.isNotEmpty && !drawn.containsKey(above)) {
          above = ownerPath(above);
        }
        owner = above;
        line = _about(form, above, drawn[above], path, message);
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
    for (final MapEntry(:key, :value) in model.issues.entries) {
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
      final name = _keyLabel(form, holder, at, key);
      named.add((said) => form.words.namedProblem(name, said));
      at = at.values;
    } else if (step is PositionStep) {
      final position = step.position + 1;
      named.add((said) => form.words.entryProblem(position, said));
      at = at == null ? null : _entriesOf(at) ?? at.oneOrManyArm?.items;
    } else {
      final member = at == null ? null : _memberNamed(model, holder, at, key);
      final name = member == null ? key : nameOfField(model, here, member);
      named.add((said) => form.words.namedProblem(name, said));
      at = member;
    }
  }
  return named.reversed.fold(message, (said, name) => name(said));
}

/// The schema of the member [key] of what is at [path], whose schema is [at],
/// one of an arm not chosen included, or `null`.
FieldSchema? _memberNamed(
  FormModel model,
  String path,
  FieldSchema at,
  String key,
) {
  final members = at.hasMembers ? at : at.memberArm ?? at;
  final found = memberAt(model, path, members, key)?.schema;
  if (found != null) return found;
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
