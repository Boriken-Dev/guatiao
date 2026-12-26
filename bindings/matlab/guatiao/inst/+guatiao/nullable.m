% This Source Code Form is subject to the terms of the Mozilla Public
% License, v. 2.0. If a copy of the MPL was not distributed with this
% file, You can obtain one at https://mozilla.org/MPL/2.0/.

function s = nullable(shape)
% A borrowed 'value' that may be no value at all: [] given is a null
% pointer, and a method receives [] for one; a null value there is
% guatiao.Value([]). A 'value' given [] is a null value.
  if ~ischar(shape) || ~strcmp(shape, 'value')
    error('guatiao:BadValue', 'guatiao.nullable takes ''value'', a borrowed value');
  end
  s = struct('wrap', 'nullable', 'shape', shape);
end
