% This Source Code Form is subject to the terms of the Mozilla Public
% License, v. 2.0. If a copy of the MPL was not distributed with this
% file, You can obtain one at https://mozilla.org/MPL/2.0/.

function cases = t_verify()
% A registry's verified loading through the binding's own callback: a check
% over the exact bytes, refusing and accepting, and the race probe.
  cases = {
    'a refusing check over the C greeter loads nothing', @refuses_the_greeter
    'an accepting check over the C greeter loads it and the report says so', @accepts_the_greeter
    'the race probe: the check replaces the file and the checked bytes map', @race_probe
    'the same swap with no check maps the replacement', @control
    'a refused library never runs and an accepted one does', @marker_runs
    'a setting the core cannot take is refused and changes nothing', @bad_settings
    'replacing the setting and closing the registry free the check', @releases
  };
end

function bytes = file_bytes(path)
  fid = fopen(path, 'rb');
  bytes = fread(fid, Inf, 'uint8=>uint8')';
  fclose(fid);
end

function write_bytes(path, bytes)
  fid = fopen(path, 'wb');
  fwrite(fid, bytes, 'uint8');
  fclose(fid);
end

function p = marker_pair()
% The checked marker library and its replacement; each initialiser appends
% its id to the marker file. `library` is a copy of the checked one.
  dir = tempname();
  mkdir(dir);
  p.marker = fullfile(dir, 'marker.txt');
  checked = gt_env('c_marker', 'verified_checked', p.marker);
  swapped = gt_env('c_marker', 'verified_swapped', p.marker);
  if isempty(checked) || isempty(swapped)
    skip_case('no C compiler');
  end
  [~, ~, ext] = fileparts(checked);
  p.library = fullfile(dir, ['library' ext]);
  copyfile(checked, p.library);
  p.replacement = swapped;
  p.dir = dir;
end

function ids = ran(marker)
  ids = {};
  if exist(marker, 'file') == 2
    ids = strsplit(strtrim(fileread(marker)));
    ids = ids(~cellfun(@isempty, ids));
  end
end

function file = c_greeter_file()
  dir = gt_env('c_greeter_own');
  if isempty(dir)
    skip_case('no C compiler');
  end
  file = fullfile(dir, gt_env('file', 'c_greeter'));
end

function r = refusing_check(f)
% Records what it was shown, then refuses.
  global GT_VERIFY_SEEN
  GT_VERIFY_SEEN{end + 1} = f;
  error('guatiao:CheckRefused', 'c_greeter is not pinned');
  r = true; %#ok<UNRCH>
end

function r = accepting_check(f)
  global GT_VERIFY_SEEN
  GT_VERIFY_SEEN{end + 1} = f;
  r = true;
end

function refuses_the_greeter()
  global GT_VERIFY_SEEN
  GT_VERIFY_SEEN = {};
  file = c_greeter_file();
  reg = guatiao.Registry('m-verify-refuse', '1.0');
  reg.set_verify(@refusing_check);
  report = reg.load_file(file);
  expect_true(~isempty(strfind(report.failed, 'c_greeter is not pinned')), 'the words');
  expect_true(strncmp(report.digest, 'sha256:', 7) && numel(report.digest) == 71, 'the digest');
  expect_equal(numel(reg.libraries()), 0, 'nothing loaded');
  expect_equal(numel(GT_VERIFY_SEEN), 1, 'shown once');
  seen = GT_VERIFY_SEEN{1};
  expect_equal(seen.role, 'library', 'role');
  expect_true(isequal(seen.data, file_bytes(file)), 'the exact bytes');
  expect_equal(seen.digest, report.digest, 'the digest the check saw');
  reg.close();
end

function accepts_the_greeter()
  global GT_VERIFY_SEEN
  GT_VERIFY_SEEN = {};
  file = c_greeter_file();
  reg = guatiao.Registry('m-verify-accept', '1.0');
  reg.set_verify(@accepting_check);
  report = reg.load_file(file);
  expect_equal(report.loaded.verified.digest, GT_VERIFY_SEEN{1}.digest, 'the digest');
  expect_equal(numel(report.loaded.verified.weakened), 0, 'strict');
  expect_true(numel(reg.providers('greeter')) > 0, 'the greeter serves');
  reg.close();
