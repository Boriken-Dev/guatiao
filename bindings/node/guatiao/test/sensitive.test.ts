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

import { ALLOC, OWNED, PROVIDER_ERROR, SIZE, Status, Tag, VALUE } from '../src/abi.js';
import { describeInterfaces } from '../src/describe.js';
import { generate } from '../src/generate.js';
import { borrow } from '../src/ffi.js';
import { BadValue, Ref, Registry, type RevealedBytes, Value, wipingAlloc } from '../src/index.js';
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
import { Provider, library } from '../src/provide.js';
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
    } finally {
      n.release(carrier);
      n.release(err);
    }
  });

  it('refuses handing over, lending, or borrowing a value inside a reveal, or while lent', () => {
    using reg = new Registry('vault-guards', '0.1');
    const keeper = new Keeper();
    reg.registerLibrary(library('guard_lib', '1.0', { providers: [Keeper] }));
    // Bind through a direct instance by registering a provider class whose instance we hold via tableFor:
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
    void keeper;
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
