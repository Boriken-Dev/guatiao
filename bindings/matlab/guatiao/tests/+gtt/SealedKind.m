% This Source Code Form is subject to the terms of the Mozilla Public
% License, v. 2.0. If a copy of the MPL was not distributed with this
% file, You can obtain one at https://mozilla.org/MPL/2.0/.

classdef SealedKind < guatiao.Kind
% Two slots taking the same arguments, one sensitive, and one reporting what the provider saw.
  properties (Constant, Hidden)
    SealedKindKind = guatiao.Kind.describe('matlab_sealed', 4242, ...
      guatiao.slot('seal', {'key', 'string', 'blob', 'bytes', 'tree', 'value', 'map', 'map', 'items', 'list'}, ...
                   'Returns', 'string', 'Required', true, 'Fallible', true, 'Sensitive', true), ...
      guatiao.slot('open', {'key', 'string', 'blob', 'bytes', 'tree', 'value', 'map', 'map', 'items', 'list'}, ...
                   'Returns', 'string', 'Required', true, 'Fallible', true), ...
      guatiao.slot('seen', {}, 'Returns', 'string', 'Required', true))
  end

  methods
    function out = seal(self, key, blob, tree, map, items), out = self.call('seal', key, blob, tree, map, items); end
    function out = open(self, key, blob, tree, map, items), out = self.call('open', key, blob, tree, map, items); end
    function out = seen(self), out = self.call('seen'); end
  end
end
