// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/**
 * What a schema says about a value: here, which parts are secrets,
 * and what decides who receives them.
 *
 * @module
 */

import { SIZE, Tag } from './abi.js';
import { type Bound, type SecretPlace, SecretsRefused, raiseForStatus } from './errors.js';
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

/** The `[{key, by}]` a refusal or a comparison wrote. */
function bounds(list: Value): Bound[] {
  return (list.toJS() as Bound[]).map(({ key, by }) => (by === undefined ? { key } : { key, by }));
}

/**
 * `submitted` with the secrets a form left untouched put back from
 * `stored`, unless a destination that binds one changed.
 *
 * **A schema with no `x-destination` protects nothing**: whoever may submit
 * the form sends the stored password to a host of their choosing. Mark each
 * host, port and address.
 *
 * The write-back half of {@link redact}. Every secret position
 * (exactly those `redact` replaces, what the schema does not describe
 * included) holding `placeholder` takes the value at the same position in
 * `stored`; a secret holding anything else is kept as typed, and
 * everything else is kept as submitted. `redact` then `unredact`
 * with the form unchanged returns `stored`. Local `$ref`s are followed.
 *
 * Positions pair by object key and by the arm a variant selects; a list's
 * elements by the field their schema marks `x-identity`. With no such
 * field they pair by content: an element as redaction shows it, so no
 * secret counts, an undeclared key not counting, and a declared key left
 * out, null or empty, or holding its default being one and the same. A
 * content one element of each list has pairs them wherever they stand;
 * one several have pairs each with its own place, only when those places
 * are the same in both lists, not counting an added one that holds no
 * placeholder; then one element left over on each side, at
 * one place, pairs. Anything else pairs with nothing and is refused: two
 * entries edited in one call, or one moved and edited.
 *
 * Throws {@link SecretsRefused}, a `BadValue`, naming every placeholder that
 * is refused: one bound by a field marked `x-destination` that changed,
 * appeared or was taken out, and one `stored` has nothing for (a key it
 * lacks, an element that pairs with nothing, another arm). `BadValue` alone
 * is a tree nested too deep, `WrongKind` a schema that is not a map.
 * `schema`, `submitted` and `stored` are `Ref`s or plain data; the copy is
 * a new `Value` the caller closes.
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
    const slot = n.alloc(SIZE.value);
    const refused = adopt(slot, lib.alloc);
    try {
      const status = lib.fn.guatiao_schema_unredact!(s, f, t, n.str(placeholder), lib.alloc, out, slot);
      if (refused.tag === Tag.LIST) throw new SecretsRefused(bounds(refused));
      raiseForStatus(status);
    } catch (e) {
      n.freeNode(out);
      n.release(out);
      throw e;
    } finally {
      refused.close();
    }
    return adopt(out, lib.alloc);
  });
}

/**
 * Every secret of `submitted` that a changed destination binds, in the
 * document's order: what {@link unredact} refuses by, refusing nothing.
 *
 * For a host that lets some people keep a secret on a change, restores
 * secrets its own way, or keeps them apart from the settings. Listed are
 * each secret a changed destination binds, typed new or left as
 * `placeholder`; each value marked `x-secret-name` one binds, and each such
 * name that changed itself (its `by` is then its own path); and each
 * `placeholder` nothing is stored for, with no `by`. An empty list means
 * `unredact` refuses nothing. Paths only, never a value.
 *
 * `schema`, `submitted` and `stored` are `Ref`s or plain data. `WrongKind`
 * for a schema that is not a map.
 */
export function destinationsChanged(
  schema: unknown,
  submitted: unknown,
  stored: unknown,
  placeholder = '[redacted]',
): Bound[] {
  return withNodes([schema, submitted, stored], ([s, f, t]) => {
    const lib = n.core();
    const slot = n.alloc(SIZE.value);
    const changed = adopt(slot, lib.alloc);
    try {
      raiseForStatus(
        lib.fn.guatiao_schema_destinations_changed!(s, f, t, n.str(placeholder), lib.alloc, slot),
      );
      return bounds(changed);
    } finally {
      changed.close();
    }
  });
}

/**
 * Where the secrets of `value` stand: every place {@link redact} replaces, in
 * the document's order, as `{ key, declared }`.
 *
 * For a host that keeps secrets apart from its settings. `key` is the path
 * (`relays[0].key`), empty for the whole value; `declared` is `true` where
 * the schema marks a secret and `false` where nothing describes the value (a
 * key it does not declare, a value no arm takes, a map or a list where a
 * scalar is named), which the host may decide by a rule of its own. A place
 * is listed whatever it holds, a null included; a secret that is a map or a
 * list is one place. Paths and flags only, never a value. Local `$ref`s are
 * followed.
 *
 * `schema` and `value` are `Ref`s or plain data. `WrongKind` for a schema
 * that is not a map, `BadValue` for a tree nested too deep.
 */
export function secretPlaces(schema: unknown, value: unknown): SecretPlace[] {
  return withNodes([schema, value], ([s, v]) => {
    const lib = n.core();
    const slot = n.alloc(SIZE.value);
    const places = adopt(slot, lib.alloc);
    try {
      raiseForStatus(lib.fn.guatiao_schema_secret_places!(s, v, lib.alloc, slot));
      return (places.toJS() as SecretPlace[]).map(({ key, declared }) => ({ key, declared }));
    } finally {
      places.close();
    }
  });
}
