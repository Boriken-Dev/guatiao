// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// What stands in a form, taken to compare with later. Of a secret only the
// number of the last write to it is kept: never its content, nor anything
// made from it.

part of 'form_model.dart';

/// What stands at one place, and under it.
class _Node {
  /// `(Tag, String)` for a value, an `int` (the write's number) for a
  /// secret, `null` for a map, a list and no value.
  Object? leaf;
  Map<String, _Node>? members;
  List<_Node>? entries;

  /// The id of each of [entries].
  List<int>? ids;

  /// There though it holds nothing: a map's entry, or a union's arm of
  /// fields.
  bool present = false;

  /// Text typed that did not read; for a secret, the write's number.
  Object? draft;

  /// A host holds it, and nothing was written there.
  bool held = false;

  /// The id of a part not ready here and the latest write under it: what it
  /// holds is not looked into, since what is secret in it is not known.
  (String?, int)? unread;

  /// Whether this says the same as nothing at all: an empty map or list is
  /// what a value given and taken back leaves behind.
  bool get isNothing =>
      leaf == null &&
      draft == null &&
      unread == null &&
      !held &&
      !present &&
      (members?.values.every((member) => member.isNothing) ?? true) &&
      (entries?.isEmpty ?? true);

  bool get hasSecret =>
      leaf is int ||
      draft is int ||
      held ||
      unread != null ||
      (members?.values.any((member) => member.hasSecret) ?? false) ||
      (entries?.any((entry) => entry.hasSecret) ?? false);

  static bool same(_Node? a, _Node? b) {
    if (a == null || a.isNothing) return b == null || b.isNothing;
    if (b == null ||
        a.leaf != b.leaf ||
        a.draft != b.draft ||
        a.held != b.held ||
        a.present != b.present ||
        a.unread != b.unread) {
      return false;
    }
    final entries = a.entries ?? const <_Node>[];
    final others = b.entries ?? const <_Node>[];
    if (entries.length != others.length) return false;
    for (var at = 0; at < entries.length; at++) {
      // Secrets are not told apart by value, so their entries are by id.
      if ((entries[at].hasSecret || others[at].hasSecret) &&
          a.ids![at] != b.ids![at]) {
        return false;
      }
      if (!same(entries[at], others[at])) return false;
    }
    return {
      ...?a.members?.keys,
      ...?b.members?.keys,
    }.every((key) => same(a.members?[key], b.members?[key]));
  }

  @override
  String toString() =>
      '(${[?leaf, ?draft, ?unread, if (held) 'held', ?members, ?entries].join(' ')})';
}

/// The node at [path] under [root]; the one of a part not ready for a path
/// inside it.
_Node? _under(_Node root, String path) {
  _Node? at = root;
  for (final step in parsePath(path)) {
    if (at == null || at.unread != null) return at;
    final entries = at.entries;
    at = step is PositionStep && entries != null
        ? (step.position < entries.length ? entries[step.position] : null)
        : at.members?[FormModel._keyOf(step)];
  }
  return at;
}

/// [was] with what [now] has at [steps] below them in its place.
_Node? _patched(_Node? was, _Node? now, List<Step> steps) {
  // Nothing lies inside a value, and a part not ready is not looked into:
  // what holds it is taken whole.
  if (steps.isEmpty || now?.leaf != null || now?.unread != null) return now;
  final step = steps.first;
  final rest = steps.sublist(1);
  final out = _Node()
    ..draft = now?.draft
    ..held = now?.held ?? false
    ..present = now?.present ?? false;
  final listed = now?.entries ?? (now == null ? was?.entries : null);
  if (step is PositionStep && listed != null) {
    final entries = now?.entries ?? const <_Node>[];
    final position = step.position;
    // An entry that is gone is settled with its list.
    if (position >= entries.length) return now;
    final kept = [...?was?.entries];
    final ids = [...?was?.ids];
    final id = now!.ids![position];
    var at = ids.indexOf(id);
    if (at < 0) {
      at = position < kept.length ? position : kept.length;
      kept.insert(at, _Node());
      ids.insert(at, id);
    }
    kept[at] = _patched(kept[at], entries[position], rest) ?? _Node();
    return out
      ..entries = kept
      ..ids = ids;
  }
  final key = FormModel._keyOf(step);
  final members = {...?was?.members};
  final member = _patched(members[key], now?.members?[key], rest);
  if (member != null) {
    members[key] = member;
  } else if (was == null && !out.present && !out.held && out.draft == null) {
    // Nothing was there to take, so the beginning gets no group for it.
    return null;
  } else {
    members.remove(key);
  }
  return out..members = members;
}

