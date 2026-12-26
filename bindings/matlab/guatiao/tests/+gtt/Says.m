% This Source Code Form is subject to the terms of the Mozilla Public
% License, v. 2.0. If a copy of the MPL was not distributed with this
% file, You can obtain one at https://mozilla.org/MPL/2.0/.

classdef Says < gtt.Holding
% Says which value it was lent: "null", "number N", or "nothing" when
% keep_if was given no value at all.
  methods
    function out = keep(~, value)
      out = gtt.Says.said(value);
    end
    function out = keep_if(~, value)
      if isempty(value)
        out = 'nothing';
      else
        out = gtt.Says.said(value);
      end
    end
  end
  methods (Static)
    function out = said(value)
      if value.isnull()
        out = 'null';
      else
        out = sprintf('number %d', value.data());
      end
    end
  end
end
