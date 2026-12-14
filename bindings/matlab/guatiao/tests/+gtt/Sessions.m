% This Source Code Form is subject to the terms of the Mozilla Public
% License, v. 2.0. If a copy of the MPL was not distributed with this
% file, You can obtain one at https://mozilla.org/MPL/2.0/.

classdef Sessions < guatiao.Kind
% A test kind opening sessions.
  properties (Constant, Hidden)
    SessionsKind = guatiao.Kind.describe('sessions', 12, ...
      guatiao.slot('open', {}, 'Returns', 'gtt.Session', 'Required', true, 'Fallible', true))
  end
  methods
    function out = open(self)
      out = self.call('open');
    end
  end
end
