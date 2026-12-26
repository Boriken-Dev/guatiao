% This Source Code Form is subject to the terms of the Mozilla Public
% License, v. 2.0. If a copy of the MPL was not distributed with this
% file, You can obtain one at https://mozilla.org/MPL/2.0/.

function changed = destinations_changed(schema, submitted, stored, placeholder)
% The comparison guatiao.unredact refuses by, alone, refusing nothing: a
% struct array, one element per secret, in the document's order.
%
%   changed(k).key   the secret's path, 'relays[1].key'
%   changed(k).by    the destination that changed, 'relays[1].url', or []
%                    where nothing is stored for the placeholder
%
% Paths are guatiao's own, their list indexes from 0. It holds every secret
% whose `x-destination` changed, typed new or left alone, each name of a
% secret kept elsewhere (`x-secret-name`) that is bound or changed, and each
% `placeholder` (default '[redacted]') nothing is stored for. No value is
% in it.
  if nargin < 4 || isempty(placeholder)
    placeholder = '[redacted]';
  end
  changed = guatiao.internal.bounds(guatiao_mex('destinations_changed', schema, submitted, stored, placeholder));
end
