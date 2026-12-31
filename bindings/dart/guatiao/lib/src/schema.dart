// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import 'dart:ffi';

import 'package:ffi/ffi.dart';

import 'bindings.g.dart';
import 'errors.dart';
import 'library.dart' as native;
import 'value.dart';

/// `null` when [schema] accepts [value], otherwise the error map
/// `guatiao_schema_validate` writes: `key` (the field's key, `''` for the
/// root), `known` for an undeclared key or `expected` for a refused value,
/// and `message`. A refused value's map also holds `keyword`, the JSON
/// Schema keyword that refused (`minLength`), and `limit`, its value in the
/// schema (`20`), each left out where the schema gives none. The refused
/// value is never quoted.
///
/// Throws [WrongKind] for a schema that is not a map, and [BadValue]
/// when the refusal map could not be built.
Map<String, Object?>? validate(
  Ref schema,
  Ref value, {
  Pointer<guatiao_alloc>? alloc,
}) {
  final lib = native.core();
  final allocator = alloc ?? lib.alloc;
  final out = calloc<guatiao_value>();
  var filled = false;
  try {
    final status = lib.bindings.guatiao_schema_validate(
      schema.requireNode(),
      value.requireNode(),
      allocator,
      out,
    );
    if (status == Status.ok.code) return null;
    // A value that does not fit is the answer, not a failure: only that
    // one status carries the report.
    if (status != Status.badValue.code || out.ref.tag == Tag.absent.code) {
      checkStatus(status);
    }
    filled = true;
    return (takeValue(out)! as Map).cast<String, Object?>();
  } finally {
    if (!filled) {
      lib.bindings.guatiao_value_free(out);
      calloc.free(out);
    }
  }
}

/// A copy of [value] with every secret replaced by [placeholder].
///
/// A secret is a field whose schema sets `x-sensitive` or `writeOnly`, at
/// any depth: in a nested object, in every element of a list, in a
/// variant's arm. Where the schema stops describing the value (a key it
/// does not declare, say) the value is hidden too, since nothing says it
/// is not a secret. Local `$ref`s are followed.
///
/// [schema] and [value] are [Ref]s or [Value]s, or what [Value.fromDart]
/// takes. The copy is a new [Value] the caller closes. Throws [WrongKind]
/// for a schema that is not a map.
Value redact(
  Object? schema,
  Object? value, {
  String placeholder = '[redacted]',
  Pointer<guatiao_alloc>? alloc,
}) {
  final lib = native.core();
  final allocator = alloc ?? lib.alloc;
  final built = <Value>[];
  Pointer<guatiao_value> nodeOf(Object? item) {
    if (item is Ref) return item.requireNode();
    final v = Value.fromDart(item);
    built.add(v);
    return v.pointer;
  }

  final out = calloc<guatiao_value>();
  try {
    final schemaNode = nodeOf(schema);
    final valueNode = nodeOf(value);
    using((arena) {
      checkStatus(
        lib.bindings.guatiao_schema_redact(
          schemaNode,
          valueNode,
          strOf(arena, placeholder).ref,
          allocator,
          out,
        ),
      );
    });
  } catch (_) {
    lib.bindings.guatiao_value_free(out);
    calloc.free(out);
    rethrow;
  } finally {
    for (final v in built) {
      v.close();
    }
  }
  return Value.adopt(out, alloc: allocator);
}

