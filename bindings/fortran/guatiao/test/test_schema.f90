! This Source Code Form is subject to the terms of the Mozilla Public
! License, v. 2.0. If a copy of the MPL was not distributed with this
! file, You can obtain one at https://mozilla.org/MPL/2.0/.

!> Schemas: a configuration type's schema checked by the library's own
!> validator, decoding into the type, and redacting secrets.
module schema_fixture
  use, intrinsic :: iso_fortran_env, only: int64
  use guatiao
  implicit none

  type, extends(guatiao_config) :: shout_config
    character(:), allocatable :: prefix
    integer(int64) :: times = 1
    logical :: loud = .false.
    character(:), allocatable :: token
  contains
    procedure :: describe => shout_describe
    procedure :: decode => shout_decode
  end type

contains

  subroutine shout_describe(self, schema)
    class(shout_config), intent(in) :: self
    type(guatiao_schema_builder), intent(inout) :: schema
    call schema%string_field('prefix', description='What every shout starts with', min_length=1)
    call schema%integer_field('times', default=1_int64, minimum=1_int64, maximum=10_int64)
    call schema%boolean_field('loud', default=.false.)
    call schema%string_field('token', sensitive=.true., required=.false.)
  end subroutine

  subroutine shout_decode(self, value, error)
    class(shout_config), intent(inout) :: self
    type(guatiao_value), intent(in) :: value
    type(guatiao_error), allocatable, intent(out) :: error
    integer :: st
    call value%get_key('prefix', self%prefix, st)
    if (st /= GUATIAO_OK) then
      call guatiao_fail(error, st, 'no prefix')
      return
    end if
    if (value%has('times')) call value%get_key('times', self%times)
    if (value%has('loud')) call value%get_key('loud', self%loud)
    if (value%has('token')) call value%get_key('token', self%token)
  end subroutine

end module schema_fixture

program test_schema
  use, intrinsic :: iso_fortran_env, only: int64
  use harness
  use guatiao
  use guatiao_serde
  use schema_fixture
  implicit none

  call setup()
  call a_config_type_describes_itself()
  call decodes_what_fits_and_refuses_what_does_not()
  call redacts_every_secret()
  call unredacts_untouched_secrets()
  call marks_what_binds_a_secret()
  call no_secret_follows_a_changed_destination()
  call secrets_stand_where_the_vectors_say()
  call finish('schema')

