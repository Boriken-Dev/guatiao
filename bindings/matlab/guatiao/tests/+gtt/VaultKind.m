% This Source Code Form is subject to the terms of the Mozilla Public
% License, v. 2.0. If a copy of the MPL was not distributed with this
% file, You can obtain one at https://mozilla.org/MPL/2.0/.

classdef VaultKind < guatiao.Kind
% Vault kind with sensitive slots for testing.
  properties (Constant, Hidden)
    VaultKindKind = guatiao.Kind.describe('matlab_vault', 1835814789, ...
      guatiao.slot('read', {'key', 'string'}, 'Returns', 'value', 'Required', true, 'Fallible', true, 'Sensitive', true), ...
      guatiao.slot('every', {}, 'Returns', 'map', 'Required', true, 'Fallible', true, 'Sensitive', true), ...
      guatiao.slot('pin', {}, 'Returns', 'string', 'Required', true, 'Sensitive', true), ...
      guatiao.slot('label', {}, 'Returns', 'string', 'Required', true), ...
      guatiao.slot('touch', {'map', guatiao.lent('map')}, 'Required', true), ...
      guatiao.slot('keep', {'value', guatiao.taken('value')}, 'Required', true))
  end

  methods
    function out = read(self, key), out = self.call('read', key); end
    function out = every(self), out = self.call('every'); end
    function out = pin(self), out = self.call('pin'); end
    function out = label(self), out = self.call('label'); end
    function touch(self, map), self.call('touch', map); end
    function keep(self, value), self.call('keep', value); end
  end
end
