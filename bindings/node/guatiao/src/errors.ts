// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/**
 * The binding's errors: `guatiao_status` as JavaScript errors (defined in
 * `status.ts`, which guatiao-remote shares) and the ones only a native
 * library can raise.
 *
 * @module
 */

import { BadValue, Status, errorFor } from './status.js';

export * from './status.js';

/**
 * A date, time, instant or span whose text its grammar refused. `form` is
 * `'date'`, `'time'`, `'datetime'`, `'timestamp'` or `'span'`; `at` is the
 * byte offset, in the UTF-8 text, where reading stopped; `expected` says
 * what would have been accepted there. Neither quotes the text.
 */
export class Unparsed extends BadValue {
  readonly form: string;
  readonly at: number;
  readonly expected: string;

  constructor(expected: string, where: { form: string; at: number }) {
    super(Status.ERR_BAD_VALUE, `${expected} at byte ${where.at}`);
    this.expected = expected;
    this.form = where.form;
    this.at = where.at;
  }
}

/** One secret and the destination that binds it. Both are paths, never a value. */
export interface Bound {
  /** The secret's path, `relays[0].key`. */
  key: string;
  /**
   * The path of the destination that changed, `relays[0].url`; left out
   * where nothing is stored for the placeholder.
   */
  by?: string;
}

/**
 * One place a value holds a secret, or something nothing describes. A path
 * and a flag, never a value.
 */
export interface SecretPlace {
  /** The place's path, `relays[0].key`; empty for the whole value. */
  key: string;
  /**
   * `true` where the schema marks a secret; `false` where nothing describes
   * the value, which may be no secret at all.
   */
  declared: boolean;
}

/**
 * The secrets `unredact` would not put back. `refused` holds a `Bound` for
 * each one to type again, in the document's order.
 */
export class SecretsRefused extends BadValue {
  readonly refused: readonly Bound[];

  constructor(refused: readonly Bound[]) {
    const listed = refused.map(({ key, by }) =>
      by === undefined ? `'${key}' (nothing is stored for it)` : `'${key}' ('${by}' changed)`,
    );
    super(Status.ERR_BAD_VALUE, `these secrets have to be typed again: ${listed.join(', ')}`);
    this.refused = refused;
  }
}

/** No `basename` library was found by any route. */
export class LibraryNotFound extends Error {
  readonly basename: string;
  constructor(basename: string, looked: readonly string[]) {
    super(`could not find the ${basename} library: looked in ${looked.join('; ')}`);
    this.name = 'LibraryNotFound';
    this.basename = basename;
  }
}

/**
 * `symbol` is not exported by the library that was loaded: it was built
 * without the feature the symbol belongs to.
 */
export class MissingSymbol extends Error {
  readonly path: string;
  readonly symbol: string;
  readonly feature: string | undefined;
  constructor(path: string, symbol: string, feature?: string) {
    super(`${path} was not built with ${symbol}${feature ? ` (feature '${feature}')` : ''}`);
    this.name = 'MissingSymbol';
    this.path = path;
    this.symbol = symbol;
    this.feature = feature;
  }
}

/** A kind table that is not the one a kind describes, or too small for it. */
export class FloorMismatch extends Error {
  constructor(message: string) {
    super(message);
    this.name = 'FloorMismatch';
  }
}

/** Throws unless `status` is `GUATIAO_OK`. */
export function raiseForStatus(status: number, message = ''): void {
  if (status !== Status.OK) throw errorFor(status, message);
}
