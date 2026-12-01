// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/**
 * What a library written for this binding asks its host: the providers the
 * host has loaded, found by kind or by key, and called through a kind.
 *
 * ```ts
 * import { providers, get, bind } from 'guatiao/host';
 *
 * for (const view of providers(Greeter)) {   // every provider claiming the kind
 *   if (view.available()) return bind(view, Greeter).greet('ana');
 * }
 * get('acme_hello');                          // one by key; NotFound otherwise
 * ```
 *
 * `providers`, `get` and `bind` answer for the host that loaded the library
 * whose slot (or constructor, or `available()`) is running; called from
 * anywhere else they throw. `new HostServices(address)` is the same over a
 * `guatiao_host_info *` in hand (`Registry.host()`), for code that is not a
 * library's. A view holds the host's pin on its provider's library until it
 * is garbage collected, and so does a table bound from it: the host's
 * `unload` answers `Busy` until then.
 *
 * @module
 */

import { HOST_INFO, KIND_TABLE, PROVIDER_INFO, SIZE, Status, VIEW, WORD } from './abi.js';
import { NotFound, NullArgument, errorFor, raiseForStatus } from './errors.js';
import { type KindLike, type Remote, asKind, owner } from './kinds.js';
import * as n from './native.js';

type Fn = (...args: unknown[]) => unknown;

interface Slots {
  readonly ctx: bigint | null;
  readonly pinned: boolean;
  readonly get: Fn;
  readonly list: Fn;
  readonly pin: Fn | undefined;
  readonly unpin: Fn | undefined;
}

/** Gives a hold back once whatever kept it has been collected. */
const holds = new FinalizationRegistry<{ unpin: Fn; ctx: bigint | null; desc: bigint }>(({ unpin, ctx, desc }) => {
  try {
    unpin(ctx, desc);
  } catch {
    // A host that is gone has nothing left to tell.
  }
});

const protos = new Map<string, unknown>();

function decodeSlot(table: bigint, offset: number, result: string, args: string[]): Fn | undefined {
  const ptr = n.ptrAt(table, offset);
  if (!ptr) return undefined;
  const k = n.koffi();
  const key = `${result}(${args.join(',')})`;
  let proto = protos.get(key);
  if (proto === undefined) {
    proto = k.proto(result, args);
    protos.set(key, proto);
  }
  return k.decode(ptr, proto as never) as Fn;
}

/** `guatiao_host_services`: `struct_size`, `ctx`, then eight slots. */
const SERVICES = { ctx: WORD, get: 2 * WORD, list: 3 * WORD, alloc: 4 * WORD, getPinned: 5 * WORD, listPinned: 6 * WORD, pin: 7 * WORD, unpin: 8 * WORD } as const;

const GET = ['void *', 'guatiao_str', 'void *'];
const LIST = ['void *', 'guatiao_str', 'void *', 'size_t', 'void *'];

/** A provider a host answered with: what it declares, and whether it can run. */
export class ProviderView {
  readonly #services: HostServices;
  readonly #desc: bigint;

  /** @internal */
  constructor(services: HostServices, desc: bigint) {
    this.#services = services;
    this.#desc = desc;
  }

