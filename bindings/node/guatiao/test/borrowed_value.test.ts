// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// `null` given for a value a slot borrows: a null value, and no value at
// all where the slot is nullable, both ways round.

import { describe, expect, it } from 'vitest';

import { Tag } from '../src/abi.js';
import { NullArgument, Ref, Registry, Value } from '../src/index.js';
import { generate } from '../src/generate.js';
import { type KindsDocument, describeKinds, kind, kindsOf, t } from '../src/kinds.js';
import { Provider, library } from '../src/provide.js';
import { libraryDir } from './setup.js';

/** The keeper kind, as `examples/keeper_library` declares it. */
const KEEPER: KindsDocument = {
  kinds: [
    {
      name: 'keeper',
      floor_hash: 2387063185,
      object: false,
      doc: 'Says which value it was lent for the call.',
      slots: [
        {
          name: 'keep',
          required: true,
          fallible: true,
          args: [{ name: 'value', type: 'value', pass: 'borrowed' }],
          answer: { type: 'text' },
          doc: 'What it was given, as text.',
        },
        {
          name: 'keep_if',
          required: true,
          fallible: true,
          args: [{ name: 'value', type: 'value', pass: 'borrowed', nullable: true }],
          answer: { type: 'text' },
          doc: 'What it was given, as text, or that it was given nothing.',
        },
      ],
    },
  ],
};

interface KeeperRemote {
  keep(value: unknown): string;
  keepIf(value: unknown): string;
}

const TAGS = Object.fromEntries(Object.entries(Tag).map(([name, n]) => [n, name.toLowerCase()]));
const says = (value: Ref): string => `${TAGS[value.tag]} ${JSON.stringify(value.toJS())}`;

function served(keeper: unknown, caller: unknown = keeper): { reg: Registry; remote: KeeperRemote } {
  class Says extends Provider {
    static override readonly kinds = [keeper as never];
    keep(value: Ref): string {
      return says(value);
    }
    keepIf(value: Ref | null): string {
      return value === null ? 'nothing' : says(value);
    }
  }
  const reg = new Registry('keeper', '0.1');
  reg.registerLibrary(library('says', '1.0', { providers: [Says] }));
  return { reg, remote: reg.bind('says_says', caller as never) as unknown as KeeperRemote };
}

describe('null given for a borrowed value', () => {
  it('is a null value where the slot takes a value', () => {
    const { reg, remote } = served(kindsOf(KEEPER).keeper);
    using _ = reg;
    expect(remote.keep(null)).toBe('null null');
    expect(remote.keep(undefined)).toBe('null null');
    expect(remote.keep(3)).toBe('number 3');
  });

  it('is no value at all where the slot is nullable, and Value.null() a null value', () => {
    const { reg, remote } = served(kindsOf(KEEPER).keeper);
    using _ = reg;
    expect(remote.keepIf(null)).toBe('nothing');
    expect(remote.keepIf(3)).toBe('number 3');
    using none = Value.null();
    expect(remote.keepIf(none)).toBe('null null');
  });

  it('is refused by a callee whose slot is not nullable when it comes as a null pointer', () => {
    const loose = structuredClone(KEEPER) as unknown as { kinds: { slots: { args: { nullable?: boolean }[] }[] }[] };
    loose.kinds[0]!.slots[0]!.args[0]!.nullable = true;
    const { reg, remote } = served(kindsOf(KEEPER).keeper, kindsOf(loose as unknown as KindsDocument).keeper);
    using _ = reg;
    expect(() => remote.keep(null)).toThrow(NullArgument);
    expect(() => remote.keep(null)).toThrow(/argument is null/);
  });

  it('is spelled t.nullable(t.value) in a kind, and read, described and generated as nullable', () => {
    const spelled = kind('keeper', {
      floorHash: 2387063185,
      methods: {
        keep: { args: [t.value], answer: t.text, required: true, fallible: true, argNames: ['value'], doc: 'What it was given, as text.' },
        keepIf: {
          args: [t.nullable(t.value)],
          answer: t.text,
          required: true,
          fallible: true,
          argNames: ['value'],
          doc: 'What it was given, as text, or that it was given nothing.',
        },
      },
    });
    const described = describeKinds([spelled]);
    expect(described.kinds[0]!.slots).toEqual(KEEPER.kinds[0]!.slots);
    expect(describeKinds([kindsOf(KEEPER).keeper!])).toEqual(KEEPER);
    const { reg, remote } = served(spelled);
    using _ = reg;
    expect([remote.keep(null), remote.keepIf(null)]).toEqual(['null null', 'nothing']);
    expect(() => t.nullable(t.map as never)).toThrow(/t\.nullable takes t\.value/);
    const { dts } = generate(KEEPER);
    expect(dts).toContain('  keep(value: g.Ref): string;');
    expect(dts).toContain('  keepIf(value: g.Ref | null): string;');
  });
});

describe('a Rust provider', () => {
  it('reads null for an Option<i64> as None, and no value for an Option<&Value> as None', (ctx) => {
    using reg = new Registry('keeper-rust', '0.1');
    reg.scanDir(libraryDir(), { rules: 'kind=keeper' });
    if (reg.providers('keeper').length === 0) return ctx.skip('keeper_library is not built');
    const carried = reg.kindDescriptions('keeper_library_keeps')!;
    // The same slots; the hash is the one the library carries.
    expect({ ...carried.kinds[0], floor_hash: 0 }).toEqual({ ...KEEPER.kinds[0], floor_hash: 0 });
    const keeper = reg.bind('keeper_library_keeps', kindsOf(carried).keeper!) as unknown as KeeperRemote;
    expect(keeper.keep(null)).toBe('none');
    expect(keeper.keep(7)).toBe('number 7');
    expect(keeper.keepIf(null)).toBe('nothing');
    expect(keeper.keepIf(7)).toBe('number 7');
    using none = Value.null();
    expect(keeper.keepIf(none)).toBe('null');
  });
});
