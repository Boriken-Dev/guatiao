// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/// Local `$ref`s replaced by the schemas they name, by the rules of
/// guatiao's `inline_refs`.
library;

const _definitions = [r'$defs', 'definitions'];

/// Keywords whose value is an instance, where a `$ref` is data.
const _data = ['default', 'const', 'examples', 'enum'];

/// Keywords whose value maps names to schemas.
const _names = [
  'properties',
  r'$defs',
  'definitions',
  'patternProperties',
  'dependentSchemas',
];

/// The nesting past which a reference stays as written.
const _deepest = 128;

/// [schema] with each local reference to an object schema replaced by a
/// copy of it, the keywords beside the `$ref` laid over it. A reference
/// elsewhere, to nothing, back into what is being expanded or past the
/// size bound stays as written, so the root keeps its definitions. A
/// schema with no reference is answered as it is.
Map<String, Object?> inlineRefs(Map<String, Object?> schema) {
  if (!_refers(schema)) return schema;
  final inliner = _Inliner(schema, _size(schema) * 32 + 256 * 1024);
  final out = inliner.schema(schema, 0, root: true) as Map<String, Object?>;
  for (final under in _definitions) {
    if (schema[under] case final found?) out[under] = found;
  }
  return out;
}

bool _refers(Object? node) => switch (node) {
  Map() => node[r'$ref'] is String || node.values.any(_refers),
  List<Object?>() => node.any(_refers),
  _ => false,
};

/// What copying [value] costs: one per node and one per character of text.
int _size(Object? value) {
  var total = 0;
  final stack = [value];
  while (stack.isNotEmpty) {
    final next = stack.removeLast();
    total++;
    switch (next) {
      case Map():
        for (final MapEntry(:key, :value) in next.entries) {
          total += '$key'.length;
          stack.add(value);
        }
      case List<Object?>():
        stack.addAll(next);
      case String():
        total += next.length;
    }
  }
  return total;
}

class _Inliner {
  _Inliner(this.root, this.budget);

  final Map<String, Object?> root;
  final int budget;
  var spent = 0;

  /// The definitions being expanded now.
  final active = <String>{};

  /// Each definition's size as written.
  final sizes = <String, int>{};

  /// The definition [node]'s `$ref` names, when it can be expanded.
  (String, Map<Object?, Object?>)? target(Map<Object?, Object?> node) {
    final reference = node[r'$ref'];
    if (reference is! String) return null;
    for (final under in _definitions) {
      final prefix = '#/$under/';
      if (!reference.startsWith(prefix)) continue;
      final name = reference
          .substring(prefix.length)
          .replaceAll('~1', '/')
          .replaceAll('~0', '~');
      final definitions = root[under];
      if (active.contains(name) || definitions is! Map) return null;
      final found = definitions[name];
      return found is Map ? (name, found) : null;
    }
    return null;
  }

  /// [node] as a schema, a chain of references followed where it stands.
  Object? schema(Object? node, int depth, {bool root = false}) {
    final referrers = <Map<Object?, Object?>>[];
    final followed = <String>[];
    var current = node;
    while (current is Map && depth < _deepest) {
      final found = target(current);
      if (found == null) break;
      final (name, to) = found;
      if (spent + (sizes[name] ??= _size(to)) > budget) break;
      referrers.add(current);
      active.add(name);
      followed.add(name);
      current = to;
    }
    Object? out = current;
    if (current is Map) {
      final map = object(current, depth, root: root && referrers.isEmpty);
      // The outermost referrer last, so that it wins.
      for (var i = referrers.length - 1; i >= 0; i--) {
        for (final MapEntry(:key, :value) in referrers[i].entries) {
          final name = '$key';
          if (name == r'$ref' ||
              (root && i == 0 && _definitions.contains(name)) ||
              // A secret mark is never taken off.
              ((name == 'x-sensitive' || name == 'writeOnly') &&
                  map[name] == true)) {
            continue;
          }
          map[name] = entry(name, value, depth);
        }
      }
      out = map;
    } else {
      spent += _size(current);
    }
    active.removeAll(followed);
    return out;
  }

  Map<String, Object?> object(
    Map<Object?, Object?> node,
    int depth, {
    required bool root,
  }) {
    spent++;
    final out = <String, Object?>{};
    for (final MapEntry(:key, :value) in node.entries) {
      final name = '$key';
      if (root && _definitions.contains(name)) continue;
      spent += name.length;
      out[name] = entry(name, value, depth);
    }
    return out;
  }

  /// The value under the keyword [key], read as that keyword says.
  Object? entry(String key, Object? value, int depth) {
    if (_data.contains(key)) {
      spent += _size(value);
      return value;
    }
    if (_names.contains(key) && value is Map) {
      spent++;
      return <String, Object?>{
        for (final MapEntry(key: name, value: each) in value.entries)
          '$name': schema(each, depth + 2),
      };
    }
    if (value is List<Object?>) {
      spent++;
      return [for (final each in value) schema(each, depth + 2)];
    }
    return schema(value, depth + 1);
  }
}