/// What the schemas that may describe one place say of secrets, every arm of
/// a union and of a variant taken at once: what is a secret in one is kept
/// as one.
class _Shape {
  _Shape._(this.schemas, this.secret);

  /// The schemas at one place, each with the root its `$ref`s are read from.
  final List<(Map<String, Object?>, Map<String, Object?>)> schemas;
  final bool secret;

  factory _Shape.of(Iterable<(Object?, Map<String, Object?>)> given) {
    final found = <(Map<String, Object?>, Map<String, Object?>)>[];
    final seen = Set<Object>.identity();
    var secret = false;
    void add(Object? node, Map<String, Object?> root) {
      if (node is! Map || !seen.add(node)) return;
      final schema = node.cast<String, Object?>();
      found.add((schema, root));
      if (schema['x-sensitive'] == true || schema['writeOnly'] == true) {
        secret = true;
      }
      if (schema[r'$ref'] case final String ref) {
        add(FormModel._definition(root, ref), root);
      }
      for (final keyword in const ['allOf', 'anyOf', 'oneOf']) {
        if (schema[keyword] case final List<Object?> arms) {
          for (final arm in arms) {
            add(arm, root);
          }
        }
      }
      add(schema['then'], root);
      add(schema['else'], root);
      if (schema['dependentSchemas'] case final Map<Object?, Object?> all) {
        for (final dependent in all.values) {
          add(dependent, root);
        }
      }
    }

    for (final (node, root) in given) {
      add(node, root);
    }
    return _Shape._(found, secret);
  }

  factory _Shape.root(Map<String, Object?> schema) =>
      _Shape.of([(schema, schema)]);

  bool declares(String key) => schemas.any((schema) {
    final properties = schema.$1['properties'];
    return properties is Map && properties.containsKey(key);
  });

  _Shape member(String key) => _Shape.of([
    for (final (node, root) in schemas) ...[
      if (node['properties'] case final Map<Object?, Object?> properties
          when properties.containsKey(key))
        (properties[key], root)
      else
        (node['additionalProperties'], root),
      if (node['patternProperties'] case final Map<Object?, Object?> patterns)
        for (final pattern in patterns.values) (pattern, root),
    ],
  ]);

  _Shape entry(int position) => _Shape.of([
    for (final (node, root) in schemas) ...[
      (node['items'], root),
      if (node['prefixItems'] case final List<Object?> prefix
          when position < prefix.length)
        (prefix[position], root),
    ],
  ]);
}

/// [text], a number, spelled one way for each value (`1.50` as `15e-1`).
String _decimal(String text) {
  final match = RegExp(
    r'^([+-]?)([0-9]+)(?:\.([0-9]+))?(?:[eE]([+-]?[0-9]+))?$',
  ).firstMatch(text);
  final scale = match == null ? null : int.tryParse(match[4] ?? '0');
  if (match == null || scale == null) return text;
  var digits = BigInt.parse('${match[2]}${match[3] ?? ''}');
  if (digits == BigInt.zero) return '0';
  var exponent = scale - (match[3]?.length ?? 0);
  final ten = BigInt.from(10);
  while (digits % ten == BigInt.zero) {
    digits ~/= ten;
    exponent += 1;
  }
  return '${match[1] == '-' ? '-' : ''}${digits}e$exponent';
}

extension _Standings on FormModel {
  /// Everything that stands now.
  _Node _standingTree() {
    final root = _read(tree, '', _Shape.root(schema.node), false);
    for (final MapEntry(:key, :value) in _drafts.entries) {
      _graft(root, key).draft = _secretAt(key) ? _latest(key) : value;
    }
    for (final path in _held) {
      if (_heldNow(path)) _graft(root, path).held = true;
    }
    for (final MapEntry(key: place, value: state) in _parts.entries) {
      if (state.answer != null && state.compiled == null) {
        _graft(root, place).unread = (state.id, _latest(place));
      }
    }
    return root;
  }