end

function r = swapping_check(f)
% Replaces the file inside the check, with the replacement bytes the test
% left in a global.
  global GT_VERIFY_SEEN GT_VERIFY_REPLACEMENT
  GT_VERIFY_SEEN{end + 1} = f.data;
  write_bytes(f.path, GT_VERIFY_REPLACEMENT);
  r = true;
end

function race_probe()
  global GT_VERIFY_SEEN GT_VERIFY_REPLACEMENT
  GT_VERIFY_SEEN = {};
  p = marker_pair();
  checked_bytes = file_bytes(p.library);
  GT_VERIFY_REPLACEMENT = file_bytes(p.replacement);
  reg = guatiao.Registry('m-verify-race', '1.0');
  % A copy is never held, so the swap succeeds on every platform.
  reg.set_verify(@swapping_check, 'Placement', 'copy', 'Dir', fullfile(p.dir, 'copies'));
  report = reg.load_file(p.library);
  expect_equal(report.loaded.id, 'verified_checked', 'the checked library mapped');
  expect_true(isequal(file_bytes(report.loaded.verified.copy), checked_bytes), 'the copy holds the bytes checked');
  expect_equal(numel(GT_VERIFY_SEEN), 1, 'shown once');
  expect_true(isequal(GT_VERIFY_SEEN{1}, checked_bytes), 'the check saw the bytes that map');
  expect_true(isequal(file_bytes(p.library), GT_VERIFY_REPLACEMENT), 'the file was replaced');
  expect_equal(ran(p.marker), {'verified_checked'}, 'the marker');
  reg.close();
end

function control()
  p = marker_pair();
  copyfile(p.replacement, p.library);
  reg = guatiao.Registry('m-verify-control', '1.0');
  report = reg.load_file(p.library);
  expect_equal(report.loaded.id, 'verified_swapped', 'the replacement mapped');
  expect_true(~isfield(report.loaded, 'verified'), 'no verified entry');
  expect_equal(ran(p.marker), {'verified_swapped'}, 'the marker');
  reg.close();
end

function r = refusing_false(f)
  r = false;
end

function r = refusing_bad_value(f)
  error('guatiao:BadValue', 'bad bytes');
  r = true; %#ok<UNRCH>
end

function r = accepting(f)
  r = true;
end

function marker_runs()
  p = marker_pair();
  reg = guatiao.Registry('m-verify-marker', '1.0');
  reg.set_verify(@refusing_false);
  expect_true(isfield(reg.load_file(p.library), 'failed'), 'false refuses');
  reg.set_verify(@refusing_bad_value);
  report = reg.load_file(p.library);
  expect_true(~isempty(strfind(report.failed, 'bad bytes')), 'an error refuses');
  expect_equal(numel(ran(p.marker)), 0, 'no initialiser ran');
  reg.set_verify(@accepting);
  report = reg.load_file(p.library);
  expect_equal(report.loaded.id, 'verified_checked', 'accepted');
  expect_equal(ran(p.marker), {'verified_checked'}, 'the marker');
  reg.set_verify([]);
  reg.close();
end

function bad_settings()
  reg = guatiao.Registry('m-verify-bad', '1.0');
  live = guatiao_mex('verify_live');
  expect_error(@() reg.set_verify(@accepting, 'Allow', {'everything'}), 'guatiao:BadValue');
  expect_error(@() reg.set_verify(@accepting, 'Placement', 'copy'), 'guatiao:BadValue');
  expect_error(@() reg.set_verify(@accepting, 'Placement', 'nowhere'), 'guatiao:BadValue');
  expect_equal(guatiao_mex('verify_live'), live, 'nothing held');
  reg.close();
end

function releases()
  live = guatiao_mex('verify_live');
  reg = guatiao.Registry('m-verify-release', '1.0');
  reg.set_verify(@accepting);
  reg.set_verify(@accepting);
  expect_equal(guatiao_mex('verify_live') - live, 1, 'the replaced check went');
  reg.close();
  expect_equal(guatiao_mex('verify_live') - live, 0, 'the registry freed the last');
end
