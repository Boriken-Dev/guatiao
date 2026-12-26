% This Source Code Form is subject to the terms of the Mozilla Public
% License, v. 2.0. If a copy of the MPL was not distributed with this
% file, You can obtain one at https://mozilla.org/MPL/2.0/.

classdef LooseHolding < guatiao.Kind
% The keeper kind taken with keep nullable too: its [] is a null pointer,
% which a keep that is not nullable refuses.
  properties (Constant, Hidden)
    LooseHoldingKind = guatiao.Kind.describe('keeper', 2387063185, ...
      guatiao.slot('keep', {'value', guatiao.nullable('value')}, 'Returns', 'string', 'Required', true, 'Fallible', true), ...
      guatiao.slot('keep_if', {'value', guatiao.nullable('value')}, 'Returns', 'string', 'Required', true, 'Fallible', true))
  end
  methods
    function out = keep(self, value)
      out = self.call('keep', value);
    end
    function out = keep_if(self, value)
      out = self.call('keep_if', value);
    end
  end
end
