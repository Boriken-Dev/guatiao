% This Source Code Form is subject to the terms of the Mozilla Public
% License, v. 2.0. If a copy of the MPL was not distributed with this
% file, You can obtain one at https://mozilla.org/MPL/2.0/.

function cases = t_intake()
  cases = {
    'checking a form and laying it out', @check_layout
    'a path names one place inside a value', @paths
    'a form made out of a schema', @forms
    'a provider''s form is its own over the one its schema implies', @provider_forms
    'the flat projection', @flat
    'redaction', @redaction
    'a stored secret does not follow a changed destination', @destinations
    'where the secrets stand', @secret_places
    'validation against a schema', @validation
  };
end

function s = name_schema()
  s = ['{"type": "object", "properties": {"name": {"type": "string", "title": "Name"}},' ...
       ' "required": ["name"], "additionalProperties": false}'];
end

function s = flat_schema()
  s = ['{"type": "object", "properties": {' ...
       '"auth": {"type": "object", "x-variant-tag": "auth", "oneOf": [' ...
       '{"type": "object", "properties": {"auth": {"const": "sso"}}, "required": ["auth"]},' ...
       '{"type": "object", "properties": {"auth": {"const": "userpass"}, "username": {"type": "string"},' ...
       '"password": {"type": "string", "x-sensitive": true}}, "required": ["auth"]}]},' ...
       '"agent": {"type": "array", "items": {"type": "object", "properties": {"name": {"type": "string"}}}},' ...
       '"env": {"type": "object", "additionalProperties": {"type": "string"}},' ...
       '"host": {"type": "string", "title": "Host"}}}'];
end

function check_layout()
  schema = guatiao.serde.parse(name_schema());
  expect_equal(guatiao.intake.check(schema, struct()), []);
  err = guatiao.intake.check(schema, struct('sections', {{}}, 'fields', struct('nope', struct())));
  expect_equal(err.kind, 'unknown_field');
  sections = guatiao.intake.layout(schema, struct());
  expect_equal(sections{1}.fields, {'name'});
  expect_true(guatiao.intake.is_visible(schema, struct(), 'name', struct('name', 'ana')));
  expect_error(@() guatiao.intake.is_visible(schema, struct(), 'nope', struct()), 'guatiao:NotFound');
  schema.close();
end

function paths()
  env = containers.Map({'PATH', 'a.b', '1'}, {'/bin', 'dotted', 'keyed'});
  v = guatiao.Value(struct('agent', {{struct('name', 'one'), struct('name', 'two')}}, 'env', env));
  % Octave cannot index the result of a package function in place: name it.
  want = {'agent[0].name', 'one'; 'agent[1].name', 'two'; 'env[PATH]', '/bin'; 'env[a.b]', 'dotted'; ...
          'env["1"]', 'keyed'};
  for k = 1:size(want, 1)
    n = guatiao.intake.at(v, want{k, 1});
    expect_equal(n.data(), want{k, 2}, want{k, 1});
  end
  expect_equal(guatiao.intake.at(v, 'agent[9].name'), []);
  expect_equal(guatiao.intake.at(v, 'nonesuch'), []);
  expect_equal(guatiao.intake.at(v, 'agent['), []);
  view = guatiao.intake.at(v, 'agent[0]');
  expect_equal(class(view), 'guatiao.Node');
  expect_equal(view.path(), 'agent[0]');
  agents = v.at('agent');
  inner = guatiao.intake.at(agents, '[1]');
  if ~isempty(inner)
    expect_equal(inner.path(), 'agent[1]', 'a view''s own path, then the lookup''s');
  end
  copy = guatiao.intake.at(struct('a', struct('b', 1)), 'a.b');
  expect_equal(class(copy), 'guatiao.Value');
  expect_equal(copy.data(), 1);
  v.close();
  expect_error(@() view.data(), 'guatiao:Gone:closed');
end

