% This Source Code Form is subject to the terms of the Mozilla Public
% License, v. 2.0. If a copy of the MPL was not distributed with this
% file, You can obtain one at https://mozilla.org/MPL/2.0/.

function cases = t_described()
% Kind classes written from a kinds document by guatiao.write_kinds: the
% committed greeter and tally packages are what their documents write, a
% kind that exists only as a document is served from M and called in
% every slot, and a document no class can be written from is refused.
  cases = {
    'the committed kind classes are what their documents write', @current
    'a kind written from its document is served and called in every slot', @tally
    'a document no class can be written from is refused', @refusals
    'a stale class is found, and written again', @stale
    'a kind lending records, and one opening it, get no class, saying why', @records
    'a kind that grew is refused by name, and nothing is written', @grew
  };
end

function current()
  root = repo_root();
  guatiao.write_kinds(fullfile(root, 'examples', 'greeter_kind', 'include', 'greeter_kind.kinds.json'), ...
                      fullfile(root, 'examples', 'greeter_kind', 'matlab', '+greeterkind'), 'Check', true);
  guatiao.write_kinds(fullfile(root, 'examples', 'tally_kind', 'include', 'tally_kind.kinds.json'), ...
                      fullfile(root, 'examples', 'tally_kind', 'matlab', '+tallykind'), 'Check', true);
end

