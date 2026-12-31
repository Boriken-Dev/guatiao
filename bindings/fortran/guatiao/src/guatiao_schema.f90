! This Source Code Form is subject to the terms of the Mozilla Public
! License, v. 2.0. If a copy of the MPL was not distributed with this
! file, You can obtain one at https://mozilla.org/MPL/2.0/.

!> Schemas: checking a value against one, hiding what one marks secret,
!> describing an object field by field, and a configuration as a derived
!> type that describes and decodes itself.
module guatiao_schema
  use, intrinsic :: iso_c_binding
  use, intrinsic :: iso_fortran_env, only: int64, real64
  use guatiao_c
  use guatiao_native
  use guatiao_errors
  use guatiao_values
  implicit none
  private

  public :: guatiao_validate, guatiao_redact, guatiao_unredact, guatiao_bound, &
            guatiao_destinations_changed, guatiao_secret_place, guatiao_secret_places, &
            guatiao_schema_builder, &
            guatiao_object_schema, guatiao_config, &
            guatiao_schema_of, guatiao_decode_config

  !> A secret to type again: its path (`relays[0].key`), and the
  !> destination that changed (`relays[0].url`), unallocated where nothing
  !> is stored for the placeholder. List indexes are from 0, as in every
  !> guatiao path.
  type :: guatiao_bound
    character(:), allocatable :: key
    character(:), allocatable :: by
  end type

  !> One place a value holds a secret, or something nothing describes: its
  !> path (`relays[0].key`, empty for the whole value; list indexes are from
  !> 0) and whether the schema marks a secret there (`.false.` where nothing
  !> describes the value, which may be no secret at all). Never a value.
  type :: guatiao_secret_place
    character(:), allocatable :: key
    logical :: declared = .false.
  end type

  !> An object schema built field by field: `{"type": "object",
  !> "properties": {...}, "required": [...], "additionalProperties": false}`.
  type :: guatiao_schema_builder
    type(guatiao_value) :: doc
  contains
    procedure :: string_field => builder_string
    procedure :: integer_field => builder_integer
    procedure :: number_field => builder_number
    procedure :: boolean_field => builder_boolean
    procedure :: field => builder_field
    procedure :: value => builder_value
  end type

  !> A configuration: a derived type that says what it takes and reads it.
  type, abstract :: guatiao_config
  contains
    procedure(config_describe), deferred :: describe
    procedure(config_decode), deferred :: decode
  end type

  abstract interface
    !> Adds this configuration's fields to `schema`.
    subroutine config_describe(self, schema)
      import :: guatiao_config, guatiao_schema_builder
      class(guatiao_config), intent(in) :: self
      type(guatiao_schema_builder), intent(inout) :: schema
    end subroutine
    !> Reads `value`, already checked against the schema, into `self`.
    subroutine config_decode(self, value, error)
      import :: guatiao_config, guatiao_value, guatiao_error
      class(guatiao_config), intent(inout) :: self
      type(guatiao_value), intent(in) :: value
      type(guatiao_error), allocatable, intent(out) :: error
    end subroutine
  end interface