/// [submitted] with the secrets a form left untouched put back from
/// [stored], unless a destination that binds one changed.
///
/// **A schema with no `x-destination` protects nothing**: whoever may
/// submit the form sends the stored password to a host of their choosing.
/// Mark each host, port and address.
///
/// The write-back half of [redact]. Every secret position (exactly those
/// [redact] replaces, what the schema does not describe included) holding
/// [placeholder] takes the value at the same position in [stored]; a secret
/// holding anything else is kept as typed, and everything else is kept as
/// submitted. [redact] then [unredact] with the form unchanged returns
/// [stored]. Local `$ref`s are followed.
///
/// Positions pair by object key and by the arm a variant selects; a list's
/// elements by the field their schema marks `x-identity`. With no such field
/// they pair by content: an element as redaction shows it, so no secret counts,
/// an undeclared key not counting, and a declared key left out, null or empty,
/// or holding its default being one and the same. A content one element of each
/// list has pairs them wherever they stand; one several have pairs each with
/// its own place, only when those places are the same in both lists, not
/// counting an added one that holds no placeholder; then one element left over
/// on each side, at one place, pairs. Anything else pairs with nothing and is
/// refused: two entries edited in one call, or one moved and edited.
///
/// Throws [SecretsRefused], a [BadValue], naming every placeholder that is
/// refused: one bound by a field marked `x-destination` that changed,
/// appeared or was taken out, and one [stored] has nothing for (a key it
/// lacks, an element that pairs with nothing, another arm). [BadValue]
/// alone is a tree nested too deep, [WrongKind] a schema that is not a map.
///
/// [schema], [submitted] and [stored] are [Ref]s or [Value]s, or what
/// [Value.fromDart] takes. The copy is a new [Value] the caller closes.
Value unredact(
  Object? schema,
  Object? submitted,
  Object? stored, {
  String placeholder = '[redacted]',
  Pointer<guatiao_alloc>? alloc,
}) {
  final lib = native.core();
  final allocator = alloc ?? lib.alloc;
  final built = <Value>[];
  Pointer<guatiao_value> nodeOf(Object? item) {
    if (item is Ref) return item.requireNode();
    final v = Value.fromDart(item);
    built.add(v);
    return v.pointer;
  }

  final out = calloc<guatiao_value>();
  final refused = calloc<guatiao_value>();
  var taken = false;
  try {
    final schemaNode = nodeOf(schema);
    final submittedNode = nodeOf(submitted);
    final storedNode = nodeOf(stored);
    final status = using(
      (arena) => lib.bindings.guatiao_schema_unredact(
        schemaNode,
        submittedNode,
        storedNode,
        strOf(arena, placeholder).ref,
        allocator,
        out,
        refused,
      ),
    );
    if (refused.ref.tag == Tag.list.code) {
      taken = true;
      throw SecretsRefused(boundsFrom(takeValue(refused)));
    }
    checkStatus(status);
  } catch (_) {
    lib.bindings.guatiao_value_free(out);
    calloc.free(out);
    rethrow;
  } finally {
    if (!taken) {
      lib.bindings.guatiao_value_free(refused);
      calloc.free(refused);
    }
    for (final v in built) {
      v.close();
    }
  }
  return Value.adopt(out, alloc: allocator);
}

/// Every secret of [submitted] that a changed destination binds, in the
/// document's order: what [unredact] refuses by, refusing nothing.
///
/// For a host that lets some people keep a secret on a change, restores
/// secrets its own way, or keeps them apart from the settings. Listed are
/// each secret a changed destination binds, typed new or left as
/// [placeholder]; each value marked `x-secret-name` one binds, and each such
/// name that changed itself (its [Bound.by] is then its own path); and each
/// [placeholder] nothing is stored for, with no [Bound.by]. An empty list
/// means [unredact] refuses nothing. Paths only, never a value.
///
/// [schema], [submitted] and [stored] are [Ref]s or [Value]s, or what
/// [Value.fromDart] takes. Throws [WrongKind] for a schema that is not a
/// map.
List<Bound> destinationsChanged(
  Object? schema,
  Object? submitted,
  Object? stored, {
  String placeholder = '[redacted]',
  Pointer<guatiao_alloc>? alloc,
}) {
  final lib = native.core();
  final allocator = alloc ?? lib.alloc;
  final built = <Value>[];
  Pointer<guatiao_value> nodeOf(Object? item) {
    if (item is Ref) return item.requireNode();
    final v = Value.fromDart(item);
    built.add(v);
    return v.pointer;
  }

  final out = calloc<guatiao_value>();
  var taken = false;
  try {
    final schemaNode = nodeOf(schema);
    final submittedNode = nodeOf(submitted);
    final storedNode = nodeOf(stored);
    using((arena) {
      checkStatus(
        lib.bindings.guatiao_schema_destinations_changed(
          schemaNode,
          submittedNode,
          storedNode,
          strOf(arena, placeholder).ref,
          allocator,
          out,
        ),
      );
    });
    taken = true;
    return boundsFrom(takeValue(out));
  } finally {
    if (!taken) {
      lib.bindings.guatiao_value_free(out);
      calloc.free(out);
    }
    for (final v in built) {
      v.close();
    }
  }
}