function tally()
  gt_env('examples');
  e = guatiao.internal.kinds('of', 'tallykind.Tally');
  expect_equal(e.desc.floor_hash, 2688319391, 'the floor hash the document names');
  [~, most] = computer();
  word = 4 + 4 * (most > 2^32);
  expect_equal(e.size, 8 + word * 7, 'a word per slot');
  w = guatiao.internal.kinds('of', 'tallykind.Watcher');
  expect_equal(w.floor_size, 8 + word * 2, 'destroy and changed');
  reg = guatiao.Registry('m-tally', '0.1');
  reg.register_library(guatiao.Library('m_tally', '0.1.0', {'gtt.Tallies'}));
  t = reg.bind('m_tally_tallies', 'tallykind.Tally');
  expect_equal(double(t.add('apples', 3)), 3);
  expect_error(@() t.add('', 1), 'guatiao:BadValue', 'a refusal crosses');
  expect_equal(double(t.total('apples')), 3);
  counts = guatiao.Value(struct('pears', 2, 'apples', 1));
  expect_equal(double(t.load(counts)), 2);
  expect_true(counts.isabsent(), 'handed over');
  everything = t.all();
  got = everything.data();
  expect_equal(sort(fieldnames(got))', {'apples', 'pears'});
  expect_equal([double(got.apples), double(got.pears)], [4, 2]);
  everything.close();
  expect_equal(t.known('plums'), false);
  expect_equal(double(t.checksum(uint8([250 10 1]))), 261);
  heard = gtt.Watching();
  t.report(heard);
  expect_equal(heard.Said, {'apples=4', 'pears=2'});
  t.destroy();
  reg.close();
end

function refusals()
  dir = gt_env('temp');
  mkdir(dir);
  cleanup = onCleanup(@() rmdir(dir, 's'));
  slot = '{"name": "f", "required": true, "fallible": false, "args": [%s]%s}';
  % An object kind after k: the document's closing brackets end it.
  memo = [']}, {"name": "memo", "floor_hash": 2, "object": true, "slots": [' ...
          '{"name": "count", "required": true, "fallible": false, "args": []}'];
  cases = {
    sprintf(slot, '{"name": "o", "type": "object", "kind": "far", "pass": "lent"}', ''), 'not in this document'
    sprintf(slot, '', ', "answer": {"type": "bytes"}'), 'an answer cannot be bytes'
    strrep(sprintf(slot, '', ''), '"f"', '"destroy"'), 'names no method'
    strrep(sprintf(slot, '', ''), '"f"', '"until"'), 'names no method'
    sprintf(slot, '{"name": "x", "type": "u256"}', ''), 'not a type an argument can have'
    sprintf(slot, '{"name": "self", "type": "i8"}, {"name": "self_", "type": "i8"}', ''), 'two arguments are self_'
    sprintf(slot, '{"name": "n", "type": "u32"}, {"name": "n", "type": "u32"}', ''), 'two arguments are n'
    '', 'k: a kind needs at least one slot; an empty table serves nothing'
    sprintf(slot, '{"name": "b", "type": "bytes_mut"}', ''), 'on an object kind only'
    sprintf(slot, '{"name": "o", "type": "object", "kind": "k", "pass": "lent"}', ''), 'no object kind'
    [sprintf(slot, '', '') ', ' sprintf(slot, '', '')], 'two slots are f'
    strrep(sprintf(slot, '', ''), '"f"', '"header"'), 'the table''s first field'
    [sprintf(slot, '{"name": "o", "type": "object", "kind": "memo", "pass": "lent"}', '') memo], 'k.f(o): an object crosses on a fallible slot only'
    [sprintf(slot, '', ', "answer": {"type": "object", "kind": "memo"}') memo], 'k.f answer: an object crosses on a fallible slot only'
  };
  for i = 1:size(cases, 1)
    path = fullfile(dir, 'k.kinds.json');
    fid = fopen(path, 'w');
    fprintf(fid, '{"kinds": [{"name": "k", "floor_hash": 1, "object": false, "slots": [%s]}]}', cases{i, 1});
    fclose(fid);
    e = expect_error(@() guatiao.write_kinds(path, fullfile(dir, '+k')), 'guatiao:BadValue', cases{i, 2});
    expect_true(~isempty(strfind(e.message, cases{i, 2})), sprintf('%s: %s', cases{i, 2}, e.message));
  end
  fid = fopen(fullfile(dir, 'other.json'), 'w');
  fprintf(fid, '{"name": "k"}');
  fclose(fid);
  expect_error(@() guatiao.write_kinds(fullfile(dir, 'other.json'), fullfile(dir, '+k')), 'guatiao:BadValue', 'no kinds');
  expect_error(@() guatiao.write_kinds(fullfile(dir, 'none.json'), fullfile(dir, '+k')), 'guatiao:NotFound', 'no file');
  doc = fullfile(repo_root(), 'examples', 'tally_kind', 'include', 'tally_kind.kinds.json');
  e = expect_error(@() guatiao.write_kinds(doc, dir), 'guatiao:BadValue', 'no package folder');
  expect_true(~isempty(strfind(e.message, 'no package folder')), e.message);
  expect_true(~exist(fullfile(dir, '+k'), 'dir'), 'a refusal writes nothing');
  % An optional slot may come between required ones, as in a trait.
  fid = fopen(fullfile(dir, 'between.json'), 'w');
  fprintf(fid, '{"kinds": [{"name": "k", "floor_hash": 1, "object": false, "slots": [%s, %s, %s]}]}', ...
    sprintf(slot, '', ''), ...
    strrep(strrep(sprintf(slot, '', ''), '"required": true', '"required": false'), '"f"', '"g"'), ...
    strrep(sprintf(slot, '', ''), '"f"', '"h"'));
  fclose(fid);
  guatiao.write_kinds(fullfile(dir, 'between.json'), fullfile(dir, '+k'));
  expect_true(exist(fullfile(dir, '+k', 'K.m'), 'file') == 2, 'the kind class is written');
  addpath(dir);
  restore = onCleanup(@() rmpath(dir));
  d = k.K.KKind;
  expect_equal(cellfun(@(s) s.name, d.slots, 'UniformOutput', false), {'f', 'g', 'h'});
  expect_equal(cellfun(@(s) s.required, d.slots), [true false true]);
end

function stale()
  dir = gt_env('temp');
  mkdir(dir);
  cleanup = onCleanup(@() rmdir(dir, 's'));
  doc = fullfile(repo_root(), 'examples', 'tally_kind', 'include', 'tally_kind.kinds.json');
  folder = fullfile(dir, '+tallycopy');
  files = guatiao.write_kinds(doc, folder);
  expect_equal(numel(files), 2);
  text = fileread(files{2});
  expect_true(~isempty(strfind(text, 'guatiao.lent(''tallycopy.Watcher'')')), 'named by its own package');
  guatiao.write_kinds(doc, folder, 'Check', true);
  fid = fopen(files{1}, 'a');
  fprintf(fid, '%% edited\n');
  fclose(fid);
  expect_error(@() guatiao.write_kinds(doc, folder, 'Check', true), 'guatiao:Stale', 'an edited class');
  guatiao.write_kinds(doc, folder);
  guatiao.write_kinds(doc, folder, 'Check', true);
  % A class written for a kind the document no longer holds is stale too,
  % and writing again removes it; a file of the author's own stays.
  fid = fopen(fullfile(folder, 'Gone.m'), 'w');
  fprintf(fid, '%% GENERATED by guatiao.write_kinds from old.kinds.json. DO NOT EDIT.\n');
  fclose(fid);
  fid = fopen(fullfile(folder, 'Mine.m'), 'w');
  fprintf(fid, 'function mine()\nend\n');
  fclose(fid);
  expect_error(@() guatiao.write_kinds(doc, folder, 'Check', true), 'guatiao:Stale', 'an orphan');
  guatiao.write_kinds(doc, folder);
  expect_true(~exist(fullfile(folder, 'Gone.m'), 'file'), 'the orphan is removed');
  expect_true(exist(fullfile(folder, 'Mine.m'), 'file') == 2, 'the author''s file stays');
  guatiao.write_kinds(doc, folder, 'Check', true);
end

function records()
  dir = gt_env('temp');
  mkdir(dir);
  cleanup = onCleanup(@() rmdir(dir, 's'));
  units = '{"name": "units", "type": "records", "record": "Unit", "layout": 2401305515}';
  text = ['{"kinds": [' ...
          '{"name": "converter", "floor_hash": 2, "object": false, "slots": [{"name": "open", "required": true, ' ...
          '"fallible": true, "args": [], "answer": {"type": "object", "kind": "run"}}]}, ' ...
          '{"name": "run", "floor_hash": 4180370995, "object": true, "slots": [{"name": "pull", "required": true, ' ...
          '"fallible": true, "args": [' units '], "answer": {"type": "u64"}}]}, ' ...
          '{"name": "plain", "floor_hash": 3, "object": false, "slots": [{"name": "n", "required": true, ' ...
          '"fallible": false, "args": [], "answer": {"type": "u32"}}]}]}'];
  path = fullfile(dir, 'records.kinds.json');
  fid = fopen(path, 'w');
  fprintf(fid, '%s', text);
  fclose(fid);
  why = 'slot `pull` takes records (`Unit`), which only Rust and C carry';
  was = warning('query', 'guatiao:OnlyRustAndC');
  restore = onCleanup(@() warning(was.state, 'guatiao:OnlyRustAndC'));
  % The warning, raised as an error: the first kind refused, in document order.
  warning('error', 'guatiao:OnlyRustAndC');
  e = expect_error(@() guatiao.write_kinds(path, fullfile(dir, '+recs')), 'guatiao:OnlyRustAndC', 'the warning');
  expect_equal(e.message, ['the kind converter is not written for M: `converter` opens a `run`: ' why]);
  warning('off', 'guatiao:OnlyRustAndC');
  files = guatiao.write_kinds(path, fullfile(dir, '+recs'));
  expect_equal(files, {fullfile(dir, '+recs', 'Plain.m')});
  expect_true(~exist(fullfile(dir, '+recs', 'Converter.m'), 'file'), 'no class for the opener');
  expect_true(~exist(fullfile(dir, '+recs', 'Run.m'), 'file'), 'no class for the lender');
  % Records where none crosses are refused, as the library refuses them.
  fid = fopen(path, 'w');
  fprintf(fid, '%s', strrep(text, '"floor_hash": 4180370995, "object": true', '"floor_hash": 4180370995, "object": false'));
  fclose(fid);
  e = expect_error(@() guatiao.write_kinds(path, fullfile(dir, '+recs')), 'guatiao:BadValue', 'a provider kind');
  expect_true(~isempty(strfind(e.message, 'records cross on an object kind only')), e.message);
end

function grew()
  dir = gt_env('temp');
  mkdir(dir);
  cleanup = onCleanup(@() rmdir(dir, 's'));
  said = ['the kind shelf grew: its description gives `since` or `generations`, ' ...
          'which M does not read, so M declares no kind that grew'];
  doc = fullfile(repo_root(), 'examples', 'shelf_kind', 'include', 'shelf_kind.kinds.json');
  folder = fullfile(dir, '+shelves');
  e = expect_error(@() guatiao.write_kinds(doc, folder), 'guatiao:Unsupported', 'the shelf kinds after they grew');
  expect_equal(e.message, said);
  expect_true(~exist(folder, 'dir'), 'nothing is written');
  % `since` on a slot alone says the kind grew, as `generations` alone does.
  text = fileread(doc);
  path = fullfile(dir, 'since.kinds.json');
  fid = fopen(path, 'w');
  fprintf(fid, '%s', regexprep(text, '"generations": \[[^\]]*\],', ''));
  fclose(fid);
  e = expect_error(@() guatiao.write_kinds(path, folder), 'guatiao:Unsupported', 'since alone');
  expect_equal(e.message, said);
  % A kind class whose description says it grew is refused where it is read.
  mkdir(fullfile(dir, '+grewpkg'));
  fid = fopen(fullfile(dir, '+grewpkg', 'Shelf.m'), 'w');
  fprintf(fid, ['classdef Shelf < guatiao.Kind\n  properties (Constant, Hidden)\n' ...
                '    ShelfKind = setfield(guatiao.Kind.describe(''shelf'', 1144830774, ' ...
                'guatiao.slot(''count'', {}, ''Returns'', ''uint64'', ''Required'', true)), ''generations'', 2999282920)\n' ...
                '  end\nend\n']);
  fclose(fid);
  addpath(dir);
  unpath = onCleanup(@() rmpath(dir));
  e = expect_error(@() guatiao.internal.kinds('of', 'grewpkg.Shelf'), 'guatiao:Unsupported', 'a class that grew');
  expect_equal(e.message, said);
end