  _Node _read(guatiao.Ref at, String path, _Shape shape, bool within) {
    var secret = within || shape.secret || (path.isNotEmpty && _isSecret(path));
    final node = _Node();
    switch (at.tag) {
      case guatiao.Tag.map:
        final own = path.isEmpty ? schema : field(path);
        node.present = path.isNotEmpty && own?.memberArm != null;
        final open = own?.isOpenMap ?? false;
        final map = at.asMap();
        node.members = {
          for (final key in map.keys)
            key: _readMember(
              map[key]!,
              open ? keyedPath(path, key) : memberPath(path, key),
              path,
              key,
              shape,
              secret,
            )..present |= open,
        };
      case guatiao.Tag.list:
        final list = at.asList();
        node.entries = [
          for (var i = 0; i < list.length; i++)
            _read(list[i], entryPath(path, i), shape.entry(i), secret),
        ];
        node.ids = entryIds(path);
      case guatiao.Tag.nullValue:
        node.leaf = (at.tag, '');
      default:
        // One value may stand where a list of secrets may.
        secret =
            secret ||
            (field(path)?.oneOrManyArm != null && shape.entry(0).secret);
        node.leaf = secret
            ? _stamp(path)
            : (
                at.tag,
                switch (at.tag) {
                  guatiao.Tag.number => _decimal(
                    at.toDart(numbers: guatiao.Numbers.text) as String,
                  ),
                  guatiao.Tag.bytes => base64Encode(at.toDart() as List<int>),
                  _ => '${at.toDart()}',
                },
              );
    }
    return node;
  }

  /// [at], the member [key] of the map at [holder], read by the schema of the
  /// part it belongs to, if any.
  _Node _readMember(
    guatiao.Ref at,
    String path,
    String holder,
    String key,
    _Shape shape,
    bool secret,
  ) {
    _Node unread(String? id) => _Node()..unread = (id, _latest(path));
    final part = _parts[path];
    if (part != null && !part.beside && part.answer != null) {
      final compiled = part.compiled;
      if (compiled == null) return unread(part.id);
      return _read(
        at,
        path,
        _Shape.root(compiled.schema.node),
        secret || shape.member(key).secret,
      );
    }
    if (!shape.declares(key)) {
      (String?,)? pending;
      for (final MapEntry(key: place, value: state) in _parts.entries) {
        if (!state.beside || state.answer == null) continue;
        if (ownerPath(place) != holder) continue;
        final compiled = state.compiled;
        if (compiled == null) {
          pending = (state.id,);
        } else if (compiled.schema.member(key) != null) {
          final own = _Shape.root(compiled.schema.node).member(key);
          return _read(at, path, own, secret);
        }
      }
      if (pending != null) return unread(pending.$1);
    }
    // What no schema describes may be a secret of a part not chosen.
    final own = shape.member(key);
    return _read(
      at,
      path,
      own,
      secret || (_partFor != null && own.schemas.isEmpty),
    );
  }

  /// Whether [steps] go into an entry of a list or a map, to something
  /// inside it, that the beginning does not have or that is not there now.
  bool _insideNewEntry(List<Step> steps) {
    var was = _beginning?._node;
    var path = '';
    for (var i = 0; i < steps.length - 1; i++) {
      final step = steps[i];
      final now = path.isEmpty ? tree : _at(path);
      final list = now?.tag == guatiao.Tag.list;
      if (step is PositionStep && (list || was?.entries != null)) {
        if (!list || step.position >= now!.asList().length) return true;
        final found = was?.ids?.indexOf(entryIds(path)[step.position]) ?? -1;
        if (found < 0) return true;
        was = was!.entries![found];
        path = entryPath(path, step.position);
        continue;
      }
      final key = FormModel._keyOf(step);
      final entry = path.isNotEmpty && _keysEntries(path);
      was = was?.members?[key];
      if (entry &&
          (was == null ||
              now?.tag != guatiao.Tag.map ||
              !now!.asMap().keys.contains(key))) {
        return true;
      }
      path = entry ? keyedPath(path, key) : memberPath(path, key);
    }
    return false;
  }

