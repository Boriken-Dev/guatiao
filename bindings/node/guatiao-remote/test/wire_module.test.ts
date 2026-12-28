// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// The guatiao package's committed web/wire.mjs, the module a page loads with
// no build step, held to the shared vectors in Node and in a page.

import { describe, expect, test } from 'vitest';

import { type Vectors, auto, plain, written } from '../../guatiao/test/web_vectors.js';
import * as web from '../../guatiao/web/wire.mjs';
import { hex, toHex, wireVectors } from './support.js';

const VECTORS = wireVectors as unknown as Vectors;

describe('web/wire.mjs', () => {
  test.each(VECTORS.values.map((v) => [v.name, v] as const))('%s is read and written', (_name, v) => {
    expect(web.wireToJS(hex(v.hex), { strict: true, maps: 'map' })).toStrictEqual(plain(v.tree, auto));
    expect(toHex(written(v.tree))).toBe(v.hex);
  });

  test.each(VECTORS.malformed.map((v) => [v.name, v] as const))('%s is refused, naming the byte', (_name, v) => {
    let refused: unknown;
    try {
      web.wireToJS(hex(v.hex), { strict: true });
    } catch (e) {
      refused = e;
    }
    expect(refused).toBeInstanceOf(web.TapeError);
    expect((refused as Error).message).toMatch(new RegExp(` at ${v.at}$`));
  });
});