function forms()
  props = struct('host', struct('type', 'string', 'x_section', 'net'));
  schema = guatiao.Value(struct('type', 'object', 'additionalProperties', false));
  p = guatiao.Value(struct());
  p.set('host', containers.Map({'type', 'x-section'}, {'string', 'net'}));
  p.set('tls', struct('type', 'object', 'additionalProperties', false, 'properties', ...
        struct('verify', containers.Map({'type', 'x-section'}, {'boolean', 'trust'}))));
  p.set('label', struct('type', 'string'));
  schema.set('properties', p);
  clear('props');
  made = guatiao.intake.for_schema(schema);
  doc = made.data();
  expect_equal(doc.sections{1}.id, 'net');
  expect_equal(doc.fields.tls.form.sections, {struct('id', 'trust')});
  expect_equal(guatiao.intake.check(schema, made), []);
  made.close();
  implied = guatiao.intake.form_for(struct(), schema, 'tls');
  expect_equal(class(implied), 'guatiao.Value');
  implied.close();
  expect_equal(guatiao.intake.form_for(struct(), schema, 'label'), []);
  expect_equal(guatiao.intake.form_for(struct(), schema, 'nonesuch'), []);
  schema.close();
end

function flat()
  schema = guatiao.serde.parse(flat_schema());
  host = guatiao.intake.resolve(schema, 'host');
  expect_equal(host.at('title').data(), 'Host');
  password = guatiao.intake.resolve(schema, 'auth.password');
  expect_equal(password.at('x-sensitive').data(), true);
  expect_equal(guatiao.intake.resolve(schema, 'nonesuch'), []);
  expect_equal(guatiao.intake.flat_keys(schema, 'auth'), {'auth', 'auth.username', 'auth.password'});
  expect_error(@() guatiao.intake.flat_keys(schema, 'nonesuch'), 'guatiao:');
  rows = {
    'auth', struct('auth', 'userpass', 'username', 'alice', 'password', 's3cret'), ...
      {'auth', 'userpass'; 'auth.username', 'alice'; 'auth.password', 's3cret'}
    'auth', struct('auth', 'sso'), {'auth', 'sso'}
    'agent', {struct('name', 'one'), struct('name', 'two')}, {'agent[0].name', 'one'; 'agent[1].name', 'two'}
    'env', containers.Map({'PATH', 'a.b'}, {'/bin', 'dotted'}), {'env[PATH]', '/bin'; 'env[a.b]', 'dotted'}
    'host', 'example.org', {'host', 'example.org'}
  };
  for r = 1:size(rows, 1)
    key = rows{r, 1};
    want = containers.Map(rows{r, 3}(:, 1), rows{r, 3}(:, 2));
    got = guatiao.intake.flatten(schema, key, rows{r, 2});
    expect_equal(sort(keys(got)), sort(keys(want)), ['flatten ' key]);
    expect_equal(values(got, sort(keys(got))), values(want, sort(keys(want))), ['flatten ' key ' values']);
    back = guatiao.intake.unflatten(schema, key, want);
    expect_equal(guatiao.serde.emit(back), guatiao.serde.emit(rows{r, 2}), ['unflatten ' key]);
    back.close();
  end
  expect_equal(guatiao.intake.unflatten(schema, 'auth', containers.Map({'auth'}, {'nonesuch'})), []);
  expect_equal(guatiao.intake.unflatten(schema, 'nonesuch', struct()), []);
  expect_equal(guatiao.intake.unflatten(schema, 'host', struct()), []);
  expect_error(@() guatiao.intake.unflatten(schema, 'host', struct('host', 1)), 'guatiao:');
  expect_error(@() guatiao.intake.flatten(schema, 'auth', {1}), 'guatiao:');
  schema.close();
  expect_error(@() host.data(), 'guatiao:Gone:closed');
end