  /** The key the host files the provider under. */
  get key(): string {
    return readStr(this.#desc, PROVIDER_INFO.id);
  }

  /** The kinds the provider serves. */
  get kinds(): readonly string[] {
    const start = n.ptrAt(this.#desc, PROVIDER_INFO.kinds);
    const count = n.size(this.#desc, PROVIDER_INFO.kinds + VIEW.len);
    return Array.from({ length: count }, (_, i) => readStr(start + BigInt(i * SIZE.str), 0));
  }

  get displayName(): string {
    return readStr(this.#desc, PROVIDER_INFO.displayName);
  }

  get version(): string {
    return readStr(this.#desc, PROVIDER_INFO.version);
  }

  /** Whether the provider has a table for `kind` (a name or a kind). */
  serves(kind: KindLike | string): boolean {
    return this.#table(kindName(kind)) !== undefined;
  }

  /** Why the provider cannot run here, or `undefined` when it can. Asked of it each time. */
  whyNot(): string | undefined {
    const ask = decodeSlot(this.#desc, PROVIDER_INFO.available, 'bool', ['void *', 'void *']);
    if (ask === undefined) return undefined;
    const reason = n.alloc(SIZE.str);
    try {
      n.setPtr(reason, 0, null);
      n.setSize(reason, VIEW.len, 0);
      if (ask(n.ptrAt(this.#desc, PROVIDER_INFO.ctx) || null, reason)) return undefined;
      return readStr(reason, 0) || 'unavailable';
    } finally {
      n.release(reason);
    }
  }

  /** Whether the provider can run here, asked of it now. */
  available(): boolean {
    return this.whyNot() === undefined;
  }

  #table(kind: string): { table: bigint; size: number } | undefined {
    const tables = n.ptrAt(this.#desc, PROVIDER_INFO.tables);
    const count = n.size(this.#desc, PROVIDER_INFO.tables + VIEW.len);
    const stride = n.size(this.#desc, PROVIDER_INFO.tables + VIEW.stride);
    for (let i = 0; i < count; i++) {
      const entry = tables + BigInt(i * stride);
      if (readStr(entry, KIND_TABLE.kind) === kind) {
        const table = n.ptrAt(entry, KIND_TABLE.vtable);
        return table ? { table, size: n.u32(entry, KIND_TABLE.vtableSize) } : undefined;
      }
    }
    // A provider with no per-kind tables speaks its one `vtable` as each kind it names.
    const vtable = n.ptrAt(this.#desc, PROVIDER_INFO.vtable);
    if (vtable && this.kinds.includes(kind)) return { table: vtable, size: n.u32(this.#desc, PROVIDER_INFO.vtableSize) };
    return undefined;
  }

  /** @internal */
  bindAs<K extends KindLike>(kind: K): Remote<K> {
    const k = asKind(kind);
    const found = this.#table(k.name);
    if (found === undefined) throw new NotFound(`${this.key} serves no ${k.name} table`);
    const ctx = n.ptrAt(this.#desc, PROVIDER_INFO.ctx);
    const remote = k.remote(found.table, found.size, ctx);
    this.#services.holdFor(remote, this.#desc);
    return remote as unknown as Remote<K>;
  }

  toString(): string {
    return `ProviderView(${this.key})`;
  }
}

function readStr(at: bigint, offset: number): string {
  const len = n.size(at, offset + VIEW.len);
  return len === 0 ? '' : n.textAt(n.ptrAt(at, offset), len);
}

function kindName(kind: KindLike | string): string {
  return typeof kind === 'string' ? kind : asKind(kind).name;
}

/**
 * A host's services over its `guatiao_host_info *`, which a library's entry
 * point is handed and `Registry.host()` answers.
 */
export class HostServices {
  readonly #slots: Slots;

  constructor(address: bigint) {
    if (!address) throw new NullArgument('the host passed no description of itself');
    if (n.u32(address, HOST_INFO.structSize) < SIZE.hostInfo) throw new NullArgument('the host offers no services');
    const table = n.ptrAt(address, HOST_INFO.services);
    if (!table || n.u32(table, 0) < 9 * WORD) throw new NullArgument('the host offers no services');
    const ctx = n.ptrAt(table, SERVICES.ctx) || null;
    const getPinned = decodeSlot(table, SERVICES.getPinned, 'uint32_t', GET);
    const listPinned = decodeSlot(table, SERVICES.listPinned, 'uint32_t', LIST);
    const pin = decodeSlot(table, SERVICES.pin, 'void', ['void *', 'void *']);
    const unpin = decodeSlot(table, SERVICES.unpin, 'void', ['void *', 'void *']);
    const pinned = getPinned !== undefined && listPinned !== undefined && pin !== undefined && unpin !== undefined;
    const get = pinned ? getPinned : decodeSlot(table, SERVICES.get, 'uint32_t', GET);
    const list = pinned ? listPinned : decodeSlot(table, SERVICES.list, 'uint32_t', LIST);
    if (get === undefined || list === undefined) throw new NullArgument('the host offers no lookups');
    this.#slots = { ctx, pinned, get, list, pin, unpin };
  }

  /** The provider filed under `key`; `NotFound` when nothing is. */
  get(key: string): ProviderView {
    const s = this.#slots;
    const out = n.alloc(WORD);
    try {
      n.setPtr(out, 0, null);
      const status = s.get(s.ctx, n.str(key), out) as number;
      if (status === Status.OK) {
        const desc = n.ptrAt(out, 0);
        const view = desc ? this.#view(desc) : undefined;
        if (view !== undefined) return view;
      } else if (status !== Status.ERR_NOT_FOUND) {
        throw errorFor(status, `the host could not look up ${key}`);
      }
      throw new NotFound(`no provider is filed under ${key}`);
    } finally {
      n.release(out);
    }
  }

  /**
   * Every provider serving `kind` (a name or a kind; every provider when
   * empty), in the host's order, unavailable ones included: ask each and
   * choose. Empty when none does.
   */
  list(kind: KindLike | string = ''): ProviderView[] {
    const s = this.#slots;
    const name = kind === '' ? '' : kindName(kind);
    const total = n.alloc(WORD);
    try {
      n.setSize(total, 0, 0);
      raiseForStatus(s.list(s.ctx, n.str(name), null, 0, total) as number, 'the host could not list');
      const room = n.size(total, 0);
      const found = n.alloc(Math.max(1, room) * WORD);
      try {
        raiseForStatus(s.list(s.ctx, n.str(name), found, room, total) as number, 'the host could not list');
        const written = Math.min(n.size(total, 0), room);
        const out: ProviderView[] = [];
        for (let i = 0; i < written; i++) {
          const desc = n.ptrAt(found, i * WORD);
          const view = desc ? this.#view(desc) : undefined;
          if (view !== undefined) out.push(view);
        }
        return out;
      } finally {
        n.release(found);
      }
    } finally {
      n.release(total);
    }
  }

  /**
   * `view` as `kind`: a remote calling the provider's slots. It holds its
   * own pin, so it outlives `view`. `NotFound` when the provider serves no
   * table of the kind; `FloorMismatch` when the table is not the kind's.
   */
  bind<K extends KindLike>(view: ProviderView, kind: K): Remote<K> {
    return view.bindAs(kind);
  }

  /** The view of an answer, which holds its pin; one this build cannot read gives it back. */
  #view(desc: bigint): ProviderView | undefined {
    const s = this.#slots;
    if (n.u32(desc, PROVIDER_INFO.structSize) < SIZE.providerInfo) {
      if (s.pinned) s.unpin!(s.ctx, desc);
      return undefined;
    }
    const view = new ProviderView(this, desc);
    this.holdFor(view, desc, false);
    return view;
  }

  /** @internal Gives `desc`'s pin back when `holder` is collected; `again` takes another first. */
  holdFor(holder: object, desc: bigint, again = true): void {
    const s = this.#slots;
    if (!s.pinned) return;
    if (again) s.pin!(s.ctx, desc);
    holds.register(holder, { unpin: s.unpin!, ctx: s.ctx, desc });
  }
}

const services = new WeakMap<object, HostServices>();

function here(): HostServices {
  const library = owner() as { readonly host?: bigint | null } | undefined;
  if (library === undefined || !library.host) {
    throw new Error('guatiao/host: called from code no host loaded as a library');
  }
  let found = services.get(library);
  if (found === undefined) {
    found = new HostServices(library.host);
    services.set(library, found);
  }
  return found;
}

/**
 * Every provider the host that loaded this library has loaded that serves
 * `kind` (a name or a kind; all when omitted), in its order, unavailable
 * ones included. Empty when none does.
 */
export function providers(kind: KindLike | string = ''): ProviderView[] {
  return here().list(kind);
}

/** The provider the host files under `key`; `NotFound` when nothing is. */
export function get(key: string): ProviderView {
  return here().get(key);
}

/** `view` called as `kind`: see `HostServices.bind`. */
export function bind<K extends KindLike>(view: ProviderView, kind: K): Remote<K> {
  return view.bindAs(kind);
}