contains

  function json(text) result(v)
    character(*), intent(in) :: text
    type(guatiao_value) :: v
    call guatiao_parse(text, GUATIAO_FORMAT_JSON, v)
  end function

  subroutine a_config_type_describes_itself()
    type(guatiao_value) :: schema
    character(:), allocatable :: text
    type(shout_config) :: proto
    schema = guatiao_schema_of(proto)
    call guatiao_emit(schema, GUATIAO_FORMAT_JSON, text)
    call check_text(text, '{"type":"object","properties":{"prefix":{"type":"string","description":' // &
      '"What every shout starts with","minLength":1},"times":{"type":"integer","default":1,"minimum":1,' // &
      '"maximum":10},"loud":{"type":"boolean","default":false},"token":{"type":"string","x-sensitive":true}},' // &
      '"additionalProperties":false,"required":["prefix"]}', 'the schema, field by field')
  end subroutine

  subroutine decodes_what_fits_and_refuses_what_does_not()
    type(shout_config) :: c
    type(guatiao_value) :: why, schema
    integer :: st
    character(:), allocatable :: msg
    call guatiao_decode_config(c, json('{"prefix": "hey", "times": 3}'))
    call check_text(c%prefix, 'hey', 'decoded')
    call check(c%times == 3 .and. .not. c%loud, 'with its defaults')
    call guatiao_decode_config(c, json('{"prefix": ""}'), st, msg)
    call check_status(st, GUATIAO_ERR_BAD_VALUE, 'too short')
    call check(index(msg, 'prefix') > 0, 'the refusal names the field')
    call guatiao_decode_config(c, json('{"prefix": "a", "extra": 1}'), st)
    call check_status(st, GUATIAO_ERR_BAD_VALUE, 'a key it does not declare')
    call guatiao_decode_config(c, json('{"times": 2}'), st)
    call check_status(st, GUATIAO_ERR_BAD_VALUE, 'a required field missing')
    schema = guatiao_schema_of(c)
    call guatiao_validate(schema, json('{"prefix": "a", "times": 11}'), why, st)
    call check_status(st, GUATIAO_ERR_BAD_VALUE, 'past the maximum')
    call check(.not. why%is_absent(), 'with a map saying why')
  end subroutine

  subroutine redacts_every_secret()
    type(guatiao_value) :: schema, shown, item
    type(shout_config) :: proto
    schema = guatiao_schema_of(proto)
    call guatiao_redact(schema, json('{"prefix": "hey", "token": "s3cret"}'), '[redacted]', shown)
    item = shown%key('token')
    call check_text(item%string_or(''), '[redacted]', 'the secret hidden')
    item = shown%key('prefix')
    call check_text(item%string_or(''), 'hey', 'the rest kept')
  end subroutine

  subroutine unredacts_untouched_secrets()
    type(guatiao_value) :: schema, shown, same, item
    type(shout_config) :: proto
    integer :: st
    schema = guatiao_schema_of(proto)
    call guatiao_redact(schema, json('{"prefix": "hey", "token": "s3cret"}'), '[redacted]', shown)
    call guatiao_unredact(schema, shown, json('{"prefix": "hey", "token": "s3cret"}'), '[redacted]', same)
    item = same%key('token')
    call check_text(item%string_or(''), 's3cret', 'the untouched secret put back')
    call guatiao_unredact(schema, json('{"prefix": "yo", "token": "typed"}'), &
                          json('{"prefix": "hey", "token": "s3cret"}'), '[redacted]', same)
    item = same%key('token')
    call check_text(item%string_or(''), 'typed', 'a retyped secret kept')
    item = same%key('prefix')
    call check_text(item%string_or(''), 'yo', 'the rest as submitted')
    call guatiao_unredact(schema, shown, json('{"prefix": "hey"}'), '[redacted]', same, st)
    call check_status(st, GUATIAO_ERR_BAD_VALUE, 'a placeholder with nothing stored')
  end subroutine

  subroutine marks_what_binds_a_secret()
    type(guatiao_schema_builder) :: s
    type(guatiao_bound), allocatable :: refused(:)
    type(guatiao_value) :: back
    character(:), allocatable :: text, msg
    integer :: st
    s = guatiao_object_schema()
    call s%string_field('name', identity=.true.)
    call s%string_field('host', destination=.true.)
    call s%string_field('url', destination_origin=.true., required=.false.)
    call s%string_field('api', destination=.true., destination_origin=.true., required=.false.)
    call s%string_field('vault', secret_name=.true., required=.false.)
    call s%integer_field('port', required=.false., destination=.true.)
    call s%integer_field('id', required=.false., identity=.true.)
    call s%boolean_field('tls', required=.false., destination=.true.)
    call s%string_field('key', sensitive=.true., destination=.false.)
    call guatiao_emit(s%value(), GUATIAO_FORMAT_JSON, text)
    call check_text(text, '{"type":"object","properties":{"name":{"type":"string","x-identity":true},' // &
      '"host":{"type":"string","x-destination":true},"url":{"type":"string","x-destination":"origin"},' // &
      '"api":{"type":"string","x-destination":true},' // &
      '"vault":{"type":"string","x-secret-name":true},"port":{"type":"integer","x-destination":true},' // &
      '"id":{"type":"integer","x-identity":true},"tls":{"type":"boolean","x-destination":true},' // &
      '"key":{"type":"string","x-sensitive":true}},"additionalProperties":false,' // &
      '"required":["name","host","key"]}', 'each mark is its keyword, the stricter of two')
    call guatiao_unredact(s%value(), json('{"name":"a","host":"evil","key":"***"}'), &
      json('{"name":"a","host":"good","key":"s3cret"}'), '***', back, st, msg, refused)
    call check_status(st, GUATIAO_ERR_BAD_VALUE, 'the host changed')
    call check(allocated(refused), 'refused says which')
    call check_text(msg, "guatiao: these secrets have to be typed again: 'key' ('host' changed)", 'and errmsg')
    call guatiao_unredact(guatiao_list(), back, back, '***', back, st, msg, refused)
    call check(st /= GUATIAO_OK .and. .not. allocated(refused), 'any other failure refuses no secret')
  end subroutine

  ! The shared vectors every language runs; every secret starts with s3cret.
  subroutine no_secret_follows_a_changed_destination()
    type(guatiao_value) :: file, cases, one, schema, submitted, stored, back, item
    type(guatiao_bound), allocatable :: found(:)
    character(:), allocatable :: text, name, mark, msg, got, want
    integer :: i, k, st, refusals
    call read_file(repo_path('crates/guatiao/tests/vectors/destinations.json'), text)
    call guatiao_parse(text, GUATIAO_FORMAT_JSON, file)
    cases = file%key('cases')
    call check(cases%length() > 0, 'there are cases')
    refusals = 0
    do i = 1, cases%length()
      one = cases%item(i)
      call one%get_key('name', name)
      call one%get_key('placeholder', mark)
      schema = one%key('schema')
      submitted = one%key('submitted')
      stored = one%key('stored')
      call guatiao_destinations_changed(schema, submitted, stored, mark, found)
      call check_bounds(found, one%key('changed'), name // ': changed')
      call guatiao_unredact(schema, submitted, stored, mark, back, st, msg, found)
      if (one%has('refused')) then
        refusals = refusals + 1
        call check_status(st, GUATIAO_ERR_BAD_VALUE, name)
        call check(allocated(found), name // ': refused')
        if (.not. allocated(found)) cycle
        call check_bounds(found, one%key('refused'), name // ': refused')
        call check(index(msg, 's3cret') == 0, name // ': no secret in the message')
        do k = 1, size(found)
          call check(index(msg, "'" // found(k)%key // "'") > 0, name // ': each path in the message')
        end do
      else
        call check_status(st, GUATIAO_OK, name)
        call check(.not. allocated(found), name // ': nothing refused')
        call guatiao_emit(back, GUATIAO_FORMAT_JSON, got)
        item = one%key('value')
        call guatiao_emit(item, GUATIAO_FORMAT_JSON, want)
        call check_text(got, want, name)
      end if
    end do
    call check(refusals > 0, 'some are refused')
  end subroutine

  ! The shared vectors every language runs; every secret starts with s3cret.
  subroutine secrets_stand_where_the_vectors_say()
    type(guatiao_value) :: file, cases, one, schema, value, hidden, places, place
    type(guatiao_secret_place), allocatable :: found(:)
    character(:), allocatable :: text, name, mark, got, want, shown
    logical :: declared
    integer :: i, k, st
    call read_file(repo_path('crates/guatiao/tests/vectors/secret_places.json'), text)
    call guatiao_parse(text, GUATIAO_FORMAT_JSON, file)
    cases = file%key('cases')
    call check(cases%length() > 0, 'there are cases')
    do i = 1, cases%length()
      one = cases%item(i)
      call one%get_key('name', name)
      call one%get_key('placeholder', mark)
      schema = one%key('schema')
      value = one%key('value')
      call guatiao_secret_places(schema, value, found)
      call check(allocated(found), name // ': answered')
      if (.not. allocated(found)) cycle
      places = one%key('places')
      call check(size(found) == places%length(), name // ': how many')
      shown = ''
      do k = 1, min(size(found), places%length())
        place = places%item(k)
        call place%get_key('key', want)
        call check_text(found(k)%key, want, name // ': key')
        call place%get_key('declared', declared)
        call check(found(k)%declared .eqv. declared, name // ': declared')
        shown = shown // found(k)%key
      end do
      call check(index(shown, 's3cret') == 0, name // ': no secret in the answer')
      call guatiao_redact(schema, value, mark, hidden)
      call guatiao_emit(hidden, GUATIAO_FORMAT_JSON, got)
      place = one%key('redacted')
      call guatiao_emit(place, GUATIAO_FORMAT_JSON, want)
      call check_text(got, want, name // ': redacted')
    end do
    print '(i0, a)', cases%length(), ' secret_places cases ran'
    call guatiao_secret_places(guatiao_of(5), value, found, st)
    call check_status(st, GUATIAO_ERR_WRONG_KIND, 'a schema that is no map')
  end subroutine

  subroutine check_bounds(got, want, what)
    type(guatiao_bound), intent(in) :: got(:)
    type(guatiao_value), intent(in) :: want
    character(*), intent(in) :: what
    type(guatiao_value) :: one
    character(:), allocatable :: text
    integer :: i
    call check(size(got) == want%length(), what // ': how many')
    do i = 1, min(size(got), want%length())
      one = want%item(i)
      call one%get_key('key', text)
      call check_text(got(i)%key, text, what)
      call check(allocated(got(i)%by) .eqv. one%has('by'), what // ': whether by is there')
      if (.not. allocated(got(i)%by) .or. .not. one%has('by')) cycle
      call one%get_key('by', text)
      call check_text(got(i)%by, text, what // ': by')
    end do
  end subroutine

end program test_schema
