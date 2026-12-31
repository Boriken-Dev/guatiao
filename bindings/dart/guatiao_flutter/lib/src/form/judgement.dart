// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/// Which problems of an app's still hold.
library;

import 'form_model.dart';
import 'paths.dart';
import 'standing.dart';

/// What was made of one map of problems of one model: those mended since it
/// was first given, and where each of the others is now. Every view given
/// the map and [FormModel.problemsIn] share it. It holds no reference to the
/// map.
class Judgement {
  Judgement(this.model);

  final FormModel model;
  final _judged = <String, _Judged>{};

  /// The problems of [given] not mended, by where each is now.
  Map<String, String> live(Map<String, String> given) {
    _judged.removeWhere((path, _) => !given.containsKey(path));
    if (given.isEmpty || isClosedModel(model)) return const {};
    final now = standingOf(model);
    Map<String, Object>? drawn;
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

  /// Where the problem given for [path] is now, its entry having moved, else
  /// [path] itself.
  String nowAt(String path) => _judged[path]?.at ?? path;
}

/// One problem as it was given: what it watches, and what stood there.
class _Judged {
  _Judged._(this.message, this.ids, this.above, this.was);

  /// Watches what stands at [path]; where nothing does and it has no control
  /// of its own, the nearest field drawn above it.
  factory _Judged.of(
    FormModel model,
    StandingNow now,
    Map<String, Object> drawn,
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
