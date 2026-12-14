% This Source Code Form is subject to the terms of the Mozilla Public
% License, v. 2.0. If a copy of the MPL was not distributed with this
% file, You can obtain one at https://mozilla.org/MPL/2.0/.

classdef Talk < gtt.Session
% A session: close ends its conversation, destroy is the hook a host's
% destroy() reaches. Both are counted in GTT_TALK.
  methods
    function out = session_id(self)
      out = 'abc-1';
    end
    function close(self)
      global GTT_TALK
      GTT_TALK.closed = GTT_TALK.closed + 1;
    end
    function destroy(self)
      global GTT_TALK
      GTT_TALK.destroyed = GTT_TALK.destroyed + 1;
    end
  end
end
