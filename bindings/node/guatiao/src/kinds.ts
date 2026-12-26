// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/**
 * A kind's function table, from JavaScript: calling one, and serving one.
 *
 * A kind that exists elsewhere is loaded from its description, the
 * document its crate commits beside its C header: `kindsOf(document)`
 * answers each kind by name, and `guatiao-kind` writes a module (`.js`
 * and `.d.ts`) exporting each as a value and, in TypeScript, an interface
 * of the same name, which a provider class implements.
 *
 * ```ts
 * import { Greeter } from './greeter_kind.js';   // written by guatiao-kind
 * export class Hello extends Provider implements Greeter {
 *   static override readonly kinds = [Greeter];
 *   greet(name: string) { return { greeting: `hello, ${name}` }; }
 * }
 * ```
 *
 * A kind defined here, with no header to come from, is a class with
 * static fields, or the primitive underneath both, `kind()`: a method
 * per slot in the table's order, the shapes from `t`.
 *
 * ```js
 * export class Echo extends Kind {
 *   static kind = 'echo';
 *   static floorHash = 1;
 *   static slots = { echo: slot(t.str).returns(t.text).required() };
 * }
 * ```
 *
 * @module
 */

import { ALLOC, KIND_HEADER, OBJECT, OWNED, PROVIDER_ERROR, SIZE, Status, Tag, VALUE, WORD } from './abi.js';
import { BadValue, FloorMismatch, GuatiaoError, Internal, NullArgument, Unsupported, errorFor } from './errors.js';
import * as n from './native.js';
import {
  type Owner,
  ListRef,
  MapRef,
  Ref,
  Value,
  adopt,
  checkUnrevealed,
  markBorrowed,
  markLent,
  unmarkBorrowed,
  unmarkLent,
  wipingAlloc,
  writeJS,
} from './value.js';

import type { SensitiveText } from './markers.js';

export type {
  Borrowed,
  BytesMut,
  Lent,
  ObjectKind,
  SensitiveText,
  Taken,
  ValueAnswer,
  f32,
  f64,
  i8,
  i16,
  i32,
  i64,
  isize,
  u8,
  u16,
  u32,
  u64,
  usize,
} from './markers.js';

// ---- the types a description gives ---------------------------------------------

declare const types: unique symbol;

/**
 * One argument or answer of a slot, as the C header spells it. The type
 * parameters say what crosses: what a caller passes and what a method
 * receives, what a method returns and what a caller gets.
 */
export interface Shape<CallIn = unknown, ImplIn = unknown, CallOut = unknown, ImplOut = unknown> {
  readonly name: string;
  /** What crosses, for the type checker only: nothing holds it at run time. */
  readonly [types]: { callIn: CallIn; implIn: ImplIn; callOut: CallOut; implOut: ImplOut };
}

/** One slot: its arguments, its answer, and whether it is required and fallible. */
export interface MethodSpec {
  /** The arguments after `ctx`, in the header's order. */
  readonly args?: readonly Shape<any, any, any, any>[];
  /** A shape, an object kind (an object the caller then owns), or none. */
  readonly answer?: Shape<any, any, any, any> | ObjectKindLike;
  /** A slot every table fills; a provider may leave any other null. */
  readonly required?: boolean;
  /** A slot ending in `guatiao_provider_error *err`: it can refuse. */
  readonly fallible?: boolean;
  /**
   * A slot whose answer is a secret: a caller names the wiping allocator
   * for it, and gets a tree or text back as a `Value` kept there. Not
   * part of the floor hash.
   */
  readonly sensitive?: boolean;
  /** What the slot does, for the description. */
  readonly doc?: string;
  /** The arguments' names, for the description (default `arg0`, `arg1`, ...). */
  readonly argNames?: readonly string[];
  /**
   * The generation the slot came in, for a slot added after the kind was
   * born: from 1, in the order of the slots, none left out. Such a slot is
   * optional: a table built before it existed has no place for it.
   */
  readonly since?: number;
}

export type Methods = { readonly [name: string]: MethodSpec };

/**
 * A kind: what `kind()` and `kindsOf()` make. Also the base of a kind
 * defined as a class, whose static fields describe it.
 */
export interface Kind<M extends Methods = Methods, O extends boolean = boolean> {
  readonly name: string;
  /** The `<table>_FLOOR_HASH` the header defines, as written there. */
  readonly floorHash: number;
  /** An object kind: `destroy` first, an object one holder owns. */
  readonly isObject: O;
  /** What the kind is, for the description. */
  readonly doc?: string;
  readonly methods: M;
  /**
   * The hash of each generation after the first, for a kind that grew (the
   * header's `<KIND>_GENERATION_<n>`, in order); empty for one that never grew.
   */
  readonly generations: readonly number[];
  /** The table's size in bytes: the header, `destroy`, a word per slot and per later generation. */
  readonly tableSize: number;
  /** The smallest table this kind accepts: generation 0's slots, `tableSize` for a kind that never grew. */
  readonly floor: number;
  /** A caller's handle on a table of this kind, over `ctx`. */
  bind(table: bigint, size: number, ctx: bigint | null): Remote<Kind<M, O>>;
}

/**
 * The base of a kind defined in JavaScript as a class: its static fields
 * say what `kind()` would be told. `static kind` is its name (default: the
 * class name in snake_case), `static floorHash` its hash, `static object`
 * whether it is an object kind, and `static slots` a `slot()` per slot, in
 * table order. The class itself is the kind: list it in a provider's
 * `static kinds`, bind a table with it, pass it to `t.taken`/`t.lent`.
 * It is described when first used, which must not be inside a call a
 * library is making.
 */
// The class merges with the interface above: an instance would be a kind,
// though none is made; what matters is the constructor and its statics.
export abstract class Kind<M extends Methods = Methods, O extends boolean = boolean> {}

declare const implType: unique symbol;
declare const remoteType: unique symbol;

/**
 * A kind whose types are written out rather than inferred: what the
 * `.d.ts` that `guatiao-kind` writes declares, `I` the interface a
 * provider implements and `R` what a caller holds.
 */
export interface DescribedKind<I, R, O extends boolean = boolean> extends Kind<Methods, O> {
  /** For the type checker only: nothing holds it at run time. */
  readonly [implType]: I;
  /** For the type checker only. */
  readonly [remoteType]: R;
}

declare const slotSpec: unique symbol;

/**
 * One slot of a kind defined as a class, built by `slot(...args)` and
 * refined by `.returns(answer)`, `.required()` and `.fallible()`.
 */
export interface Slot<S extends MethodSpec = MethodSpec> {
  /** What the slot says, for the type checker and the description. */
  readonly [slotSpec]: S;
  /** What the slot answers: a shape, or an object kind. */
  returns<A extends Shape<any, any, any, any> | ObjectKindLike>(answer: A): Slot<Omit<S, 'answer'> & { readonly answer: A }>;
  /** A slot every table fills. */
  required(): Slot<Omit<S, 'required'> & { readonly required: true }>;
  /** A slot ending in `guatiao_provider_error *err`: it can refuse. */
  fallible(): Slot<Omit<S, 'fallible'> & { readonly fallible: true }>;
  /**
   * A slot whose answer is a secret: a caller names the wiping allocator
   * for it, and gets a tree or text back as a `Value` kept there.
   */
  sensitive(): Slot<Omit<S, 'sensitive'> & { readonly sensitive: true }>;
  /** What the slot does, for the description. */
  doc(text: string): Slot<S>;
  /** The arguments' names, in order, for the description. */
  named(...names: string[]): Slot<S>;
  /** A slot added in generation `generation`, from 1: optional, as an older table lacks it. */
  since(generation: number): Slot<Omit<S, 'since'> & { readonly since: number }>;
}

/** A class extending `Kind`, as a type: its static fields. */
export interface KindClass {
  readonly prototype: Kind;
  readonly floorHash: number;
  readonly slots: { readonly [name: string]: Slot | MethodSpec };
  readonly kind?: string;
  readonly object?: boolean;
  readonly doc?: string;
  /** The hash of each generation after the first, for a kind that grew. */
  readonly generations?: readonly number[];
}

/** Anything naming a kind: a value `kind()` or `kindsOf()` made, or a class extending `Kind`. */
export type KindLike = Kind<any, any> | KindClass;
/**
 * A kind of objects one holder owns. A class says so with `static object`,
 * which plain JavaScript types as a `boolean`: the value is checked when
 * the class is described.
 */
export type ObjectKindLike = Kind<any, true> | (KindClass & { readonly object: boolean });
/** A kind a provider serves. */
export type ProviderKindLike = Kind<any, false> | KindClass;

type SpecOf<T> = T extends Slot<infer S> ? S : T extends MethodSpec ? T : never;

/** The slots of a kind, as `kind()` would be told them. */
export type MethodsOf<K> =
  K extends Kind<infer M, any> ? M : K extends { readonly slots: infer S } ? { [N in keyof S]: SpecOf<S[N]> } : never;

type CallArgs<S extends MethodSpec> = S['args'] extends infer A extends readonly unknown[]
  ? { -readonly [I in keyof A]: A[I] extends Shape<infer X, any, any, any> ? X : never }
  : [];
type ImplArgs<S extends MethodSpec> = S['args'] extends infer A extends readonly unknown[]
  ? { -readonly [I in keyof A]: A[I] extends Shape<any, infer X, any, any> ? X : never }
  : [];
type CallAnswer<A, Sensitive = false> = A extends ObjectKindLike
  ? ObjectHandle<A>
  : A extends Shape<any, any, infer X, any>
    ? Sensitive extends true
      ? X extends string
        ? Value
        : X
      : X
    : void;
type ImplAnswer<A, Sensitive = false> = A extends ObjectKindLike
  ? Implementation<A> | ObjectHandle<A>
  : A extends Shape<any, any, any, infer X>
    ? Sensitive extends true
      ? X extends string
        ? SensitiveText
        : X
      : X
    : void;
type CallMethod<S extends MethodSpec> = (...args: CallArgs<S>) => CallAnswer<S['answer'], S['sensitive']>;
type ImplMethod<S extends MethodSpec> = (...args: ImplArgs<S>) => ImplAnswer<S['answer'], S['sensitive']>;

type ImplOf<M> = M extends Methods
  ? { [N in keyof M as M[N]['required'] extends true ? N : never]: ImplMethod<M[N]> } & {
      [N in keyof M as M[N]['required'] extends true ? never : N]?: ImplMethod<M[N]>;
    }
  : never;

/**
 * What implements a kind: a provider class, or an object handed to a
 * table. Required methods are mandatory, the rest optional.
 */
export type Implementation<K> = K extends { readonly [implType]: infer I } ? I : ImplOf<MethodsOf<K>>;

/** A caller's handle on a table: a method per slot, and what it is. */
export interface RemoteBase<K> {
  /** The kind, described: for a class extending `Kind`, what its statics describe. */
  readonly kind: K extends Kind<any, any> ? K : Kind;
  readonly table: bigint;
  readonly size: number;
  readonly ctx: bigint | null;
  /**
   * Whether the table carries the slot for `name`: no for one it leaves
   * null, and for one of a generation the table was built before.
   */
  has(name: keyof MethodsOf<K> & string): boolean;
  /** How many of the kind's generations the table declares: 1 for one built as the kind was born. */
  readonly generations: number;
}

/** A caller's handle on a table of `K`. */
export type Remote<K> = K extends { readonly [remoteType]: infer R }
  ? R
  : RemoteBase<K> & (MethodsOf<K> extends infer M extends Methods ? { [N in keyof M]: CallMethod<M[N]> } : never);

/** An object of an object kind this side owns: `destroy()` ends it, once, and so does `close()` unless the kind has a slot of that name. */
export type ObjectHandle<K> = Remote<K> & Disposable & { destroy(): void } & Omit<{ close(): void; readonly closed: boolean }, keyof Remote<K>>;

