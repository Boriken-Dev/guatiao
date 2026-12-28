// Generated from src/tape.ts by `npm run web`: do not edit.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
/** How deep containers nest: what every walk in the library follows. */
export declare const MAX_DEPTH = 128;
/** How `wireToJS` and `toJS` read numbers and maps. */
export interface ReadOptions {
    /**
     * `'auto'` (the default): a `number` for a fraction or an exponent, and
     * for an integer a `number` when it is safe and a `bigint` when it is
     * not. `'bigint'`: a `bigint` for every integer. `'text'`: the exact
     * text, always.
     */
    numbers?: 'auto' | 'bigint' | 'text';
    /** `'object'` (the default) reads a map as a plain object, `'map'` as a `Map`. */
    maps?: 'object' | 'map';
}
/** {@link ReadOptions}, and whether to read as strictly as bytes from a peer need. */
export interface TapeReadOptions extends ReadOptions {
    strict?: boolean;
}
/**
 * Writes `text` into `into` at `at` a byte per UTF-16 unit and answers
 * true when every unit is ASCII; answers false, having written nothing,
 * otherwise. Room for `text.length` bytes is there.
 */
export type CopyAscii = (text: string, into: Uint8Array, at: number) => boolean;
/** What a writer is told beyond plain data. */
export interface WriteOptions {
    /** The wire bytes of an object plain data does not cover, or `undefined`. */
    embed?: (value: object) => Uint8Array | undefined;
    /** A faster copy of long ASCII text than `TextEncoder.encodeInto`, where there is one. */
    copyAscii?: CopyAscii;
}
/**
 * Bytes that are not one value, or data nested past {@link MAX_DEPTH}. A
 * refusal of bytes names the byte it went wrong at (`... at N`).
 */
export declare class TapeError extends Error {
    constructor(message: string);
}
/** A number's text read as `ReadOptions.numbers` says. */
export declare function readNumber(text: string, numbers: ReadOptions['numbers']): number | bigint | string;
/** The text a JS number or bigint is written as. */
export declare function numberTextFor(value: number | bigint): string;
/** Whether `value` is an object literal, not an instance of a class. */
export declare function isPlainObject(value: object): value is Record<string, unknown>;
/** A byte view's bytes, without copying; `undefined` for anything else. */
export declare function asBytes(value: unknown): Uint8Array | undefined;
/** Defined, not assigned: a key named `__proto__` is data here. */
export declare function define(target: Record<string, unknown>, key: string, value: unknown): void;
/**
 * The plain data wire bytes hold: absent is `undefined`, numbers as
 * `options.numbers` says, bytes a `Uint8Array` copy, maps as
 * `options.maps` says (a key named `__proto__` is data). Throws
 * {@link TapeError} for bytes that are not one value (see the module's
 * note on what is checked, and what `strict` adds).
 */
export declare function wireToJS(data: Uint8Array, options?: TapeReadOptions): unknown;
/** Wire bytes being written, in a buffer that grows as needed. */
export declare class TapeWriter {
    private buf;
    private len;
    private readonly embed;
    private readonly copyAscii;
    constructor(options?: WriteOptions);
    private room;
    byte(b: number): void;
    /** An unsigned LEB128 of a count: a safe, non-negative integer. */
    leb(n: number): void;
    /** `data` as it is, with no length in front. */
    raw(data: Uint8Array): void;
    /** `data` behind its LEB128 length. */
    bytes(data: Uint8Array): void;
    /** `text` as its LEB128 length and UTF-8 bytes; a lone surrogate is a `TypeError`. */
    text(text: string): void;
    /**
     * `value` as plain data: `undefined` is absent, then `null`, booleans,
     * finite numbers and bigints (as their text), strings, byte views,
     * arrays, `Map`s with string keys and plain objects, else what `embed`
     * answers. `TypeError` for anything else (a cycle included), `RangeError`
     * for a number that is not finite, {@link TapeError} past
     * {@link MAX_DEPTH}.
     */
    value(value: unknown): void;
    /** What was written; a view of the buffer. */
    done(): Uint8Array;
    private write;
}
/** The wire bytes of `value` (see {@link TapeWriter.value}). */
export declare function jsToWire(value: unknown, options?: WriteOptions): Uint8Array;
