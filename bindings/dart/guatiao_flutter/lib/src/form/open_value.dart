// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// What a model holds that is known to be no secret, built up from its walk:
// a part is here because something says it is open, never for want of a
// mark.
part of 'form_model.dart';

/// Two placeholders: a position of a redacted value was masked when it holds
/// each of them in turn, which no held text does.
const _placeholders = ('a', 'b');

/// Whether a field of [schema] holds a single value.
bool _saysScalar(FieldSchema schema) =>
    schema.choices != null ||
    schema.types.any(
      const {
        'string',
        'integer',
        'number',
        'boolean',
        'null',
        'bytes',
      }.contains,
    ) ||
    schema.arms.any(_saysScalar);

/// Whether [schema], or a form's [hints] for it, marks a secret at any depth.
bool marksSecret(FieldSchema schema, FieldHints hints) =>
    FormModel._hasSecret(schema.node) ||
    FormModel._hasPasswordWidget(hints.node);

/// What is known to be open of each entry of the list at [path], drawn whole:
/// `null` for an entry of which nothing is.
List<Object?> openEntries(FormModel model, String path) {
  final held = model._at(path);
  final visit = model
      ._walk(hiddenToo: true)
      .where((visit) => visit.path == path)
      .firstOrNull;
  if (held == null || visit == null || !model._isOpen(visit)) return const [];
  final open = model._openLeaf(held, visit)?.$1;
  return held.tag == guatiao.Tag.list
      ? open as List<Object?>? ?? const []
      : [open];
}

extension _Open on FormModel {
  Map<String, Object?> _openRecord() {
    // A part is asked for a hidden field and for none inside it, so with
    // parts what is under a hidden one is unknown.
    final visits = {
      for (final visit in _walk(hiddenToo: _partFor == null)) visit.path: visit,
    };
    return _openMembers(tree, '', visits, _unsetNulls());
  }

  bool _isOpen(_Visit visit) {
    final part = visit.part;
    return !(part?.answer != null && !part!.beside && part.compiled == null) &&
        !visit.secret &&
        !_secretAt(visit.path) &&
        !_Shape.of([(visit.node, visit.root)]).secret;
  }

  /// The members of the map [at], at [path], that have a field which is open,
  /// with the [nulls] written there; a variant's [tag] besides.
  Map<String, Object?> _openMembers(
    guatiao.Ref at,
    String path,
    Map<String, _Visit> visits,
    List<String> nulls, {
    String? tag,
  }) {
    final held = at.asMap();
    final out = <String, Object?>{};
    for (final key in held.keys) {
      final child = memberPath(path, key);
      if (key == tag) {
        final name = held[key]!;
        if (name.tag != guatiao.Tag.map &&
            name.tag != guatiao.Tag.list &&
            !_secretAt(child)) {
          out[key] = name.toDart();
        }
        continue;
      }
      final visit = visits[child];
      if (visit == null || !_isOpen(visit)) continue;
      if (_openField(held[key]!, visit, visits, nulls) case (final found,)) {
        out[key] = found;
      }
    }
    for (final empty in nulls) {
      if (ownerPath(empty) != path) continue;
      final visit = visits[empty];
      if (visit != null && _isOpen(visit)) {
        out[FormModel._keyOf(parsePath(empty).last)] = null;
      }
    }
    return out;
  }

