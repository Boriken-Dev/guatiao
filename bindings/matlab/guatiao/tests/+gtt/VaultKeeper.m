% This Source Code Form is subject to the terms of the Mozilla Public
% License, v. 2.0. If a copy of the MPL was not distributed with this
% file, You can obtain one at https://mozilla.org/MPL/2.0/.

classdef VaultKeeper < gtt.VaultKind
% Test provider serving VaultKind slots from M.
  properties
    PinAsValue = false
    TouchedSecret = false
    TouchedBytes = ''
    KeptText = ''
  end

  methods
    function out = read(self, key) %#ok<INUSL>
      if strcmp(key, 'missing')
        error('guatiao:NotFound', 'no such secret');
      end
      if strcmp(key, 'raw')
        out = guatiao.Value('raw-secret-from-keeper', 'Alloc', guatiao.wiping_alloc());
      elseif strcmp(key, 'plain')
        out = 'plain-text-secret';
      else
        out = struct('key', key, 'token', 'abc-123');
      end
    end

    function out = every(self) %#ok<MANU>
      out = struct('a', 's1', 'b', 's2');
    end

    function out = pin(self)
      if self.PinAsValue
        out = guatiao.Value('7788', 'Alloc', guatiao.wiping_alloc());
      else
        out = '4291';
      end
    end

    function out = label(self) %#ok<MANU>
      out = 'keeper';
    end

    function touch(self, map)
      self.TouchedSecret = map.is_sensitive();
      if map.has('secret')
        self.TouchedBytes = map.at('secret').reveal(@(b) b.char());
      end
      if map.has('refuse_wipe')
        map.wipe();
      end
    end

    function keep(self, value)
      if value.has('secret')
        self.KeptText = value.at('secret').reveal(@(b) b.char());
      elseif strcmp(value.tag(), 'string')
        self.KeptText = value.reveal(@(b) b.char());
      end
      value.close();
    end
  end
end
