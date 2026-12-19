// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/// Value classes from a schema.
///
/// `dart run guatiao:kind types SCHEMA -o FILE` writes, from a JSON Schema
/// document of the vocabulary guatiao's `Schema` derive writes, a class per
/// object, an enum per choice of texts and a sealed class per variant, each
/// reading itself from a [Value](package:guatiao/guatiao.dart) (`fromValue`)
/// and writing itself back (`toValue`). [generateTypes] is the same from
/// code. The generated file imports this library with the prefix `g`; what
/// it holds is the reading and comparing the classes share, and is not
/// meant to be called by hand. Pure Dart: the same on the VM and the web.
library;

export 'src/type_generator.dart' show generateTypes;
export 'src/types_runtime.dart';
