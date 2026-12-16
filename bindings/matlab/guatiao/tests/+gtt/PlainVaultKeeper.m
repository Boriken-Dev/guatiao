% This Source Code Form is subject to the terms of the Mozilla Public
% License, v. 2.0. If a copy of the MPL was not distributed with this
% file, You can obtain one at https://mozilla.org/MPL/2.0/.

classdef PlainVaultKeeper < gtt.PlainVaultKind
% Test provider serving PlainVaultKind slots from M (none sensitive).
  methods
    function out = read(self, key) %#ok<INUSL>
      out = struct('key', key, 'token', 'open-123');
    end

    function out = every(self) %#ok<MANU>
      out = struct('a', 'p1');
    end

    function out = pin(self) %#ok<MANU>
      out = '0000';
    end

    function out = label(self) %#ok<MANU>
      out = 'plain';
    end

    function touch(self, map) %#ok<INUSD>
    end

    function keep(self, value) %#ok<INUSL>
      value.close();
    end
  end
end
