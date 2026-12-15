// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/**
 * A registry's verified loading (`guatiao_registry_set_verify`): every
 * file the registry opens is shown to the host's check, as the exact bytes
 * that will be mapped or interpreted, before any of it runs.
 *
 * @module
 */

import { CHECKED, SIZE, Status, VERIFY, WORD } from './abi.js';
import { BadValue, raiseForStatus } from './errors.js';
import { inCall, refuseInsideACall, statusOf, writeErr } from './kinds.js';
import * as n from './native.js';

/** Why a file is shown to the check. */
export type Role = 'library' | 'source' | 'import' | 'file';

/** Where the checked bytes are mapped from: the file itself, held; or a copy kept in `dir`. */
export type Placement = 'held' | 'copy';

/** What a load may do without rather than refuse; a load that did says so in its report's `allowances`. */
export type Allowance = 'sharedCopyDir' | 'unheld' | 'copyByPath' | 'changedDeclaration';

/** What a check is shown, valid for the call: the file, exactly the bytes mapped or interpreted, and their SHA-256. */
export interface Checked {
  readonly role: Role;
  readonly path: string;
  readonly data: Uint8Array;
  readonly sha256: Uint8Array;
  /** `"sha256:"` and the hex of `sha256`, as a load report names it. */
  readonly digest: string;
}

/**
 * The host's check: returning `true` accepts the file; any other answer
 * (`false`, nothing, `null`, a number, a string) refuses it, naming what it
 * answered, and so does throwing; nothing of a refused file is mapped or
 * run. A thrown `GuatiaoError` keeps its status; anything else is
 * `CheckRefused` with its words. It runs on the host's thread while the
 * registry loads (a file a JavaScript, Lua or Rhai source reads on its
 * engine's own thread is refused, "own thread", before the check is
 * called), and a call it makes on that registry is answered `Busy`.
 */
export type Check = (file: Checked) => boolean;

export interface VerifyOptions {
  /** Where the checked bytes are mapped from; `'held'` unless named. */
  placement?: Placement;
  /** The allowances a load may use rather than refuse. */
  allow?: readonly Allowance[];
  /** The copy directory, for `'copy'`. */
  dir?: string;
}

const ROLES: readonly Role[] = ['library', 'source', 'import', 'file'];
const PLACEMENTS: Readonly<Record<Placement, number>> = { held: 0, copy: 1 };
const ALLOW: Readonly<Record<Allowance, number>> = { sharedCopyDir: 1, unheld: 2, copyByPath: 4, changedDeclaration: 8 };

let live = 0;

/** @internal How many settings still hold their callbacks: one per registry until it is released. */
export function verifyStatesLive(): number {
  return live;
}

/** What a check answered, as words. */
function describeAnswer(answer: unknown): string {
  if (answer === undefined) return 'nothing (undefined)';
  if (typeof answer === 'string') return `the string ${JSON.stringify(answer)}`;
  if (typeof answer === 'object' && answer !== null) return `an object (${answer.constructor?.name ?? 'Object'})`;
  return String(answer);
}

/** `GUATIAO_VERIFY_SAME_THREAD`: koffi marshals a call from another thread to the event loop the host is blocked on. */
const SAME_THREAD = 1;

const hex = (bytes: Uint8Array): string => Array.from(bytes, (b) => b.toString(16).padStart(2, '0')).join('');

/**
 * Sets (or, with `null`, clears) `registry`'s check. The callbacks are
 * registered with koffi for as long as the core keeps the setting, and
 * unregistered after it releases it.
 *
 * @internal
 */
export function setVerify(registry: bigint, check: Check | null, options: VerifyOptions): void {
  const core = n.core().fn.guatiao_registry_set_verify!;
  if (check === null) {
    raiseForStatus(core(registry, null) as number);
    return;
  }
  if (typeof check !== 'function') throw new TypeError('a check is a function');
  const placement = PLACEMENTS[options.placement ?? 'held'];
  if (placement === undefined) throw new BadValue(`no placement ${String(options.placement)}: 'held' or 'copy'`);
  let allow = 0;
  for (const allowance of options.allow ?? []) {
    const bit = ALLOW[allowance];
    if (bit === undefined) throw new BadValue(`no allowance ${String(allowance)}`);
    allow |= bit;
  }
  // koffi cannot register a callback from inside one.
  refuseInsideACall('a verified loading');
  const k = n.koffi();
  const checkProto = k.pointer(k.proto('uint32_t', ['void *', 'void *', 'void *']));
  const releaseProto = k.pointer(k.proto('void', ['void *']));

  const run = (_ctx: unknown, checked: bigint | null, err: bigint | null): number => {
    try {
      if (!checked) return Status.ERR_NULL;
      const c = BigInt(checked);
      const role = ROLES[n.u32(c, CHECKED.role)];
      if (role === undefined) throw new RangeError('the core showed a role this binding does not know');
      const len = n.size(c, CHECKED.len);
      const data = len === 0 ? new Uint8Array(0) : n.bytesAt(n.ptrAt(c, CHECKED.bytes), len);
      const sha256 = n.bytesAt(n.ptrAt(c, CHECKED.sha256), 32);
      const path = n.textAt(n.ptrAt(c, CHECKED.path), n.size(c, CHECKED.path + WORD));
      const answer = inCall(() => check({ role, path, data, sha256, digest: `sha256:${hex(sha256)}` }));
      if (answer !== true) {
        writeErr(err, Status.ERR_REFUSED, `the host's check answered ${describeAnswer(answer)}, not true`);
        return Status.ERR_REFUSED;
      }
      return Status.OK;
    } catch (e) {
      let [status, words] = statusOf(e);
      if (status === Status.ERR_INTERNAL) {
        status = Status.ERR_REFUSED;
        words = e instanceof Error ? e.message : String(e);
      }
      writeErr(err, status, words);
      return status;
    }
  };
  let registered: unknown[] = [];
  const release = (): void => {
    live -= 1;
    // Not inside the call that is running: unregister once it returns.
    const gone = registered;
    registered = [];
    setImmediate(() => {
      for (const callback of gone) k.unregister(callback as never);
    });
  };
  const checkFn = k.register(run, checkProto as never);
  const releaseFn = k.register(release, releaseProto as never);
  registered = [checkFn, releaseFn];

  const setting = n.alloc(SIZE.verify);
  try {
    n.zero(setting, SIZE.verify);
    n.setU32(setting, VERIFY.structSize, SIZE.verify);
    n.setU32(setting, VERIFY.placement, placement);
    n.setU32(setting, VERIFY.allow, allow);
    n.setU32(setting, VERIFY.flags, SAME_THREAD);
    // The core copies `dir` while the call runs.
    const dir = n.encode(options.dir ?? '');
    const dirAt = n.alloc(Math.max(1, dir.length));
    try {
      n.write(dirAt, dir);
      n.setPtr(setting, VERIFY.dir, dir.length === 0 ? null : dirAt);
      n.setSize(setting, VERIFY.dir + WORD, dir.length);
      n.setPtr(setting, VERIFY.check, checkFn as bigint);
      n.setPtr(setting, VERIFY.release, releaseFn as bigint);
      live += 1;
      const status = core(registry, setting) as number;
      if (status !== Status.OK) {
        // Nothing was kept and nothing released: the callbacks go now.
        live -= 1;
        k.unregister(checkFn as never);
        k.unregister(releaseFn as never);
        registered = [];
      }
      raiseForStatus(status);
    } finally {
      n.release(dirAt);
    }
  } finally {
    n.release(setting);
  }
}
