// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// A library written in TypeScript asks the host that loaded it for
// providers, from a slot: it lists the providers of a kind, finds one by
// key, binds it and calls it. The host here is a Registry holding the Rust
// greeter and the library under test.

import { describe, expect, it } from 'vitest';

import { Busy, NotFound, Registry } from '../src/index.js';
import { HostServices, bind, get, providers } from '../src/host.js';
import { Provider, library } from '../src/provide.js';
import { Greeter } from '../../../../examples/greeter_kind/node/greeter_kind.js';
import { libraryDir } from './setup.js';

/** Answers `command:argument`, each by asking the host. */
class Asker extends Provider implements Greeter {
  static override readonly kinds = [Greeter];
  greet(name: string): { greeting: string } {
    const [command, ...rest] = name.split(':');
    const argument = rest.join(':');
    switch (command) {
      case 'peer': {
        for (const view of providers(Greeter)) {
          if (view.key !== 'hostprobe_asker' && view.available()) {
            using answer = bind(view, Greeter).greet(argument);
            return { greeting: `via ${(answer.toJS() as { greeting: string }).greeting}` };
          }
        }
        throw new NotFound('no other greeter is available');
      }
      case 'count':
        return { greeting: String(providers(argument).length) };
      case 'keys':
        return { greeting: providers(argument).map((view) => view.key).join(',') };
      case 'get':
        return { greeting: get(argument).key };
      default:
        throw new NotFound(`no command ${command}`);
    }
  }
}

function host(): { reg: Registry; asker: ReturnType<Registry['bind']> & Greeter } {
  const reg = new Registry('node-host-services', '0.1');
  reg.scanDir(libraryDir(), { rules: 'kind=greeter' });
  reg.registerLibrary(library('hostprobe', '1.0', { providers: [Asker] }));
  return { reg, asker: reg.bind('hostprobe_asker', Greeter) as never };
}

describe('a slot asks its host for providers', () => {
  it('finds, binds and calls a provider of the host', () => {
    const { reg, asker } = host();
    using _reg = reg;
    using answer = asker.greet('peer:ana') as never as { toJS(): { greeting: string }; [Symbol.dispose](): void };
    expect(answer.toJS()).toEqual({ greeting: 'via hello, ana' });
  });

  it('lists by kind, and a kind nobody serves lists nothing', () => {
    const { reg, asker } = host();
    using _reg = reg;
    const say = (command: string): string => {
      using answer = asker.greet(command) as never as { toJS(): { greeting: string }; [Symbol.dispose](): void };
      return answer.toJS().greeting;
    };
    expect(Number(say('count:greeter'))).toBeGreaterThanOrEqual(2);
    expect(say('keys:greeter').split(',')).toContain('derived_greeter_hello');
    expect(say('count:nobody-serves-this')).toBe('0');
    expect(say('keys:nobody-serves-this')).toBe('');
    expect(say('get:derived_greeter_hello')).toBe('derived_greeter_hello');
  });

  it('refuses an unknown key as NotFound', () => {
    const { reg, asker } = host();
    using _reg = reg;
    expect(() => asker.greet('get:nothing_filed_here')).toThrow(NotFound);
  });

  it('is refused from code no host loaded as a library', () => {
    expect(() => providers('greeter')).toThrow(/no host loaded/);
  });
});

describe('a view over a host in hand', () => {
  it('says what the provider declares, and holds its library until collected', () => {
    using reg = new Registry('node-host-views', '0.1');
    reg.scanDir(libraryDir(), { rules: 'kind=greeter' });
    const services = new HostServices(reg.host());
    const view = services.get('derived_greeter_hello');
    expect(view.key).toBe('derived_greeter_hello');
    expect(view.kinds).toContain('greeter');
    expect(view.serves(Greeter)).toBe(true);
    expect(view.serves('nothing-of-the-kind')).toBe(false);
    expect(view.available()).toBe(true);
    expect(view.whyNot()).toBeUndefined();
    expect(services.list('nobody-serves-this')).toEqual([]);
    expect(() => services.get('nothing_filed_here')).toThrow(NotFound);
    const remote = services.bind(view, Greeter);
    using answer = remote.greet('bo');
    expect(answer.toJS()).toEqual({ greeting: 'hello, bo' });
    const libraries = reg.libraries() as { key: string }[];
    const key = libraries.map((l) => l.key).find((k) => k.includes('derived_greeter'))!;
    expect(() => reg.unload(key)).toThrow(Busy);
  });
});