/** What a slot answering a map may return. @guatiaoType answer_map */
export type MapAnswer = MapRef | Value | { readonly [key: string]: unknown } | ReadonlyMap<string, unknown>;
/** What a slot answering a list may return. @guatiaoType answer_list */
export type ListAnswer = ListRef | Value | readonly unknown[];

// ---- one call's lifetime ------------------------------------------------------------

/**
 * What one call keeps alive and what runs once it returns. A view lent to
 * a callee checks it on every access, so one kept past the call throws
 * instead of reading memory that is no longer lent.
 * @internal
 */
export class Scope {
  /** Whether the call is to a sensitive slot: what it converts for the callee is built in the wiping allocator. */
  constructor(readonly sensitive = false) {}

  #open = true;
  readonly #keep: unknown[] = [];
  readonly #after: (() => void)[] = [];
  #given: (() => void)[] = [];
  readonly #blocks: bigint[] = [];
  /** Trees lent for the call, each with the allocator it recorded when lent and whether it is a map. */
  #lent: [bigint, bigint, boolean][] = [];

  get open(): boolean {
    return this.#open;
  }

  keep<T>(value: T): T {
    this.#keep.push(value);
    return value;
  }

  /** Runs once the call is over, in reverse order. */
  after(fn: () => void): void {
    this.#after.push(fn);
  }

  /** Undoes a hand-over if the call never happens. */
  given(fn: () => void): void {
    this.#given.push(fn);
  }

  /** The call happened: what was handed over is the callee's. */
  called(): void {
    this.#given = [];
  }

  /** A tree lent for the call, settled into `home` once it returns. */
  lend(node: bigint, home: bigint, isMap = false): void {
    this.#lent.push([node, home, isMap]);
  }

  /**
   * Moves every tree lent for the call into the allocator it recorded when
   * it was lent, so what the callee grew it with, or wrote over it,
   * outlives the callee's library; a lent map also loses any key the
   * callee wrote that is not UTF-8 (`ERR_BAD_VALUE`). The first refusal's
   * status, else OK; a tree whose move is refused is left whole, where it
   * stands.
   */
  settle(): number {
    let status: number = Status.OK;
    for (const [node, home, isMap] of this.#lent.splice(0)) {
      const moved = isMap ? n.core().fn.guatiao_map_settle_lent!(node, home) : makeLocal(node, home);
      if (moved !== Status.OK && status === Status.OK) status = moved;
    }
    return status;
  }

  /** `len` zeroed bytes, released when the scope closes. */
  block(len: number): bigint {
    return this.own(n.alloc(len));
  }

  /** Memory from `n.alloc`, released last when the scope closes. */
  own(ptr: bigint): bigint {
    this.#blocks.push(ptr);
    return ptr;
  }