/// Where the secrets of [value] stand: every place [redact] replaces, in the
/// document's order.
///
/// For a host that keeps secrets apart from its settings. [SecretPlace.key] is
/// the path (`relays[0].key`), empty for the whole value;
/// [SecretPlace.declared] is `true` where the schema marks a secret and
/// `false` where nothing describes the value (a key it does not declare, a
/// value no arm takes, a map or a list where a scalar is named), which the
/// host may decide by a rule of its own. A place is listed whatever it holds,
/// a null included; a secret that is a map or a list is one place. Paths and
/// flags only, never a value. Local `$ref`s are followed.
///
/// [schema] and [value] are [Ref]s or [Value]s, or what [Value.fromDart]
/// takes. Throws [WrongKind] for a schema that is not a map, [BadValue] for
/// a tree nested too deep.
List<SecretPlace> secretPlaces(
  Object? schema,
  Object? value, {
  Pointer<guatiao_alloc>? alloc,
}) {
  final lib = native.core();
  final allocator = alloc ?? lib.alloc;
  final built = <Value>[];
  Pointer<guatiao_value> nodeOf(Object? item) {
    if (item is Ref) return item.requireNode();
    final v = Value.fromDart(item);
    built.add(v);
    return v.pointer;
  }

  final out = calloc<guatiao_value>();
  var taken = false;
  try {
    final schemaNode = nodeOf(schema);
    final valueNode = nodeOf(value);
    checkStatus(
      lib.bindings.guatiao_schema_secret_places(
        schemaNode,
        valueNode,
        allocator,
        out,
      ),
    );
    taken = true;
    return secretPlacesFrom(takeValue(out));
  } finally {
    if (!taken) {
      lib.bindings.guatiao_value_free(out);
      calloc.free(out);
    }
    for (final v in built) {
      v.close();
    }
  }
}

/// Where [value] differs from [baseline], or from the schema's defaults
/// when [baseline] is null.
///
/// A list of maps `{path: [segments], key: 'tls.ca', value: .., default:
/// ..}`; `value` and `default` are left out where that side has nothing.
/// An object's declared fields, an open map's keys and the fields of a
/// variant that kept its arm are places of their own; anything else (a
/// number, text, a list, a tuple such as a duration, a variant that
/// changed arm) is one place, compared whole. A field a side leaves out
/// reads as its schema default. A secret that differs is listed with
/// [placeholder] on each side, never its value. Local `$ref`s are
/// followed.
///
/// [schema], [value] and [baseline] are [Ref]s or [Value]s, or what
/// [Value.fromDart] takes. The result is a new [Value] the caller closes.
/// Throws [WrongKind] for a schema that is not a map.
Value differences(
  Object? schema,
  Object? value, {
  Object? baseline,
  String placeholder = '***',
  Pointer<guatiao_alloc>? alloc,
}) {
  final lib = native.core();
  final allocator = alloc ?? lib.alloc;
  final built = <Value>[];
  Pointer<guatiao_value> nodeOf(Object? item) {
    if (item is Ref) return item.requireNode();
    final v = Value.fromDart(item);
    built.add(v);
    return v.pointer;
  }

  final out = calloc<guatiao_value>();
  try {
    final schemaNode = nodeOf(schema);
    final valueNode = nodeOf(value);
    final baselineNode = baseline == null ? nullptr : nodeOf(baseline);
    using((arena) {
      checkStatus(
        lib.bindings.guatiao_schema_differences(
          schemaNode,
          valueNode,
          baselineNode,
          strOf(arena, placeholder).ref,
          allocator,
          out,
        ),
      );
    });
  } catch (_) {
    lib.bindings.guatiao_value_free(out);
    calloc.free(out);
    rethrow;
  } finally {
    for (final v in built) {
      v.close();
    }
  }
  return Value.adopt(out, alloc: allocator);
}