contains

  !> Whether what `value` names fits `schema`: GUATIAO_OK, or
  !> GUATIAO_ERR_BAD_VALUE with `why` holding the map that says why.
  recursive subroutine guatiao_validate(schema, value, why, stat, errmsg)
    type(guatiao_value), intent(in) :: schema, value
    type(guatiao_value), intent(inout), optional :: why
    integer, intent(out), optional :: stat
    character(:), allocatable, intent(inout), optional :: errmsg
    type(c_ptr) :: ps, pv, out
    integer :: st
    character(:), allocatable :: msg
    type(guatiao_value) :: answer, said
    call gt_need(GT_CORE, st, msg)
    if (st == GUATIAO_OK) then
      ps = gt_node(schema)
      pv = gt_node(value)
      if (.not. c_associated(ps) .or. .not. c_associated(pv)) then
        st = GUATIAO_ERR_NOT_FOUND
        msg = 'guatiao: nothing to check, or nothing to check it against'
      else
        call gt_new_owned(answer, gt_default_alloc(), out)
        st = gt_schema_validate(ps, pv, gt_default_alloc(), out)
        if (st /= GUATIAO_OK) then
          said = answer%key('message')
          msg = 'guatiao: ' // said%string_or('the value does not fit its schema')
        end if
        if (present(why)) why = answer
      end if
    end if
    call gt_report(st, msg, stat, errmsg)
  end subroutine

  !> A copy of what `value` names with every field `schema` marks
  !> (`x-sensitive`, `writeOnly`) replaced by `placeholder`, and whatever
  !> it does not describe hidden too.
  recursive subroutine guatiao_redact(schema, value, placeholder, shown, stat, errmsg)
    type(guatiao_value), intent(in) :: schema, value
    character(*), intent(in), target :: placeholder
    type(guatiao_value), intent(inout) :: shown
    integer, intent(out), optional :: stat
    character(:), allocatable, intent(inout), optional :: errmsg
    type(c_ptr) :: ps, pv, out
    integer :: st
    character(:), allocatable :: msg
    type(guatiao_value) :: answer
    call gt_need(GT_CORE, st, msg)
    if (st == GUATIAO_OK) then
      ps = gt_node(schema)
      pv = gt_node(value)
      if (.not. c_associated(ps) .or. .not. c_associated(pv)) then
        st = GUATIAO_ERR_NOT_FOUND
        msg = 'guatiao: nothing to redact'
      else
        call gt_new_owned(answer, gt_default_alloc(), out)
        st = gt_schema_redact(ps, pv, gt_view(placeholder), gt_default_alloc(), out)
        if (st == GUATIAO_OK) then
          shown = answer
        else
          msg = 'guatiao: the schema is not a map'
        end if
      end if
    end if
    call gt_report(st, msg, stat, errmsg)
  end subroutine

  !> `submitted` (what a form returned from `guatiao_redact` of `stored`)
  !> with every secret position holding `placeholder` replaced by the value
  !> at the same position in `stored`.
  !>
  !> A schema with no `x-destination` protects nothing: whoever may submit
  !> the form sends the stored password to a host of their choosing. Mark
  !> each host, port and address `destination`.
  !>
  !> The positions are those `guatiao_redact` replaces, paired by key and
  !> the arm a variant selects, a list's elements by the field marked
  !> `x-identity`. With no such field they pair by content: an element as
  !> redaction shows it, so no secret counts, an undeclared key not
  !> counting, and a declared key left out, null or empty, or holding its
  !> default being one and the same. A content one element of each list has
  !> pairs them wherever they stand; one several have pairs each with its
  !> own place, only when those places are the same in both lists, not
  !> counting an added one that holds no placeholder; then one element left
  !> over on each side, at one place, pairs. Anything else pairs with
  !> nothing and is refused: two entries edited in one call, or one moved
  !> and edited. A secret holding anything else is kept as typed. A
  !> placeholder bound by a destination that changed, or with nothing stored
  !> for it, is `GUATIAO_ERR_BAD_VALUE`: `refused` is every secret to type
  !> again (unallocated for any other outcome), and `errmsg` names them,
  !> never a value.
  recursive subroutine guatiao_unredact(schema, submitted, stored, placeholder, restored, stat, errmsg, refused)
    type(guatiao_value), intent(in) :: schema, submitted, stored
    character(*), intent(in), target :: placeholder
    type(guatiao_value), intent(inout) :: restored
    integer, intent(out), optional :: stat
    character(:), allocatable, intent(inout), optional :: errmsg
    type(guatiao_bound), allocatable, intent(out), optional :: refused(:)
    type(c_ptr) :: ps, pf, pt, out, why
    integer :: st
    character(:), allocatable :: msg
    type(guatiao_value) :: answer, list
    type(guatiao_bound), allocatable :: found(:)
    call gt_need(GT_CORE, st, msg)
    if (st == GUATIAO_OK) then
      ps = gt_node(schema)
      pf = gt_node(submitted)
      pt = gt_node(stored)
      if (.not. c_associated(ps) .or. .not. c_associated(pf) .or. .not. c_associated(pt)) then
        st = GUATIAO_ERR_NOT_FOUND
        msg = 'guatiao: nothing to unredact'
      else
        call gt_new_owned(answer, gt_default_alloc(), out)
        call gt_new_owned(list, gt_default_alloc(), why)
        st = gt_schema_unredact(ps, pf, pt, gt_view(placeholder), gt_default_alloc(), out, why)
        if (st == GUATIAO_OK) then
          restored = answer
        else if (list%tag() == GUATIAO_TAG_LIST) then
          call read_bounds(list, found)
          msg = 'guatiao: ' // typed_again(found)
          if (present(refused)) call move_alloc(found, refused)
        else if (st == GUATIAO_ERR_WRONG_KIND) then
          msg = 'guatiao: the schema is not a map'
        else
          msg = 'guatiao: the value could not be unredacted'
        end if
      end if
    end if
    call gt_report(st, msg, stat, errmsg)
  end subroutine

  !> The comparison `guatiao_unredact` refuses by, alone, refusing nothing:
  !> every secret whose destination changed, typed new or left alone, each
  !> name of a secret kept elsewhere (`x-secret-name`) that is bound or
  !> changed, and each `placeholder` nothing is stored for.
  recursive subroutine guatiao_destinations_changed(schema, submitted, stored, placeholder, changed, stat, errmsg)
    type(guatiao_value), intent(in) :: schema, submitted, stored
    character(*), intent(in), target :: placeholder
    type(guatiao_bound), allocatable, intent(out) :: changed(:)
    integer, intent(out), optional :: stat
    character(:), allocatable, intent(inout), optional :: errmsg
    type(c_ptr) :: ps, pf, pt, out
    integer :: st
    character(:), allocatable :: msg
    type(guatiao_value) :: answer
    call gt_need(GT_CORE, st, msg)
    if (st == GUATIAO_OK) then
      ps = gt_node(schema)
      pf = gt_node(submitted)
      pt = gt_node(stored)
      if (.not. c_associated(ps) .or. .not. c_associated(pf) .or. .not. c_associated(pt)) then
        st = GUATIAO_ERR_NOT_FOUND
        msg = 'guatiao: nothing to compare'
      else
        call gt_new_owned(answer, gt_default_alloc(), out)
        st = gt_schema_destinations_changed(ps, pf, pt, gt_view(placeholder), gt_default_alloc(), out)
        if (st == GUATIAO_OK) then
          call read_bounds(answer, changed)
        else if (st == GUATIAO_ERR_WRONG_KIND) then
          msg = 'guatiao: the schema is not a map'
        else
          msg = 'guatiao: the values could not be compared'
        end if
      end if
    end if
    call gt_report(st, msg, stat, errmsg)
  end subroutine

  !> Where the secrets of `value` stand: every place `guatiao_redact`
  !> replaces, in the document's order, as `places`. For a host that keeps
  !> secrets apart from its settings. `key` is the path, empty for the whole
  !> value; `declared` is `.true.` where the schema marks a secret and
  !> `.false.` where nothing describes the value (a key it does not declare,
  !> a value no arm takes, a map or a list where a scalar is named), which
  !> the host may decide by a rule of its own. A place is listed whatever it
  !> holds, a null included; a secret that is a map or a list is one place.
  !> Paths and flags only, never a value. Local `$ref`s are followed.
  !> `GUATIAO_ERR_WRONG_KIND` for a schema that is not a map.
  recursive subroutine guatiao_secret_places(schema, value, places, stat, errmsg)
    type(guatiao_value), intent(in) :: schema, value
    type(guatiao_secret_place), allocatable, intent(out) :: places(:)
    integer, intent(out), optional :: stat
    character(:), allocatable, intent(inout), optional :: errmsg
    type(c_ptr) :: ps, pv, out
    integer :: st, i
    character(:), allocatable :: msg
    type(guatiao_value) :: answer, one
    call gt_need(GT_CORE, st, msg)
    if (st == GUATIAO_OK) then
      ps = gt_node(schema)
      pv = gt_node(value)
      if (.not. c_associated(ps) .or. .not. c_associated(pv)) then
        st = GUATIAO_ERR_NOT_FOUND
        msg = 'guatiao: nothing to look in'
      else
        call gt_new_owned(answer, gt_default_alloc(), out)
        st = gt_schema_secret_places(ps, pv, gt_default_alloc(), out)
        if (st == GUATIAO_OK) then
          allocate (places(answer%length()))
          do i = 1, size(places)
            one = answer%item(i)
            call one%get_key('key', places(i)%key)
            call one%get_key('declared', places(i)%declared)
          end do
        else if (st == GUATIAO_ERR_WRONG_KIND) then
          msg = 'guatiao: the schema is not a map'
        else
          msg = 'guatiao: the secrets could not be placed'
        end if
      end if
    end if
    call gt_report(st, msg, stat, errmsg)
  end subroutine

  recursive subroutine read_bounds(list, found)
    type(guatiao_value), intent(in) :: list
    type(guatiao_bound), allocatable, intent(out) :: found(:)
    type(guatiao_value) :: one
    integer :: i
    allocate (found(list%length()))
    do i = 1, size(found)
      one = list%item(i)
      call one%get_key('key', found(i)%key)
      if (one%has('by')) call one%get_key('by', found(i)%by)
    end do
  end subroutine

  recursive function typed_again(refused) result(msg)
    type(guatiao_bound), intent(in) :: refused(:)
    character(:), allocatable :: msg
    integer :: i
    msg = 'these secrets have to be typed again: '
    do i = 1, size(refused)
      if (i > 1) msg = msg // ', '
      msg = msg // "'" // refused(i)%key // "'"
      if (allocated(refused(i)%by)) then
        msg = msg // " ('" // refused(i)%by // "' changed)"
      else
        msg = msg // ' (nothing is stored for it)'
      end if
    end do
  end function

  !> An empty object schema to add fields to.
  recursive function guatiao_object_schema(title, description) result(s)
    character(*), intent(in), optional :: title, description
    type(guatiao_schema_builder) :: s
    s%doc = guatiao_map()
    call s%doc%set('type', 'object')
    if (present(title)) call s%doc%set('title', title)
    if (present(description)) call s%doc%set('description', description)
    call s%doc%set('properties', guatiao_map())
    call s%doc%set('additionalProperties', .false.)
  end function

  ! A new property `name` of `json_type`, required unless said otherwise.
  recursive subroutine property(self, name, json_type, description, required, field)
    class(guatiao_schema_builder), intent(inout) :: self
    character(*), intent(in) :: name, json_type
    character(*), intent(in), optional :: description
    logical, intent(in) :: required
    type(guatiao_value), intent(inout) :: field
    type(guatiao_value) :: props
    props = self%doc%key('properties')
    call props%set(name, guatiao_map())
    field = props%key(name)
    call field%set('type', json_type)
    if (present(description)) call field%set('description', description)
    if (required) call require(self, name)
  end subroutine

  recursive subroutine require(self, name)
    class(guatiao_schema_builder), intent(inout) :: self
    character(*), intent(in) :: name
    type(guatiao_value) :: list
    if (.not. self%doc%has('required')) call self%doc%set('required', guatiao_list())
    list = self%doc%key('required')
    call list%push(name)
  end subroutine

  recursive logical function wanted(required, has_default)
    logical, intent(in), optional :: required
    logical, intent(in) :: has_default
    wanted = .not. has_default
    if (present(required)) wanted = required
  end function

  !> A text field. Required unless `required` says otherwise or it has a
  !> default; `sensitive` marks it a secret (`x-sensitive`), `destination`
  !> what decides who receives its neighbours' secrets (`x-destination`;
  !> `destination_origin` a URL whose path may change), `identity` the name
  !> of a list's element (`x-identity`), `secret_name` the name of a secret
  !> kept elsewhere (`x-secret-name`).
  recursive subroutine builder_string(self, name, description, default, min_length, max_length, pattern, format, &
                            sensitive, required, destination, destination_origin, identity, secret_name)
    class(guatiao_schema_builder), intent(inout) :: self
    character(*), intent(in) :: name
    character(*), intent(in), optional :: description, default, pattern, format
    integer, intent(in), optional :: min_length, max_length
    logical, intent(in), optional :: sensitive, required, destination, destination_origin, identity, secret_name
    type(guatiao_value) :: f
    call property(self, name, 'string', description, wanted(required, present(default)), f)
    if (present(default)) call f%set('default', default)
    if (present(min_length)) call f%set('minLength', min_length)
    if (present(max_length)) call f%set('maxLength', max_length)
    if (present(pattern)) call f%set('pattern', pattern)
    if (present(format)) call f%set('format', format)
    call mark(f, 'x-sensitive', sensitive)
    if (present(destination_origin)) then
      if (destination_origin) call f%set('x-destination', 'origin')
    end if
    ! After it: given both, the stricter stands.
    call mark(f, 'x-destination', destination)
    call mark(f, 'x-identity', identity)
    call mark(f, 'x-secret-name', secret_name)
  end subroutine

  recursive subroutine mark(field, keyword, on)
    type(guatiao_value), intent(inout) :: field
    character(*), intent(in) :: keyword
    logical, intent(in), optional :: on
    if (.not. present(on)) return
    if (on) call field%set(keyword, .true.)
  end subroutine

  !> An integer field, with optional bounds; `destination` (a port) and
  !> `identity` as for a text field.
  recursive subroutine builder_integer(self, name, description, default, minimum, maximum, required, &
                             destination, identity)
    class(guatiao_schema_builder), intent(inout) :: self
    character(*), intent(in) :: name
    character(*), intent(in), optional :: description
    integer(int64), intent(in), optional :: default, minimum, maximum
    logical, intent(in), optional :: required, destination, identity
    type(guatiao_value) :: f
    call property(self, name, 'integer', description, wanted(required, present(default)), f)
    if (present(default)) call f%set('default', default)
    if (present(minimum)) call f%set('minimum', minimum)
    if (present(maximum)) call f%set('maximum', maximum)
    call mark(f, 'x-destination', destination)
    call mark(f, 'x-identity', identity)
  end subroutine

  !> A number field, with optional bounds.
  recursive subroutine builder_number(self, name, description, default, minimum, maximum, required)
    class(guatiao_schema_builder), intent(inout) :: self
    character(*), intent(in) :: name
    character(*), intent(in), optional :: description
    real(real64), intent(in), optional :: default, minimum, maximum
    logical, intent(in), optional :: required
    type(guatiao_value) :: f
    call property(self, name, 'number', description, wanted(required, present(default)), f)
    if (present(default)) call f%set('default', default)
    if (present(minimum)) call f%set('minimum', minimum)
    if (present(maximum)) call f%set('maximum', maximum)
  end subroutine

  !> A boolean field; `destination` (whether to use TLS) as for a text field.
  recursive subroutine builder_boolean(self, name, description, default, required, destination)
    class(guatiao_schema_builder), intent(inout) :: self
    character(*), intent(in) :: name
    character(*), intent(in), optional :: description
    logical, intent(in), optional :: default, required, destination
    type(guatiao_value) :: f
    call property(self, name, 'boolean', description, wanted(required, present(default)), f)
    if (present(default)) call f%set('default', default)
    call mark(f, 'x-destination', destination)
  end subroutine

  !> A field whose schema is written out in full (a copy of `schema`).
  recursive subroutine builder_field(self, name, schema, required)
    class(guatiao_schema_builder), intent(inout) :: self
    character(*), intent(in) :: name
    type(guatiao_value), intent(in) :: schema
    logical, intent(in), optional :: required
    type(guatiao_value) :: props
    props = self%doc%key('properties')
    call props%set(name, schema)
    if (wanted(required, .false.)) call require(self, name)
  end subroutine

  !> The schema document built so far.
  recursive function builder_value(self) result(v)
    class(guatiao_schema_builder), intent(in) :: self
    type(guatiao_value) :: v
    v = self%doc
  end function

  !> The schema a configuration type describes.
  recursive function guatiao_schema_of(config) result(schema)
    class(guatiao_config), intent(in) :: config
    type(guatiao_value) :: schema
    type(guatiao_schema_builder) :: b
    b = guatiao_object_schema()
    call config%describe(b)
    schema = b%value()
  end function

  !> Checks `value` against the configuration's schema, then decodes it
  !> into `config`.
  recursive subroutine guatiao_decode_config(config, value, stat, errmsg)
    class(guatiao_config), intent(inout) :: config
    type(guatiao_value), intent(in) :: value
    integer, intent(out), optional :: stat
    character(:), allocatable, intent(inout), optional :: errmsg
    type(guatiao_value) :: schema
    type(guatiao_error), allocatable :: error
    integer :: st
    character(:), allocatable :: msg
    schema = guatiao_schema_of(config)
    call guatiao_validate(schema, value, stat=st, errmsg=msg)
    if (st == GUATIAO_OK) then
      call config%decode(value, error)
      call gt_report_error(error, stat, errmsg)
    else
      call gt_report(st, msg, stat, errmsg)
    end if
  end subroutine

end module guatiao_schema
