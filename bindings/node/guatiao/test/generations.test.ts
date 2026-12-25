// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// A kind that grew: its description read and written, the shared vectors,
// every case of reading a table, and the shelf kind served and called
// across both of its generations, from TypeScript and from Rust, both ways
// round.

import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

import { afterAll, beforeAll, describe, expect, it } from 'vitest';

import { BadValue, FloorMismatch, Registry, Unsupported } from '../src/index.js';
import { DescribeError, describeInterfaces, floorHashOf, generationHashesOf } from '../src/describe.js';
import { generate } from '../src/generate.js';
import { Kind, type KindDescription, type KindsDocument, type ProviderKindLike, describeKinds, hold, kindsOf, release, slot, t, tableFor, asKind } from '../src/kinds.js';
import * as n from '../src/native.js';
import { Provider, library } from '../src/provide.js';
import { adopt } from '../src/value.js';
import { REPO, readText } from './helpers.js';
import { workspaceLibrary } from './native.js';
import { libraryDir } from './setup.js';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const SRC = path.join(HERE, '..', 'src');
const WORD = n.koffi().sizeof('void *');
const VECTORS = JSON.parse(readText(path.join(REPO, 'crates', 'guatiao-derive', 'tests', 'vectors', 'floor_hash.json'))) as {
  generations: (KindDescription & { generations: number[]; object: boolean; slots: KindDescription['slots'] })[];
  generations_refused: { name: string; object: boolean; slots: KindDescription['slots']; why: string }[];
};
const GROWN_DOCUMENT = path.join(REPO, 'examples', 'shelf_kind', 'include', 'shelf_kind.kinds.json');
const BORN_DOCUMENT = path.join(REPO, 'examples', 'shelf_kind', 'born', 'include', 'shelf_kind.kinds.json');
const ITEMS = ['apple', 'pear', 'fig'];
const TWICE = ITEMS.flatMap((item) => [item, item]);

function documentAt(file: string): KindsDocument {
  return JSON.parse(readText(file)) as KindsDocument;
}

function withoutDocs(document: KindsDocument): KindsDocument {
  return {
    kinds: document.kinds.map(({ doc: _doc, slots, ...kind }) => ({ ...kind, slots: slots.map(({ doc: _d, ...slot }) => slot) })),
  };
}

const grownKinds = kindsOf(documentAt(GROWN_DOCUMENT));
const bornKinds = kindsOf(documentAt(BORN_DOCUMENT));
const grown = { shelf: grownKinds.shelf! as ProviderKindLike, basket: grownKinds.basket! };
const born = { shelf: bornKinds.shelf! as ProviderKindLike, basket: bornKinds.basket! };

