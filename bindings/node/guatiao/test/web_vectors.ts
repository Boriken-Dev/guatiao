// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// The shared wire vectors as web/wire.mjs reads and writes them. Nothing of
// Node or of a test runner here: guatiao-remote's suite runs it in a page too.

import * as web from '../web/wire.mjs';

export type Tree = [string, ...unknown[]];

export interface Vectors {
  values: { name: string; tree: Tree; hex: string }[];
  malformed: { name: string; hex: string; at: number }[];
}

export function fromHex(text: string): Uint8Array {
  return Uint8Array.from({ length: text.length / 2 }, (_, i) => parseInt(text.slice(i * 2, i * 2 + 2), 16));
}

export function toHex(bytes: Uint8Array): string {
  return Array.from(bytes, (b) => b.toString(16).padStart(2, '0')).join('');
}

/** The data a vector tree names, maps as `Map`s and numbers as `number` answers them. */
export function plain(tree: Tree, number: (text: string) => unknown): unknown {
  const [tag, arg] = tree;
  switch (tag) {
    case 'absent':
      return undefined;
    case 'null':
      return null;
    case 'bytes':
      return fromHex(arg as string);
    case 'number':
      return number(arg as string);
    case 'list':
      return (arg as Tree[]).map((item) => plain(item, number));
    case 'map':
      return new Map((arg as [string, Tree][]).map(([k, v]) => [k, plain(v, number)]));
    default:
      return arg;
  }
}

/** A number's text as `numbers: 'auto'` reads it. */
export function auto(text: string): number | bigint {
  if (/[.eE]/.test(text)) return Number(text);
  return Number.isSafeInteger(Number(text)) ? Number(text) : BigInt(text);
}

/** A number whose text no JavaScript number keeps (`1.10`): written through `embed`. */
class Exact {
  constructor(readonly text: string) {}
}

function embed(value: object): Uint8Array | undefined {
  if (!(value instanceof Exact)) return undefined;
  const out = new web.TapeWriter();
  out.byte(3); // the number's tag
  out.text(value.text);
  return out.done();
}

/** The bytes `jsToWire` writes for the data a vector tree names. */
export function written(tree: Tree): Uint8Array {
  const number = (text: string): unknown => (String(auto(text)) === text ? auto(text) : new Exact(text));
  return web.jsToWire(plain(tree, number), { embed });
}
