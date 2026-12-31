// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import 'dart:typed_data';

import 'status.dart';

/// Reads one plain Dart node (what `Ref.toDart()` answers) as a `T`.
///
/// [path] names the node for a refusal: `$` is the root, `.name` a field,
/// `[2]` a list position and `['key']` a map entry.
typedef Reader<T> = T Function(Object? value, String path);

/// The path of the field [key] of the node at [path].
String at(String path, String key) => '$path.$key';

/// The path of position [index] of the list at [path].
String atIndex(String path, int index) => '$path[$index]';

/// The path of the entry [key] of the map at [path].
String atKey(String path, String key) => "$path['$key']";

/// What kind of node [value] is, for a refusal that never quotes it.
String describe(Object? value) {
  if (value == null) return 'null';
  if (value is bool) return 'a boolean';
  if (value is num || value is BigInt) return 'a number';
  if (value is String) return 'text';
  if (value is Uint8List) return 'bytes';
  if (value is List) return 'a list';
  if (value is Map) return 'a map';
  return 'nothing';
}

/// Refuses [value] at [path] as not being [expected]; quotes nothing of it.
Never refuse(String path, String expected, Object? value) => throw BadValue(
  Status.badValue.code,
  '$path: expected $expected, found ${describe(value)}',
);

/// A map's node as `Map<String, Object?>`.
Map<String, Object?> readMap(Object? value, String path) {
  if (value is Map) return value.cast<String, Object?>();
  refuse(path, 'a map', value);
}

/// The field [key] of [map], read by [read]; refused when it is missing.
T required<T>(
  Map<String, Object?> map,
  String key,
  String path,
  Reader<T> read,
) {
  if (!map.containsKey(key)) {
    throw BadValue(
      Status.badValue.code,
      '${at(path, key)}: the field is missing',
    );
  }
  return read(map[key], at(path, key));
}

/// The field [key] of [map], read by [read]; `null` when it is missing.
T? optional<T>(
  Map<String, Object?> map,
  String key,
  String path,
  Reader<T> read,
) => map.containsKey(key) ? read(map[key], at(path, key)) : null;

/// The open keys of the record [map]: every entry whose key is not among
/// [declared] (its fields, and a variant's tag), each value read by [read].
Map<String, T> readOpenKeys<T>(
  Map<String, Object?> map,
  Set<String> declared,
  String path,
  Reader<T> read,
) => {
  for (final MapEntry(:key, :value) in map.entries)
    if (!declared.contains(key)) key: read(value, at(path, key)),
};

/// [open], a record's open keys, to be written beside its fields; refused
/// when one of them is among [declared], which would replace that member.
Map<String, T> checkOpenKeys<T>(Map<String, T> open, Set<String> declared) {
  for (final key in declared) {
    if (open.containsKey(key)) {
      throw BadValue(
        Status.badValue.code,
        "the open key '$key' names a declared field or the tag",
      );
    }
  }
  return open;
}

/// A reader that answers `null` for a null node and defers to [read]
/// otherwise.
Reader<T?> nullable<T>(Reader<T> read) =>
    (value, path) => value == null ? null : read(value, path);

/// [value] written by [write], or `null` for `null`.
Object? writeNullable<T extends Object>(
  T? value,
  Object? Function(T value) write,
) => value == null ? null : write(value);

/// Any value, as it is.
Object? readAny(Object? value, String path) => value;

/// Text.
String readString(Object? value, String path) =>
    value is String ? value : refuse(path, 'text', value);

/// A boolean.
bool readBool(Object? value, String path) =>
    value is bool ? value : refuse(path, 'a boolean', value);

/// An integer that fits an `int` on this platform.
int readInt(Object? value, String path) {
  if (value is int) return value;
  if (value is BigInt) {
    if (value.isValidInt) return value.toInt();
    throw BadValue(
      Status.badValue.code,
      '$path: the integer does not fit an int here',
    );
  }
  refuse(path, 'an integer', value);
}

