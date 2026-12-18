// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// A secret in Node: built in the wiping allocator, never shown by
// inspect or toString, read through a read-only view released after the
// callback, wiped on demand, and answered by a sensitive slot as a Value
// kept there rather than a JS string.

import { execFileSync } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { inspect } from 'node:util';

import { afterAll, describe, expect, it } from 'vitest';

import { ALLOC, ALLOC_WIPES, OWNED, PROVIDER_ERROR, SIZE, Status, Tag, VALUE } from '../src/abi.js';
import { describeInterfaces } from '../src/describe.js';
import { generate } from '../src/generate.js';
import { borrow } from '../src/ffi.js';
import { BadValue, GuatiaoError, Ref, Registry, type RevealedBytes, Value, wipingAlloc } from '../src/index.js';
import {
  type Implementation,
  Kind,
  type KindsDocument,
  type MapAnswer,
  type ProviderKindLike,
  type Remote,
  type SensitiveText,
  describeKinds,
  kind,
  kindsOf,
  slot,
  t,
} from '../src/kinds.js';
import * as n from '../src/native.js';
import { Provider, library, s } from '../src/provide.js';
import { REPO } from './helpers.js';

const SECRET = 'hunter2-SECRET';
const HERE = path.dirname(fileURLToPath(import.meta.url));
const SRC = path.join(HERE, '..', 'src');
const DIST = path.join(HERE, '..', 'dist');

const scratchDirs: string[] = [];
afterAll(() => {
  for (const dir of scratchDirs) rmSync(dir, { recursive: true, force: true });
});

function livesInWiping(node: bigint): boolean {
  const tag = n.u32(node, VALUE.tag);
  if (tag < Tag.NUMBER || tag > Tag.MAP) return false;
  const alloc = n.ptrAt(node, VALUE.payload + OWNED.alloc);
  return Boolean(n.core().fn.guatiao_alloc_is_wiping!(alloc));
}

function holdsText(ref: Ref, expected: string): boolean {
  return ref.reveal((bytes) => Buffer.from(bytes.slice()).toString('utf8') === expected);
}

let watchProtos: { alloc: unknown; free: unknown } | undefined;

function getWatchProtos(): { alloc: unknown; free: unknown } {
  const k = n.koffi();
  watchProtos ??= {
    alloc: k.proto('void *watch_alloc_fn(void *ctx, size_t size, size_t align)'),
    free: k.proto('void watch_free_fn(void *ctx, void *ptr, size_t size, size_t align)'),
  };
  return watchProtos;
}

class Watching implements Disposable {
  held = 0;
  freed = 0;
  readonly alloc: bigint;
  readonly #callbacks: bigint[];

  constructor() {
    const k = n.koffi();
    const base = n.core().alloc;
    const { alloc: allocProto, free: freeProto } = getWatchProtos();
    const ctx = n.ptrAt(base, ALLOC.ctx);
    const baseAlloc = k.decode(n.ptrAt(base, ALLOC.alloc), allocProto as never) as (c: bigint, s: number, a: number) => bigint | null;
    const baseFree = k.decode(n.ptrAt(base, ALLOC.free), freeProto as never) as (c: bigint, p: bigint, s: number, a: number) => void;
    const secretBytes = Buffer.from(SECRET, 'utf8');
    const onAlloc = k.register((_c: unknown, size: number, align: number) => baseAlloc(ctx, size, align), k.pointer(allocProto as never));
    const onFree = k.register((_c: unknown, p: bigint | null, size: number, align: number) => {
      this.freed += 1;
      if (p && size > 0) {
        const bytes = n.bytesAt(p, size);
        if (Buffer.from(bytes).includes(secretBytes)) this.held += 1;
      }
      baseFree(ctx, p ?? 0n, size, align);
    }, k.pointer(freeProto as never));
    this.#callbacks = [onAlloc, onFree];
    this.alloc = n.alloc(SIZE.alloc);
    n.setU32(this.alloc, ALLOC.structSize, SIZE.alloc);
    n.setPtr(this.alloc, ALLOC.alloc, onAlloc);
    n.setPtr(this.alloc, ALLOC.free, onFree);
    n.setU32(this.alloc, ALLOC.flags, 0);
  }

  [Symbol.dispose](): void {
    const k = n.koffi();
    for (const cb of this.#callbacks) k.unregister(cb);
    n.release(this.alloc);
  }
}

class PoisonOnFree implements Disposable {
  readonly alloc: bigint;
  readonly #callbacks: bigint[];

  constructor(fill = 0xdd) {
    const k = n.koffi();
    const base = n.core().alloc;
    const { alloc: allocProto, free: freeProto } = getWatchProtos();
    const ctx = n.ptrAt(base, ALLOC.ctx);
    const baseAlloc = k.decode(n.ptrAt(base, ALLOC.alloc), allocProto as never) as (c: bigint, s: number, a: number) => bigint | null;
    const baseFree = k.decode(n.ptrAt(base, ALLOC.free), freeProto as never) as (c: bigint, p: bigint, s: number, a: number) => void;
    const onAlloc = k.register((_c: unknown, size: number, align: number) => baseAlloc(ctx, size, align), k.pointer(allocProto as never));
    const onFree = k.register((_c: unknown, p: bigint | null, size: number, align: number) => {
      if (p && size > 0) n.withView(p, size, (bytes) => bytes.fill(fill));
      baseFree(ctx, p ?? 0n, size, align);
    }, k.pointer(freeProto as never));
    this.#callbacks = [onAlloc, onFree];
    this.alloc = n.alloc(SIZE.alloc);
    n.setU32(this.alloc, ALLOC.structSize, SIZE.alloc);
    n.setPtr(this.alloc, ALLOC.alloc, onAlloc);
    n.setPtr(this.alloc, ALLOC.free, onFree);
    n.setU32(this.alloc, ALLOC.flags, 0);
  }

