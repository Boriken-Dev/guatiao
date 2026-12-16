% This Source Code Form is subject to the terms of the Mozilla Public
% License, v. 2.0. If a copy of the MPL was not distributed with this
% file, You can obtain one at https://mozilla.org/MPL/2.0/.

classdef SealedKeeper < gtt.SealedKind
% Serves SealedKind: records whether each tree argument lives in the wiping allocator, and refuses 'refuse'.
  properties
    Seen = ''
  end

  methods
    function out = seal(self, key, blob, tree, map, items)
      out = self.record(key, blob, tree, map, items);
    end

    function out = open(self, key, blob, tree, map, items)
      out = self.record(key, blob, tree, map, items);
    end

    function out = seen(self)
      out = self.Seen;
    end

    function out = record(self, key, blob, tree, map, items)
      self.Seen = sprintf('%d%d%d', tree.is_sensitive(), map.is_sensitive(), items.is_sensitive());
      if numel(blob) ~= 3
        error('guatiao:BadValue', 'the blob arrived with %d bytes', numel(blob));
      end
      if strcmp(key, 'refuse')
        error('guatiao:NotFound', 'the-vault-words');
      end
      out = 'sealed';
    end
  end
end