function redaction()
  schema = ['{"type": "object", "properties": {"user": {"type": "string"},' ...
            '"password": {"type": "string", "writeOnly": true, "x-sensitive": true},' ...
            '"tls": {"type": "object", "properties": {"ca": {"type": "string"}, "key": {"$ref": "#/$defs/Key"}}},' ...
            '"recovery": {"type": "array", "items": {"type": "string", "x-sensitive": true}}},' ...
            '"$defs": {"Key": {"type": "string", "x-sensitive": true}}}'];
  s = guatiao.serde.parse(schema);
  login = struct('user', 'ana', 'password', 'hunter2', 'tls', struct('ca', '/ca', 'key', 'k'), ...
                 'recovery', {{'r1', 'r2'}}, 'extra', '?');
  shown = guatiao.redact(s, login);
  expect_equal(shown.data(), struct('user', 'ana', 'password', '[redacted]', ...
    'tls', struct('ca', '/ca', 'key', '[redacted]'), 'recovery', {{'[redacted]', '[redacted]'}}, ...
    'extra', '[redacted]'));
  shown.close();
  doc = guatiao.Value(struct('inner', login));
  r = guatiao.redact(s, doc.at('inner'), '***');
  expect_equal(r.at('password').data(), '***');
  doc.close();
  expect_error(@() guatiao.redact({1}, login), 'guatiao:WrongKind');
  shown = guatiao.redact(s, login);
  same = guatiao.unredact(s, shown, login);
  expect_equal(same.data(), login);
  same.close();
  form = shown.data();
  form.password = 'new password';
  form.recovery{2} = 'typed';
  back = guatiao.unredact(s, form, login);
  expect_equal(back.at('password').data(), 'new password');
  expect_equal(back.at('recovery').data(), {'r1', 'typed'});
  expect_equal(back.at('tls').at('key').data(), 'k');
  back.close();
  shown.close();
  more = struct('recovery', {{'[redacted]', '[redacted]', '[redacted]'}});
  e = expect_error(@() guatiao.unredact(s, more, login), 'guatiao:BadValue:secrets');
  expect_equal(e.message, ...
    ['these secrets have to be typed again: ''recovery[0]'' (nothing is stored for it), ' ...
     '''recovery[1]'' (nothing is stored for it), ''recovery[2]'' (nothing is stored for it)']);
  expect_error(@() guatiao.unredact({1}, login, login), 'guatiao:WrongKind');
  expect_error(@() guatiao.destinations_changed({1}, login, login), 'guatiao:WrongKind');
  s.close();
end

function b = bounds_of(list)
  b = struct('key', {}, 'by', {});
  for k = 1:numel(list)
    b(k).key = list{k}.key;
    b(k).by = [];
    if isfield(list{k}, 'by')
      b(k).by = list{k}.by;
    end
  end
end

function destinations()
% The shared vectors every language runs; every secret in them starts
% with s3cret.
  file = guatiao.serde.parse(read_text_file( ...
    fullfile(repo_root(), 'crates', 'guatiao', 'tests', 'vectors', 'destinations.json')));
  cases = file.at('cases');
  expect_true(cases.length() > 0, 'has cases');
  refusals = 0;
  c = guatiao.Allocator.counting();
  for k = 1:cases.length()
    one = cases.at(k);
    name = one.at('name').data();
    schema = one.at('schema');
    submitted = one.at('submitted');
    stored = one.at('stored');
    mark = one.at('placeholder').data();
    changed = guatiao.destinations_changed(schema, submitted, stored, mark);
    expect_equal(changed, bounds_of(one.at('changed').data()), name);
    [back, refused] = guatiao.unredact(schema, submitted, stored, mark, 'Alloc', c);
    if one.has('refused')
      refusals = refusals + 1;
      expect_equal(back, [], name);
      expect_equal(refused, bounds_of(one.at('refused').data()), name);
      e = expect_error(@() guatiao.unredact(schema, submitted, stored, mark, 'Alloc', c), ...
                       'guatiao:BadValue:secrets', name);
      expect_true(isempty(strfind([e.message evalc('disp(e)') evalc('disp(refused)')], 's3cret')), ...
                  [name ' shows no secret']);
      for r = 1:numel(refused)
        expect_true(~isempty(strfind(e.message, [ refused(r).key ])), [name ' names each secret']);
      end
    else
      expect_true(isempty(refused), name);
      expect_equal(guatiao.serde.emit(back), guatiao.serde.emit(one.at('value')), name);
      back.close();
    end
    expect_equal(c.live(), 0, [name ' frees']);
  end
  expect_true(refusals > 0, 'has refusals');
  file.close();
end

function p = places_of(list)
  p = struct('key', {}, 'declared', {});
  for k = 1:numel(list)
    p(k).key = list{k}.key;
    p(k).declared = list{k}.declared;
  end
end

function secret_places()
% The shared vectors every language runs; every secret in them starts
% with s3cret.
  file = guatiao.serde.parse(read_text_file( ...
    fullfile(repo_root(), 'crates', 'guatiao', 'tests', 'vectors', 'secret_places.json')));
  cases = file.at('cases');
  expect_true(cases.length() > 0, 'has cases');
  for k = 1:cases.length()
    one = cases.at(k);
    name = one.at('name').data();
    schema = one.at('schema');
    value = one.at('value');
    found = guatiao.secret_places(schema, value);
    expect_equal(found, places_of(one.at('places').data()), name);
    hidden = guatiao.redact(schema, value, one.at('placeholder').data());
    expect_equal(guatiao.serde.emit(hidden), guatiao.serde.emit(one.at('redacted')), name);
    hidden.close();
    expect_true(isempty(strfind([evalc('disp(found)') found.key], 's3cret')), [name ' shows no secret']);
  end
  fprintf('%d secret_places cases ran\n', cases.length());
  expect_error(@() guatiao.secret_places({1}, struct()), 'guatiao:WrongKind');
  file.close();
end

function validation()
  schema = struct('type', 'object', 'properties', struct('n', struct('type', 'integer', 'minimum', 1)), ...
                  'required', {{'n'}});
  expect_equal(guatiao.validate(schema, struct('n', 2)), []);
  problem = guatiao.validate(schema, struct('n', 0));
  expect_true(isstruct(problem) || isa(problem, 'containers.Map'), 'a refusal');
  problem = guatiao.validate(schema, struct());
  expect_true(~isempty(problem), 'missing');
end

function provider_forms()
  schema = guatiao.serde.parse(['{"type": "object", "properties": {' ...
    '"user": {"type": "string", "x-section": "account"},' ...
    '"token": {"type": "string", "x-sensitive": true}}}']);
  meta = guatiao.serde.parse(['{"form": {"sections": [{"id": "account", "title": "Account"}]}, "other": 1}']);
  form = guatiao.intake.provider_form(schema, meta);
  % Declared, over the implied: the secret stays masked.
  own = form.data();
  expect_equal(own.sections, {struct('id', 'account', 'title', 'Account')});
  expect_equal(own.fields.token.widget, 'password');
  form.close();

  implied = guatiao.intake.provider_form(schema, []);
  made = implied.data();
  expect_equal(made.sections, {struct('id', 'account')});
  expect_equal(made.fields.token.widget, 'password');
  implied.close();

  % Meta without a form is the same as none; MATLAB data works as values do.
  other = guatiao.serde.parse('{"other": 1}');
  again = guatiao.intake.provider_form(schema, other);
  expect_equal(again.data(), made);
  again.close();

  expect_equal(guatiao.intake.provider_form([], []), []);
  expect_equal(guatiao.intake.provider_form([], other), []);

  % What is not a form is skipped, as reading the key by hand skips it.
  list = guatiao.serde.parse('{"form": ["not", "a", "form"]}');
  skipped = guatiao.intake.provider_form(schema, list);
  expect_equal(skipped.data(), made);
  skipped.close();
  text = guatiao.serde.parse('{"form": "a form"}');
  expect_equal(guatiao.intake.provider_form([], text), []);
  schema.close();
  meta.close();
  other.close();
  list.close();
  text.close();
end
