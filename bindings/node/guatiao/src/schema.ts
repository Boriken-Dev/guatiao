// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/**
 * What a schema says about a value: here, which parts are secrets.
 *
 * @module
 */

import { SIZE } from './abi.js';
import { raiseForStatus } from './errors.js';
import * as n from './native.js';
import { type Value, adopt, withNodes } from './value.js';

/**
 * A copy of `value` with every secret replaced by `placeholder`: every
 * field the schema marks (`x-sensitive` or `writeOnly`), at any depth, and
 * whatever the schema does not describe. Local `$ref`s are followed.
 * `schema` and `value` are `Ref`s or plain data; the copy is a new `Value`
 * the caller closes. `WrongKind` for a schema that is not a map.
 */
export function redact(schema: unknown, value: unknown, placeholder = '[redacted]'): Value {
  return withNodes([schema, value], ([s, v]) => {
    const lib = n.core();
    const out = n.alloc(SIZE.value);
    try {
      raiseForStatus(lib.fn.guatiao_schema_redact!(s, v, n.str(placeholder), lib.alloc, out));
    } catch (e) {
      n.freeNode(out);
      n.release(out);
      throw e;
    }
    return adopt(out, lib.alloc);
  });
}

/**
 * `submitted` with the secrets a form left untouched put back from
 * `stored`: the write-back half of {@link redact}. Every secret position
 * (exactly those `redact` replaces, what the schema does not describe
 * included) holding `placeholder` takes the value at the same position in
 * `stored`; a secret holding anything else is kept as typed, and
 * everything else is kept as submitted. Positions pair by object key, by
 * list index and by the arm a variant selects. `redact` then `unredact`
 * with the form unchanged returns `stored`. Local `$ref`s are followed.
 * `schema`, `submitted` and `stored` are `Ref`s or plain data; the copy is
 * a new `Value` the caller closes. `BadValue` for a placeholder at a secret
 * position `stored` has no value for, `WrongKind` for a schema that is not
 * a map.
 */
export function unredact(
  schema: unknown,
  submitted: unknown,
  stored: unknown,
  placeholder = '[redacted]',
): Value {
  return withNodes([schema, submitted, stored], ([s, f, t]) => {
    const lib = n.core();
    const out = n.alloc(SIZE.value);
    try {
      raiseForStatus(
        lib.fn.guatiao_schema_unredact!(s, f, t, n.str(placeholder), lib.alloc, out),
      );
    } catch (e) {
      n.freeNode(out);
      n.release(out);
      throw e;
    }
    return adopt(out, lib.alloc);
  });
}
