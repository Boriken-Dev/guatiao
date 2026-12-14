% This Source Code Form is subject to the terms of the Mozilla Public
% License, v. 2.0. If a copy of the MPL was not distributed with this
% file, You can obtain one at https://mozilla.org/MPL/2.0/.

function varargout = verify_state(op, varargin)
% The checks registries hold, by number: the number is the core's ctx.
%   id = verify_state('hold', fn)           keeps a check
%   verify_state('drop', id)                lets one go, once the core released it
%   n = verify_state('live')                how many are held
%   [status, words] = verify_state('run', id, file)
% `run` answers a status and words, so no M error crosses into the loader:
% an error raised guatiao:<Status> keeps that status, any other error, or any
% answer but a logical scalar true, is the status of a refusal.
  persistent held next
  if isempty(held)
    held = containers.Map('KeyType', 'double', 'ValueType', 'any');
    next = 0;
  end
  switch op
    case 'hold'
      next = next + 1;
      held(next) = varargin{1};
      varargout{1} = next;
    case 'drop'
      if isKey(held, varargin{1})
        remove(held, varargin{1});
      end
    case 'live'
      varargout{1} = double(held.Count);
    case 'run'
      status = 0;
      words = '';
      try
        fn = held(varargin{1});
        if nargout(fn) == 0
          fn(varargin{2});
          status = 15;
          words = 'the host''s check answered nothing, not true';
        else
          answer = fn(varargin{2});
          if ~(islogical(answer) && isscalar(answer) && answer)
            status = 15;
            words = ['the host''s check answered ' describe(answer) ', not true'];
          end
        end
      catch ex
        status = 15;
        words = ex.message;
        parts = strsplit(ex.identifier, ':');
        if numel(parts) >= 2 && strcmp(parts{1}, 'guatiao')
          codes = guatiao.statuses();
          if isfield(codes, parts{2}) && codes.(parts{2}) ~= 0
            status = codes.(parts{2});
          end
        end
      end
      varargout{1} = status;
      varargout{2} = words;
    otherwise
      error('guatiao:BadValue', 'verify_state: no %s', op);
  end
end

function text = describe(answer)
% What the check answered, in a few words.
  if isempty(answer)
    text = 'an empty value';
  elseif ischar(answer) || (isstring(answer) && isscalar(answer))
    text = ['"' char(answer) '"'];
  elseif (isnumeric(answer) || islogical(answer)) && numel(answer) <= 8
    text = mat2str(answer);
  else
    text = ['a ' class(answer) ' of size ' mat2str(size(answer))];
  end
  if numel(text) > 60
    text = [text(1:57) '...'];
  end
end
