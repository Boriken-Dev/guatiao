% This Source Code Form is subject to the terms of the Mozilla Public
% License, v. 2.0. If a copy of the MPL was not distributed with this
% file, You can obtain one at https://mozilla.org/MPL/2.0/.

function [v, refused] = unredact(schema, submitted, stored, placeholder, varargin)
% A new guatiao.Value: `submitted` with the secrets a form left untouched
% put back from `stored`, the write-back half of guatiao.redact.
%
%   v = guatiao.unredact(schema, submitted, stored)
%   [v, refused] = guatiao.unredact(schema, submitted, stored)   % no error: v is []
%
% A schema with no `x-destination` protects nothing: whoever may submit the
% form sends the stored password to a host of their choosing. Mark each
% host, port and address `x-destination`: true ('origin' for a URL whose
% path may change).
%
% Every secret position (exactly those guatiao.redact replaces, and
% whatever the schema does not describe) holding `placeholder` (default
% '[redacted]') takes the value at the same position in `stored`; a secret
% holding anything else is kept as typed, and everything else is kept as
% submitted. Local $refs are followed. Positions pair by key and by the arm
% a variant selects, a list's elements by the field marked `x-identity`.
% With no such field they pair by content: an element as redaction shows it,
% so no secret counts, an undeclared key not counting, and a declared key
% left out, null or empty, or holding its default being one and the same. A
% content one element of each list has pairs them wherever they stand; one
% several have pairs each with its own place, only when those places are the
% same in both lists, not counting an added one that holds no placeholder;
% then one element left over on each side, at one place,
% pairs. Anything else pairs with nothing and is refused: two entries edited
% in one call, or one moved and edited. Option 'Alloc': an allocator.
%
% A placeholder bound by a destination that changed, or with nothing stored
% for it, raises guatiao:BadValue:secrets, its message naming every secret
% to type again and never a value; with two outputs it answers them instead,
% as guatiao.destinations_changed does.
  if nargin < 4 || isempty(placeholder)
    placeholder = '[redacted]';
  end
  alloc = guatiao.internal.option(varargin, 'Alloc', []);
  [id, found] = guatiao_mex('unredact', schema, submitted, stored, placeholder, guatiao.internal.alloc_id(alloc));
  refused = guatiao.internal.bounds(found);
  if ~isempty(id)
    v = guatiao.Value.adopt(id);
    return
  end
  if nargout < 2
    words = cell(1, numel(refused));
    for k = 1:numel(refused)
      if ischar(refused(k).by)
        words{k} = sprintf('''%s'' (''%s'' changed)', refused(k).key, refused(k).by);
      else
        words{k} = sprintf('''%s'' (nothing is stored for it)', refused(k).key);
      end
    end
    error('guatiao:BadValue:secrets', '%s', ['these secrets have to be typed again: ' strjoin(words, ', ')]);
  end
  v = [];
end
