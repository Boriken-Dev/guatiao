// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/// The schema a path leads to in a value: guatiao_intake's `resolve`, but
/// for the arm of each variant on the way, which is the one the value holds.
library;

import 'paths.dart';

/// What [schemaAt] found.
class SchemaAt {
  SchemaAt._(this.node, this._through, {this.varies = false});

  /// Whether a variant is on the way, so that what the value holds says
  /// where the path leads.
  final bool varies;

  /// The schema as it is written: the map itself, the same one each time.
  final Map<Object?, Object?> node;

  /// The containers on the way, when an arm a value holds was followed.
  final List<(_Kind, String)>? _through;

  /// The record holding [node] alone where the path leads, so that the
  /// library finds by the same path what the arms followed declare; `null`
  /// when no arm was, and the record's own schema says the same.
  Map<String, Object?>? get narrowed {
    final through = _through;
    if (through == null) return null;
    var out = node.cast<String, Object?>();
    for (final (kind, name) in through.reversed) {
      out = switch (kind) {
        _Kind.list => {'type': 'array', 'items': out},
        _Kind.tuple => {
          'type': 'array',
          'prefixItems': [...List.filled(int.parse(name), true), out],
        },
        _Kind.openMap => {'type': 'object', 'additionalProperties': out},
        _ => {
          'type': 'object',
          'properties': {name: out},
        },
      };
    }
    return out;
  }
}

/// The schema [steps], those of the path [written], lead to in [root], or
/// `null` where they name nothing; [root] itself when [whole]. [held] answers
/// what the tag [tag] of the variant that many steps down holds: the arm it
/// names is followed, and where it names none that has the next step, the
/// first arm that does.
SchemaAt? schemaAt(
  Map<Object?, Object?> root,
  String written,
  List<Step> steps,
  Object? Function(int depth, String tag) held, {
  bool whole = false,
}) {
  if (whole) return SchemaAt._(root, null);
  if (steps.isEmpty) return null;
  // A name that is a field outright is that field, whatever it holds.
  final direct = _member(root, written);
  if (direct != null) return SchemaAt._(direct, null);

  var at = root;
  var followed = false;
  var varies = false;
  final through = <(_Kind, String)>[];
  for (var depth = 0; depth < steps.length; depth++) {
    final step = steps[depth];
    final name = switch (step) {
      KeyStep(:final key) => key,
      PositionStep(:final key) => key,
    };
    var (kind, node) = _read(at);
    if (kind == _Kind.union) {
      final alternative = _alternative(node, step);
      if (alternative == null) return null;
      (kind, node) = _read(alternative);
    }
    Map<Object?, Object?>? next;
    if (kind == _Kind.variant) {
      varies = true;
      final tag = node['x-variant-tag'] as String;
      final arms = (node['oneOf'] as List).whereType<Map<Object?, Object?>>();
      final chosen = held(depth, tag);
      if (chosen != null) {
        for (final arm in arms) {
          final named = _member(arm, tag);
          if (named == null || named['const'] != chosen) continue;
          next = _member(arm, name);
          followed = followed || next != null;
          break;
        }
      }
      // A variant that is [root] itself declares no field of its own: only
      // the arm held answers for one.
      if (next == null && depth > 0) {
        for (final arm in arms) {
          next = _member(arm, name);
          if (next != null) break;
        }
      }
    } else if (kind == _Kind.object || depth == 0 && kind == _Kind.other) {
      next = _member(node, name);
    } else {
      final entry = switch (kind) {
        _Kind.openMap => node['additionalProperties'],
        _Kind.list when step is PositionStep => node['items'],
        _Kind.tuple when step is PositionStep => switch (node['prefixItems']) {
          final List<Object?> all when step.position < all.length =>
            all[step.position],
          _ => null,
        },
        _ => null,
      };
      next = entry is Map ? entry : null;
    }
    if (next == null) return null;
    through.add((kind, name));
    at = next;
  }
  return SchemaAt._(at, followed ? through : null, varies: varies);
}

/// What a schema is stepped into as.
enum _Kind { object, openMap, list, tuple, variant, union, other }

Map<Object?, Object?>? _member(Map<Object?, Object?> node, String name) {
  final properties = node['properties'];
  final member = properties is Map ? properties[name] : null;
  return member is Map ? member : null;
}

/// The alternative of the union [node] that [step] goes into: an array's for
/// a position, else an object's.
Map<Object?, Object?>? _alternative(Map<Object?, Object?> node, Step step) {
  Map<Object?, Object?>? first(Set<_Kind> wanted) {
    for (final arm in node['anyOf'] as List) {
      if (arm is Map && wanted.contains(_read(arm).$1)) return arm;
    }
    return null;
  }

  return (step is PositionStep
          ? first(const {_Kind.list, _Kind.tuple})
          : null) ??
      first(const {_Kind.object, _Kind.openMap});
}

/// The kind of [schema] as the library reads it, and the schema inside the
/// wrappers it reads through: `anyOf: [X, null]` and a lone `allOf: [X]`.
(_Kind, Map<Object?, Object?>) _read(Map<Object?, Object?> schema) {
  var node = schema;
  while (true) {
    final inner = _unwrapped(node);
    if (inner == null) break;
    node = inner;
  }
  final arms = node['oneOf'];
  final tagged = node['x-variant-tag'] is String;
  // A choice of fixed values is stepped into by nothing.
  if (node.containsKey(r'$ref') ||
      node['enum'] is List ||
      node.containsKey('const') ||
      !node.containsKey('x-variant-tag') &&
          arms is List &&
          arms.isNotEmpty &&
          arms.every((arm) => arm is Map && arm.containsKey('const'))) {
    return (_Kind.other, node);
  }
  final kind = switch (_type(node)) {
    null when node.containsKey('anyOf') =>
      node['anyOf'] is List ? _Kind.union : _Kind.other,
    null when arms is List && tagged => _Kind.variant,
    'array' when node['prefixItems'] is List => _Kind.tuple,
    'array' => _Kind.list,
    'object' when tagged => arms is List ? _Kind.variant : _Kind.other,
    'object'
        when !node.containsKey('properties') &&
            node['additionalProperties'] is Map =>
      _Kind.openMap,
    'object' => _Kind.object,
    _ => _Kind.other,
  };
  return (kind, node);
}

/// The one type `type` names, `"null"` aside; `null` when there is no `type`,
/// `''` when it names several or none.
String? _type(Map<Object?, Object?> node) {
  if (!node.containsKey('type')) return null;
  final type = node['type'];
  if (type is String) return type;
  if (type is! List) return '';
  final named = type.where((each) => each != 'null').toList();
  return named.length == 1 && named.single is String
      ? named.single as String
      : '';
}

/// What one wrapper around [node] holds, or `null` when it is none.
Map<Object?, Object?>? _unwrapped(Map<Object?, Object?> node) {
  final any = node['anyOf'];
  if (!node.containsKey('type') && any is List && any.length == 2) {
    bool nothing(Object? arm) =>
        arm is Map &&
        (arm['type'] == 'null' ||
            arm.containsKey('const') && arm['const'] == null);
    final [a, b] = any;
    if (nothing(a) != nothing(b)) {
      final other = nothing(a) ? b : a;
      if (other is Map) return other;
    }
  }
  const own = ['type', 'enum', 'const', 'anyOf', 'oneOf'];
  if (node['allOf'] case [final Map<Object?, Object?> only]
      when !own.any(node.containsKey)) {
    return only;
  }
  return null;
}
