// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/// Paths in guatiao_intake's grammar (`agent[1].name`, `env[PATH]`,
/// `env["a.b"]`), spelled as that grammar writes them.
library;

import 'dart:convert';

/// Whether [name] can be written as a member segment as it stands: not
/// empty, and holding no `.`, `[` or `]`.
bool isBareName(String name) =>
    name.isNotEmpty &&
    !name.contains('.') &&
    !name.contains('[') &&
    !name.contains(']');

/// Whether a bracket key written bare would read back as something else:
/// empty, a leading `"`, a bracket, or a position (digits, no leading zero).
bool needsQuoting(String key) =>
    key.isEmpty ||
    key.startsWith('"') ||
    key.contains('[') ||
    key.contains(']') ||
    _positionOf(key) != null;

int? _positionOf(String text) {
  if (text.isEmpty || !RegExp(r'^[0-9]+$').hasMatch(text)) return null;
  if (text.length > 1 && text.startsWith('0')) return null;
  return int.tryParse(text);
}

String _bracket(String key) => needsQuoting(key)
    ? '["${key.replaceAll(r'\', r'\\').replaceAll('"', r'\"')}"]'
    : '[$key]';

/// The path of the member [key] of what is at [owner] (`''` for the root).
String memberPath(String owner, String key) {
  if (isBareName(key)) return owner.isEmpty ? key : '$owner.$key';
  return '$owner${_bracket(key)}';
}

/// The path of the entry at [position] of the list at [owner].
String entryPath(String owner, int position) => '$owner[$position]';

/// The path of what holds [path], in the spelling [path] has: `''` for a
/// member of the record.
///
/// Cut from the text rather than written anew from the steps, which do not
/// say whether a key was a member's (`a.b`) or a map entry's (`a[b]`).
String ownerPath(String path) {
  final starts = <int>[];
  _parse(path, starts);
  return starts.isEmpty ? '' : path.substring(0, starts.last);
}

/// What [path] goes through, one step more each, [path] itself last; none
/// for `''`. Throws [FormatException] for text off the grammar.
List<String> prefixesOf(String path) {
  final starts = <int>[];
  _parse(path, starts);
  return [
    for (var at = 1; at < starts.length; at++) path.substring(0, starts[at]),
    if (starts.isNotEmpty) path,
  ];
}

/// The path of the entry under [key] of the map at [owner].
String keyedPath(String owner, String key) => '$owner${_bracket(key)}';

/// Where the bracket opened at [open] of [text] closes, its index or key
/// written as a path writes one, or -1 where it does not.
int closingBracket(String text, int open) {
  var at = open + 1;
  if (at >= text.length || text[at] != '"') return text.indexOf(']', at);
  for (at += 1; at < text.length; at++) {
    if (text[at] == r'\') {
      at += 1;
    } else if (text[at] == '"') {
      final close = at + 1;
      return close < text.length && text[close] == ']' ? close : -1;
    }
  }
  return -1;
}

/// Whether [path] is [owner] or lies under it.
bool isAtOrUnder(String path, String owner) =>
    path == owner ||
    (owner.isEmpty) ||
    path.startsWith('$owner.') ||
    path.startsWith('$owner[');

/// One step of a path: a member or map key (`String`), or a bracket that
/// may be a position (`int`) or the key its digits spell.
sealed class Step {
  const Step();
}

/// A member, or a quoted or non-numeric bracket key.
final class KeyStep extends Step {
  const KeyStep(this.key);
  final String key;
}

/// A bracket holding a position; on a map it is the key its digits spell.
final class PositionStep extends Step {
  const PositionStep(this.position);
  final int position;
  String get key => '$position';
}

/// [path] without its list positions and map keys: `agents[1].env[PATH]` as
/// `agents.env`, the same for every entry. A member is written with brackets
/// too when its name is not bare, so [isMap] is asked, with the owner's path,
/// whether such a key is one of a map.
String fieldPathOf(String path, bool Function(String owner) isMap) {
  if (!path.contains('[')) return path;
  final starts = <int>[];
  final steps = _parse(path, starts);
  var out = '';
  for (var at = 0; at < steps.length; at++) {
    final step = steps[at];
    if (step is! KeyStep) continue;
    final start = starts[at];
    if (path[start] == '[' &&
        (isBareName(step.key) || isMap(path.substring(0, start)))) {
      continue;
    }
    out = memberPath(out, step.key);
  }
  return out;
}

/// The steps of [path]; throws [FormatException] for text off the grammar.
List<Step> parsePath(String path) => _parse(path, <int>[]);

/// [parsePath], with where each step begins in [path], its separator or
/// bracket included, added to [starts].
List<Step> _parse(String path, List<int> starts) {
  final steps = <Step>[];
  var at = 0;
  var first = true;
  while (at < path.length) {
    starts.add(at);
    final c = path[at];
    if (c == '[') {
      at += 1;
      if (at < path.length && path[at] == '"') {
        at += 1;
        final key = StringBuffer();
        while (true) {
          if (at >= path.length) {
            throw FormatException('an unclosed quote', path, at);
          }
          final d = path[at];
          if (d == '"') break;
          if (d == r'\') {
            at += 1;
            if (at >= path.length) {
              throw FormatException('a bad escape', path, at);
            }
          }
          key.write(path[at]);
          at += 1;
        }
        at += 1;
        if (at >= path.length || path[at] != ']') {
          throw FormatException('text after a quoted key', path, at);
        }
        steps.add(KeyStep(key.toString()));
      } else {
        final end = path.indexOf(']', at);
        if (end < 0) throw FormatException('an unclosed bracket', path, at);
        final text = path.substring(at, end);
        if (text.isEmpty || text.contains('[')) {
          throw FormatException('a bad bracket', path, at);
        }
        final position = _positionOf(text);
        steps.add(position == null ? KeyStep(text) : PositionStep(position));
        at = end;
      }
      at += 1;
    } else {
      if (!first) {
        if (c != '.') throw FormatException('a missing separator', path, at);
        at += 1;
      }
      var end = at;
      while (end < path.length && !'.[]'.contains(path[end])) {
        end += 1;
      }
      if (end == at) throw FormatException('an empty member', path, at);
      steps.add(KeyStep(path.substring(at, end)));
      at = end;
    }
    first = false;
  }
  return steps;
}

/// [path] with each position in a list spelled as that entry's identity
/// (`agents[#7].name`), which [idsOf] answers for the list at an owner's
/// path: what stays the same of a field while its entry moves. What [within]
/// says a step goes through is written before it, after `[]`, which no path
/// holds. A name to compare, not a path.
String entryPlace(
  String path,
  List<int> Function(String owner) idsOf, [
  String? Function(String owner, Step step)? within,
]) {
  final starts = <int>[];
  final steps = _parse(path, starts);
  final out = StringBuffer();
  for (var at = 0; at < steps.length; at++) {
    final start = starts[at];
    final end = at + 1 < starts.length ? starts[at + 1] : path.length;
    final step = steps[at];
    final owner = path.substring(0, start);
    if (within?.call(owner, step) case final through?) out.write('[]$through');
    final ids = step is PositionStep ? idsOf(owner) : null;
    final written = path.substring(start, end);
    if (step is PositionStep && ids != null && step.position < ids.length) {
      out.write('[#${ids[step.position]}]');
    } else if (step is KeyStep && written.startsWith('[#')) {
      // A key that reads as an identity is quoted.
      out.write('[${jsonEncode(step.key)}]');
    } else {
      out.write(written);
    }
  }
  return out.toString();
}