const escaped = (text: string): RegExp => new RegExp(text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'));

describe('a kind that grew, described', () => {
  it('hashes each generation as Rust does the shared vectors, and is read and written back as it was', () => {
    expect(VECTORS.generations.length).toBeGreaterThanOrEqual(2);
    expect(VECTORS.generations.some((v) => v.object)).toBe(true);
    for (const v of VECTORS.generations) {
      expect(floorHashOf(v.object, v.slots), v.name).toBe(v.floor_hash);
      expect(generationHashesOf(v.object, v.slots), v.name).toEqual(v.generations);
      const document = {
        kinds: [{ name: v.name, floor_hash: v.floor_hash, generations: v.generations, object: v.object, slots: v.slots }],
      };
      const kind = asKind(kindsOf(document)[v.name]);
      expect(kind.generations).toEqual(v.generations);
      expect(kind.slots.map((s) => s.since)).toEqual(v.slots.map((s) => s.since ?? 0));
      expect(describeKinds([kind])).toEqual(document);
    }
  });

  it('is refused as the shared vectors say, by the reader and by the library', () => {
    expect(VECTORS.generations_refused.length).toBeGreaterThanOrEqual(3);
    for (const v of VECTORS.generations_refused) {
      const document = { kinds: [{ name: v.name, floor_hash: 1, object: v.object, slots: v.slots }] };
      expect(() => kindsOf(document), v.name).toThrow(escaped(v.why));
      expect(() => generationHashesOf(v.object, v.slots), v.name).toThrow(BadValue);
      expect(() => generationHashesOf(v.object, v.slots), v.name).toThrow(escaped(v.why));
    }
  });

  it('refuses generations of another length than the slots reach, and a since of 0', () => {
    const shelf = (change: (kind: Record<string, unknown> & { slots: Record<string, unknown>[] }) => void): KindsDocument => {
      const document = JSON.parse(JSON.stringify(documentAt(GROWN_DOCUMENT))) as KindsDocument;
      change(document.kinds[0] as never);
      return document;
    };
    expect(() => kindsOf(shelf((k) => (k.generations = [])))).toThrow('the slots reach generation 1, and the kind holds 0 generation hashes');
    expect(() => kindsOf(shelf((k) => delete k.generations))).toThrow('the slots reach generation 1, and the kind holds 0 generation hashes');
    expect(() => kindsOf(shelf((k) => (k.generations = [1, 2])))).toThrow('the slots reach generation 1, and the kind holds 2 generation hashes');
    expect(() => kindsOf(shelf((k) => delete k.slots[2]!.since))).toThrow('no slot says `since`: a kind that never grew has no `generations`');
    expect(() => kindsOf(shelf((k) => (k.slots[2]!.since = 0)))).toThrow('since is 0: a slot the kind was born with says no `since`');
  });

  it('is declared as a class with slot().since(n) and static generations', () => {
    class Tray extends Kind {
      static readonly kind = 'tray';
      static readonly floorHash = 1144830774;
      static readonly generations = [2999282920];
      static readonly slots = {
        count: slot().returns(t.u64).required(),
        pack: slot(t.taken(grown.basket as never)).returns(t.u64).required().fallible(),
        capacity: slot().returns(t.u64).since(1),
      };
    }
    const tray = asKind(Tray);
    expect(tray.generations).toEqual([2999282920]);
    expect(tray.floor).toBe(asKind(grown.shelf).floor);
    expect(tray.tableSize).toBe(asKind(grown.shelf).tableSize);
    const described = describeKinds([Tray]).kinds[0]!;
    expect(described.generations).toEqual([2999282920]);
    expect(described.slots.map((s) => s.since)).toEqual([undefined, undefined, 1]);

    class Late extends Kind {
      static readonly floorHash = 1;
      static readonly generations = [2];
      static readonly slots = { a: slot().returns(t.u64).required(), b: slot().returns(t.u64).required().since(1) };
    }
    expect(() => asKind(Late)).toThrow('a slot added after a kind was born may be absent, so it is optional');
  });

  it('writes a module that marks each later slot and loads as the document', () => {
    const written = generate(documentAt(GROWN_DOCUMENT));
    expect(written.dts).toContain('@since 1');
    expect(written.dts).toContain('capacity?(): number | bigint;');
    expect(written.js).toContain('"generations": [\n        2999282920\n      ]');
    expect(written.js).toContain('"since": 1');
    expect(generate(documentAt(BORN_DOCUMENT)).dts).not.toContain('@since');
  });
});

describe('a kind that grew, as interfaces', () => {
  const scratch: string[] = [];
  afterAll(() => {
    for (const dir of scratch) rmSync(dir, { recursive: true, force: true });
  });

  async function describeText(source: string): Promise<KindsDocument> {
    const dir = mkdtempSync(path.join(tmpdir(), 'guatiao-generations-'));
    scratch.push(dir);
    const main = path.join(dir, 'kinds.ts');
    writeFileSync(main, source);
    writeFileSync(
      path.join(dir, 'tsconfig.json'),
      JSON.stringify({
        compilerOptions: {
          target: 'es2024',
          lib: ['es2024', 'esnext.disposable'],
          module: 'nodenext',
          moduleResolution: 'nodenext',
          types: [],
          strict: true,
          noEmit: true,
          allowImportingTsExtensions: true,
          paths: { guatiao: [path.join(SRC, 'index.ts')], 'guatiao/*': [path.join(SRC, '*.ts')] },
        },
        include: ['*.ts'],
      }),
    );
    return describeInterfaces(main);
  }

  const SHELF = `import type { ObjectKind, Taken, u64 } from 'guatiao/kinds';

export interface Shelf {
  count(): u64;
  /** @throws */
  pack(basket: Taken<Basket>): u64;
  /** @since 1 */
  capacity?(): u64;
}

export interface Basket extends ObjectKind {
  /** @throws */
  put(item: string): void;
  /**
   * @since 1
   * @throws
   */
  putMany?(item: string, times: u64): void;
}
`;

  it('marks a later slot @since and describes as the Rust trait does', async () => {
    expect(await describeText(SHELF)).toEqual(withoutDocs(documentAt(GROWN_DOCUMENT)));
  });

  it('refuses a later slot that is not optional', async () => {
    await expect(describeText(SHELF.replace('capacity?(): u64', 'capacity(): u64'))).rejects.toThrow(
      /a slot added after a kind was born may be absent, so it is optional; write capacity\?/,
    );
    await expect(describeText(SHELF.replace('@since 1 */', '@since 0 */'))).rejects.toThrow(DescribeError);
  });
});

// ---- reading a table ---------------------------------------------------------------------

class Full {
  count(): bigint {
    return 3n;
  }
  pack(basket: { destroy(): void }): bigint {
    basket.destroy();
    return 0n;
  }
  capacity(): bigint {
    return 12n;
  }
}

/** A copy of the table this binding serves `kind` with through `target`, `extra` zero bytes longer, its header saying so. */
function tableCopy(kind: ReturnType<typeof asKind>, target: object, extra = 0): { table: bigint; size: number } {
  const served = tableFor(kind, target);
  const size = kind.tableSize + extra;
  const table = n.alloc(size);
  for (let at = 0; at < kind.tableSize; at += WORD) n.setPtr(table, at, n.ptrAt(served, at));
  n.setU32(table, 0, size);
  return { table, size };
}

describe('reading a table of a kind that grew', () => {
  const shelf = asKind(grown.shelf);
  const word = shelf.words[0]!;

  it('takes a table of every generation, its word holding the hash', () => {
    const { table, size } = tableCopy(shelf, new Full());
    expect(n.ptrAt(table, word.offset)).toBe(2999282920n);
    const remote = shelf.bind(table, size, null) as { generations: number; has(name: string): boolean };
    expect(remote.generations).toBe(2);
    expect(remote.has('capacity')).toBe(true);
  });

  it('takes a table ending before a generation, whose slots are absent', () => {
    const { table } = tableCopy(shelf, new Full());
    n.setU32(table, 0, shelf.floor);
    const remote = shelf.bind(table, shelf.tableSize, null) as { generations: number; has(name: string): boolean; capacity(): bigint };
    expect(remote.generations).toBe(1);
    expect(remote.has('capacity')).toBe(false);
    expect(() => remote.capacity()).toThrow(Unsupported);
  });

  it('takes a word of 0 beside null slots as a generation not offered', () => {
    const { table, size } = tableCopy(shelf, new Full());
    n.setPtr(table, word.offset, 0n);
    n.setPtr(table, word.offset + WORD, 0n);
    const remote = shelf.bind(table, size, null) as { generations: number; has(name: string): boolean };
    expect(remote.generations).toBe(1);
    expect(remote.has('capacity')).toBe(false);
  });

  it('refuses a word of 0 beside a filled slot, naming the generation', () => {
    const { table, size } = tableCopy(shelf, new Full());
    n.setPtr(table, word.offset, 0n);
    expect(() => shelf.bind(table, size, null)).toThrow('generation 1 of `shelf` fills a slot and its hash word is 0');
  });

  it('refuses a word holding another hash, naming the generation', () => {
    const { table, size } = tableCopy(shelf, new Full());
    n.setPtr(table, word.offset, 7n);
    expect(() => shelf.bind(table, size, null)).toThrow(FloorMismatch);
    expect(() => shelf.bind(table, size, null)).toThrow('generation 1 of `shelf` was built from another declaration');
  });

  it('refuses a size ending inside a generation, naming the sizes', () => {
    const { table } = tableCopy(shelf, new Full());
    const inside = shelf.floor + WORD;
    expect(() => shelf.bind(table, inside, null)).toThrow(`is ${inside} bytes, which is where no generation of the kind ends`);
  });

  it('takes a newer table and reads nothing past its own generations', () => {
    const { table, size } = tableCopy(shelf, new Full(), 2 * WORD);
    n.setPtr(table, shelf.tableSize, 0xdeadn);
    n.setPtr(table, shelf.tableSize + WORD, 1n);
    const ctx = hold(new Full());
    try {
      const remote = shelf.bind(table, size, ctx) as { generations: number; capacity(): bigint };
      expect(remote.generations).toBe(2);
      expect(remote.capacity()).toBe(12n);
      const older = asKind(born.shelf).bind(table, size, ctx) as { generations: number; count(): bigint };
      expect(older.generations).toBe(1);
      expect(older.count()).toBe(3n);
      expect('capacity' in older).toBe(false);
    } finally {
      release(ctx);
    }
  });

  it('leaves null a slot the object lacks, every word filled', () => {
    const { table, size } = tableCopy(shelf, { count: () => 3n, pack: () => 0n });
    expect(n.ptrAt(table, word.offset)).toBe(2999282920n);
    const remote = shelf.bind(table, size, null) as { generations: number; has(name: string): boolean };
    expect(remote.generations).toBe(2);
    expect(remote.has('capacity')).toBe(false);
  });

  it('serves a kind that never grew as it was', () => {
    const kind = asKind(born.shelf);
    expect(kind.words).toEqual([]);
    expect(kind.floor).toBe(kind.tableSize);
  });
});

// ---- a host at each generation over a library at each ------------------------------------

class Recording {
  readonly told: string[] = [];
  put(item: string): void {
    this.told.push(item);
  }
}

class RecordingMany extends Recording {
  putMany(item: string, times: bigint): void {
    this.told.push(`${item}*${times}`);
  }
}

type ShelfRemote = {
  generations: number;
  has(name: string): boolean;
  count(): bigint;
  pack(basket: object): bigint;
  capacity(): bigint;
};

describe('a host at each generation over the shelf library at each', () => {
  let reg: Registry;
  beforeAll(() => {
    reg = new Registry('node-generations', '0.1');
    reg.scanDir(libraryDir(), { rules: 'kind=shelf' });
  });
  afterAll(() => reg.close());

  it('after the kind grew, over a library after it', () => {
    const shelf = reg.bind('shelf_library_pantry', grown.shelf) as unknown as ShelfRemote;
    expect(shelf.generations).toBe(2);
    expect(shelf.has('capacity')).toBe(true);
    expect(shelf.capacity()).toBe(12n);
    const basket = new RecordingMany();
    expect(shelf.pack(basket)).toBe(6n);
    expect(basket.told).toEqual(ITEMS.map((item) => `${item}*2`));
  });

  it('after the kind grew, over a library before it', () => {
    const shelf = reg.bind('shelf_library_born_pantry', grown.shelf) as unknown as ShelfRemote;
    expect(shelf.generations).toBe(1);
    expect(shelf.has('capacity')).toBe(false);
    expect(() => shelf.capacity()).toThrow(Unsupported);
    const basket = new RecordingMany();
    expect(shelf.pack(basket)).toBe(6n);
    expect(basket.told).toEqual(TWICE);
  });

  it('before the kind grew, over a library after it: the library runs its default for put_many', () => {
    const shelf = reg.bind('shelf_library_pantry', born.shelf) as unknown as ShelfRemote;
    expect(shelf.generations).toBe(1);
    const basket = new Recording();
    expect(shelf.pack(basket)).toBe(6n);
    expect(basket.told).toEqual(TWICE);
  });

  it('before the kind grew, over a library before it', () => {
    const shelf = reg.bind('shelf_library_born_pantry', born.shelf) as unknown as ShelfRemote;
    expect(shelf.generations).toBe(1);
    expect(shelf.count()).toBe(3n);
    const basket = new Recording();
    expect(shelf.pack(basket)).toBe(6n);
    expect(basket.told).toEqual(TWICE);
  });

  it('hands over a basket of the grown kind lacking put_many, which the library reads as offered with a null slot', () => {
    const shelf = reg.bind('shelf_library_pantry', grown.shelf) as unknown as ShelfRemote;
    const basket = new Recording();
    expect(shelf.pack(basket)).toBe(6n);
    expect(basket.told).toEqual(TWICE);
  });
});

// ---- a shelf written in TypeScript, read by Rust at each generation ----------------------

/** What each TypeScript shelf's `pack` found of the basket it was handed. */
const seen: [number, boolean][] = [];

type Handed = { generations: number; has(name: string): boolean; put(item: string): void; putMany?(item: string, times: bigint): void; destroy(): void };

function pantry(kinds: typeof grown, capacity: boolean): typeof Provider {
  const knowsMany = 'putMany' in asKind(kinds.basket).methods;
  class Pantry extends Provider {
    static override readonly kinds: readonly ProviderKindLike[] = [kinds.shelf];
    count(): bigint {
      return BigInt(ITEMS.length);
    }
    pack(basket: Handed): bigint {
      try {
        const many = knowsMany && basket.has('putMany');
        seen.push([basket.generations, many]);
        for (const item of ITEMS) {
          if (many) basket.putMany!(item, 2n);
          else {
            basket.put(item);
            basket.put(item);
          }
        }
      } finally {
        basket.destroy();
      }
      return BigInt(2 * ITEMS.length);
    }
  }
  if (capacity) Object.defineProperty(Pantry.prototype, 'capacity', { value: () => 12n });
  return Pantry as unknown as typeof Provider;
}

describe('Rust reads a shelf written in TypeScript', () => {
  let reg: Registry;
  let run: (host: bigint, key: n.StrArg, out: bigint) => number;
  let runBorn: (host: bigint, key: n.StrArg, out: bigint) => number;
  beforeAll(() => {
    const lib = n.koffi().load(workspaceLibrary('shelf_caller'));
    run = lib.func('uint32_t shelf_caller_run(void *host, guatiao_str key, void *out)') as typeof run;
    runBorn = lib.func('uint32_t shelf_caller_run_born(void *host, guatiao_str key, void *out)') as typeof run;
    reg = new Registry('node-generations', '0.1');
    reg.registerLibrary(library('node_shelf_grown', '0.1.0', { providers: [pantry(grown, true)] }));
    reg.registerLibrary(library('node_shelf_uncapped', '0.1.0', { providers: [pantry(grown, false)] }));
    reg.registerLibrary(library('node_shelf_born', '0.1.0', { providers: [pantry(born, false)] }));
  });
  afterAll(() => reg.close());

  function report(caller: typeof run, key: string): Record<string, unknown> {
    const out = n.alloc(40);
    expect(caller(reg.host(), n.str(key), out)).toBe(0);
    using value = adopt(out);
    return value.toJS<Record<string, unknown>>({ numbers: 'bigint' });
  }

  it('as a caller after the kind grew', () => {
    seen.length = 0;
    expect(report(run, 'node_shelf_grown_pantry')).toEqual({
      generations: 2n,
      count: 3n,
      packed: 6n,
      told: ITEMS.map((item) => `${item}*2`),
      capacity: 12n,
    });
    const uncapped = report(run, 'node_shelf_uncapped_pantry');
    expect([uncapped.generations, uncapped.capacity]).toEqual([2n, null]);
    expect(report(run, 'node_shelf_born_pantry')).toEqual({ generations: 1n, count: 3n, packed: 6n, told: TWICE, capacity: null });
    // The basket Rust hands over offers put_many; a shelf built before the
    // kind grew reads it as its own generation.
    expect(seen).toEqual([
      [2, true],
      [2, true],
      [1, false],
    ]);
  });

  it('as a caller before the kind grew: the grown shelf asks for put_many and is told no', () => {
    seen.length = 0;
    for (const key of ['node_shelf_grown_pantry', 'node_shelf_born_pantry']) {
      expect(report(runBorn, key), key).toEqual({ generations: 1n, count: 3n, packed: 6n, told: TWICE, capacity: null });
    }
    expect(seen).toEqual([
      [1, false],
      [1, false],
    ]);
  });
});
