// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// The committed web/wire.mjs, the module a page loads: it is what the command
// writes of src/tape.ts, and it passes the shared vectors.

import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, readdirSync } from 'node:fs';
import path from 'node:path';

import { describe, expect, inject, it } from 'vitest';

import * as web from '../web/wire.mjs';
import { REPO, readText } from './helpers.js';
import { type Vectors, auto, fromHex, plain, toHex, written } from './web_vectors.js';

const PACKAGE = path.join(REPO, 'bindings', 'node', 'guatiao');
const VECTORS = JSON.parse(readText(path.join(REPO, 'crates', 'guatiao', 'tests', 'vectors', 'wire.json'))) as Vectors;

describe('web/wire.mjs', () => {
  it('is what `npm run web` writes', () => {
    const out = mkdtempSync(path.join(inject('scratchRoot'), 'web-'));
    execFileSync(process.execPath, [path.join(PACKAGE, 'scripts', 'web.js'), out]);
    const committed = path.join(PACKAGE, 'web');
    const stale = 'is not what `npm run web` writes of src/tape.ts: run it in bindings/node/guatiao and commit web/';
    expect(readdirSync(committed).sort(), `web/ ${stale}`).toEqual(readdirSync(out).sort());
    for (const name of readdirSync(out)) {
      const same = readFileSync(path.join(committed, name)).equals(readFileSync(path.join(out, name)));
      expect(same, `web/${name} ${stale}`).toBe(true);
    }
  });

  it.each(VECTORS.values.map((v) => [v.name, v] as const))('%s is read and written', (_name, v) => {
    const data = fromHex(v.hex);
    for (const strict of [false, true]) {
      expect(web.wireToJS(data, { strict, maps: 'map', numbers: 'text' })).toStrictEqual(plain(v.tree, (text) => text));
      expect(web.wireToJS(data, { strict, maps: 'map' })).toStrictEqual(plain(v.tree, auto));
    }
    expect(toHex(written(v.tree))).toBe(v.hex);
  });

  it.each(VECTORS.malformed.map((v) => [v.name, v] as const))('%s is refused, naming the byte', (_name, v) => {
    let refused: unknown;
    try {
      web.wireToJS(fromHex(v.hex), { strict: true });
    } catch (e) {
      refused = e;
    }
    expect(refused).toBeInstanceOf(web.TapeError);
    expect((refused as Error).message).toMatch(new RegExp(` at ${v.at}$`));
  });
});