  /// Whether the keys of a map at [path] are entries, not declared fields.
  bool _keysEntries(String path) {
    final schema = field(path);
    return schema == null ||
        !(schema.hasMembers ||
            schema.variantTag != null ||
            schema.memberArm != null ||
            schema.oneOrManyArm != null);
  }

  /// The node at [path], made where nothing stands.
  _Node _graft(_Node root, String path) {
    var at = root;
    for (final step in parsePath(path)) {
      final entries = at.entries;
      if (step is PositionStep &&
          entries != null &&
          step.position < entries.length) {
        at = entries[step.position];
      } else {
        at = (at.members ??= {})[FormModel._keyOf(step)] ??= _Node();
      }
    }
    return at;
  }

  /// Whether what is typed at [path] is a secret's.
  bool _secretAt(String path) {
    for (var at = path; at.isNotEmpty; at = ownerPath(at)) {
      if (_isSecret(at)) return true;
    }
    var shape = _Shape.root(schema.node);
    for (final step in parsePath(path)) {
      shape = step is PositionStep
          ? _Shape.of([
              ...shape.entry(step.position).schemas,
              ...shape.member(step.key).schemas,
            ])
          : shape.member(FormModel._keyOf(step));
      if (shape.secret) return true;
    }
    return false;
  }

  /// Notes a write at [path], which what was written under it gives way to.
  void _wrote(String path) {
    _unwrote(path);
    _secretWrites[path] = _mutated[path] = ++_writes;
  }

  /// Forgets the writes at and under [path], whose values are gone.
  void _unwrote(String path) {
    _secretWrites.removeWhere((key, _) => isAtOrUnder(key, path));
    _mutated[path] = ++_writes;
  }

  /// The number of the last write at [path] or above it.
  int _stamp(String path) => _secretWrites.entries.fold(
    0,
    (last, write) =>
        isAtOrUnder(path, write.key) && write.value > last ? write.value : last,
  );

  /// The number of the last change at, above or under [path].
  int _latest(String path) => _mutated.entries.fold(
    0,
    (last, change) =>
        (isAtOrUnder(path, change.key) || isAtOrUnder(change.key, path)) &&
            change.value > last
        ? change.value
        : last,
  );
}

class _Standing implements Standing {
  _Standing(this._node, this._writes, this._readings);

  _Node? _node;
  final int _writes;

  /// How many of the model's parts read since were taken in.
  int _readings;

  /// Takes in the parts that became readable at or near [path] since, and
  /// were not written: reading what was not looked into is no change.
  void _catchUp(FormModel model, _Node? now, String path) {
    for (final (place, id, regions) in model._readings.skip(_readings)) {
      final within = isAtOrUnder(path, place);
      if (!within && !isAtOrUnder(place, path)) continue;
      final steps = within ? null : parsePath(place);
      final depth = parsePath(path).length;
      final there = within
          ? _node
          : _node == null
          ? null
          : _under(_node!, _from(steps!, depth));
      if (there?.unread?.$1 != id || there?.unread == null) continue;
      if (model._latest(place) > _writes) continue;
      if (within) {
        _node = now;
        continue;
      }
      for (final region in regions) {
        final below = parsePath(region).sublist(depth);
        _node = _patched(_node, now, below);
      }
    }
    _readings = model._readings.length;
  }

  /// The steps from [depth] on, as a path.
  static String _from(List<Step> steps, int depth) => steps
      .skip(depth)
      .fold(
        '',
        (path, step) => switch (step) {
          KeyStep(:final key) => memberPath(path, key),
          PositionStep(:final position) => entryPath(path, position),
        },
      );
}

class _StandingNow implements StandingNow {
  _StandingNow(this._model) : _root = _model._standingTree();

  final FormModel _model;
  final _Node _root;

  @override
  bool has(String path) => !(_under(_root, path)?.isNothing ?? true);

  @override
  _Standing at(String path) =>
      _Standing(_under(_root, path), _model._writes, _model._readings.length);

  @override
  bool stands(Standing was, String path) {
    final now = _under(_root, path);
    was as _Standing;
    was._catchUp(_model, now, path);
    return _Node.same(was._node, now);
  }
}

/// What stands in [model] now.
StandingNow standingOf(FormModel model) => _StandingNow(model);
