! This Source Code Form is subject to the terms of the Mozilla Public
! License, v. 2.0. If a copy of the MPL was not distributed with this
! file, You can obtain one at https://mozilla.org/MPL/2.0/.

!> The kind modules guatiao-kind writes: the committed greeter kinds and
!> shape kinds are what their documents write, and a document no module
!> can be written from is refused, naming the place.
program test_kind_writer
  use guatiao
  use guatiao_kind_writer
  use harness
  implicit none

  call setup()
  call committed_modules_are_current()
  call refusals()
  call optional_before_required()
  call records_left_out()
  call finish('kind_writer')

contains

  subroutine committed_modules_are_current()
    integer :: st
    character(:), allocatable :: msg
    msg = ''
    call guatiao_write_kinds(repo_path('examples/greeter_kind/include/greeter_kind.kinds.json'), &
                             repo_path('examples/greeter_kind/fortran/src/greeter_kinds.F90'), check=.true., &
                             stat=st, errmsg=msg)
    call check(st == GUATIAO_OK, 'the greeter kinds are what their document writes: ' // msg)
    call guatiao_write_kinds('test/shape_kind.kinds.json', 'test/shape_kinds.F90', check=.true., stat=st, errmsg=msg)
    call check(st == GUATIAO_OK, 'the shape kinds are what their document writes: ' // msg)
    call guatiao_write_kinds('test/vault.kinds.json', 'test/vault_kinds.F90', check=.true., stat=st, errmsg=msg)
    call check(st == GUATIAO_OK, 'the vault kinds are what their document writes: ' // msg)
    call guatiao_write_kinds(repo_path('examples/shelf_kind/include/shelf_kind.kinds.json'), &
                             repo_path('examples/shelf_kind/fortran/src/shelf_kinds.F90'), check=.true., &
                             stat=st, errmsg=msg)
    call check(st == GUATIAO_OK, 'the shelf kinds after they grew are what their document writes: ' // msg)
    call guatiao_write_kinds(repo_path('examples/shelf_kind/born/include/shelf_kind.kinds.json'), &
                             repo_path('examples/shelf_kind/born/fortran/src/shelf_kinds.F90'), check=.true., &
                             stat=st, errmsg=msg)
    call check(st == GUATIAO_OK, 'the shelf kinds as they were born are what their document writes: ' // msg)
    call written('examples/tally_kind/include/tally_kind.kinds.json', 'tally_kinds')
  end subroutine

  ! A document another language wrote is written as a module too.
  subroutine written(document, module)
    character(*), intent(in) :: document, module
    character(:), allocatable :: json, text, msg
    integer :: st
    msg = ''
    call read_file(repo_path(document), json)
    call guatiao_kinds_source(json, module, 'x.kinds.json', text, st, msg)
    call check(st == GUATIAO_OK .and. index(text, 'module ' // module) > 0, document // ' is written: ' // msg)
  end subroutine

  subroutine refusals()
    character(*), parameter :: HEAD = '{"kinds": [{"name": "k", "floor_hash": 1, "object": false, ' // &
                                      '"slots": [{"name": "f", "required": true, "fallible": false, "args": ['
    character(*), parameter :: FALLIBLE = '{"kinds": [{"name": "k", "floor_hash": 1, "object": false, ' // &
                                          '"slots": [{"name": "f", "required": true, "fallible": true, "args": ['
    call refused(HEAD // '{"name": "o", "type": "object", "kind": "k", "pass": "lent"}]}]}]}', 'on a fallible slot only')
    call refused(HEAD // '{"name": "b", "type": "bytes_mut"}]}]}]}', 'on an object kind only')
    call refused(FALLIBLE // '{"name": "o", "type": "object", "kind": "far", "pass": "lent"}]}]}]}', &
                 'the object kind far is not in this document')
    call refused(FALLIBLE // '{"name": "o", "type": "object", "kind": "k", "pass": "lent"}]}]}]}', &
                 'k is a kind but no object kind')
    call refused(HEAD // '{"name": "a", "type": "i8"}, {"name": "a", "type": "i8"}]}]}]}', 'names `a` a second time')
    call refused(HEAD // '{"name": "a", "type": "i8"}, {"name": "A", "type": "i8"}]}]}]}', &
                 'two arguments are A in Fortran, which ignores case')
    call refused('{"kinds": [{"name": "k", "floor_hash": 1, "object": false, "slots": []}]}', &
                 'an empty table serves nothing')
    call refused(HEAD // ']}, {"name": "f", "required": true, "fallible": false, "args": []}]}]}', 'names `f` a second time')
    call refused(HEAD // ']}, {"name": "destroy", "required": true, "fallible": false, "args": []}]}]}', &
                 'destroy names no method')
    call refused(HEAD // '], "answer": {"type": "bytes"}}]}]}', 'which no answer is')
    call refused(HEAD // '{"name": "a", "type": "i8"}, {"name": "A", "type": "i8"}]}]}]}', 'which ignores case')
    call carried(HEAD // '{"name": "v", "type": "value", "pass": "lent"}]}]}]}', 'guatiao_end_lent_value')
    call carried(HEAD // '{"name": "v", "type": "value", "pass": "taken"}]}]}]}', 'guatiao_taken_value')
    call carried(HEAD // '{"name": "v", "type": "value", "pass": "taken"}]}]}]}', 'guatiao_hand_over(v, GUATIAO_TAG_ABSENT')
    call refused(HEAD // ']}, {"name": "kind", "required": true, "fallible": false, "args": []}]}]}', &
                 'two things in the module would be named k_kind')
    call refused('{"kinds": [{"name": "k", "floor_hash": 1, "object": false, "slots": [' // &
                 '{"name": "k", "required": true, "fallible": false, "args": []}]}]}', 'k names no method')
    call refused('{"kinds": [', 'not a value')
    call refused('{"kinds": 3}', 'kinds')
  end subroutine

  ! An optional slot may come before a required one, as in a trait.
  subroutine optional_before_required()
    character(:), allocatable :: text, msg
    integer :: st
    msg = ''
    call guatiao_kinds_source('{"kinds": [{"name": "k", "floor_hash": 1, "object": false, "slots": [' // &
                              '{"name": "f", "required": false, "fallible": false, "args": []}, ' // &
                              '{"name": "g", "required": true, "fallible": false, "args": []}]}]}', &
                              'k_kinds', 'k.kinds.json', text, st, msg)
    call check(st == GUATIAO_OK .and. index(text, 'module k_kinds') > 0, 'an optional slot first is written: ' // msg)
  end subroutine

  ! A kind lending records, and one opening it, are left out, a comment
  ! saying why; the document's other kinds are written.
  subroutine records_left_out()
    character(*), parameter :: WHY = 'slot `pull` takes records (`Unit`), which only Rust and C carry'
    character(*), parameter :: RUN = '{"name": "run", "floor_hash": 4180370995, "object": true, "slots": [' // &
      '{"name": "pull", "required": true, "fallible": true, "args": [{"name": "units", "type": "records", ' // &
      '"record": "Unit", "layout": 2401305515}], "answer": {"type": "u64"}}]}'
    character(*), parameter :: DOCUMENT = '{"kinds": [' // &
      '{"name": "converter", "floor_hash": 2, "object": false, "slots": [{"name": "open", "required": true, ' // &
      '"fallible": true, "args": [], "answer": {"type": "object", "kind": "run"}}]}, ' // RUN // ', ' // &
      '{"name": "plain", "floor_hash": 3, "object": false, "slots": [{"name": "n", "required": true, ' // &
      '"fallible": false, "args": [], "answer": {"type": "u32"}}]}]}'
    character(:), allocatable :: text, msg
    integer :: st
    msg = ''
    call guatiao_kinds_source(DOCUMENT, 'k_kinds', 'k.kinds.json', text, st, msg)
    call check(st == GUATIAO_OK, 'a document with kinds only Rust and C carry is written: ' // msg)
    call check(index(text, '! The kind run is not written for Fortran:' // achar(10) // '!   ' // WHY // '.') > 0, &
               'the lender is left out, saying why')
    call check(index(text, '! The kind converter is not written for Fortran:' // achar(10) // &
                     '!   `converter` opens a `run`: ' // WHY // '.') > 0, 'the opener is left out, saying why')
    call check(index(text, 'plain_kind') > 0, 'the other kind is written')
    call check(index(text, 'converter_kind') == 0 .and. index(text, 'run_kind') == 0, 'no description of either')
    call refused('{"kinds": [' // RUN(:index(RUN, '"object": true') - 1) // '"object": false' // &
                 RUN(index(RUN, '"object": true') + len('"object": true'):) // ']}', 'on an object kind only')
  end subroutine

  ! A document the module is written from, the text holding `says`.
  subroutine carried(document, says)
    character(*), intent(in) :: document, says
    character(:), allocatable :: text, msg
    integer :: st
    msg = ''
    call guatiao_kinds_source(document, 'k_kinds', 'k.kinds.json', text, st, msg)
    call check(st == GUATIAO_OK .and. index(text, says) > 0, 'written with ' // says // ': ' // msg)
  end subroutine

  subroutine refused(document, says)
    character(*), intent(in) :: document, says
    character(:), allocatable :: text, msg
    integer :: st
    msg = ''
    call guatiao_kinds_source(document, 'k_kinds', 'k.kinds.json', text, st, msg)
    call check(st /= GUATIAO_OK, 'refused: ' // says)
    call check(index(msg, says) > 0 .and. index(msg, 'k.kinds.json: ') == 1, 'naming the place: ' // msg)
    call check(len(text) == 0, 'nothing written: ' // says)
  end subroutine

end program
