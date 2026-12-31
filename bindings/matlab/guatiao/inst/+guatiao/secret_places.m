% This Source Code Form is subject to the terms of the Mozilla Public
% License, v. 2.0. If a copy of the MPL was not distributed with this
% file, You can obtain one at https://mozilla.org/MPL/2.0/.

function places = secret_places(schema, value)
% Where the secrets of value stand: every place guatiao.redact replaces, as a
% struct array in the document's order, for a host that keeps secrets apart
% from its settings.
%
%   places(k).key        the place's path, 'relays[0].key', or '' for the
%                        whole value
%   places(k).declared   true where the schema marks a secret, false where
%                        nothing describes the value
%
% Paths are guatiao's own, their list indexes from 0. A value nothing
% describes is an undeclared key, a value no arm takes, or a map or a list
% where a scalar is named; the host may decide it by a rule of its own. A
% place is listed whatever it holds, a null included, and a secret that is a
% map or a list is one place. No value is in it. A schema that is not a map
% raises guatiao:WrongKind.
  found = guatiao_mex('secret_places', schema, value);
  places = struct('key', {}, 'declared', {});
  for k = 1:numel(found)
    places(k).key = found{k}.key;
    places(k).declared = found{k}.declared;
  end
end
