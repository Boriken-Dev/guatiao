% This Source Code Form is subject to the terms of the Mozilla Public
% License, v. 2.0. If a copy of the MPL was not distributed with this
% file, You can obtain one at https://mozilla.org/MPL/2.0/.

classdef RevealedBytes < handle
% A read-only view over a revealed string, number or bytes node, valid only
% while the callback passed to Tree.reveal runs. Reading after reveal
% returns raises guatiao:Gone:closed.
%
% Reading: length, at(idx), bytes, uint8, char, is_open

  properties (Access = private)
    OwnerId = 0
    Open = false
    Path = {}
  end

  methods (Hidden)
    function self = RevealedBytes(owner_id, path)
      self.OwnerId = owner_id;
      self.Open = true;
      self.Path = path;
    end

    function release_view(self)
      self.Open = false;
    end
  end

  methods (Access = private)
    function check_open(self)
      if ~self.Open
        error('guatiao:Gone:closed', 'the revealed view has been released');
      end
    end
  end

  methods
    function u = bytes(self)
    % A uint8 row vector holding the revealed node's bytes.
      self.check_open();
      u = guatiao_mex('reveal_read', self.OwnerId, self.Path);
    end

    function n = length(self)
    % Number of bytes in the revealed node.
      n = double(numel(self.bytes()));
    end

    function b = at(self, idx)
    % The idx-th byte (1-based) of the revealed node, as uint8.
      u = self.bytes();
      if ~isscalar(idx) || ~isnumeric(idx) || idx < 1 || idx > numel(u) || floor(idx) ~= idx
        error('guatiao:BadValue', 'index %g out of range for revealed view of %d bytes', ...
              double(idx), numel(u));
      end
      b = u(idx);
    end

    function u = uint8(self)
    % Alias for bytes().
      u = self.bytes();
    end

    function s = char(self)
    % UTF-8 text of a revealed string or number node.
      self.check_open();
      s = guatiao_mex('reveal_text', self.OwnerId, self.Path);
    end

    function tf = is_open(self)
    % Whether this revealed view is still active.
      tf = self.Open;
    end

    function disp(self)
      if ~self.Open
        fprintf('  guatiao RevealedBytes (released)\n');
      else
        try
          n = self.length();
          fprintf('  guatiao RevealedBytes (%d bytes)\n', n);
        catch e
          fprintf('  guatiao RevealedBytes: %s\n', e.message);
        end
      end
    end
  end
end
