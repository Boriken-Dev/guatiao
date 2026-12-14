% This Source Code Form is subject to the terms of the Mozilla Public
% License, v. 2.0. If a copy of the MPL was not distributed with this
% file, You can obtain one at https://mozilla.org/MPL/2.0/.

function v = weakened(schema, config, varargin)
% A new guatiao.Value listing the settings `config` gives that the schema
% marks x-weakens: one struct(path, key, text) each, in the order of the
% path segments (key in the path grammar, text what the setting gives
% up). WrongKind for a schema that is not a map. Option 'Alloc': an
% allocator.
  alloc = guatiao.internal.option(varargin, 'Alloc', []);
  v = guatiao.Value.adopt(guatiao_mex('weakened', schema, config, guatiao.internal.alloc_id(alloc)));
end
