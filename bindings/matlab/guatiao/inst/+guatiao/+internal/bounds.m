% This Source Code Form is subject to the terms of the Mozilla Public
% License, v. 2.0. If a copy of the MPL was not distributed with this
% file, You can obtain one at https://mozilla.org/MPL/2.0/.

function b = bounds(found)
% The {key, by} maps the library wrote, as a struct array; `by` is []
% where the library left it out.
  b = struct('key', {}, 'by', {});
  for k = 1:numel(found)
    one = found{k};
    b(k).key = one.key;
    if isfield(one, 'by')
      b(k).by = one.by;
    else
      b(k).by = [];
    end
  end
end