  checkOpen(): void {
    if (!this.#open) throw new TypeError('this view was lent for one call, which has returned');
  }

  close(): void {
    if (!this.#open) return;
    this.#open = false;
    let failure: unknown;
    this.settle();
    const run = (fns: (() => void)[]): void => {
      for (const fn of fns.reverse()) {
        try {
          fn();
        } catch (e) {
          failure ??= e;
        }
      }
    };
    run(this.#after.splice(0));
    run(this.#given.splice(0));
    for (const ptr of this.#blocks.splice(0)) n.release(ptr);
    this.#keep.length = 0;
    if (failure !== undefined) throw failure;
  }
}

/** A `Ref` owner over memory a call lends: valid while the scope is open, writable only when lent. */
class CallView implements Owner {
  readonly #node: bigint;
  readonly #scope: Scope;
  readonly #alloc: bigint | undefined;

  constructor(node: bigint, scope: Scope, alloc?: bigint) {
    this.#node = node;
    this.#scope = scope;
    this.#alloc = alloc;
  }

  root(): bigint {
    return this.#node;
  }

  checkOpen(): void {
    this.#scope.checkOpen();
  }

  checkWritable(): void {
    this.#scope.checkOpen();
    if (this.#alloc === undefined) throw new TypeError('a borrowed value is read-only');
    checkUnrevealed(this);
  }

  buildAlloc(): bigint {
    this.checkWritable();
    return this.#alloc!;
  }

  cloneAlloc(): bigint {
    return n.core().alloc;
  }
}

// ---- moving trees ----------------------------------------------------------------

const binding = (): bigint => n.core().alloc;

/** Whether `ptr` names an allocator that can build. */
function complete(ptr: bigint | null): boolean {
  if (!ptr) return false;
  return n.u32(ptr, ALLOC.structSize) >= SIZE.alloc && n.ptrAt(ptr, ALLOC.alloc) !== 0n && n.ptrAt(ptr, ALLOC.free) !== 0n;
}

const TAG_NAMES: Readonly<Record<number, string>> = Object.fromEntries(
  Object.entries(Tag).map(([name, code]) => [code, name.toLowerCase()]),
);

/**
 * A fresh root node, from `alloc`ed memory the caller releases, holding
 * `value`'s tree given up by whoever held it: a `Value`, or a view of a
 * whole one, is moved (it is left absent); another `Ref` is copied into
 * `alloc`; plain data is built there.
 */
function ownedTree(value: unknown, tag: number | undefined, alloc: bigint): bigint {
  let source: unknown = value;
  if (source instanceof Ref && !(source instanceof Value) && source.path.length === 0 && source.owner instanceof Value) {
    source = source.owner;
  }
  let root: bigint;
  if (source instanceof Value) {
    if (tag !== undefined && source.tag !== tag) {
      throw new TypeError(`expected a ${TAG_NAMES[tag]}, got a ${TAG_NAMES[source.tag] ?? 'value'}`);
    }
    return source.moveOut();
  }
  root = n.alloc(SIZE.value);
  try {
    if (source instanceof Ref) raiseCheck(n.core().fn.guatiao_value_clone!(alloc, source.requireNode(), root));
    else writeJS(root, source, alloc);
    if (tag !== undefined && n.u32(root, VALUE.tag) !== tag) {
      throw new TypeError(`expected a ${TAG_NAMES[tag]}`);
    }
  } catch (e) {
    n.freeNode(root);
    n.release(root);
    throw e;
  }
  return root;
}

function raiseCheck(status: number): void {
  if (status !== Status.OK) throw errorFor(status);
}

/**
 * The tree at `node`, moved where it stands into `alloc`, so it outlives
 * the library: a slot that ignored the carrier built it in its own.
 */
function makeLocal(node: bigint, alloc: bigint): number {
  return n.core().fn.guatiao_value_make_local!(node, alloc);
}

/**
 * The root at `node`, from `n.alloc`, moved into `alloc` (this binding's or
 * the wiping allocator) so it outlives the library that built it. Freed,
 * and the refusal thrown, when the move fails.
 */
function homedIn(node: bigint, what: string, alloc: bigint): bigint {
  const status = makeLocal(node, alloc);
  if (status !== Status.OK) {
    n.freeNode(node);
    n.release(node);
    const where = alloc === wipingAlloc() ? 'the wiping allocator' : "this binding's allocator";
    throw errorFor(status, `moving ${what} into ${where}`);
  }
  return node;
}

/**
 * The root at `node`, from `n.alloc`, moved into this binding's allocator
 * so it outlives the library that built it: a slot's answer, or a tree a
 * caller handed over. Freed, and the refusal thrown, when the move fails.
 */
function homed(node: bigint, what: string): bigint {
  return homedIn(node, what, binding());
}

/** Fills a `guatiao_provider_error *` with `status` and owned `message`. */
function writeErr(err: bigint | null, status: number, message: string, alloc?: bigint): void {
  if (!err) return;
  n.setU32(err, PROVIDER_ERROR.status, status);
  const at = err + BigInt(PROVIDER_ERROR.message);
  n.zero(at, SIZE.string);
  if (!message) return;
  try {
    const text = new Value(message, alloc === undefined ? {} : { alloc });
    const moved = text.moveOut();
    text.close();
    n.copy(at, moved + BigInt(VALUE.payload), SIZE.string);
    n.release(moved);
  } catch {
    n.zero(at, SIZE.string);
  }
}

// ---- shapes ----------------------------------------------------------------------

type Mode = 'borrow' | 'take' | 'lend' | 'answer';

/** The runtime half of a shape. @internal */
abstract class ShapeImpl {
  abstract readonly name: string;
  /** The koffi type in the slot's prototype, as an argument; undefined for none. */
  readonly cArg: string | undefined = undefined;
  /** Whether it can be an answer (written through a `void *out`). */
  readonly answers: boolean = false;
  /** Handed over: the callee owns it on every path. */
  readonly takes: boolean = false;

  // the caller
  pass(_value: unknown, _scope: Scope): unknown {
    throw new TypeError(`${this.name} is not an argument`);
  }
  outSlot(_scope: Scope): bigint {
    throw new TypeError(`${this.name} is not an answer`);
  }
  answer(_out: bigint, _scope: Scope): unknown {
    throw new TypeError(`${this.name} is not an answer`);
  }
  /** Frees what a call answered into `out`, which nobody will read. */
  drop(_out: bigint): void {}

  // the callee
  receive(_arg: unknown, _scope: Scope): unknown {
    throw new TypeError(`${this.name} is not an argument`);
  }
  write(_out: bigint, _result: unknown): void {
    throw new TypeError(`${this.name} is not an answer`);
  }
  /** Releases what `receive` handed a method that never ran. */
  unused(_received: unknown): void {}

  /** How a description spells this shape. */
  abstract describe(): TypeDescription;

  toString(): string {
    return `t.${this.name}`;
  }
}

type Width = { size: number; read: (v: DataView) => unknown; write: (v: DataView, x: unknown) => void };

class Scalar extends ShapeImpl {
  override readonly cArg: string;
  override readonly answers = true;
  readonly #kind: 'bool' | 'int' | 'float';
  readonly #wide: boolean;
  readonly #bits: number;
  readonly #lo: bigint;
  readonly #hi: bigint;
  readonly #width: Width;

  constructor(
    readonly name: string,
    cType: string,
    kind: 'bool' | 'int' | 'float',
    bits = 0,
    signed = false,
    wide = bits === 64,
  ) {
    super();
    this.cArg = cType;
    this.#kind = kind;
    this.#bits = bits;
    this.#wide = wide;
    this.#lo = signed ? -(1n << BigInt(bits - 1)) : 0n;
    this.#hi = signed ? (1n << BigInt(bits - 1)) - 1n : (1n << BigInt(bits)) - 1n;
    this.#width = widthOf(cType);
  }

  #checked(value: unknown): unknown {
    if (this.#kind === 'bool') {
      if (typeof value !== 'boolean') throw new TypeError(`t.${this.name} takes a boolean, not ${typeof value}`);
      return value;
    }
    if (this.#kind === 'float') {
      if (typeof value !== 'number') throw new TypeError(`t.${this.name} takes a number, not ${typeof value}`);
      return value;
    }
    if (typeof value === 'number' && !Number.isInteger(value)) throw new TypeError(`t.${this.name} takes an integer, not ${value}`);
    if (typeof value !== 'number' && typeof value !== 'bigint') {
      throw new TypeError(`t.${this.name} takes an integer, not ${typeof value}`);
    }
    if (!this.#wide && typeof value === 'bigint') throw new TypeError(`t.${this.name} takes a number`);
    const big = BigInt(value);
    if (big < this.#lo || big > this.#hi) throw new RangeError(`${value} does not fit t.${this.name}`);
    return this.#wide ? big : value;
  }

  override describe(): TypeDescription {
    return { type: this.name };
  }

  #normal(value: unknown): unknown {
    if (this.#kind === 'bool') return Boolean(value);
    if (this.#kind === 'float') return Number(value);
    if (!this.#wide) return Number(value);
    // koffi hands a 64-bit integer back as a number or a bigint, and an
    // unsigned one past 2^63 as negative: bring it to the declared width.
    const big = BigInt(value as number | bigint);
    return this.#lo < 0n ? BigInt.asIntN(this.#bits, big) : BigInt.asUintN(this.#bits, big);
  }

  override pass(value: unknown): unknown {
    return this.#checked(value);
  }
  override outSlot(scope: Scope): bigint {
    return scope.block(8);
  }
  override answer(out: bigint): unknown {
    return this.#normal(this.#width.read(new DataView(n.bytesAt(out, this.#width.size).buffer)));
  }
  override receive(arg: unknown): unknown {
    return this.#normal(arg);
  }
  override write(out: bigint, result: unknown): void {
    const scalar = new DataView(new ArrayBuffer(this.#width.size));
    this.#width.write(scalar, this.#checked(result));
    n.write(out, new Uint8Array(scalar.buffer));
  }
}

function widthOf(cType: string): Width {
  const big = (x: unknown): bigint => BigInt(x as number | bigint);
  switch (cType) {
    case 'bool':
      return { size: 1, read: (v) => v.getUint8(0) !== 0, write: (v, x) => v.setUint8(0, x ? 1 : 0) };
    case 'int8_t':
      return { size: 1, read: (v) => v.getInt8(0), write: (v, x) => v.setInt8(0, x as number) };
    case 'uint8_t':
      return { size: 1, read: (v) => v.getUint8(0), write: (v, x) => v.setUint8(0, x as number) };
    case 'int16_t':
      return { size: 2, read: (v) => v.getInt16(0, true), write: (v, x) => v.setInt16(0, x as number, true) };
    case 'uint16_t':
      return { size: 2, read: (v) => v.getUint16(0, true), write: (v, x) => v.setUint16(0, x as number, true) };
    case 'int32_t':
      return { size: 4, read: (v) => v.getInt32(0, true), write: (v, x) => v.setInt32(0, x as number, true) };
    case 'uint32_t':
      return { size: 4, read: (v) => v.getUint32(0, true), write: (v, x) => v.setUint32(0, x as number, true) };
    case 'intptr_t':
      if (WORD === 4) return { size: 4, read: (v) => v.getInt32(0, true), write: (v, x) => v.setInt32(0, Number(x), true) };
      return { size: 8, read: (v) => v.getBigInt64(0, true), write: (v, x) => v.setBigInt64(0, big(x), true) };
    case 'int64_t':
      return { size: 8, read: (v) => v.getBigInt64(0, true), write: (v, x) => v.setBigInt64(0, big(x), true) };
    case 'size_t':
      if (WORD === 4) return { size: 4, read: (v) => v.getUint32(0, true), write: (v, x) => v.setUint32(0, Number(x), true) };
      return { size: 8, read: (v) => v.getBigUint64(0, true), write: (v, x) => v.setBigUint64(0, big(x), true) };
    case 'uint64_t':
      return { size: 8, read: (v) => v.getBigUint64(0, true), write: (v, x) => v.setBigUint64(0, big(x), true) };
    case 'float':
      return { size: 4, read: (v) => v.getFloat32(0, true), write: (v, x) => v.setFloat32(0, x as number, true) };
    default:
      return { size: 8, read: (v) => v.getFloat64(0, true), write: (v, x) => v.setFloat64(0, x as number, true) };
  }
}

interface StrView {
  ptr: bigint | null;
  len: number | bigint;
}

function textArg(arg: unknown, what: string): string {
  const view = arg as StrView;
  try {
    return n.textAt(view.ptr ?? 0n, Number(view.len));
  } catch {
    throw new BadValue(`${what} is not UTF-8`);
  }
}

/** A text or bytes `node` built in the wiping allocator, as the borrowed view a slot takes, wiped when the call ends. */
function wipingArgument(built: Value, scope: Scope): n.StrArg {
  scope.after(() => built.close());
  const node = built.requireNode();
  const len = n.size(node, VALUE.payload + OWNED.len);
  return { ptr: len ? n.ptrAt(node, VALUE.payload + OWNED.ptr) : null, len };
}

class Str extends ShapeImpl {
  readonly name = 'str';
  override readonly cArg = 'guatiao_str';
  override describe(): TypeDescription {
    return { type: 'str' };
  }
  override pass(value: unknown, scope: Scope): unknown {
    if (typeof value !== 'string') throw new TypeError(`t.str takes a string, not ${typeof value}`);
    if (scope.sensitive) return wipingArgument(new Value(value, { alloc: wipingAlloc() }), scope);
    return n.str(value);
  }
  override receive(arg: unknown): unknown {
    return textArg(arg, 'the text argument');
  }
}

function bytesOf(value: unknown, what: string): Uint8Array {
  if (value instanceof Uint8Array) return value;
  if (value instanceof ArrayBuffer) return new Uint8Array(value);
  if (ArrayBuffer.isView(value)) return new Uint8Array(value.buffer, value.byteOffset, value.byteLength);
  throw new TypeError(`${what} takes bytes: a Uint8Array, an ArrayBuffer or a typed array`);
}

class Bytes extends ShapeImpl {
  readonly name = 'bytes';
  override readonly cArg = 'guatiao_bytes';
  override describe(): TypeDescription {
    return { type: 'bytes' };
  }
  override pass(value: unknown, scope: Scope): unknown {
    const bytes = bytesOf(value, 't.bytes');
    if (scope.sensitive) return wipingArgument(new Value(bytes, { alloc: wipingAlloc() }), scope);
    return n.bytesArg(bytes);
  }
  override receive(arg: unknown): unknown {
    const view = arg as StrView;
    return n.bytesAt(view.ptr ?? 0n, Number(view.len));
  }
}

/** An out-buffer: the caller's writable memory, for the call. */
class BytesMutShape extends ShapeImpl {
  readonly name = 'bytesMut';
  override readonly cArg = 'guatiao_bytes_mut';
  override describe(): TypeDescription {
    return { type: 'bytes_mut' };
  }
  override pass(value: unknown): unknown {
    const bytes = bytesOf(value, 't.bytesMut');
    // The callee writes straight into the caller's memory, pinned for the call.
    const shared = Buffer.from(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    return { ptr: shared.length ? shared : null, len: shared.length };
  }
  override receive(arg: unknown, scope: Scope): unknown {
    // A copy the method writes into, copied back when it returns: a view
    // over the caller's memory would outlive the call.
    const view = arg as StrView;
    const len = Number(view.len);
    const ptr = view.ptr ?? 0n;
    const copy = n.bytesAt(ptr, len);
    if (len) scope.after(() => n.write(ptr, copy.subarray(0, len)));
    return copy;
  }
}

/**
 * Owned text as an answer (`guatiao_string *out`).
 *
 * Sensitive, the caller gets it as a `Value` holding the string in the
 * wiping allocator, never as a `string`, and a Node callee's answer is
 * built there.
 */
class Text extends ShapeImpl {
  readonly name = 'text';
  override readonly answers = true;
  constructor(readonly sensitive = false) {
    super();
  }
  override describe(): TypeDescription {
    return { type: 'text' };
  }
  override outSlot(scope: Scope): bigint {
    return scope.block(SIZE.string);
  }
  override answer(out: bigint): unknown {
    if (this.sensitive) {
      const node = n.alloc(SIZE.value);
      n.setU32(node, VALUE.tag, Tag.STRING);
      n.copy(node + BigInt(VALUE.payload), out, SIZE.string);
      const wiping = wipingAlloc();
      return adopt(homedIn(node, 'the answer', wiping), wiping);
    }
    try {
      return n.textAt(n.ptrAt(out, OWNED.ptr), n.size(out, OWNED.len));
    } catch {
      throw new BadValue('the answer is not UTF-8');
    } finally {
      n.freeString(out);
    }
  }
  override drop(out: bigint): void {
    n.freeString(out, this.sensitive);
  }
  override write(out: bigint, result: unknown): void {
    if (this.sensitive) {
      const wiping = wipingAlloc();
      if (result instanceof Ref) {
        const node = ownedTree(result, Tag.STRING, wiping);
        try {
          const status = makeLocal(node, wiping);
          if (status !== Status.OK) {
            n.freeNode(node);
            throw errorFor(status, 'moving the answer into the wiping allocator');
          }
          n.copy(out, node + BigInt(VALUE.payload), SIZE.string);
        } finally {
          n.release(node);
        }
        return;
      }
      if (typeof result !== 'string') throw new TypeError(`a sensitive text answer is a string or a Ref, not ${typeof result}`);
      const text = new Value(result, { alloc: wiping });
      const moved = text.moveOut();
      text.close();
      n.copy(out, moved + BigInt(VALUE.payload), SIZE.string);
      n.release(moved);
      return;
    }
    if (typeof result !== 'string') throw new TypeError(`a text answer is a string, not ${typeof result}`);
    const text = new Value(result);
    const moved = text.moveOut();
    text.close();
    n.copy(out, moved + BigInt(VALUE.payload), SIZE.string);
    n.release(moved);
  }
}

/** A value, a map or a list, in one of the ways a tree crosses. */
class Tree extends ShapeImpl {
  override readonly cArg: string | undefined;
  override readonly answers: boolean;
  override readonly takes: boolean;

  constructor(
    readonly name: string,
    readonly tag: number | undefined,
    readonly mode: Mode,
    readonly sensitive = false,
    /** A borrowed value that may be no value at all: `null` crosses as a null pointer. */
    readonly nullable = false,
  ) {
    super();
    this.answers = mode === 'answer';
    this.takes = mode === 'take';
    this.cArg = mode === 'answer' ? undefined : 'void *';
  }

  #home(): bigint {
    return this.sensitive ? wipingAlloc() : binding();
  }

  override describe(): TypeDescription {
    const type = this.tag === Tag.MAP ? 'map' : this.tag === Tag.LIST ? 'list' : 'value';
    if (this.mode === 'answer') return { type };
    const pass = this.mode === 'take' ? 'taken' : this.mode === 'lend' ? 'lent' : 'borrowed';
    return this.nullable ? { type, pass, nullable: true } : { type, pass };
  }

  /** The struct that crosses inside `node`: the node for a value, its payload for a map or list. */
  #arm(node: bigint): bigint {
    if (this.tag === undefined) return node;
    if (n.u32(node, VALUE.tag) !== this.tag) throw new TypeError(`expected a ${TAG_NAMES[this.tag]}`);
    return node + BigInt(VALUE.payload);
  }

  /** A node in `into` holding a copy of the struct at `arg`. */
  #nodeOver(arg: bigint, into: bigint): bigint {
    if (this.tag === undefined) {
      n.copy(into, arg, SIZE.value);
    } else {
      n.setU32(into, VALUE.tag, this.tag);
      n.copy(into + BigInt(VALUE.payload), arg, SIZE.map);
    }
    return into;
  }

  #wrap(ref: Ref): Ref {
    if (this.tag === Tag.MAP) return new MapRef(ref.owner, ref.path);
    if (this.tag === Tag.LIST) return new ListRef(ref.owner, ref.path);
    return ref;
  }

  // -- the caller

  override pass(value: unknown, scope: Scope): unknown {
    if (this.mode === 'borrow') {
      // `null` is no value at all where the slot is nullable, and a null value elsewhere.
      if ((value === null || value === undefined) && this.nullable) return null;
      let ref: Ref;
      if (value instanceof Ref) {
        markBorrowed(value.owner);
        scope.after(() => unmarkBorrowed(value.owner));
        ref = value;
      } else {
        const built = scope.keep(new Value(value ?? null, scope.sensitive ? { alloc: wipingAlloc() } : {}));
        scope.after(() => built.close());
        ref = built;
      }
      return this.#arm(ref.requireNode());
    }
    if (this.mode === 'lend') {
      if (!(value instanceof Ref)) {
        throw new TypeError(`${this.toString()} takes a Value or a Ref, so what the callee changes has somewhere to go`);
      }
      value.owner.checkWritable();
      markLent(value.owner);
      scope.after(() => unmarkLent(value.owner));
      const node = value.requireNode();
      // What the callee grew it with may be in its library's allocator:
      // moved into the one the tree records now, which a callee writing a
      // fresh tree over it would change.
      scope.lend(node, recordedAlloc(node), this.tag === Tag.MAP);
      return this.#arm(node);
    }
    // Handed over: given up now; freed if the call never happens.
    const node = scope.own(ownedTree(value, this.tag, scope.sensitive ? wipingAlloc() : binding()));
    scope.given(() => n.freeNode(node));
    return this.#arm(node);
  }

  override outSlot(scope: Scope): bigint {
    // The carrier: owns nothing, and names the allocator to build in.
    const home = this.#home();
    if (this.tag === undefined) {
      const out = scope.block(SIZE.value);
      n.setPtr(out, VALUE.payload + OWNED.alloc, home);
      return out;
    }
    const out = scope.block(SIZE.map);
    n.setPtr(out, OWNED.alloc, home);
    return out;
  }

  override answer(out: bigint): unknown {
    const home = this.#home();
    return adopt(homedIn(this.#nodeOver(out, n.alloc(SIZE.value)), 'the answer', home), home);
  }

  override drop(out: bigint): void {
    const node = this.#nodeOver(out, n.alloc(SIZE.value));
    if (this.sensitive) n.core().fn.guatiao_value_wipe!(node);
    else n.freeNode(node);
    n.release(node);
  }

  // -- the callee

  override receive(arg: unknown, scope: Scope): unknown {
    const ptr = (arg as bigint | null) ?? 0n;
    if (!ptr) {
      if (this.nullable) return null;
      throw new NullArgument(`the ${this.name} argument is null`);
    }
    if (this.mode === 'take') {
      // Still in the caller's allocators, which may go with the caller's
      // library while the method keeps the tree.
      return adopt(homed(this.#nodeOver(ptr, n.alloc(SIZE.value)), 'a tree handed over'), binding());
    }
    let node: bigint;
    if (this.tag === undefined) {
      node = ptr;
    } else {
      // A node of this side's own over the caller's struct: what the
      // method changes lands here, and is written back once it returns.
      node = this.#nodeOver(ptr, scope.block(SIZE.value));
      if (this.mode === 'lend') scope.after(() => n.copy(ptr, node + BigInt(VALUE.payload), SIZE.map));
    }
    const alloc = this.mode === 'lend' ? recordedAlloc(node) : undefined;
    return this.#wrap(new Ref(new CallView(node, scope, alloc), []));
  }

  override unused(received: unknown): void {
    if (received instanceof Value) received.close();
  }

  override write(out: bigint, result: unknown): void {
    const named = n.ptrAt(out, this.tag === undefined ? VALUE.payload + OWNED.alloc : OWNED.alloc);
    const alloc = complete(named) ? named : this.#home();
    let node = ownedTree(result, this.tag, alloc);
    if (this.sensitive) {
      const status = makeLocal(node, alloc);
      if (status !== Status.OK) {
        n.freeNode(node);
        n.release(node);
        const where = alloc === wipingAlloc() ? 'the wiping allocator' : 'the carrier allocator';
        throw errorFor(status, `moving the answer into ${where}`);
      }
    } else if (alloc === named && recordedAlloc(node) !== named) {
      // A tree moved in from elsewhere: copied into the allocator the
      // caller asked for, so nothing it keeps needs another one.
      const copy = n.alloc(SIZE.value);
      try {
        raiseCheck(n.core().fn.guatiao_value_clone!(alloc, node, copy));
      } catch (e) {
        n.release(copy);
        n.freeNode(node);
        n.release(node);
        throw e;
      }
      n.freeNode(node);
      n.release(node);
      node = copy;
    }
    try {
      n.copy(out, this.tag === undefined ? node : node + BigInt(VALUE.payload), this.tag === undefined ? SIZE.value : SIZE.map);
    } finally {
      n.release(node);
    }
  }
}

/** The allocator a container node records, else this binding's. */
function recordedAlloc(node: bigint): bigint {
  const tag = n.u32(node, VALUE.tag);
  if (tag >= Tag.NUMBER && tag <= Tag.MAP) {
    const named = n.ptrAt(node, VALUE.payload + OWNED.alloc);
    if (complete(named)) return named;
  }
  return binding();
}

/**
 * An object of an object kind: handed over, lent, or answered. The kind may
 * be given as a function answering it, for a kind that names itself (or
 * one naming it back) through its slots: it is asked only once a call
 * needs it, after both are made.
 */
class ObjectShape extends ShapeImpl {
  readonly name: string;
  readonly kindName: string;
  override readonly cArg: string | undefined;
  override readonly answers: boolean;
  override readonly takes: boolean;
  readonly #kind: KindImpl | (() => KindImpl);

  constructor(
    kind: KindImpl | (() => KindImpl),
    readonly mode: 'take' | 'lend' | 'answer',
    kindName?: string,
  ) {
    super();
    this.#kind = kind;
    this.kindName = typeof kind === 'function' ? kindName! : kind.name;
    this.name = mode === 'answer' ? this.kindName : `${mode === 'lend' ? 'lent' : 'taken'}(${this.kindName})`;
    this.answers = mode === 'answer';
    this.takes = mode === 'take';
    this.cArg = mode === 'take' ? 'guatiao_object' : mode === 'lend' ? 'void *' : undefined;
  }

  get kind(): KindImpl {
    const kind = this.#kind;
    return typeof kind === 'function' ? kind() : kind;
  }

  override describe(): TypeDescription {
    if (this.mode === 'answer') return { type: 'object', kind: this.kindName };
    return { type: 'object', kind: this.kindName, pass: this.mode === 'take' ? 'taken' : 'lent' };
  }

  #raw(value: unknown, scope: Scope | undefined, lent: boolean): RawObject {
    if (value instanceof RemoteImpl && value.isHandle) {
      if (value.kind !== this.kind) {
        throw new TypeError(`an object of ${value.kind.name} where ${this.kind.name} was asked for`);
      }
      return lent ? value.rawView() : value.giveUp();
    }
    if (typeof value !== 'object' || value === null) {
      throw new TypeError(`an object implementing ${this.kind.name}, not ${value === null ? 'null' : typeof value}`);
    }
    return serve(this.kind, value, scope);
  }

  override pass(value: unknown, scope: Scope): unknown {
    if (this.mode === 'lend') {
      const raw = this.#raw(value, scope, true);
      const at = scope.block(SIZE.object);
      writeRaw(at, raw);
      return at;
    }
    const raw = this.#raw(value, undefined, false);
    scope.given(() => destroyRaw(raw));
    return { table: raw.table, size: raw.size, ctx: raw.ctx };
  }

  override outSlot(scope: Scope): bigint {
    return scope.block(SIZE.object);
  }

  override answer(out: bigint): unknown {
    return this.kind.handle(readRaw(out));
  }

  override drop(out: bigint): void {
    destroyRaw(readRaw(out));
  }

  override receive(arg: unknown, scope: Scope): unknown {
    if (this.mode === 'take') {
      const view = arg as { table: bigint | null; size: number | bigint; ctx: bigint | null };
      return this.kind.handle({ table: view.table ?? 0n, size: Number(view.size), ctx: view.ctx ?? 0n });
    }
    const ptr = (arg as bigint | null) ?? 0n;
    if (!ptr) throw new NullArgument('no object was lent');
    const raw = readRaw(ptr);
    return this.kind.remote(raw.table, raw.size, raw.ctx, scope);
  }

  override unused(received: unknown): void {
    if (received instanceof RemoteImpl && received.isHandle) received.destroy();
  }

  override write(out: bigint, result: unknown): void {
    writeRaw(out, this.#raw(result, undefined, false));
  }
}

interface RawObject {
  table: bigint;
  size: number;
  ctx: bigint;
}

function readRaw(at: bigint): RawObject {
  return { table: n.ptrAt(at, OBJECT.table), size: n.size(at, OBJECT.size), ctx: n.ptrAt(at, OBJECT.ctx) };
}

function writeRaw(at: bigint, raw: RawObject): void {
  n.setPtr(at, OBJECT.table, raw.table);
  n.setSize(at, OBJECT.size, raw.size);
  n.setPtr(at, OBJECT.ctx, raw.ctx);
}

let destroyProto: unknown;

/** Calls an object's `destroy` slot, the first after its header. */
function destroyRaw(raw: RawObject): void {
  if (!raw.table || raw.size < SIZE.kindHeader + WORD) return;
  const slot = n.ptrAt(raw.table, SIZE.kindHeader);
  if (!slot) return;
  const k = n.koffi();
  destroyProto ??= k.proto('void', ['void *']);
  k.call(slot, destroyProto as never, raw.ctx || null);
}

// ---- t: the shapes ---------------------------------------------------------------

type Plain = unknown;

/** The shapes a slot carries. */
export const t = {
  bool: new Scalar('bool', 'bool', 'bool') as unknown as Shape<boolean, boolean, boolean, boolean>,
  i8: new Scalar('i8', 'int8_t', 'int', 8, true) as unknown as Shape<number, number, number, number>,
  i16: new Scalar('i16', 'int16_t', 'int', 16, true) as unknown as Shape<number, number, number, number>,
  i32: new Scalar('i32', 'int32_t', 'int', 32, true) as unknown as Shape<number, number, number, number>,
  i64: new Scalar('i64', 'int64_t', 'int', 64, true) as unknown as Shape<number | bigint, bigint, bigint, number | bigint>,
  u8: new Scalar('u8', 'uint8_t', 'int', 8) as unknown as Shape<number, number, number, number>,
  u16: new Scalar('u16', 'uint16_t', 'int', 16) as unknown as Shape<number, number, number, number>,
  u32: new Scalar('u32', 'uint32_t', 'int', 32) as unknown as Shape<number, number, number, number>,
  u64: new Scalar('u64', 'uint64_t', 'int', 64) as unknown as Shape<number | bigint, bigint, bigint, number | bigint>,
  usize: new Scalar('usize', 'size_t', 'int', WORD * 8, false, true) as unknown as Shape<
    number | bigint,
    bigint,
    bigint,
    number | bigint
  >,
  isize: new Scalar('isize', 'intptr_t', 'int', WORD * 8, true, true) as unknown as Shape<
    number | bigint,
    bigint,
    bigint,
    number | bigint
  >,
  f32: new Scalar('f32', 'float', 'float') as unknown as Shape<number, number, number, number>,
  f64: new Scalar('f64', 'double', 'float') as unknown as Shape<number, number, number, number>,
  /** `guatiao_str`: borrowed text. */
  str: new Str() as unknown as Shape<string, string, never, never>,
  /** `guatiao_bytes`: borrowed bytes. */
  bytes: new Bytes() as unknown as Shape<Uint8Array | ArrayBuffer | ArrayBufferView, Uint8Array, never, never>,
  /** `guatiao_bytes_mut`: the caller's buffer, written in place. */
  bytesMut: new BytesMutShape() as unknown as Shape<Uint8Array, Uint8Array, never, never>,
  /** Owned text as an answer (`guatiao_string *out`). */
  text: new Text() as unknown as Shape<never, never, string, string>,
  /** A value: borrowed as an argument (`const guatiao_value *`; `null` is a null value), or an answer. */
  value: new Tree('value', undefined, 'borrow') as unknown as Shape<Ref | Plain | null, Ref, Value, Ref | Plain>,
  /** A map: borrowed as an argument (`const guatiao_map *`), or an answer. */
  map: new Tree('map', Tag.MAP, 'borrow') as unknown as Shape<Ref | MapAnswer, MapRef, Value, MapAnswer>,
  /** A list: borrowed as an argument (`const guatiao_list *`), or an answer. */
  list: new Tree('list', Tag.LIST, 'borrow') as unknown as Shape<Ref | ListAnswer, ListRef, Value, ListAnswer>,
  /** An argument handed over with the call: the callee owns it on every path. */
  taken,
  /** An argument lent for the call (`&mut`): the callee may change it where it stands. */
  lent,
  /**
   * A borrowed value that may be no value at all, `t.nullable(t.value)` (`Option<&Value>` in
   * Rust): `null` crosses as a null pointer and arrives as `null`; a null value is `Value.null()`.
   */
  nullable,
};

type TreeShape = typeof t.value | typeof t.map | typeof t.list;

function taken<K extends ObjectKindLike>(what: K): Shape<Implementation<K> | ObjectHandle<K>, ObjectHandle<K>, never, never>;
function taken(what: typeof t.map): Shape<Ref | MapAnswer, Value, never, never>;
function taken(what: typeof t.list): Shape<Ref | ListAnswer, Value, never, never>;
function taken(what: typeof t.value): Shape<Ref | Plain, Value, never, never>;
function taken(what: TreeShape | ObjectKindLike): Shape<any, any, any, any> {
  if (what instanceof Tree) return new Tree(`taken(${what.name})`, what.tag, 'take') as never;
  const object = objectKind(what);
  if (object !== undefined) return new ObjectShape(object, 'take') as never;
  throw new TypeError(`t.taken takes t.value, t.map, t.list or an object kind, not ${String(what)}`);
}

function lent<K extends ObjectKindLike>(what: K): Shape<Implementation<K> | ObjectHandle<K>, Remote<K>, never, never>;
function lent(what: typeof t.map): Shape<Ref, MapRef, never, never>;
function lent(what: typeof t.list): Shape<Ref, ListRef, never, never>;
function lent(what: typeof t.value): Shape<Ref, Ref, never, never>;
function lent(what: TreeShape | ObjectKindLike): Shape<any, any, any, any> {
  if (what instanceof Tree) return new Tree(`lent(${what.name})`, what.tag, 'lend') as never;
  const object = objectKind(what);
  if (object !== undefined) return new ObjectShape(object, 'lend') as never;
  throw new TypeError(`t.lent takes t.value, t.map, t.list or an object kind, not ${String(what)}`);
}

function nullable(what: typeof t.value): Shape<Ref | Plain | null, Ref | null, never, never> {
  if (what instanceof Tree && what.mode === 'borrow' && what.tag === undefined && !what.sensitive) {
    return new Tree('nullable(value)', undefined, 'borrow', false, true) as never;
  }
  throw new TypeError(`t.nullable takes t.value, not ${String(what)}`);
}

/** `what` as an object kind, or undefined when it is not one. */
function objectKind(what: unknown): KindImpl | undefined {
  const found = what instanceof KindImpl ? what : isKindClass(what) ? asKind(what) : undefined;
  return found?.isObject ? found : undefined;
}

// ---- a kind ------------------------------------------------------------------------

/** The answer `shape` takes in a slot its kind marks sensitive. */
function sensitiveAnswer(shape: ShapeImpl): ShapeImpl {
  if (shape instanceof Tree && shape.mode === 'answer') {
    return new Tree(shape.name, shape.tag, 'answer', true);
  }
  if (shape instanceof Text) return new Text(true);
  return shape;
}

/** One slot, resolved. @internal */
interface ResolvedSlot {
  readonly name: string;
  readonly index: number;
  readonly offset: number;
  readonly args: readonly ShapeImpl[];
  readonly answer: ShapeImpl | undefined;
  readonly required: boolean;
  readonly fallible: boolean;
  readonly sensitive: boolean;
  /** The generation the slot came in: 0 for one the kind was born with. */
  readonly since: number;
  /** The slot's C argument types, `ctx` first, for its koffi prototype. */
  readonly cTypes: readonly string[];
}

const protos = new WeakMap<ResolvedSlot, unknown>();

/** The slot's koffi prototype, made on first use: describing a kind loads nothing. */
function protoOf(slot: ResolvedSlot): unknown {
  let proto = protos.get(slot);
  if (proto === undefined) {
    proto = n.koffi().proto('uint32_t', [...slot.cTypes]);
    protos.set(slot, proto);
  }
  return proto;
}

/** Names a remote answers itself, so no method may be called them. `close` and `closed` are not: an object kind may have slots of those names, which then shadow the handle's own, and `destroy()` is always its end. */
const RESERVED = new Set(['has', 'destroy', 'kind', 'ctx', 'size', 'table', 'generations', 'then', 'constructor']);

let kindIds = 0;

/** A later generation's word in a table: where it sits, and the hash it holds. */
interface GenerationWord {
  readonly offset: number;
  readonly hash: number;
}

function sinceOf(given: unknown, where: string): number {
  if (given === undefined) return 0;
  if (!Number.isInteger(given) || (given as number) < 0) throw new TypeError(`${where}: since is ${String(given)}, not a generation`);
  if (given === 0) throw new TypeError(`${where}: since is 0: a slot the kind was born with says no \`since\``);
  return given as number;
}

/**
 * The slots' generations follow one another, from 1 with none left out, a
 * later slot is optional, and `generations` holds one hash for each after
 * the first: what a kind that grew keeps, in the library's words.
 */
function generationsInOrder(kind: string, slots: readonly ResolvedSlot[], generations: readonly number[]): void {
  let last = 0;
  slots.forEach((slot, i) => {
    const where = `${kind}.${slot.name}`;
    if (i === 0 && slot.since > 0) {
      throw new TypeError(`${where}: since is ${slot.since} on the first slot: a kind is born with at least one slot, of generation 0`);
    }
    if (slot.since < last) {
      throw new TypeError(
        `${where} is of generation ${slot.since}, after a slot of generation ${last}: a generation's slots come after every earlier generation's`,
      );
    }
    if (slot.since > last + 1) {
      throw new TypeError(`${where}: since is ${slot.since}, after generation ${last}: generations are numbered from 1 with none left out`);
    }
    if (slot.since > 0 && slot.required) {
      throw new TypeError(
        `${where} is required and of generation ${slot.since}: a slot added after a kind was born may be absent, so it is optional`,
      );
    }
    last = slot.since;
  });
  if (generations.length !== last) {
    throw new TypeError(
      last === 0
        ? `${kind}: no slot says \`since\`: a kind that never grew has no \`generations\``
        : `${kind}: the slots reach generation ${last}, and the kind holds ${generations.length} generation hashes: one for each generation after the first`,
    );
  }
  for (const hash of generations) {
    if (!Number.isInteger(hash) || hash < 0 || hash > 0xffffffff) throw new TypeError(`${kind}: a generation's hash is a 32-bit unsigned integer, not ${hash}`);
  }
}

/** @internal */
export class KindImpl implements Kind<Methods, boolean> {
  readonly id = ++kindIds;
  readonly name: string;
  readonly floorHash: number;
  readonly isObject: boolean;
  readonly doc: string | undefined;
  readonly methods: Methods;
  readonly slots: readonly ResolvedSlot[];
  readonly generations: readonly number[];
  /** Each later generation's word, in order. */
  readonly words: readonly GenerationWord[];
  readonly tableSize: number;
  readonly floor: number;
  readonly destroyOffset: number | undefined;
  /** The callbacks a table this binding serves points at: one per slot, `destroy` first. */
  readonly shims: readonly bigint[];
  readonly destroyShim: bigint | undefined;
  readonly #remoteClass: new (raw: RawObject, scope?: Scope) => RemoteImpl;
  readonly #handleClass: new (raw: RawObject) => RemoteImpl;

  constructor(
    name: string,
    spec: { floorHash: number; object?: boolean; doc?: string; methods: Methods; generations?: readonly number[] },
  ) {
    if (typeof name !== 'string' || !name) throw new TypeError('a kind has a name');
    if (!Number.isInteger(spec.floorHash) || spec.floorHash < 0 || spec.floorHash > 0xffffffff) {
      throw new TypeError(`${name}: floorHash is the header's <table>_FLOOR_HASH, a 32-bit unsigned integer`);
    }
    this.name = name;
    this.floorHash = spec.floorHash;
    this.isObject = spec.object === true;
    this.doc = spec.doc;
    this.methods = spec.methods;
    let offset = SIZE.kindHeader;
    if (this.isObject) {
      this.destroyOffset = offset;
      offset += WORD;
    }
    const slots: ResolvedSlot[] = [];
    const generations = [...(spec.generations ?? [])];
    const words: GenerationWord[] = [];
    for (const [methodName, method] of Object.entries(spec.methods)) {
      if (RESERVED.has(methodName) || methodName in Object.prototype) {
        throw new TypeError(`${name}.${methodName}: the name is a remote's own; name it otherwise, a slot is found by position`);
      }
      const args = (method.args ?? []).map((shape, i) => {
        if (!(shape instanceof ShapeImpl) || shape.cArg === undefined) {
          throw new TypeError(`${name}.${methodName}: argument ${i} (${String(shape)}) is not an argument shape`);
        }
        // A kind is made here with no description to check, and without the library.
        if (shape instanceof BytesMutShape && !this.isObject) {
          throw new TypeError(`${name}.${methodName}: argument ${i}, bytes written in place, crosses on an object kind only`);
        }
        return shape;
      });
      const names = method.argNames;
      if (names !== undefined && (names.length !== args.length || names.some((n) => typeof n !== 'string' || n === ''))) {
        throw new TypeError(`${name}.${methodName}: a name for each of its ${args.length} arguments, not ${JSON.stringify(names)}`);
      }
      const twice = names?.find((n, i) => names.indexOf(n) < i);
      if (twice !== undefined) throw new TypeError(`${name}.${methodName}: an argument names ${twice} a second time`);
      let answer: ShapeImpl | undefined;
      if (method.answer !== undefined) {
        const answerKind =
          method.answer instanceof KindImpl ? method.answer : isKindClass(method.answer) ? asKind(method.answer) : undefined;
        if (answerKind !== undefined) {
          if (!answerKind.isObject) throw new TypeError(`${name}.${methodName}: ${answerKind.name} is not an object kind`);
          answer = new ObjectShape(answerKind, 'answer');
        } else if (method.answer instanceof Tree && method.answer.mode === 'borrow') {
          answer = new Tree(method.answer.name, method.answer.tag, 'answer');
        } else if (method.answer instanceof ShapeImpl && method.answer.answers) {
          answer = method.answer;
        } else {
          throw new TypeError(`${name}.${methodName}: ${String(method.answer)} cannot be an answer`);
        }
      }
      if (methodName === 'header') {
        throw new TypeError(`${name}.header: the table's first field is its header; name the slot otherwise`);
      }
      // An object's table is checked where it arrives, which only a fallible slot can refuse.
      if (method.fallible !== true) {
        const object = args.findIndex((a) => a instanceof ObjectShape);
        if (object >= 0) throw new TypeError(`${name}.${methodName}: argument ${object}, an object, crosses on a fallible slot only`);
        if (answer instanceof ObjectShape) throw new TypeError(`${name}.${methodName}: an object answer crosses on a fallible slot only`);
      }
      const sensitive = method.sensitive === true;
      if (sensitive && answer !== undefined) answer = sensitiveAnswer(answer);
      const cTypes = ['void *', ...args.map((a) => a.cArg!), ...(answer ? ['void *'] : []), ...(method.fallible ? ['void *'] : [])];
      const since = sinceOf(method.since, `${name}.${methodName}`);
      // A later generation starts with the word holding its hash.
      if (since > words.length && since <= generations.length) {
        words.push({ offset, hash: generations[since - 1]! });
        offset += WORD;
      }
      const slot: ResolvedSlot = {
        name: methodName,
        index: slots.length,
        offset,
        args,
        answer,
        required: method.required === true,
        fallible: method.fallible === true,
        sensitive,
        since,
        cTypes,
      };
      slots.push(slot);
      offset += WORD;
    }
    if (slots.length === 0) throw new TypeError(`${name}: a kind needs at least one slot; an empty table serves nothing`);
    generationsInOrder(name, slots, generations);
    this.slots = slots;
    this.generations = Object.freeze(generations);
    this.words = Object.freeze(words);
    this.tableSize = offset;
    this.floor = words[0]?.offset ?? offset;
    // Registered now, once per slot: koffi cannot register a callback from
    // inside one, and a table is often first served from inside a call.
    refuseInsideACall(`the ${name} kind`);
    const k = n.koffi();
    this.shims = slots.map((slot) => k.register(shim(this, slot), k.pointer(protoOf(slot) as never)));
    this.destroyShim = this.isObject ? k.register(destroyShim(name), k.pointer(k.proto('void', ['void *']))) : undefined;

    const kind = this;
    class KindRemote extends RemoteImpl {
      constructor(raw: RawObject, scope?: Scope) {
        super(kind, raw, scope, false);
      }
    }
    class KindHandle extends RemoteImpl {
      constructor(raw: RawObject) {
        super(kind, raw, undefined, true);
      }
    }
    for (const slot of slots) {
      const call = function (this: RemoteImpl, ...args: unknown[]): unknown {
        return this.call(slot, args);
      };
      Object.defineProperty(call, 'name', { value: slot.name });
      for (const C of [KindRemote, KindHandle]) {
        Object.defineProperty(C.prototype, slot.name, { value: call, writable: false, enumerable: false, configurable: true });
      }
    }
    this.#remoteClass = KindRemote;
    this.#handleClass = KindHandle;
    Object.freeze(this);
  }

  bind(table: bigint, size: number, ctx: bigint | null): never {
    return this.remote(table, size, ctx ?? 0n) as never;
  }

  /** @internal */
  remote(table: bigint, size: number, ctx: bigint, scope?: Scope): RemoteImpl {
    return new this.#remoteClass({ table, size, ctx }, scope);
  }

  /** @internal */
  handle(raw: RawObject): RemoteImpl {
    if (!this.isObject) throw new TypeError(`${this.name} is not an object kind`);
    return new this.#handleClass(raw);
  }

  slot(name: string): ResolvedSlot | undefined {
    return this.slots.find((s) => s.name === name);
  }

  toString(): string {
    return `kind ${this.name}`;
  }
}

/**
 * Describes a kind from its C header: `floorHash` as the header's
 * `<table>_FLOOR_HASH`, `object: true` for an object kind, and a method
 * per slot in the header's order. A description that is not one throws
 * `TypeError` naming the method.
 */
export function kind<const M extends Methods, const O extends boolean = false>(
  name: string,
  spec: { readonly floorHash: number; readonly object?: O; readonly methods: M },
): Kind<M, O> {
  return new KindImpl(name, spec as { floorHash: number; object?: boolean; methods: Methods }) as unknown as Kind<M, O>;
}

// ---- a kind defined as a class ----------------------------------------------------------

const SLOT_SPEC = Symbol('guatiao.slot');

interface SlotImpl {
  readonly [SLOT_SPEC]: MethodSpec;
}

function slotOf(spec: MethodSpec): Slot {
  const made = {
    [SLOT_SPEC]: Object.freeze({ ...spec }),
    returns: (answer: MethodSpec['answer']) => slotOf({ ...spec, answer }),
    required: () => slotOf({ ...spec, required: true }),
    fallible: () => slotOf({ ...spec, fallible: true }),
    sensitive: () => slotOf({ ...spec, sensitive: true }),
    doc: (text: string) => slotOf({ ...spec, doc: text }),
    named: (...names: string[]) => slotOf({ ...spec, argNames: names }),
    since: (generation: number) => slotOf({ ...spec, since: generation }),
  };
  return Object.freeze(made) as unknown as Slot;
}

/**
 * One slot of a kind defined as a class: its arguments after `ctx`, in
 * the table's order. `.returns(answer)`, `.required()`, `.fallible()`
 * and `.sensitive()` say the rest.
 */
export function slot<const A extends readonly Shape<any, any, any, any>[]>(
  ...args: A
): Slot<{ readonly args: A; readonly required: false; readonly fallible: false; readonly sensitive: false }> {
  return slotOf({ args, required: false, fallible: false, sensitive: false }) as never;
}

function isSlot(value: unknown): value is SlotImpl {
  return typeof value === 'object' && value !== null && SLOT_SPEC in value;
}

/** Whether `value` is a class extending `Kind`. @internal */
export function isKindClass(value: unknown): value is KindClass {
  return typeof value === 'function' && value.prototype instanceof Kind;
}

function snakeCase(name: string): string {
  return name.replace(/(?<=[a-z0-9])([A-Z])/g, '_$1').toLowerCase();
}

/** Kinds described from their classes, once each. */
const fromClasses = new WeakMap<object, KindImpl>();

function describeClass(cls: KindClass & { readonly name: string }): KindImpl {
  let found = fromClasses.get(cls);
  if (found !== undefined) return found;
  const name = cls.kind ?? snakeCase(cls.name);
  if (cls.slots === null || typeof cls.slots !== 'object') {
    throw new TypeError(`${cls.name}: a kind class says its slots in static slots`);
  }
  const methods: Record<string, MethodSpec> = {};
  for (const [method, given] of Object.entries(cls.slots)) {
    methods[method] = isSlot(given) ? given[SLOT_SPEC] : (given as MethodSpec);
  }
  found = new KindImpl(name, {
    floorHash: cls.floorHash,
    object: cls.object === true,
    ...(cls.doc === undefined ? {} : { doc: cls.doc }),
    ...(cls.generations === undefined ? {} : { generations: cls.generations }),
    methods,
  });
  fromClasses.set(cls, found);
  return found;
}

// ---- a kind loaded from its description ------------------------------------------------

/** One kind as its description writes it: see the encodings page of the docs. */
export interface KindDescription {
  readonly name: string;
  readonly floor_hash: number;
  /** The hash of each generation after the first, for a kind that grew. */
  readonly generations?: readonly number[];
  readonly object?: boolean;
  readonly doc?: string;
  readonly slots: readonly {
    readonly name: string;
    readonly required?: boolean;
    readonly fallible?: boolean;
    /** The generation the slot came in, for one added after the kind was born. */
    readonly since?: number;
    readonly sensitive?: boolean;
    readonly args?: readonly TypeDescription[];
    readonly answer?: TypeDescription;
    readonly doc?: string;
  }[];
}

/** An argument or answer as a description writes it. */
export interface TypeDescription {
  readonly name?: string;
  readonly type: string;
  readonly pass?: 'borrowed' | 'taken' | 'lent';
  readonly kind?: string;
  readonly nullable?: boolean;
  /** The record a `records` argument lends: Rust's and C's alone. */
  readonly record?: string;
  /** That record's layout number. */
  readonly layout?: number;
}

/** A document of kinds: what a kind crate commits beside its header. */
export interface KindsDocument {
  readonly kinds: readonly KindDescription[];
}

/** A slot's name in JavaScript: `greet_into` is `greetInto`. */
export function methodName(slot: string): string {
  return slot.replace(/_+([a-z0-9])/g, (_m, c: string) => c.toUpperCase());
}

/** A method's slot name in a description: `greetInto` is `greet_into`, the inverse of `methodName`. */
export function slotName(method: string): string {
  return snakeCase(method);
}

const SCALARS = new Set(['bool', 'i8', 'i16', 'i32', 'i64', 'u8', 'u16', 'u32', 'u64', 'usize', 'isize', 'f32', 'f64']);

/** A kind a slot names: made, or, while it is being made, a way to reach it once it is. */
type Referred = KindImpl | (() => KindImpl);

function shapeOf(
  given: TypeDescription,
  where: string,
  answer: boolean,
  kindNamed: (name: string) => Referred,
): Shape<any, any, any, any> | Kind<any, true> {
  const type = given?.type;
  const shapes = t as unknown as Record<string, Shape<any, any, any, any>>;
  if (typeof type !== 'string') throw new TypeError(`${where}: no type`);
  if (SCALARS.has(type)) return shapes[type]!;
  if (answer) {
    if (type === 'text' || type === 'value' || type === 'map' || type === 'list') return shapes[type]!;
    if (type === 'object') {
      const object = objectNamed(given, where, kindNamed);
      if (typeof object === 'function') return new ObjectShape(object, 'answer', given.kind) as never;
      return object as unknown as Kind<any, true>;
    }
    throw new TypeError(`${where}: an answer cannot be ${type}`);
  }
  switch (type) {
    case 'str':
      return t.str;
    case 'bytes':
      return t.bytes;
    case 'bytes_mut':
      return t.bytesMut;
    case 'records':
      // A `bytes_mut` of records: `onlyRustAndC` keeps its kind from being made.
      throw new TypeError(`${where}: records cross from Rust and C only`);
    case 'value':
    case 'map':
    case 'list': {
      const tree = shapes[type] as TreeShape;
      const pass = given.pass ?? 'borrowed';
      if (pass === 'taken') return taken(tree as typeof t.map);
      if (pass === 'lent') return lent(tree as typeof t.map);
      if (pass === 'borrowed') return given.nullable ? nullable(tree as typeof t.value) : tree;
      throw new TypeError(`${where}: a ${type} cannot be passed ${String(pass)}`);
    }
    case 'object': {
      const object = objectNamed(given, where, kindNamed);
      if (given.pass !== 'taken' && given.pass !== 'lent') {
        throw new TypeError(`${where}: an object is passed taken or lent, not ${String(given.pass)}`);
      }
      if (typeof object === 'function') return new ObjectShape(object, given.pass === 'taken' ? 'take' : 'lend', given.kind) as never;
      const kind = object as unknown as Kind<any, true>;
      return given.pass === 'taken' ? taken(kind) : lent(kind);
    }
    default:
      throw new TypeError(`${where}: ${type} is not a type an argument can have`);
  }
}

function objectNamed(given: TypeDescription, where: string, kindNamed: (name: string) => Referred): Referred {
  if (typeof given.kind !== 'string') throw new TypeError(`${where}: an object names its kind`);
  const found = kindNamed(given.kind);
  // A kind still being made was checked against its description.
  if (typeof found !== 'function' && !found.isObject) throw new TypeError(`${where}: ${found.name} is not an object kind`);
  return found;
}

function fromDescription(description: KindDescription, kindNamed: (name: string) => Referred): KindImpl {
  const name = description?.name;
  if (typeof name !== 'string' || !name) throw new TypeError('a kind description has a name');
  if (!Array.isArray(description.slots)) throw new TypeError(`${name}: a kind description has slots`);
  const methods: Record<string, MethodSpec> = {};
  for (const slot of description.slots) {
    if (typeof slot?.name !== 'string') throw new TypeError(`${name}: a slot has a name`);
    const where = `${name}.${slot.name}`;
    const args = (slot.args ?? []).map((arg: TypeDescription, i: number) => shapeOf(arg, `${where} argument ${i}`, false, kindNamed) as Shape<any, any, any, any>);
    const spec: MethodSpec = {
      args,
      required: slot.required === true,
      fallible: slot.fallible === true,
      ...(slot.sensitive === true ? { sensitive: true } : {}),
      ...(slot.answer === undefined ? {} : { answer: shapeOf(slot.answer, `${where} answer`, true, kindNamed) }),
      ...(slot.doc === undefined ? {} : { doc: slot.doc }),
      ...(slot.since === undefined ? {} : { since: sinceOf(slot.since, where) }),
      argNames: (slot.args ?? []).map((a: TypeDescription, i: number) => a.name ?? `arg${i}`),
    };
    const method = methodName(slot.name);
    if (method in methods) throw new TypeError(`${where}: two slots are ${method} in JavaScript`);
    methods[method] = spec;
  }
  const generations = description.generations;
  if (generations !== undefined && !Array.isArray(generations)) throw new TypeError(`${name}: generations is a list of hashes`);
  return new KindImpl(name, {
    floorHash: description.floor_hash,
    object: description.object === true,
    ...(description.doc === undefined ? {} : { doc: description.doc }),
    ...(generations === undefined ? {} : { generations }),
    methods,
  });
}

function documentOf(given: KindsDocument | string): KindsDocument {
  const document = typeof given === 'string' ? (JSON.parse(given) as KindsDocument) : given;
  if (document === null || typeof document !== 'object' || !Array.isArray(document.kinds)) {
    throw new TypeError('a kinds document is { kinds: [...] }');
  }
  return document;
}

/**
 * Why only Rust and C carry each kind of `kinds` that they alone do, by
 * name, in the core's words: a slot of it takes records, the caller's
 * records written in place as a `bytes_mut` is (``slot `pull` takes
 * records (`Unit`), which only Rust and C carry``), or a slot of it takes
 * or answers an object of such a kind (`` `converter` opens a `run`: ``
 * then the other's reason), whatever the path between the two. A records
 * argument where none crosses is a `TypeError`.
 */
export function onlyRustAndC(kinds: readonly KindDescription[]): Map<string, string> {
  const why = new Map<string, string>();
  for (const kind of kinds) {
    kind.slots?.forEach((slot) => {
      slot.args?.forEach((arg, j) => {
        if (arg?.type !== 'records') return;
        const where = `${kind.name}.${slot.name} argument ${j}`;
        if (kind.object !== true) throw new TypeError(`${where}: records cross on an object kind only`);
        if (slot.fallible !== true) throw new TypeError(`${where}: records cross on a fallible slot only`);
        if (typeof arg.record !== 'string' || !Number.isInteger(arg.layout)) {
          throw new TypeError(`${where}: records name their \`record\` and its \`layout\``);
        }
        if (!why.has(kind.name)) {
          why.set(kind.name, `slot \`${slot.name}\` takes records (\`${arg.record}\`), which only Rust and C carry`);
        }
      });
    });
  }
  const opens = (kind: KindDescription): string[] =>
    (kind.slots ?? []).flatMap((slot) =>
      [...(slot.args ?? []), ...(slot.answer ? [slot.answer] : [])]
        .filter((t) => t?.type === 'object' && typeof t.kind === 'string')
        .map((t) => t.kind!),
    );
  for (let changed = true; changed; ) {
    changed = false;
    for (const kind of kinds) {
      if (why.has(kind.name)) continue;
      const other = opens(kind).find((o) => o !== kind.name && why.has(o));
      if (other !== undefined) {
        why.set(kind.name, `\`${kind.name}\` opens a \`${other}\`: ${why.get(other)!}`);
        changed = true;
      }
    }
  }
  return why;
}

/**
 * Each kind a document describes (the object, or its JSON text), by its
 * name. An object kind a slot names is found in the same document, else
 * among `known`. Every kind is described now, which must not be inside a
 * call a library is making. A kind only Rust and C carry (`onlyRustAndC`)
 * is not enumerated, and reading it throws a `TypeError` saying why.
 */
export function kindsOf(
  document: KindsDocument | string,
  options: { readonly known?: Iterable<KindLike> } = {},
): Readonly<Record<string, Kind>> {
  const given = documentOf(document);
  const known = new Map<string, KindImpl>();
  for (const k of options.known ?? []) {
    const impl = asKind(k);
    known.set(impl.name, impl);
  }
  const refused = onlyRustAndC(given.kinds);
  const descriptions = new Map(given.kinds.map((d) => [d?.name, d]));
  const made = new Map<string, KindImpl>();
  const making = new Set<string>();
  const kindNamed = (name: string): KindImpl => {
    const done = made.get(name);
    if (done !== undefined) return done;
    const description = descriptions.get(name);
    if (description === undefined) {
      const found = known.get(name);
      if (found === undefined) throw new TypeError(`no kind ${name} in the document or among the known kinds`);
      return found;
    }
    making.add(name);
    const impl = fromDescription(description, referred);
    making.delete(name);
    made.set(name, impl);
    return impl;
  };
  // A kind named while it is being made, by itself or by a kind it names:
  // reached once made. Only an object kind can be named so.
  const referred = (name: string): Referred => {
    if (!making.has(name)) return kindNamed(name);
    if (descriptions.get(name)?.object !== true) throw new TypeError(`${name} is not an object kind`);
    return () => made.get(name)!;
  };
  const out: Record<string, Kind> = {};
  for (const description of given.kinds) {
    const why = refused.get(description.name);
    if (why === undefined) {
      out[description.name] = kindNamed(description.name) as unknown as Kind;
      continue;
    }
    // Reading it is the refusal; the document's other kinds are whole.
    Object.defineProperty(out, description.name, {
      enumerable: false,
      get: (): never => {
        throw new TypeError(`the kind ${description.name} is not bound from JavaScript: ${why}`);
      },
    });
  }
  return Object.freeze(out);
}

/** One kind's description as a kind; the object kinds it names come from `known`. */
export function kindOf(description: KindDescription, options: { readonly known?: Iterable<KindLike> } = {}): Kind {
  return kindsOf({ kinds: [description] }, options)[description.name]!;
}

/**
 * The kinds in `kinds`, and the object kinds their slots reach, as the
 * document a kind crate commits beside its header: what `kindsOf` loads
 * and `guatiao-kind` and the Dart generator write code from. A kind made by
 * `kind()` or `kindsOf()` or defined as a class is described as it was
 * given; a method's slot name is its snake_case (`greetInto` is
 * `greet_into`), and a borrowed value is `nullable` where it was given as
 * `t.nullable(t.value)`. A kind written as a TypeScript interface is `describeInterfaces`'s.
 */
export function describeKinds(kinds: Iterable<KindLike>): KindsDocument {
  const queue: KindImpl[] = [];
  const named = new Map<string, KindImpl>();
  const add = (impl: KindImpl): void => {
    const other = named.get(impl.name);
    if (other === undefined) {
      named.set(impl.name, impl);
      queue.push(impl);
    } else if (other !== impl) {
      throw new TypeError(`two different kinds are called ${impl.name}`);
    }
  };
  for (const k of kinds) add(asKind(k));
  const described: KindDescription[] = [];
  for (let i = 0; i < queue.length; i += 1) {
    const impl = queue[i]!;
    const slots = impl.slots.map((slot) => {
      const spec = impl.methods[slot.name]!;
      const name = slotName(slot.name);
      if (methodName(name) !== slot.name) {
        throw new TypeError(`${impl.name}.${slot.name}: its slot would be named ${name}, which JavaScript writes ${methodName(name)}; name the method that`);
      }
      for (const shape of [...slot.args, ...(slot.answer === undefined ? [] : [slot.answer])]) {
        if (shape instanceof ObjectShape) add(shape.kind);
      }
      return {
        name,
        required: slot.required,
        fallible: slot.fallible,
        ...(slot.since > 0 ? { since: slot.since } : {}),
        args: slot.args.map((shape, j) => ({ name: spec.argNames?.[j] ?? `arg${j}`, ...shape.describe() })),
        ...(slot.answer === undefined ? {} : { answer: slot.answer.describe() }),
        ...(slot.sensitive ? { sensitive: true } : {}),
        ...(spec.doc === undefined ? {} : { doc: spec.doc }),
      };
    });
    described.push({
      name: impl.name,
      floor_hash: impl.floorHash,
      ...(impl.generations.length ? { generations: [...impl.generations] } : {}),
      object: impl.isObject,
      ...(impl.doc === undefined ? {} : { doc: impl.doc }),
      slots,
    });
  }
  return { kinds: described };
}

// ---- calling a table ----------------------------------------------------------------

const handles = new FinalizationRegistry<RawObject>((raw) => destroyRaw(raw));

/**
 * How many of `kind`'s generations the table at `table` declares, counting
 * no further than the kind's own, reading no more than `size` bytes (at
 * least the floor). `FloorMismatch` for a size ending inside a generation,
 * a word holding another generation's hash (two authors appended different
 * slots), or a word of 0 beside a filled slot. A word of 0 with every slot
 * of its generation null is a generation not offered: what a table written
 * before the kind grew holds when built against a newer header.
 */
function declaredGenerations(kind: KindImpl, table: bigint, size: number): number {
  const words = kind.words;
  if (words.length === 0) return 1;
  const endOf = (generation: number): number => words[generation]?.offset ?? kind.tableSize;
  const ends = [kind.floor, ...words.map((_w, i) => endOf(i + 1))];
  if (size < kind.tableSize && !ends.includes(size)) {
    const last = ends.at(-1)!;
    throw new FloorMismatch(
      `the ${kind.name} table is ${size} bytes, which is where no generation of the kind ends: ${ends.slice(0, -1).join(', ')} or ${last} bytes, or more than ${last}`,
    );
  }
  let declared = 1;
  for (const [i, word] of words.entries()) {
    const generation = i + 1;
    const end = endOf(generation);
    if (size < end) break;
    const found = n.ptrAt(table, word.offset);
    if (found === BigInt(word.hash)) {
      declared = generation + 1;
    } else if (found !== 0n) {
      throw new FloorMismatch(
        `generation ${generation} of \`${kind.name}\` was built from another declaration (0x${found.toString(16).padStart(8, '0')}, expected 0x${word.hash.toString(16).padStart(8, '0')})`,
      );
    } else {
      for (let at = word.offset + WORD; at < end; at += WORD) {
        if (n.ptrAt(table, at) !== 0n) {
          throw new FloorMismatch(
            `generation ${generation} of \`${kind.name}\` fills a slot and its hash word is 0: a table offering a generation writes its hash there`,
          );
        }
      }
    }
  }
  return declared;
}

/** @internal */
export class RemoteImpl {
  readonly kind: KindImpl;
  readonly table: bigint;
  readonly size: number;
  readonly ctx: bigint | null;
  readonly isHandle: boolean;
  /** How many of the kind's generations the table declares. */
  readonly generations: number;
  /** What both the descriptor and the table declare: nothing past it is read. */
  readonly #reach: number;
  readonly #scope: Scope | undefined;
  readonly #fns = new Map<number, (...args: unknown[]) => number>();
  #open = true;

  constructor(kind: KindImpl, raw: RawObject, scope: Scope | undefined, isHandle: boolean) {
    if (!raw.table) throw new FloorMismatch(`no ${kind.name} table`);
    const declared = Math.min(raw.size, n.u32(raw.table, KIND_HEADER.structSize));
    if (declared < kind.floor) {
      throw new FloorMismatch(`the ${kind.name} table is ${declared} bytes, smaller than the kind's ${kind.floor}`);
    }
    const hash = n.u32(raw.table, KIND_HEADER.floorHash);
    if (hash !== kind.floorHash) {
      throw new FloorMismatch(`the table's floor hash ${hash} is not the ${kind.name} kind's ${kind.floorHash}`);
    }
    this.generations = declaredGenerations(kind, raw.table, declared);
    this.#reach = declared;
    this.kind = kind;
    this.table = raw.table;
    this.size = raw.size;
    this.ctx = raw.ctx || null;
    this.isHandle = isHandle;
    this.#scope = scope;
    if (isHandle) handles.register(this, { ...raw }, this);
  }

  #check(): void {
    this.#scope?.checkOpen();
    if (!this.#open) throw new TypeError('this object is closed, or was handed over');
  }

  #slotFn(slot: ResolvedSlot): ((...args: unknown[]) => number) | undefined {
    if (slot.offset + WORD > this.#reach) return undefined;
    const ptr = n.ptrAt(this.table, slot.offset);
    if (!ptr) return undefined;
    let fn = this.#fns.get(slot.index);
    if (fn === undefined) {
      fn = n.koffi().decode(ptr, protoOf(slot) as never) as (...args: unknown[]) => number;
      this.#fns.set(slot.index, fn);
    }
    return fn;
  }

  has(name: string): boolean {
    this.#check();
    const slot = this.kind.slot(name);
    return slot !== undefined && this.#slotFn(slot) !== undefined;
  }

  /** @internal */
  call(slot: ResolvedSlot, args: unknown[]): unknown {
    this.#check();
    if (args.length !== slot.args.length) {
      throw new TypeError(`${slot.name} takes ${slot.args.length} arguments, ${args.length} given`);
    }
    const fn = this.#slotFn(slot);
    if (fn === undefined) throw new Unsupported(`this ${this.kind.name} table has no ${slot.name}`);
    const scope = new Scope(slot.sensitive);
    try {
      const cArgs: unknown[] = new Array(args.length);
      // Handed-over arguments last: a conversion that fails before them
      // leaves the caller's trees where they were.
      slot.args.forEach((shape, i) => {
        if (!shape.takes) cArgs[i] = shape.pass(args[i], scope);
      });
      slot.args.forEach((shape, i) => {
        if (shape.takes) cArgs[i] = shape.pass(args[i], scope);
      });
      const out = slot.answer?.outSlot(scope);
      const err = slot.fallible ? scope.block(SIZE.providerError) : undefined;
      const extra = [...(out !== undefined ? [out] : []), ...(err !== undefined ? [err] : [])];
      const status = fn(this.ctx, ...cArgs, ...extra);
      scope.called();
      // Answered or refused; the slot's own refusal wins over the
      // settle's, which is otherwise the call's error.
      const settled = scope.settle();
      if (status !== Status.OK) {
        if (slot.sensitive) {
          // The words are never read into a string, and whatever the slot
          // wrote is freed unread.
          if (err !== undefined) n.discardError(err);
          if (out !== undefined) slot.answer!.drop(out);
          throw errorFor(status, '[sensitive]');
        }
        if (err !== undefined) n.check(status, err);
        throw errorFor(status, `${slot.name} failed, which its kind says it cannot`);
      }
      if (settled !== Status.OK) {
        if (out !== undefined) slot.answer!.drop(out);
        if (settled === Status.ERR_BAD_VALUE) {
          throw errorFor(settled, `${slot.name} wrote a key that is not UTF-8 into the map it was lent; the entry was removed`);
        }
        throw errorFor(settled, `moving what ${slot.name} put into a lent tree into that tree's allocator`);
      }
      return slot.answer?.answer(out!, scope);
    } finally {
      scope.close();
    }
  }

  // -- an object this side owns

  get closed(): boolean {
    return !this.#open;
  }

  /** @internal */
  rawView(): RawObject {
    this.#check();
    return { table: this.table, size: this.size, ctx: this.ctx ?? 0n };
  }

  /** Gives the object up: from now on it is someone else's to destroy. @internal */
  giveUp(): RawObject {
    const raw = this.rawView();
    this.#open = false;
    handles.unregister(this);
    return raw;
  }

  /** Destroys an object this side owns; a second call does nothing. */
  destroy(): void {
    if (!this.isHandle || !this.#open) return;
    this.#open = false;
    handles.unregister(this);
    destroyRaw({ table: this.table, size: this.size, ctx: this.ctx ?? 0n });
  }

  /** `destroy()`, unless the kind has a slot named `close`, which then shadows this. */
  close(): void {
    this.destroy();
  }

  [Symbol.dispose](): void {
    this.destroy();
  }

  toString(): string {
    return `${this.isHandle ? 'ObjectHandle' : 'Remote'} ${this.kind.name}`;
  }
}

// ---- serving a table over JavaScript objects -----------------------------------------------

/**
 * What a C caller can reach: each served object under a `ctx` that is a
 * number shaped like an address, never reused, so a call naming one that
 * was released answers `GUATIAO_ERR_GONE` rather than reaching another.
 */
const live = new Map<bigint, object>();
let nextCtx = 0x10000n;

/**
 * The library each object served to a host belongs to, and the one whose
 * code is running now: what `guatiao/host` answers for. @internal
 */
const owners = new WeakMap<object, unknown>();
let running: unknown;

/** Runs `body` as code of `who`, a library (or nothing, which changes nothing). @internal */
export function withOwner<T>(who: unknown, body: () => T): T {
  if (who === undefined) return body();
  const before = running;
  running = who;
  try {
    return body();
  } finally {
    running = before;
  }
}

/** The library whose code is running, if one is. @internal */
export function owner(): unknown {
  return running;
}

/** A `ctx` naming `target` until `release(ctx)`. @internal */
export function hold(target: object): bigint {
  nextCtx += 16n;
  live.set(nextCtx, target);
  if (running !== undefined && !owners.has(target)) owners.set(target, running);
  return nextCtx;
}

/**
 * Lets go of what `ctx` names; harmless for one already released. With
 * `dispose`, the object's `[Symbol.dispose]()` runs, when it has one: its
 * holder destroyed it. @internal
 */
export function release(ctx: bigint | null, dispose = false): void {
  if (!ctx) return;
  const target = live.get(BigInt(ctx));
  live.delete(BigInt(ctx));
  if (dispose && target !== undefined) {
    const disposeFn = (target as Partial<Disposable>)[Symbol.dispose];
    if (typeof disposeFn === 'function') disposeFn.call(target);
  }
}

class GoneError extends GuatiaoError {}

/** How deep this thread is inside calls a library made into this binding. */
let callDepth = 0;

/** @internal Counts a callback the binding is running, for `refuseInsideACall`. */
export function inCall<T>(body: () => T): T {
  callDepth += 1;
  try {
    return body();
  } finally {
    callDepth -= 1;
  }
}

/**
 * Throws when called from inside a call a library made into this binding:
 * koffi cannot register a callback there, and one registered there fails
 * when it is called. @internal
 */
export function refuseInsideACall(what: string): void {
  if (callDepth > 0) {
    throw new Error(`${what} cannot be made inside a call a library is making; make it at module level`);
  }
}

function held(ctx: unknown): object {
  if (!ctx) throw new GoneError(Status.ERR_NULL, 'the call names no object');
  const found = live.get(BigInt(ctx as bigint));
  if (found === undefined) throw new GoneError(Status.ERR_GONE, 'the object this call names is gone');
  return found;
}

/** How many objects a C caller can still reach: served and not yet destroyed or released. */
export function liveObjects(): number {
  return live.size;
}

/** The status and words a refusal crosses with. @internal */
export function statusOf(e: unknown): [number, string] {
  if (e instanceof GuatiaoError) return [e.status === Status.OK ? Status.ERR_INTERNAL : e.status, e.message];
  if (e instanceof Error) return [Status.ERR_INTERNAL, `${e.name}: ${e.message}`];
  return [Status.ERR_INTERNAL, String(e)];
}

function refuse(e: unknown, err: bigint | null | undefined, where: string, alloc?: bigint): number {
  const [status, message] = statusOf(e);
  if (err === undefined) {
    process.emitWarning(`${where} cannot fail, and threw ${alloc !== undefined ? '[sensitive]' : message}`, {
      type: 'GuatiaoWarning',
    });
  } else {
    writeErr(err, status, message, alloc);
  }
  return status;
}

/** @internal */
export { writeErr };

function shim(kind: KindImpl, slot: ResolvedSlot): (...args: unknown[]) => number {
  const where = `${kind.name}.${slot.name}`;
  return (ctx: unknown, ...rest: unknown[]): number => inCall(() => serveCall(ctx, rest));

  function serveCall(ctx: unknown, rest: unknown[]): number {
    const scope = new Scope();
    const err = slot.fallible ? ((rest[rest.length - 1] as bigint | null) ?? null) : undefined;
    const errAlloc = slot.sensitive ? wipingAlloc() : undefined;
    let status: number = Status.OK;
    const values: unknown[] = new Array(slot.args.length);
    const received: [ShapeImpl, unknown][] = [];
    let ran = false;
    try {
      // What was handed over is taken first, every argument of it even
      // past a refusal, so the call owns, and frees, all of it.
      let refused: { error: unknown } | undefined;
      slot.args.forEach((shape, i) => {
        if (!shape.takes) return;
        try {
          received.push([shape, (values[i] = shape.receive(rest[i], scope))]);
        } catch (e) {
          refused ??= { error: e };
        }
      });
      if (refused !== undefined) throw refused.error;
      const target = held(ctx) as Record<string, (...a: unknown[]) => unknown>;
      slot.args.forEach((shape, i) => {
        if (!shape.takes) values[i] = shape.receive(rest[i], scope);
      });
      ran = true;
      const result = withOwner(owners.get(target), () => target[slot.name]!(...values));
      if (result !== null && typeof result === 'object' && typeof (result as { then?: unknown }).then === 'function') {
        throw new Internal(`${where} answered a promise; a slot answers before it returns`);
      }
      if (slot.answer !== undefined) slot.answer.write(rest[slot.args.length] as bigint, result);
    } catch (e) {
      if (!ran) for (const [shape, value] of received) shape.unused(value);
      status = refuse(e, err, where, errAlloc);
    }
    try {
      scope.close();
    } catch (e) {
      if (status === Status.OK) status = refuse(e, err, where, errAlloc);
    }
    return status;
  }
}

function destroyShim(where: string): (ctx: unknown) => void {
  return (ctx: unknown): void => {
    try {
      inCall(() => release(ctx as bigint | null, true));
    } catch (e) {
      process.emitWarning(`${where}.destroy threw ${statusOf(e)[1]}`, { type: 'GuatiaoWarning' });
    }
  };
}

/** Tables built so far, by kind and the slots implemented: kept for the process. */
const tables = new Map<string, bigint>();

/** Whether `target` (an object, or a class's prototype) implements `slot`. @internal */
export function implementsSlot(target: object, slot: ResolvedSlot): boolean {
  return typeof (target as Record<string, unknown>)[slot.name] === 'function';
}

/**
 * The table serving `kind` through `target`'s methods (an object, or a
 * class's prototype), built on first use and kept for the process: a slot
 * for each method it has, null for the rest, so a Rust caller runs the
 * kind's own default for an optional one. `TypeError` for a missing
 * required method. @internal
 */
export function tableFor(kind: KindImpl, target: object, what = 'the object'): bigint {
  const has = kind.slots.map((slot) => implementsSlot(target, slot));
  const missing = kind.slots.filter((slot, i) => slot.required && !has[i]).map((s) => s.name);
  if (missing.length) throw new TypeError(`${what} does not implement ${missing.join(', ')}, which the ${kind.name} kind requires`);
  const key = `${kind.id}:${has.map((h) => (h ? 1 : 0)).join('')}`;
  const found = tables.get(key);
  if (found !== undefined) return found;
  const table = n.alloc(kind.tableSize);
  n.setU32(table, KIND_HEADER.structSize, kind.tableSize);
  n.setU32(table, KIND_HEADER.floorHash, kind.floorHash);
  if (kind.destroyOffset !== undefined) n.setPtr(table, kind.destroyOffset, kind.destroyShim!);
  for (const word of kind.words) n.setPtr(table, word.offset, BigInt(word.hash));
  kind.slots.forEach((slot, i) => {
    if (has[i]) n.setPtr(table, slot.offset, kind.shims[i]!);
  });
  tables.set(key, table);
  return table;
}

/** `target` as a `guatiao_object` of `kind`: held until its holder destroys it, or, lent, until `scope` closes. */
function serve(kind: KindImpl, target: object, scope?: Scope): RawObject {
  const table = tableFor(kind, target);
  const ctx = hold(target);
  if (scope !== undefined) scope.after(() => release(ctx));
  return { table, size: kind.tableSize, ctx };
}

/** The kind `what` names, or a `TypeError`. @internal */
export function asKind(what: unknown): KindImpl {
  if (what instanceof KindImpl) return what;
  if (isKindClass(what)) return describeClass(what as KindClass & { readonly name: string });
  throw new TypeError(`${String(what)} is not a kind: make one with kind() or kindsOf(), or a class extending Kind`);
}
