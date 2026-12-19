% This Source Code Form is subject to the terms of the Mozilla Public
% License, v. 2.0. If a copy of the MPL was not distributed with this
% file, You can obtain one at https://mozilla.org/MPL/2.0/.

function v = unredact(schema, submitted, stored, placeholder, varargin)
% A new guatiao.Value: `submitted` with the secrets a form left untouched
% put back from `stored`, the write-back half of guatiao.redact. Every
% secret position (exactly those guatiao.redact replaces, and whatever the
% schema does not describe) holding `placeholder` (default '[redacted]')
% takes the value at the same position in `stored`; a secret holding
% anything else is kept as typed, and everything else is kept as submitted.
% Positions pair by key, by list index and by the arm a variant selects.
% Local $refs are followed. Option 'Alloc': an allocator.
  if nargin < 4 || isempty(placeholder)
    placeholder = '[redacted]';
  end
  alloc = guatiao.internal.option(varargin, 'Alloc', []);
  v = guatiao.Value.adopt(guatiao_mex('unredact', schema, submitted, stored, placeholder, guatiao.internal.alloc_id(alloc)));
end
