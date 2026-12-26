% This Source Code Form is subject to the terms of the Mozilla Public
% License, v. 2.0. If a copy of the MPL was not distributed with this
% file, You can obtain one at https://mozilla.org/MPL/2.0/.

function cases = t_borrowed_value()
% [] given for a value a slot borrows: a 'value' argument's [] is a null
% value, what an Option<T> argument of a Rust kind reads as None; a
% guatiao.nullable('value') argument's [] is no value at all, and a null
% value is given there as guatiao.Value([]).
  cases = {
    'an M keeper served and called', @served
    'the keeper document writes nullable where it says', @written
  };
end

function served()
  reg = guatiao.Registry('m-keeper', '0.1');
  reg.register_library(guatiao.Library('m_keeper', '0.1.0', {'gtt.Says'}));
  k = reg.bind('m_keeper_says', 'gtt.Holding');
  expect_equal(k.keep([]), 'null');
  expect_equal(k.keep(7), 'number 7');
  expect_equal(k.keep_if([]), 'nothing');
  expect_equal(k.keep_if(guatiao.Value([])), 'null');
  expect_equal(k.keep_if(7), 'number 7');
  loose = reg.bind('m_keeper_says', 'gtt.LooseHolding');
  expect_error(@() loose.keep([]), 'guatiao:NullArgument', 'a null pointer where the slot is not nullable');
  reg.close();
end

function written()
  dir = gt_env('temp');
  mkdir(dir);
  cleanup = onCleanup(@() rmdir(dir, 's'));
  guatiao.write_kinds(fullfile(repo_root(), 'examples', 'keeper_library', 'keeper.kinds.json'), ...
                      fullfile(dir, '+gtkeeper'));
  text = read_text_file(fullfile(dir, '+gtkeeper', 'Keeper.m'));
  expect_true(~isempty(strfind(text, 'guatiao.slot(''keep'', {''value'', ''value''}')), 'keep borrows a value');
  expect_true(~isempty(strfind(text, 'guatiao.slot(''keep_if'', {''value'', guatiao.nullable(''value'')}')), ...
              'keep_if borrows a value that may be none');
end