  [Symbol.dispose](): void {
    const k = n.koffi();
    for (const cb of this.#callbacks) k.unregister(cb);
    n.release(this.alloc);
  }
}

describe('wipingAlloc and Value', () => {
  it('uses the library wiping allocator, distinct from the default', () => {
    const core = n.core();
    expect(Boolean(core.fn.guatiao_alloc_is_wiping!(wipingAlloc()))).toBe(true);
    expect(Boolean(core.fn.guatiao_alloc_is_wiping!(core.alloc))).toBe(false);
    expect(wipingAlloc()).toBe(wipingAlloc());
  });

  it('recognises an allocator the caller wrote when it claims the bit, and refuses an unknown one', () => {
    const core = n.core();
    using claiming = new Watching();
    using plain = new Watching();
    n.setU32(claiming.alloc, ALLOC.flags, ALLOC_WIPES);
    expect(Boolean(core.fn.guatiao_alloc_is_wiping!(claiming.alloc))).toBe(true);
    expect(Boolean(core.fn.guatiao_alloc_is_wiping!(plain.alloc))).toBe(false);
    using secret = new Value({ password: SECRET }, { alloc: claiming.alloc });
    expect(secret.isSensitive).toBe(true);
    n.setU32(plain.alloc, ALLOC.flags, 0x80000000);
    expect(Boolean(core.fn.guatiao_alloc_is_wiping!(plain.alloc))).toBe(false);
  });

  it('never shows a value built in the wiping allocator', () => {
    using secret = new Value({ user: 'alice', password: SECRET }, { alloc: wipingAlloc() });
    expect(secret.isSensitive).toBe(true);
    expect(livesInWiping(secret.requireNode())).toBe(true);
    using cloned = secret.clone();
    expect(cloned.isSensitive).toBe(true);
    const shown = [inspect(secret), String(secret), secret.toString(), inspect(secret.asMap().get('password')!), inspect(cloned)];
    for (const text of shown) expect(text).not.toContain('hunter2');
    expect(inspect(secret)).toBe('Value [sensitive]');
    expect(String(secret)).toBe('Value [sensitive]');
    expect(inspect(secret.asMap().get('password')!)).toBe('Ref [sensitive]');
    using plain = new Value({ user: 'alice' });
    expect(plain.isSensitive).toBe(false);
    expect(inspect(plain)).toContain('alice');
    plain.close();
    expect(inspect(plain)).toBe('Value <closed>');
    expect(plain.toString()).toBe('Value <closed>');
  });

  it('reads a secret where it lives through a read-only view released after the callback', () => {
    using secret = new Value(SECRET, { alloc: wipingAlloc() });
    const ptr = n.ptrAt(secret.requireNode(), VALUE.payload + OWNED.ptr);
    let kept!: RevealedBytes;
    let keptSub!: RevealedBytes;
    let keptIter!: Iterator<number>;
    const k = n.koffi();
    const realView = k.view;
    const made: ArrayBuffer[] = [];
    k.view = (p: unknown, len: number): ArrayBuffer => {
      const buf = realView(p, len);
      made.push(buf);
      return buf;
    };
    try {
      secret.reveal((bytes) => {
        kept = bytes;
        keptSub = bytes.subarray(0, 4);
        keptIter = bytes[Symbol.iterator]();
        expect(bytes.length).toBe(SECRET.length);
        expect(Buffer.from(bytes.slice()).toString('utf8')).toBe(SECRET);
        expect([...bytes]).toEqual([...Buffer.from(SECRET, 'utf8')]);
        expect(() => {
          (bytes as unknown as number[])[0] = 0;
        }).toThrow(TypeError);
        expect(() => (bytes as unknown as Uint8Array).fill(0)).toThrow(TypeError);
        expect(() => (bytes as unknown as { buffer: ArrayBuffer }).buffer).toThrow(TypeError);
        // The tree's own bytes, not a copy: a byte changed where they live reads back changed.
        const was = n.u8(ptr, 0);
        n.setU8(ptr, 0, 0x58);
        try {
          expect(bytes[0]).toBe(0x58);
          expect(keptSub[0]).toBe(0x58);
        } finally {
          n.setU8(ptr, 0, was);
        }
      });
    } finally {
      k.view = realView;
    }
    expect(made.length).toBeGreaterThan(0);
    expect(made.filter((b) => !b.detached)).toEqual([]);
    expect(() => kept[0]).toThrow(TypeError);
    expect(() => kept.length).toThrow(TypeError);
    expect(() => kept.slice()).toThrow(TypeError);
    expect(() => keptSub[0]).toThrow(TypeError);
    expect(() => keptIter.next()).toThrow(TypeError);

    using num = Value.number('42.5', { alloc: wipingAlloc() });
    expect(holdsText(num, '42.5')).toBe(true);
    using raw = new Value(Uint8Array.of(0, 1), { alloc: wipingAlloc() });
    expect(raw.reveal((b) => [...b])).toEqual([0, 1]);
    using empty = Value.string('', { alloc: wipingAlloc() });
    expect(empty.reveal((b) => b.length)).toBe(0);
    using map = new Value({ a: 1 });
    expect(() => map.reveal(() => 0)).toThrow(TypeError);
  });

  it('refuses write escapes through valueOf and iteration callbacks on revealed bytes', () => {
    using secret = new Value(SECRET, { alloc: wipingAlloc() });
    let savedValueOf!: () => unknown;
    let savedForEach!: (fn: (v: number, i: number, a: RevealedBytes) => void) => void;
    let savedSlice!: () => Uint8Array;

    secret.reveal((bytes) => {
      savedValueOf = bytes.valueOf;
      savedForEach = bytes.forEach;
      savedSlice = bytes.slice;

      const raw = bytes.valueOf() as unknown as Uint8Array;
      expect(raw).toBe(bytes);
      expect(() => {
        raw[0] = 0x58;
      }).toThrow(TypeError);
      expect(() => raw.fill(0)).toThrow(TypeError);
      expect(() => raw.buffer).toThrow(TypeError);

      const refuseWrite = (arr: unknown): void => {
        expect(arr).toBe(bytes);
        expect(() => {
          (arr as Uint8Array)[0] = 0x58;
        }).toThrow(TypeError);
        expect(() => (arr as Uint8Array).fill(0)).toThrow(TypeError);
        expect(() => (arr as Uint8Array).buffer).toThrow(TypeError);
        expect(() => (arr as Uint8Array).valueOf().buffer).toThrow(TypeError);
      };

      bytes.forEach((_v, _i, arr) => refuseWrite(arr));
      (bytes as unknown as Uint8Array).map((v, _i, arr) => {
        refuseWrite(arr);
        return v;
      });
      bytes.every((_v, _i, arr) => {
        refuseWrite(arr);
        return true;
      });
      bytes.some((_v, _i, arr) => {
        refuseWrite(arr);
        return true;
      });
      (bytes as unknown as Uint8Array).find((_v, _i, arr) => {
        refuseWrite(arr);
        return true;
      });
      (bytes as unknown as Uint8Array).filter((_v, _i, arr) => {
        refuseWrite(arr);
        return true;
      });
      (bytes as unknown as Uint8Array).findIndex((_v, _i, arr) => {
        refuseWrite(arr);
        return true;
      });
      (bytes as unknown as Uint8Array).findLast((_v, _i, arr) => {
        refuseWrite(arr);
        return true;
      });
      (bytes as unknown as Uint8Array).findLastIndex((_v, _i, arr) => {
        refuseWrite(arr);
        return true;
      });
      (bytes as unknown as Uint8Array).reduce((acc, _v, _i, arr) => {
        refuseWrite(arr);
        return acc;
      }, 0);
      (bytes as unknown as Uint8Array).reduceRight((acc, _v, _i, arr) => {
        refuseWrite(arr);
        return acc;
      }, 0);
    });

    expect(() => savedValueOf()).toThrow(TypeError);
    expect(() => savedForEach(() => {})).toThrow(TypeError);
    expect(() => savedSlice()).toThrow(TypeError);
    expect(holdsText(secret, SECRET)).toBe(true);
  });

  it('refuses changing, wiping or closing while a reveal runs', () => {
    const v = new Value({ token: SECRET, user: 'alice' }, { alloc: wipingAlloc() });
    v.asMap()
      .get('token')!
      .reveal((bytes) => {
        expect(bytes.length).toBe(SECRET.length);
        expect(() => v.close()).toThrow(TypeError);
        expect(() => v.wipe()).toThrow(TypeError);
        expect(() => v.asMap().set('more', 'x')).toThrow(TypeError);
        expect(() => v.asMap().delete('user')).toThrow(TypeError);
      });
    v.asMap().set('more', 'x');
    v.close();
  });

  it('counts a reveal through a borrowed view against the value it reads', () => {
    using v = new Value({ pin: SECRET });
    const borrowed = borrow(v, () => v.asMap().get('pin')!.node());
    expect(() =>
      borrowed.reveal((bytes) => {
        v.asMap().set('pin', 'y');
        return bytes[0];
      }),
    ).toThrow(TypeError);
    expect(() =>
      borrowed.reveal((bytes) => {
        v.close();
        return bytes[0];
      }),
    ).toThrow(TypeError);
    expect(v.closed).toBe(false);
    expect(holdsText(borrowed, SECRET)).toBe(true);
  });

  it('reveals a private copy in the wiping allocator when borrowed from a registry', () => {
    const Cfg = s.object({ token: s.string({ default: SECRET }) });
    class CfgProvider extends Provider {
      static override readonly kinds = [Vault];
      static override readonly config = Cfg;
      read(): unknown {
        return {};
      }
      every(): MapAnswer {
        return {};
      }
      pin(): SensitiveText {
        return SECRET;
      }
      name(): string {
        return 'cfg';
      }
    }
    const lib = library('cfg_reveal_lib', '1.0', { providers: [CfgProvider] });

    using poison = new PoisonOnFree();
    using reg = new Registry('cfg-reveal', '0.1', { alloc: poison.alloc });
    reg.registerLibrary(lib);
    const cfg = reg.providerConfig('cfg_reveal_lib_cfg_provider')!;
    const tokenDefault = cfg.asMap().get('properties')!.asMap().get('token')!.asMap().get('default')!;
    const sourcePtr = n.ptrAt(tokenDefault.requireNode(), VALUE.payload + OWNED.ptr);

    const k = n.koffi();
    const realView = k.view;
    const viewedPtrs: unknown[] = [];
    k.view = (p: unknown, len: number): ArrayBuffer => {
      viewedPtrs.push(p);
      return realView(p, len);
    };
    try {
      const read = tokenDefault.reveal((bytes) => {
        expect(viewedPtrs.some((p) => p === sourcePtr)).toBe(false);
        reg.close();
        return Buffer.from(bytes.slice()).toString('utf8');
      });
      expect(read).toBe(SECRET);
    } finally {
      k.view = realView;
    }
    expect(() => tokenDefault.reveal(() => 0)).toThrow(RangeError);

    using reg2 = new Registry('cfg-reveal-2', '0.1', { alloc: poison.alloc });
    reg2.registerLibrary(lib);
    const cfg2 = reg2.providerConfig('cfg_reveal_lib_cfg_provider')!;
    const borrowed = borrow(cfg2, () => cfg2.asMap().get('properties')!.asMap().get('token')!.asMap().get('default')!.node());
    const readBorrowed = borrowed.reveal((bytes) => {
      reg2.close();
      return Buffer.from(bytes.slice()).toString('utf8');
    });
    expect(readBorrowed).toBe(SECRET);
  });

  it('wipe overwrites a tree in an allocator that does not', () => {
    using control = new Watching();
    new Value({ password: SECRET, [SECRET]: Buffer.from('x') }, { alloc: control.alloc }).close();
    expect(control.held).toBeGreaterThanOrEqual(2);

    using watching = new Watching();
    const secret = new Value({ password: SECRET, [SECRET]: Buffer.from('x') }, { alloc: watching.alloc });
    secret.wipe();
    expect(watching.held).toBe(0);
    expect(secret.isNull()).toBe(true);
    secret.close();
  });

  it('keeps a secret copied into a plain tree in the wiping allocator', () => {
    using secret = new Value(SECRET, { alloc: wipingAlloc() });
    using plain = new Value({ user: 'alice' });
    plain.asMap().set('token', secret);
    using items = new Value(['a']);
    items.asList().set(0, secret);
    using built = new Value(secret);
    for (const holder of [plain, items, built]) {
      expect(holder.isSensitive).toBe(true);
      expect(inspect(holder)).not.toContain('hunter2');
    }
  });
});

class Vault extends Kind {
  static readonly kind = 'node_vault';
  static readonly floorHash = 0x5641554c;
  static readonly doc = 'A store of secrets.';
  static readonly slots = {
    read: slot(t.str).returns(t.value).required().fallible().sensitive(),
    every: slot().returns(t.map).required().fallible().sensitive(),
    pin: slot().returns(t.text).required().sensitive(),
    name: slot().returns(t.text).required(),
    touch: slot(t.lent(t.map)).fallible(),
    keep: slot(t.taken(t.value)).fallible(),
    alias: slot(t.lent(t.map), t.value).fallible(),
  };
}

class PlainVault extends Kind {
  static readonly kind = 'node_plain_vault';
  static readonly floorHash = 0x5641554c;
  static readonly doc = 'A store of secrets.';
  static readonly slots = {
    read: slot(t.str).returns(t.value).required().fallible(),
    every: slot().returns(t.map).required().fallible(),
    pin: slot().returns(t.text).required(),
    name: slot().returns(t.text).required(),
    touch: slot(t.lent(t.map)).fallible(),
    keep: slot(t.taken(t.value)).fallible(),
    alias: slot(t.lent(t.map), t.value).fallible(),
  };
}

class Keeper extends Provider implements Implementation<typeof Vault> {
  static override readonly kinds = [Vault];
  captured: Value | undefined;
  revealed = '';
  changed = '';

