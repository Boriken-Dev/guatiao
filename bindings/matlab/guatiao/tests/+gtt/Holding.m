% This Source Code Form is subject to the terms of the Mozilla Public
% License, v. 2.0. If a copy of the MPL was not distributed with this
% file, You can obtain one at https://mozilla.org/MPL/2.0/.

classdef Holding < guatiao.Kind
% A test kind: the keeper kind, a value borrowed by keep and a value that
% may be no value at all by keep_if.
  properties (Constant, Hidden)
    HoldingKind = guatiao.Kind.describe('keeper', 2387063185, ...
      guatiao.slot('keep', {'value', 'value'}, 'Returns', 'string', 'Required', true, 'Fallible', true), ...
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
