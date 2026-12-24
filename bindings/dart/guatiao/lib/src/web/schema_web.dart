// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import '../status.dart';
import 'module.dart';
import 'value_web.dart';

/// `null` when [schema] accepts [value], otherwise the error map
/// `guatiao_schema_validate` writes: `key`, `known` or `expected` with
/// `keyword` and `limit`, and `message`; see the VM's `validate`, which this
/// matches.
Map<String, Object?>? validate(Ref schema, Ref value, {Address? alloc}) {
  final m = WasmModule.current;
  final allocator = alloc ?? m.defaultAlloc;
  final out = m.alloc(valueSize);
  var filled = false;
  try {
    final status = m.call('guatiao_schema_validate', [
      schema.requireNode(),
      value.requireNode(),
      allocator,
      out,
    ]);
    if (status == Status.ok.code) return null;
    if (status != Status.badValue.code || m.u32(out) == Tag.absent.code) {
      checkStatus(status);
    }
    filled = true;
    return (takeValue(out)! as Map).cast<String, Object?>();
  } finally {
    if (!filled) freeRoot(out);
  }
}

/// A copy of [value] with every secret replaced by [placeholder]; see the
/// VM's `redact`, which this matches.
Value redact(
  Object? schema,
  Object? value, {
  String placeholder = '[redacted]',
  Address? alloc,
}) {
  final m = WasmModule.current;
  final allocator = alloc ?? m.defaultAlloc;
  final built = <Value>[];
  Address nodeOf(Object? item) {
    if (item is Ref) return item.requireNode();
    final v = Value.fromDart(item);
    built.add(v);
    return v.pointer;
  }

  final out = m.alloc(valueSize);
  try {
    final schemaNode = nodeOf(schema);
    final valueNode = nodeOf(value);
    withScratch(
      (s) => checkStatus(
        m.call('guatiao_schema_redact', [
          schemaNode,
          valueNode,
          s.str(placeholder),
          allocator,
          out,
        ]),
      ),
    );
  } catch (_) {
    freeRoot(out);
    rethrow;
  } finally {
    for (final v in built) {
      v.close();
    }
  }
  return Value.adopt(out, alloc: allocator);
}

/// [submitted] with the secrets a form left untouched put back from
/// [stored]; see the VM's `unredact`, which this matches.
Value unredact(
  Object? schema,
  Object? submitted,
  Object? stored, {
  String placeholder = '[redacted]',
  Address? alloc,
}) {
  final m = WasmModule.current;
  final allocator = alloc ?? m.defaultAlloc;
  final built = <Value>[];
  Address nodeOf(Object? item) {
    if (item is Ref) return item.requireNode();
    final v = Value.fromDart(item);
    built.add(v);
    return v.pointer;
  }

  final out = m.alloc(valueSize);
  try {
    final schemaNode = nodeOf(schema);
    final submittedNode = nodeOf(submitted);
    final storedNode = nodeOf(stored);
    withScratch(
      (s) => checkStatus(
        m.call('guatiao_schema_unredact', [
          schemaNode,
          submittedNode,
          storedNode,
          s.str(placeholder),
          allocator,
          out,
        ]),
      ),
    );
  } catch (_) {
    freeRoot(out);
    rethrow;
  } finally {
    for (final v in built) {
      v.close();
    }
  }
  return Value.adopt(out, alloc: allocator);
}

/// Where [value] differs from [baseline], or from the schema's defaults;
/// see the VM's `differences`, which this matches.
Value differences(
  Object? schema,
  Object? value, {
  Object? baseline,
  String placeholder = '***',
  Address? alloc,
}) {
  final m = WasmModule.current;
  final allocator = alloc ?? m.defaultAlloc;
  final built = <Value>[];
  Address nodeOf(Object? item) {
    if (item is Ref) return item.requireNode();
    final v = Value.fromDart(item);
    built.add(v);
    return v.pointer;
  }

  final out = m.alloc(valueSize);
  try {
    final schemaNode = nodeOf(schema);
    final valueNode = nodeOf(value);
    final baselineNode = baseline == null ? Address.none : nodeOf(baseline);
    withScratch(
      (s) => checkStatus(
        m.call('guatiao_schema_differences', [
          schemaNode,
          valueNode,
          baselineNode,
          s.str(placeholder),
          allocator,
          out,
        ]),
      ),
    );
  } catch (_) {
    freeRoot(out);
    rethrow;
  } finally {
    for (final v in built) {
      v.close();
    }
  }
  return Value.adopt(out, alloc: allocator);
}