  read(key: string): unknown {
    if (!key) throw new BadValue(SECRET);
    return { key, secret: SECRET };
  }
  every(): MapAnswer {
    return { one: SECRET };
  }
  pin(): SensitiveText {
    return SECRET;
  }
  name(): string {
    return 'keeper';
  }
  touch(): void {
    const v = this.captured;
    if (!v) return;
    try {
      v.asMap().get('token')!.reveal((b) => b[0]);
      this.revealed = 'read';
    } catch {
      this.revealed = 'refused';
    }
    try {
      v.asMap().set('user', 'bob');
      this.changed = 'changed';
    } catch {
      this.changed = 'refused';
    }
  }
  keep(value: Value): void {
    value.close();
  }
  alias(): void {}
}

class PlainKeeper extends Provider implements Implementation<typeof PlainVault> {
  static override readonly kinds = [PlainVault];
  read(key: string): unknown {
    return { key, secret: SECRET };
  }
  every(): MapAnswer {
    return { one: SECRET };
  }
  pin(): string {
    return SECRET;
  }
  name(): string {
    return 'keeper';
  }
}

describe('a slot marked sensitive', () => {
  it('answers a Value kept in the wiping allocator, text included, never a string', () => {
    using reg = new Registry('vault-host', '0.1');
    reg.registerLibrary(library('vault_lib', '1.0', { providers: [Keeper, PlainKeeper] }));
    const vault = reg.bind('vault_lib_keeper', Vault);

    using answer = vault.read('k');
    expect(answer).toBeInstanceOf(Value);
    expect(answer.isSensitive).toBe(true);
    expect(livesInWiping(answer.requireNode())).toBe(true);
    expect(inspect(answer)).not.toContain('hunter2');
    expect(holdsText(answer.asMap().get('secret')!, SECRET)).toBe(true);

    using every = vault.every();
    expect(every.isSensitive).toBe(true);

    using pin: Value = vault.pin();
    expect(pin).toBeInstanceOf(Value);
    expect(pin.isSensitive).toBe(true);
    expect(livesInWiping(pin.requireNode())).toBe(true);
    expect(holdsText(pin, SECRET)).toBe(true);

    expect(vault.name()).toBe('keeper');

    const plain = reg.bind('vault_lib_plain_keeper', PlainVault);
    expect(plain.pin()).toBe(SECRET);
    using plainAnswer = plain.read('k');
    expect(plainAnswer.isSensitive).toBe(false);
  });

  it('moves an answer a provider built elsewhere into the wiping allocator', () => {
    const SecretBuilt = kind('secret_built', {
      floorHash: 0x53454352,
      methods: {
        tree: { answer: t.value, required: true, sensitive: true },
        text: { answer: t.text, required: true, sensitive: true },
      },
    });
    class LocalProvider extends Provider {
      static override readonly kinds = [SecretBuilt];
      tree(): Value {
        return new Value({ secret: SECRET });
      }
      text(): Value {
        return new Value(SECRET);
      }
    }
    using reg = new Registry('moved-secret', '0.1');
    reg.registerLibrary(library('local_secret', '1.0', { providers: [LocalProvider] }));
    const remote = reg.bind('local_secret_local_provider', SecretBuilt);

    using tree = remote.tree();
    expect(tree.isSensitive).toBe(true);
    expect(livesInWiping(tree.requireNode())).toBe(true);
    expect(holdsText(tree.asMap().get('secret')!, SECRET)).toBe(true);

    using text: Value = remote.text();
    expect(text).toBeInstanceOf(Value);
    expect(text.isSensitive).toBe(true);
    expect(livesInWiping(text.requireNode())).toBe(true);
    expect(holdsText(text, SECRET)).toBe(true);

    // Direct call with no carrier allocator: sensitive text error and uncarried tree land in wipingAlloc.
    reg.registerLibrary(library('keeper_check', '1.0', { providers: [Keeper] }));
    const { table, ctx } = reg.providerTable('keeper_check_keeper', 'node_vault');
    const read = n.koffi().decode(n.ptrAt(table, 8), n.koffi().proto('uint32_t', ['void *', 'guatiao_str', 'void *', 'void *'])) as (
      ...a: unknown[]
    ) => number;
    const carrier = n.alloc(SIZE.value);
    const err = n.alloc(SIZE.providerError);
    try {
      expect(read(ctx, n.str(''), carrier, err)).toBe(Status.ERR_BAD_VALUE);
      const errAlloc = n.ptrAt(err, PROVIDER_ERROR.message + OWNED.alloc);
      expect(Boolean(n.core().fn.guatiao_alloc_is_wiping!(errAlloc))).toBe(true);
      n.check(Status.OK, err);

      n.zero(carrier, SIZE.value);
      expect(read(ctx, n.str('k'), carrier, err)).toBe(Status.OK);
      expect(livesInWiping(carrier)).toBe(true);
      n.freeNode(carrier);
    } finally {
      n.freeNode(carrier);
      n.release(carrier);
      n.release(err);
    }
  });

  it('moves a sensitive slot answer into another wiping allocator, overwriting the provider blocks', () => {
    const CrossKind = kind('cross_secret', {
      floorHash: 0x43524f53,
      methods: {
        tree: { answer: t.value, required: true, sensitive: true },
        map: { answer: t.map, required: true, sensitive: true },
      },
    });
    using watching = new Watching();
    class CrossProvider extends Provider {
      static override readonly kinds = [CrossKind];
      tree(): Value {
        return new Value({ secret: SECRET }, { alloc: watching.alloc });
      }
      map(): Value {
        return new Value({ secret: SECRET }, { alloc: watching.alloc });
      }
    }
    const otherWiping = n.alloc(SIZE.alloc);
    try {
      expect(n.core().fn.guatiao_alloc_wiping!(otherWiping)).toBe(Status.OK);
      expect(otherWiping).not.toBe(wipingAlloc());
      using reg = new Registry('cross-secret', '0.1');
      reg.registerLibrary(library('cross_lib', '1.0', { providers: [CrossProvider] }));
      const { table, ctx } = reg.providerTable('cross_lib_cross_provider', 'cross_secret');
      const proto = n.koffi().proto('uint32_t', ['void *', 'void *']);
      const callTree = n.koffi().decode(n.ptrAt(table, 8), proto) as (c: bigint, out: bigint) => number;
      const callMap = n.koffi().decode(n.ptrAt(table, 16), proto) as (c: bigint, out: bigint) => number;

      const valueCarrier = n.alloc(SIZE.value);
      n.setPtr(valueCarrier, VALUE.payload + OWNED.alloc, otherWiping);
      try {
        expect(callTree(ctx, valueCarrier)).toBe(Status.OK);
        expect(watching.held).toBe(0);
        expect(livesInWiping(valueCarrier)).toBe(true);
      } finally {
        n.freeNode(valueCarrier);
        n.release(valueCarrier);
      }

      const mapCarrier = n.alloc(SIZE.map);
      n.setPtr(mapCarrier, OWNED.alloc, otherWiping);
      try {
        expect(callMap(ctx, mapCarrier)).toBe(Status.OK);
        expect(watching.held).toBe(0);
        expect(Boolean(n.core().fn.guatiao_alloc_is_wiping!(n.ptrAt(mapCarrier, OWNED.alloc)))).toBe(true);
      } finally {
        const node = n.alloc(SIZE.value);
        n.setU32(node, VALUE.tag, Tag.MAP);
        n.copy(node + BigInt(VALUE.payload), mapCarrier, SIZE.map);
        n.freeNode(node);
        n.release(node);
        n.release(mapCarrier);
      }
    } finally {
      n.release(otherWiping);
    }
  });

  it('logs [sensitive] rather than the refusal text when an infallible sensitive slot throws', () => {
    class FailingKeeper extends Provider implements Implementation<typeof Vault> {
      static override readonly kinds = [Vault];
      read(): unknown {
        return {};
      }
      every(): MapAnswer {
        return {};
      }
      pin(): SensitiveText {
        throw new BadValue(SECRET);
      }
      name(): string {
        throw new BadValue('plain-reason');
      }
    }
    using reg = new Registry('warn-vault', '0.1');
    reg.registerLibrary(library('warn_lib', '1.0', { providers: [FailingKeeper] }));
    const vault = reg.bind('warn_lib_failing_keeper', Vault);

    const warnings: { warning: string | Error; options: unknown }[] = [];
    const realEmit = process.emitWarning;
    process.emitWarning = ((warning: string | Error, options?: unknown) => {
      warnings.push({ warning, options });
    }) as typeof process.emitWarning;
    try {
      expect(() => vault.pin()).toThrow(BadValue);
      expect(() => vault.name()).toThrow(BadValue);
    } finally {
      process.emitWarning = realEmit;
    }
    expect(warnings).toHaveLength(2);
    expect(String(warnings[0]!.warning)).toContain('[sensitive]');
    expect(String(warnings[0]!.warning)).not.toContain('hunter2');
    expect(String(warnings[1]!.warning)).toContain('plain-reason');
  });

  it('refuses handing over, lending, or borrowing a value inside a reveal, or while lent', () => {
    using reg = new Registry('vault-guards', '0.1');
    reg.registerLibrary(library('guard_lib', '1.0', { providers: [Keeper] }));
    const vault = reg.bind('guard_lib_keeper', Vault);

    using secret = new Value(SECRET, { alloc: wipingAlloc() });
    expect(() =>
      secret.reveal((bytes) => {
        vault.keep(secret);
        return bytes[0];
      }),
    ).toThrow(TypeError);
    expect(holdsText(secret, SECRET)).toBe(true);

    using plain = new Value({ user: 'alice', token: secret });
    expect(() =>
      plain.asMap()
        .get('token')!
        .reveal((bytes) => {
          vault.touch(plain);
          return bytes[0];
        }),
    ).toThrow(TypeError);
    expect(holdsText(plain.asMap().get('token')!, SECRET)).toBe(true);

    // A call cannot both lend and borrow the same value (even through a borrowed view).
    const borrowed = borrow(plain, () => plain.node());
    expect(() => vault.alias(plain, borrowed)).toThrow(TypeError);
    expect(() => vault.alias(borrowed as unknown as Value, plain)).toThrow(TypeError);

    // Leaves a secret in a lent map in the wiping allocator.
    vault.touch(plain);
    expect(plain.isSensitive).toBe(true);
    expect(livesInWiping(plain.asMap().get('token')!.requireNode())).toBe(true);
    expect(inspect(plain)).not.toContain('hunter2');

    // While lent to a call, reveal and mutation on the captured value are refused.
    const ProbeKind = kind('probe_lent', {
      floorHash: 0x50524f42,
      methods: { touch: { args: [t.lent(t.map)], required: true } },
    });
    const probeTarget: { captured?: Value; revealed?: string; changed?: string } = {};
    class Probe extends Provider {
      static override readonly kinds = [ProbeKind];
      touch(): void {
        const v = probeTarget.captured!;
        try {
          v.asMap().get('token')!.reveal((b) => b[0]);
          probeTarget.revealed = 'read';
        } catch {
          probeTarget.revealed = 'refused';
        }
        try {
          v.asMap().set('user', 'bob');
          probeTarget.changed = 'changed';
        } catch {
          probeTarget.changed = 'refused';
        }
      }
    }
    reg.registerLibrary(library('probe_lib', '1.0', { providers: [Probe] }));
    probeTarget.captured = plain;
    reg.bind('probe_lib_probe', ProbeKind).touch(plain);
    expect(probeTarget.revealed).toBe('refused');
    expect(probeTarget.changed).toBe('refused');
    plain.asMap().get('token')!.reveal((b) => b[0]);
    plain.asMap().set('user', 'bob');

    vault.keep(secret);
    expect(secret.isAbsent()).toBe(true);
  });

  it('writes sensitive slot keys in Rust order: name, required, fallible, args, answer, sensitive, doc', async () => {
    class OrderedVault extends Kind {
      static readonly kind = 'ordered_vault';
      static readonly floorHash = 0x4f524456;
      static readonly doc = 'Ordered secret slots.';
      static readonly slots = {
        read: slot(t.str).named('key').returns(t.value).required().fallible().sensitive().doc('A secret, as a tree.'),
      };
    }
    const tsDir = mkdtempSync(path.join(tmpdir(), 'guatiao-ordered-vault-'));
    scratchDirs.push(tsDir);
    const tsFile = path.join(tsDir, 'ordered_vault.ts');
    writeFileSync(
      tsFile,
      `import type { ValueAnswer } from 'guatiao/kinds';
/**
 * Ordered secret slots.
 * @floorHash 1330791510
 */
export interface OrderedVault {
  /**
   * A secret, as a tree.
   * @throws
   * @sensitive
   */
  read(key: string): ValueAnswer;
}
`,
    );
    writeFileSync(
      path.join(tsDir, 'tsconfig.json'),
      JSON.stringify({
        compilerOptions: {
          target: 'es2024',
          module: 'nodenext',
          moduleResolution: 'nodenext',
          strict: true,
          noEmit: true,
          paths: { guatiao: [path.join(SRC, 'index.ts')], 'guatiao/*': [path.join(SRC, '*.ts')] },
        },
        include: ['*.ts'],
      }),
    );
    const expected = JSON.stringify(
      {
        kinds: [
          {
            name: 'ordered_vault',
            floor_hash: 0x4f524456,
            object: false,
            doc: 'Ordered secret slots.',
            slots: [
              {
                name: 'read',
                required: true,
                fallible: true,
                args: [{ name: 'key', type: 'str' }],
                answer: { type: 'value' },
                sensitive: true,
                doc: 'A secret, as a tree.',
              },
            ],
          },
        ],
      },
      null,
      2,
    );
    expect(JSON.stringify(describeKinds([OrderedVault]), null, 2)).toBe(expected);
    expect(JSON.stringify(await describeInterfaces(tsFile), null, 2)).toBe(expected);
  });

  it('describes, generates, and loads sensitive slots from interfaces and documents', async () => {
    const doc = describeKinds([Vault]);
    const slots = Object.fromEntries(doc.kinds[0]!.slots.map((s) => [s.name, s]));
    expect(slots.read?.sensitive).toBe(true);
    expect(slots.every?.sensitive).toBe(true);
    expect(slots.pin?.sensitive).toBe(true);
    expect('sensitive' in slots.name!).toBe(false);

    const plainDoc = describeKinds([PlainVault]);
    expect(JSON.stringify(plainDoc)).not.toContain('sensitive');

    const loaded = kindsOf(doc);
    expect(describeKinds([loaded.node_vault!])).toEqual(doc);

    const tsDir = mkdtempSync(path.join(tmpdir(), 'guatiao-vault-iface-'));
    scratchDirs.push(tsDir);
    const tsFile = path.join(tsDir, 'vault_iface.ts');
    writeFileSync(
      tsFile,
      `import type { MapAnswer, SensitiveText, ValueAnswer } from 'guatiao/kinds';
export interface Vault {
  /**
   * @throws
   * @sensitive
   */
  read(key: string): ValueAnswer;
  /**
   * @throws
   * @sensitive
   */
  every(): MapAnswer;
  /** @sensitive */
  pin(): SensitiveText;
  name(): string;
}
`,
    );
    writeFileSync(
      path.join(tsDir, 'tsconfig.json'),
      JSON.stringify({
        compilerOptions: {
          target: 'es2024',
          module: 'nodenext',
          moduleResolution: 'nodenext',
          strict: true,
          noEmit: true,
          paths: { guatiao: [path.join(SRC, 'index.ts')], 'guatiao/*': [path.join(SRC, '*.ts')] },
        },
        include: ['*.ts'],
      }),
    );
    const ifaceDoc = await describeInterfaces(tsFile);
    const ifaceSlots = Object.fromEntries(ifaceDoc.kinds[0]!.slots.map((s) => [s.name, s]));
    expect(ifaceSlots.read?.sensitive).toBe(true);
    expect(ifaceSlots.every?.sensitive).toBe(true);
    expect(ifaceSlots.pin?.sensitive).toBe(true);
    expect('sensitive' in ifaceSlots.name!).toBe(false);

    const unmarkedFile = path.join(tsDir, 'plain_iface.ts');
    writeFileSync(
      unmarkedFile,
      `import type { MapAnswer, ValueAnswer } from 'guatiao/kinds';
export interface Vault {
  /** @throws */
  read(key: string): ValueAnswer;
  /** @throws */
  every(): MapAnswer;
  pin(): string;
  name(): string;
}
`,
    );
    const unmarkedDoc = await describeInterfaces(unmarkedFile);
    expect(ifaceDoc.kinds[0]!.floor_hash).toBe(unmarkedDoc.kinds[0]!.floor_hash);

    const generated = generate(ifaceDoc);
    expect(generated.dts).toContain('  pin(): k.SensitiveText;');
    expect(generated.dts).toContain('  pin(): g.Value;');
    expect(generated.dts).toContain('  name(): string;');
    expect(generated.js).toContain('"sensitive": true');

    const genDir = mkdtempSync(path.join(HERE, 'vault-gen-'));
    scratchDirs.push(genDir);
    writeFileSync(path.join(genDir, 'vault_kind.js'), generated.js);
    const mod = (await import(pathToFileURL(path.join(genDir, 'vault_kind.js')).href)) as {
      Vault: ProviderKindLike;
    };
    class GenKeeper extends Provider {
      static override readonly kinds = [mod.Vault];
      read(key: string): unknown {
        return { key, secret: SECRET };
      }
      every(): MapAnswer {
        return { one: SECRET };
      }
      pin(): SensitiveText {
        return SECRET;
      }
      name(): string {
        return 'gen';
      }
    }
    using reg = new Registry('gen-vault', '0.1');
    reg.registerLibrary(library('gen_lib', '1.0', { providers: [GenKeeper] }));
    const remote = reg.bind('gen_lib_gen_keeper', mod.Vault) as unknown as {
      pin(): Value;
      name(): string;
    };
    const pin: Value = remote.pin();
    expect(pin).toBeInstanceOf(Value);
    expect(pin.isSensitive).toBe(true);
    expect(holdsText(pin, SECRET)).toBe(true);
    expect(remote.name()).toBe('gen');
    pin.close();

    const cli = path.join(DIST, 'kind_cli.js');
    if (existsSync(cli)) {
      const cliOut = path.join(tsDir, 'cli_vault');
      execFileSync(process.execPath, [cli, tsFile, '--out', cliOut, '--project', path.join(tsDir, 'tsconfig.json')], {
        encoding: 'utf8',
      });
      expect(readFileSync(`${cliOut}.d.ts`, 'utf8')).toContain('  pin(): k.SensitiveText;');
      expect(readFileSync(`${cliOut}.d.ts`, 'utf8')).toContain('  pin(): g.Value;');
      execFileSync(process.execPath, [cli, tsFile, '--out', cliOut, '--project', path.join(tsDir, 'tsconfig.json'), '--check'], {
        encoding: 'utf8',
      });
    }
  });

  it('reads SensitiveText from dist declarations when built', async (ctx) => {
    if (!existsSync(path.join(DIST, 'kinds.d.ts'))) return ctx.skip('the package is not built: npm run build');
    const dir = mkdtempSync(path.join(tmpdir(), 'guatiao-dist-sensitive-'));
    scratchDirs.push(dir);
    const tsFile = path.join(dir, 'vault.ts');
    writeFileSync(
      tsFile,
      `import type { SensitiveText } from 'guatiao/kinds';
export interface DistVault {
  pin(): SensitiveText;
}
`,
    );
    writeFileSync(
      path.join(dir, 'tsconfig.json'),
      JSON.stringify({
        compilerOptions: {
          target: 'es2024',
          module: 'nodenext',
          moduleResolution: 'nodenext',
          strict: true,
          noEmit: true,
          paths: { guatiao: [path.join(DIST, 'index.d.ts')], 'guatiao/*': [path.join(DIST, '*.d.ts')] },
        },
        include: ['*.ts'],
      }),
    );
    const doc = await describeInterfaces(tsFile);
    expect(doc.kinds[0]!.slots[0]!.sensitive).toBe(true);
    expect(doc.kinds[0]!.slots[0]!.answer).toEqual({ type: 'text' });
  });
});

// ---- a sensitive slot's refusal, arguments and refused answers -----------------

class Refusing extends Provider implements Implementation<typeof Vault> {
  static override readonly kinds = [Vault];
  read(): unknown {
    throw new BadValue(SECRET);
  }
  every(): MapAnswer {
    throw new BadValue(SECRET);
  }
  pin(): SensitiveText {
    return SECRET;
  }
  name(): string {
    return 'refusing';
  }
}

class PlainRefusing extends Provider implements Implementation<typeof PlainVault> {
  static override readonly kinds = [PlainVault];
  read(): unknown {
    throw new BadValue(SECRET);
  }
  every(): MapAnswer {
    return {};
  }
  pin(): string {
    return SECRET;
  }
  name(): string {
    return 'plain';
  }
}

function holdsNoSecret(error: unknown): void {
  const e = error as Error;
  const shown = [e.message, String(e), inspect(e), JSON.stringify(e), ...Object.getOwnPropertyNames(e).map((k) => String((e as never)[k]))];
  for (const text of shown) expect(text).not.toContain(SECRET);
}

describe('a sensitive slot that refuses', () => {
  it('carries the status and [sensitive], never the words, and a plain slot keeps its words', () => {
    using reg = new Registry('refusing-host', '0.1');
    reg.registerLibrary(library('refusing_lib', '1.0', { providers: [Refusing, PlainRefusing] }));
    const vault = reg.bind('refusing_lib_refusing', Vault);
    const plain = reg.bind('refusing_lib_plain_refusing', PlainVault);

    for (const refuse of [() => vault.read('k'), () => vault.every()]) {
      let caught: unknown;
      try {
        refuse();
      } catch (e) {
        caught = e;
      }
      expect(caught).toBeInstanceOf(BadValue);
      expect((caught as BadValue).status).toBe(Status.ERR_BAD_VALUE);
      expect((caught as BadValue).message).toBe('[sensitive]');
      expect(String(caught)).toContain('[sensitive]');
      holdsNoSecret(caught);
    }

    expect(() => plain.read('k')).toThrow(SECRET);
  });

  it('frees the refusal and any answer unread, overwriting what an allocator that does not wipe held', () => {
    const k = n.koffi();
    const proto = k.proto('uint32_t refused_fn(void *ctx, void *out, void *err)');
    const Refused = kind('node_refused', {
      floorHash: 0x52454655,
      methods: {
        text: { answer: t.text, fallible: true, sensitive: true },
        value: { answer: t.value, fallible: true, sensitive: true },
        map: { answer: t.map, fallible: true, sensitive: true },
        list: { answer: t.list, fallible: true, sensitive: true },
      },
    });
    const shapes: [string, unknown, number, number][] = [
      ['text', SECRET, Tag.STRING, SIZE.string],
      ['value', SECRET, -1, SIZE.value],
      ['map', { key: SECRET }, Tag.MAP, SIZE.map],
      ['list', [SECRET], Tag.LIST, SIZE.map],
    ];
    for (const [name, plain, tag, width] of shapes) {
      using answer = new Watching();
      using message = new Watching();
      const answered = new Value(plain, { alloc: answer.alloc });
      const answerNode = answered.moveOut();
      answered.close();
      const said = new Value(SECRET, { alloc: message.alloc });
      const messageNode = said.moveOut();
      said.close();
      const callback = k.register((_ctx: unknown, out: bigint, err: bigint) => {
        n.copy(out, tag === -1 ? answerNode : answerNode + BigInt(VALUE.payload), width);
        n.setU32(err, PROVIDER_ERROR.status, Status.ERR_NOT_FOUND);
        n.copy(err + BigInt(PROVIDER_ERROR.message), messageNode + BigInt(VALUE.payload), SIZE.string);
        return Status.ERR_NOT_FOUND;
      }, k.pointer(proto));
      const table = n.alloc(8 + 8 * 4);
      try {
        n.setU32(table, 0, 8 + 8 * 4);
        n.setU32(table, 4, Refused.floorHash);
        n.setPtr(table, 8 + 8 * ['text', 'value', 'map', 'list'].indexOf(name), callback);
        const remote = Refused.bind(table, 8 + 8 * 4, null) as unknown as Record<string, () => unknown>;
        let caught: unknown;
        try {
          remote[name]!();
        } catch (e) {
          caught = e;
        }
        expect(caught).toBeInstanceOf(GuatiaoError);
        expect((caught as GuatiaoError).status).toBe(Status.ERR_NOT_FOUND);
        expect((caught as GuatiaoError).message).toBe('[sensitive]');
        holdsNoSecret(caught);
        expect(message.freed, `${name}: the message is freed`).toBe(1);
        expect(message.held, `${name}: the message is overwritten first`).toBe(0);
        expect(answer.freed, `${name}: the answer is freed`).toBeGreaterThan(0);
        expect(answer.held, `${name}: the answer is overwritten first`).toBe(0);
      } finally {
        k.unregister(callback);
        n.release(table);
        n.release(answerNode);
        n.release(messageNode);
      }
    }
  });
});

describe('a sensitive slot called with arguments', () => {
  it('builds each converted argument in the wiping allocator and passes a held Value as it is', () => {
    const Checked = kind('node_checked_args', {
      floorHash: 0x43484b41,
      methods: {
        check: {
          args: [t.map, t.list, t.value, t.taken(t.value), t.value, t.taken(t.map)],
          answer: t.bool,
          required: true,
          sensitive: true,
        },
        plain: { args: [t.map, t.value], answer: t.bool, required: true },
      },
    });
    class Checking extends Provider {
      static override readonly kinds = [Checked];
      check(map: Ref, list: Ref, value: Ref, taken: Value, existing: Ref, takenMap: Value): boolean {
        try {
          return (
            map.isSensitive &&
            list.isSensitive &&
            value.isSensitive &&
            taken.isSensitive &&
            takenMap.isSensitive &&
            !existing.isSensitive
          );
        } finally {
          taken.close();
          takenMap.close();
        }
      }
      plain(map: Ref, value: Ref): boolean {
        return map.isSensitive || value.isSensitive;
      }
    }
    using reg = new Registry('checked-args', '0.1');
    reg.registerLibrary(library('checked_lib', '1.0', { providers: [Checking] }));
    const remote = reg.bind('checked_lib_checking', Checked);
    using existing = new Value('held');
    expect(remote.check({ key: SECRET }, [SECRET], SECRET, SECRET, existing, { key: SECRET })).toBe(true);
    expect(remote.plain({ key: SECRET }, SECRET)).toBe(false);
  });

  it('passes text and bytes arguments of a sensitive slot, and of a plain one, with their content intact', () => {
    const k = n.koffi();
    const proto = k.proto('uint32_t seen_fn(void *ctx, guatiao_str text, guatiao_bytes data)');
    const Seen = kind('node_seen_args', {
      floorHash: 0x5345454e,
      methods: {
        put: { args: [t.str, t.bytes], required: true, sensitive: true },
        plain: { args: [t.str, t.bytes], required: true },
      },
    });
    const text = `${SECRET}${'-'.repeat(48)}`;
    for (const sensitive of [true, false]) {
      const seen: { ptr: bigint; len: number }[] = [];
      const callback = k.register((_ctx: unknown, a: n.StrArg, b: n.StrArg) => {
        for (const arg of [a, b]) {
          const ptr = BigInt(arg.ptr as bigint);
          seen.push({ ptr, len: arg.len });
          expect(Buffer.from(n.bytesAt(ptr, arg.len)).toString('latin1')).toBe(text);
        }
        return Status.OK;
      }, k.pointer(proto));
      const table = n.alloc(8 + 16);
      try {
        n.setU32(table, 0, 8 + 16);
        n.setU32(table, 4, Seen.floorHash);
        n.setPtr(table, sensitive ? 8 : 16, callback);
        const remote = Seen.bind(table, 8 + 16, null) as unknown as Record<string, (a: string, b: Uint8Array) => void>;
        remote[sensitive ? 'put' : 'plain']!(text, Buffer.from(text));
        expect(seen).toHaveLength(2);
      } finally {
        k.unregister(callback);
        n.release(table);
      }
    }
  });
});