/// An integer of any size.
BigInt readBigInt(Object? value, String path) {
  if (value is BigInt) return value;
  if (value is int) return BigInt.from(value);
  refuse(path, 'an integer', value);
}

/// A number, as a `double`.
double readDouble(Object? value, String path) {
  if (value is double) return value;
  if (value is int) return value.toDouble();
  if (value is BigInt) return value.toDouble();
  refuse(path, 'a number', value);
}

/// Bytes.
Uint8List readBytes(Object? value, String path) =>
    value is Uint8List ? value : refuse(path, 'bytes', value);

/// A list whose every element [read] reads.
Reader<List<T>> listOf<T>(Reader<T> read) => (value, path) {
  if (value is! List) refuse(path, 'a list', value);
  return [
    for (var i = 0; i < value.length; i++) read(value[i], atIndex(path, i)),
  ];
};

/// A map of text keys whose every value [read] reads.
Reader<Map<String, T>> mapOf<T>(Reader<T> read) => (value, path) {
  if (value is! Map) refuse(path, 'a map', value);
  return {
    for (final MapEntry(key: k, value: item) in value.entries)
      k as String: read(item, atKey(path, k)),
  };
};

/// Text [parse] reads as a `T`; the refusal names [expected] and the path.
Reader<T> parsed<T>(String expected, T Function(String text) parse) =>
    (value, path) {
      final text = readString(value, path);
      try {
        return parse(text);
      } on GuatiaoException catch (e) {
        throw BadValue(
          Status.badValue.code,
          '$path: expected $expected, ${e.message}',
        );
      }
    };

/// One of [values], written as the text [wire] answers.
Reader<T> choiceOf<T>(
  List<T> values,
  String Function(T choice) wire,
) => (value, path) {
  final text = readString(value, path);
  for (final choice in values) {
    if (wire(choice) == text) return choice;
  }
  throw BadValue(
    Status.badValue.code,
    '$path: expected one of ${[for (final c in values) wire(c)].join(', ')}',
  );
};

/// The text a variant's map holds under [key], one of [tags].
String readTag(
  Map<String, Object?> map,
  String key,
  String path,
  List<String> tags,
) {
  final tag = required(map, key, path, readString);
  if (!tags.contains(tag)) {
    throw BadValue(
      Status.badValue.code,
      '${at(path, key)}: expected one of ${tags.join(', ')}',
    );
  }
  return tag;
}

/// Refuses a variant's map that holds [key] but not [tag].
void expectTag(Map<String, Object?> map, String key, String tag, String path) {
  readTag(map, key, path, [tag]);
}

/// How `toString` shows a list holding secrets: how many values it has.
String hiddenList(List<Object?>? list) =>
    list == null ? 'null' : '[${list.length} sensitive]';

/// How `toString` shows a map holding secrets: its keys.
String hiddenMap(Map<String, Object?>? map) => map == null
    ? 'null'
    : '{${[for (final key in map.keys) '$key: [sensitive]'].join(', ')}}';

/// Whether two plain trees are equal: lists and maps by their contents.
bool equal(Object? a, Object? b) {
  if (identical(a, b)) return true;
  if (a is List && b is List) {
    if (a.length != b.length) return false;
    for (var i = 0; i < a.length; i++) {
      if (!equal(a[i], b[i])) return false;
    }
    return true;
  }
  if (a is Map && b is Map) {
    if (a.length != b.length) return false;
    for (final MapEntry(:key, :value) in a.entries) {
      if (!b.containsKey(key) || !equal(value, b[key])) return false;
    }
    return true;
  }
  return a == b;
}

/// A hash that agrees with [equal].
int hash(Object? value) {
  if (value is List) return Object.hashAll(value.map(hash));
  if (value is Map) {
    var sum = 0;
    for (final MapEntry(key: k, value: item) in value.entries) {
      sum += Object.hash(k, hash(item));
    }
    return sum;
  }
  return value.hashCode;
}

/// A hash of every one of [values].
int hashAll(List<Object?> values) => Object.hashAll(values.map(hash));
