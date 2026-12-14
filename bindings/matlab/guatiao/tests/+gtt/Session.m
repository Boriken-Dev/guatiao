% This Source Code Form is subject to the terms of the Mozilla Public
% License, v. 2.0. If a copy of the MPL was not distributed with this
% file, You can obtain one at https://mozilla.org/MPL/2.0/.

classdef Session < guatiao.Kind
% A test object kind whose slots are named as an agent's are: a slot named
% close beside the remote's own destroy().
  properties (Constant, Hidden)
    SessionKind = guatiao.Kind.describe('session', 11, ...
      guatiao.slot('session_id', {}, 'Returns', 'string', 'Required', true), ...
      guatiao.slot('close', {}, 'Required', true), 'Object', true)
  end
  methods
    function out = session_id(self)
      out = self.call('session_id');
    end
    function close(self)
      self.call('close');
    end
  end
end