  /// What is open of [value], held by the open field of [visit], or `null`
  /// when the field is to be left out.
  (Object?,)? _openField(
    guatiao.Ref value,
    _Visit visit,
    Map<String, _Visit> visits,
    List<String> nulls,
  ) {
    final path = visit.path;
    final schema = visit.schema;
    final tag = value.tag;
    if (tag == guatiao.Tag.nullValue) return (null,);
    if (schema.variantTag case final variant?) {
      if (tag != guatiao.Tag.map ||
          schema.variantArm(variantName(path, schema)) == null) {
        return null;
      }
      return (_openMembers(value, path, visits, nulls, tag: variant),);
    }
    Object? entry(guatiao.Ref at, String path) =>
        at.tag == guatiao.Tag.map && !_secretAt(path)
        ? _openMembers(at, path, visits, nulls)
        : null;
    // An entry of variants is opened as a variant field is, `{}` while it
    // holds nothing; `null` when it is to be left out.
    (Object?,)? variantEntry(guatiao.Ref at, String path) {
      final empty = at.tag == guatiao.Tag.map && at.asMap().keys.isEmpty;
      final visit = visits[path];
      // Not walked: under a field no part was asked inside.
      if (visit == null) {
        return at.tag == guatiao.Tag.map ? (<String, Object?>{},) : null;
      }
      if (!_isOpen(visit)) return null;
      return empty
          ? (<String, Object?>{},)
          : _openField(at, visit, visits, nulls);
    }

    if (tag == guatiao.Tag.map) {
      if (schema.memberArm != null || schema.hasMembers) {
        return (_openMembers(value, path, visits, nulls),);
      }
      if (schema.isOpenMap && schema.values?.variantTag != null) {
        final entries = value.asMap();
        return (
          <String, Object?>{
            for (final key in entries.keys)
              if (variantEntry(entries[key]!, keyedPath(path, key)) case (
                final found,
              ))
                key: found,
          },
        );
      }
      if (schema.isOpenMap && schema.values?.hasMembers == true) {
        final entries = value.asMap();
        return (
          <String, Object?>{
            for (final key in entries.keys)
              if (!_secretAt(keyedPath(path, key)))
                key: entry(entries[key]!, keyedPath(path, key)),
          },
        );
      }
      return _openLeaf(value, visit);
    }
    if (tag == guatiao.Tag.list) {
      if (schema.isList && schema.items?.variantTag != null) {
        final entries = value.asList();
        return (
          [
            for (var i = 0; i < entries.length; i++)
              variantEntry(entries[i], entryPath(path, i))?.$1,
          ],
        );
      }
      if (schema.isList && schema.items?.hasMembers == true) {
        final entries = value.asList();
        return (
          [
            for (var i = 0; i < entries.length; i++)
              entry(entries[i], entryPath(path, i)),
          ],
        );
      }
      return _openLeaf(value, visit);
    }
    return _saysScalar(schema) ? (value.toDart(),) : null;
  }

  /// What is open of a list or a map its field draws whole, by the library's
  /// `redact`, run with each of two placeholders.
  (Object?,)? _openLeaf(guatiao.Ref value, _Visit visit) {
    // A form of the entries may mask what their schema does not mark.
    final fields = hints(visit.scopePath, visit.relative, visit.scopeSchema);
    if (FormModel._hasPasswordWidget(fields.node)) return null;
    final schema = {
      ...visit.node,
      for (final defs in const [r'$defs', 'definitions'])
        if (visit.root[defs] case final found? when visit.node[defs] == null)
          defs: found,
    };
    final first = guatiao.redact(schema, value, placeholder: _placeholders.$1);
    try {
      final second = guatiao.redact(
        schema,
        value,
        placeholder: _placeholders.$2,
      );
      try {
        return _openRead(first, second, visit.schema, visit.path);
      } finally {
        second.close();
      }
    } finally {
      first.close();
    }
  }

  /// What is open at [path], whose schema is [schema], of a value redacted
  /// twice: [a] with the first placeholder and [b] with the second.
  (Object?,)? _openRead(
    guatiao.Ref a,
    guatiao.Ref b,
    FieldSchema? schema,
    String path,
  ) {
    if (schema == null || schema.sensitive || _secretAt(path)) return null;
    switch (a.tag) {
      case guatiao.Tag.nullValue:
        return (null,);
      case guatiao.Tag.string
          when a.toDart() == _placeholders.$1 && b.toDart() == _placeholders.$2:
        return null;
      case guatiao.Tag.list:
        final items =
            schema.items ??
            schema.oneOrManyArm?.items ??
            schema.arms.where((arm) => arm.isList).firstOrNull?.items;
        if (items == null) return null;
        final first = a.asList();
        final second = b.asList();
        return (
          [
            for (var i = 0; i < first.length; i++)
              _openRead(first[i], second[i], items, entryPath(path, i))?.$1,
          ],
        );
      case guatiao.Tag.map:
        final first = a.asMap();
        final second = b.asMap();
        final variant = schema.variantTag;
        final VariantArm? arm;
        final FieldSchema object;
        if (variant != null) {
          arm = schema.variantArm(variantName(path, schema));
          if (arm == null) return null;
          object = arm.schema;
        } else {
          arm = null;
          object = schema.memberArm ?? schema;
        }
        if (arm == null && !object.hasMembers && object.values == null) {
          return null;
        }
        final out = <String, Object?>{};
        for (final key in first.keys) {
          final keyed = arm != null || object.hasMembers;
          final child = keyed ? memberPath(path, key) : keyedPath(path, key);
          final of = key == variant
              ? FieldSchema(const {'type': 'string'})
              : keyed
              ? object.member(key)
              : object.values;
          if (_openRead(first[key]!, second[key]!, of, child) case (
            final found,
          )) {
            out[key] = found;
          }
        }
        return (out,);
      default:
        return _saysScalar(schema) ? (a.toDart(),) : null;
    }
  }
}
