% This Source Code Form is subject to the terms of the Mozilla Public
% License, v. 2.0. If a copy of the MPL was not distributed with this
% file, You can obtain one at https://mozilla.org/MPL/2.0/.

classdef Opener < gtt.Sessions
% Opens a Talk.
  methods
    function out = open(self)
      out = gtt.Talk();
    end
  end
end
