! This Source Code Form is subject to the terms of the Mozilla Public
! License, v. 2.0. If a copy of the MPL was not distributed with this
! file, You can obtain one at https://mozilla.org/MPL/2.0/.

!> A kind that grew: the hash of each generation as the library gives
!> them against the shared vectors, what a document may not declare (in
!> the library words, and the few this binding adds), what guatiao-kind
!> writes for such a kind, and every rule a table of one is read by.
program test_generations
  use, intrinsic :: iso_c_binding
  use, intrinsic :: iso_fortran_env, only: int64
  use guatiao
  use guatiao_c, only: gt_kind_header
  use guatiao_serde
  use guatiao_kind_writer
  use harness
  implicit none

  ! A kind that grew once: `count` it was born with, `capacity` after.
  character(*), parameter :: BORN_SLOT = '{"name": "count", "required": true, "fallible": false, "args": [], ' // &
                                         '"answer": {"type": "u64"}}'
  character(*), parameter :: LATER_SLOT = '{"name": "capacity", "required": false, "fallible": false, ' // &
                                          '"since": 1, "args": [], "answer": {"type": "u64"}}'

  call setup()
  call the_shared_vectors()
  call generations_of_another_length_are_refused()
  call what_this_binding_refuses()
  call the_written_module()
  call reading_a_table()
  call finish('generations')

contains

  ! A document of one kind named tray: `head` after its floor hash, then
  ! its slots.
  function tray(head, slots) result(doc)
    character(*), intent(in) :: head, slots
    character(:), allocatable :: doc
    doc = '{"kinds": [{"name": "tray", "floor_hash": 1' // head // ', "object": false, "slots": [' // slots // ']}]}'
  end function

  ! ---- the description ---------------------------------------------------

  !> The library hashes each generation as the vectors say, and a module is
  !> written for each kind holding those hashes; what the vectors refuse is
  !> refused, in the words they give.
  subroutine the_shared_vectors()
    type(guatiao_value) :: vectors, list, v, kind, hashes, item
    character(:), allocatable :: json, kind_text, text, msg, doc, name, why
    integer :: st, i, g, n, objects
    integer(c_int32_t) :: hash
    integer(int64) :: want
    call read_file(repo_path('crates/guatiao-derive/tests/vectors/floor_hash.json'), json)
    call check(len(json) > 0, 'the vectors are read')
    msg = ''
    call guatiao_parse(json, GUATIAO_FORMAT_JSON, vectors, stat=st, errmsg=msg)
    if (st /= GUATIAO_OK) then
      call skip('the vectors need guatiao_serde: ' // msg)
      return
    end if
    list = vectors%key('generations')
    call check(list%length() >= 2, 'the vectors hold kinds that grew')
    objects = 0
    do i = 1, list%length()
      v = list%item(i)
      item = v%key('object')
      if (item%bool_or(.false.)) objects = objects + 1
      item = v%key('name')
      name = item%string_or('')
      kind = guatiao_map()
      call kind%set('name', v%key('name'))
      call kind%set('floor_hash', v%key('floor_hash'))
      call kind%set('generations', v%key('generations'))
      call kind%set('object', v%key('object'))
      call kind%set('slots', v%key('slots'))
      call guatiao_emit(kind, GUATIAO_FORMAT_JSON, kind_text)
      hashes = v%key('generations')
      n = hashes%length()
      do g = 0, n
        if (g == 0) then
          item = v%key('floor_hash')
        else
          item = hashes%item(g)
        end if
        want = item%int_or(-1_int64)
        call guatiao_generation_hash(kind_text, g, hash, st, msg)
        call check(st == GUATIAO_OK .and. iand(int(hash, int64), 4294967295_int64) == want, &
                   name // ': generation ' // itoa(g) // ' hashes as the vectors say ' // msg)
      end do
      call guatiao_generation_hash(kind_text, n + 1, hash, st, msg)
      call check_status(st, GUATIAO_ERR_NOT_FOUND, name // ': no generation past the last')
      doc = '{"kinds": [' // kind_text // ']}'
      call guatiao_kinds_source(doc, 'v_kinds', 'v.kinds.json', text, st, msg)
      call check(st == GUATIAO_OK, name // ': a module is written ' // msg)
      do g = 1, n
        item = hashes%item(g)
        call check(index(text, upper(name) // '_GENERATION_' // itoa(g) // ' = ' // &
                         bits(item%int_or(-1_int64))) > 0, &
                   name // ': the module holds generation ' // itoa(g) // '''s hash')
      end do
    end do
    call check(objects >= 1, 'an object kind among them')

    list = vectors%key('generations_refused')
    call check(list%length() >= 3, 'the vectors hold what a kind that grew may not declare')
    do i = 1, list%length()
      v = list%item(i)
      item = v%key('name')
      name = item%string_or('')
      item = v%key('why')
      why = item%string_or('?')
      kind = guatiao_map()
      call kind%set('name', v%key('name'))
      call kind%set('floor_hash', 1)
      call kind%set('object', v%key('object'))
      call kind%set('slots', v%key('slots'))
      call guatiao_emit(kind, GUATIAO_FORMAT_JSON, kind_text)
      call refused('{"kinds": [' // kind_text // ']}', why)
      call guatiao_generation_hash(kind_text, 0, hash, st, msg)
      call check(st == GUATIAO_ERR_BAD_VALUE .and. index(msg, why) > 0, &
                 'the library hashes nothing of ' // name // ': ' // msg)
    end do
  end subroutine

  !> `generations` missing, of another length than the slots reach, or on a
  !> kind that never grew; a `since` of 0: the library words.
  subroutine generations_of_another_length_are_refused()
    call refused(tray('', BORN_SLOT // ', ' // LATER_SLOT), &
                 'is missing, and the slots reach generation 1: a kind that grew holds each later generation''s hash')
    call refused(tray(', "generations": []', BORN_SLOT // ', ' // LATER_SLOT), &
                 'holds 0 hashes, and the slots reach generation 1: one for each generation after the first')
    call refused(tray(', "generations": [1, 2]', BORN_SLOT // ', ' // LATER_SLOT), &
                 'holds 2 hashes, and the slots reach generation 1')
    call refused(tray(', "generations": [1]', BORN_SLOT), &
                 'is there, and no slot says `since`: a kind that never grew has no `generations`')
    call refused(tray(', "generations": [1]', BORN_SLOT // ', {"name": "capacity", "required": false, ' // &
                      '"fallible": false, "since": 0, "args": []}'), &
                 'is 0: a slot the kind was born with says no `since`')
  end subroutine

  !> What only a Fortran module could not hold: a later kind's types answer
  !> `generations`, and its table names each generation's word.
  subroutine what_this_binding_refuses()
    character(:), allocatable :: text, msg
    integer :: st
    call refused(tray(', "generations": [1]', BORN_SLOT // ', {"name": "generations", "required": false, ' // &
                      '"fallible": false, "since": 1, "args": []}'), &
                 'generations names no method a kind type that grew may have')
    call refused(tray(', "generations": [1]', BORN_SLOT // ', {"name": "tray_generation_1", "required": false, ' // &
                      '"fallible": false, "since": 1, "args": []}'), &
                 'tray_generation_1 names the word that starts generation 1')
    call refused(tray(', "generations": [1]', BORN_SLOT // ', {"name": "generation_1", "required": false, ' // &
                      '"fallible": false, "since": 1, "args": []}'), &
                 'two things in the module would be named tray_generation_1')
    ! A kind that never grew may name a slot so.
    msg = ''
    call guatiao_kinds_source(tray('', BORN_SLOT // ', {"name": "generations", "required": false, ' // &
                                   '"fallible": false, "args": []}'), 'k_kinds', 'k.kinds.json', text, st, msg)
    call check(st == GUATIAO_OK, 'a kind that never grew has a slot named generations: ' // msg)
  end subroutine

  !> The table keeps a word before the later slots, a served table fills
  !> it, and a remote answers `generations`; a kind that never grew is
  !> written as it was.
  subroutine the_written_module()
    character(:), allocatable :: text, json, msg
    integer :: st
    msg = ''
    call guatiao_kinds_source(tray(', "generations": [2999282920]', BORN_SLOT // ', ' // LATER_SLOT), &
                              'k_kinds', 'k.kinds.json', text, st, msg)
    call check(st == GUATIAO_OK, 'a kind that grew is written: ' // msg)
    call check(index(text, '    type(c_funptr) :: count = c_null_funptr' // achar(10) // '    ! Generation 1 starts') > 0 &
               .and. index(text, '    integer(c_intptr_t) :: tray_generation_1 = 0' // achar(10) // &
                           '    type(c_funptr) :: capacity = c_null_funptr') > 0, 'the word before the later slot')
    call check(index(text, 'TRAY_GENERATION_1 = -1295684376_c_int32_t  ! 2999282920') > 0, 'the hash as int32 bits')
    call check(index(text, 'gk_t%tray_generation_1 = guatiao_generation_word(TRAY_GENERATION_1)') > 0, &
               'every served table fills the word')
    call check(index(text, 'if (iand(gk_bits, 1) /= 0) gk_t%capacity = c_funloc(tray_capacity_slot)') > 0, &
               'the later slot is optional: filled when the provider says it serves it')
    call check(index(text, 'recursive function tray_serving(impl, capacity) result(gk_s)') > 0, &
               'the serving function names the later slot')
    call check(index(text, "case ('capacity'); i = 3") > 0, 'the remote calls past the word')
    call check(index(text, 'gk_k%generations = [TRAY_GENERATION_1]') > 0 .and. index(text, 'gk_k%words = [2]') > 0, &
               'the description holds the generations and where each word sits')
    call check(index(text, 'procedure :: generations => tray_remote_generations') > 0, 'the remote answers generations')
    call read_file(repo_path('examples/shelf_kind/born/include/shelf_kind.kinds.json'), json)
    call guatiao_kinds_source(json, 'shelf_kinds', 'shelf_kind.kinds.json', text, st, msg)
    call check(st == GUATIAO_OK .and. index(text, 'GENERATION') == 0 .and. index(text, 'generations') == 0 .and. &
               index(text, 'kind_of') == 0, 'a kind that never grew is written with nothing of generations')
  end subroutine

  ! ---- reading a table ---------------------------------------------------

  !> A table of a kind grown twice: `a`, `b`, then generation 1's word and
  !> `c`, then generation 2's word and `d`; slots 1 to 6 as `slot(i)`
  !> numbers them, 3 and 5 the words.
  subroutine reading_a_table()
    integer(c_size_t), parameter :: P = c_sizeof(c_null_funptr)
    integer, parameter :: HEADER = int(8 / P)
    integer(c_int32_t), parameter :: FLOOR = 12345_c_int32_t, G1 = 1111_c_int32_t, G2 = -2_c_int32_t
    integer(c_intptr_t), target :: t(HEADER + 8)
    type(guatiao_kind) :: k, older
    type(guatiao_remote) :: r, copy
    integer(c_size_t) :: whole, ends(0:2)
    character(:), allocatable :: msg, sizes
    integer :: st
    k%name = 'tray'
    k%floor_hash = FLOOR
    k%size = 8 + 6 * P
    k%generations = [G1, G2]
    k%words = [3, 5]
    whole = k%size
    ends = [8 + 2 * P, 8 + 4 * P, 8 + 6 * P]
    call check(guatiao_generation_word(G2) == 4294967294_int64 .or. P == 4, 'a word holds the uint32, not its sign')

    ! Every generation offered.
    call fill(whole)
    call bind(whole, r, st, msg)
    call check_status(st, GUATIAO_OK, 'every generation: taken ' // msg)
    call check(r%generations() == 3, 'every generation: declared')
    call check(r%has(1) .and. r%has(2) .and. r%has(4) .and. r%has(6), 'every generation: each slot')
    call check(.not. r%has(3) .and. .not. r%has(5), 'a word is never a slot')
    copy = r
    call check(.not. copy%has(3) .and. copy%generations() == 3, 'a copy keeps where the words are')

    ! A table ending where a generation ends.
    call fill(ends(1))
    call bind(whole, r, st, msg)
    call check(st == GUATIAO_OK .and. r%generations() == 2 .and. r%has(4) .and. .not. r%has(6), &
               'a table ending before generation 2 lacks its slots ' // msg)
    call fill(ends(0))
    call bind(whole, r, st, msg)
    call check(st == GUATIAO_OK .and. r%generations() == 1 .and. r%has(2) .and. .not. r%has(4), &
               'a table built as the kind was born ' // msg)

    ! The holder and the header both bound the reading: the smaller wins.
    call fill(whole)
    call bind(ends(0), r, st, msg)
    call check(st == GUATIAO_OK .and. r%generations() == 1 .and. .not. r%has(4), &
               'a holder giving less than the header says ' // msg)

    ! A word of 0 with every slot of its generation null: not offered.
    call fill(whole)
    t(HEADER + 3) = 0
    t(HEADER + 4) = 0
    t(HEADER + 5) = 0
    t(HEADER + 6) = 0
    call bind(whole, r, st, msg)
    call check(st == GUATIAO_OK .and. r%generations() == 1 .and. .not. r%has(4) .and. .not. r%has(6), &
               'a word of 0 beside null slots is a generation not offered ' // msg)

    ! A slot left null in a generation offered is absent.
    call fill(whole)
    t(HEADER + 4) = 0
    call bind(whole, r, st, msg)
    call check(st == GUATIAO_OK .and. r%generations() == 3 .and. .not. r%has(4) .and. r%has(6), &
               'a null slot of a generation offered is absent ' // msg)

    ! A word of 0 beside a filled slot.
    call fill(whole)
    t(HEADER + 3) = 0
    call bind(whole, r, st, msg)
    call check_status(st, GUATIAO_STAT_FLOOR_MISMATCH, 'a word of 0 beside a filled slot')
    call check(index(msg, 'generation 1 of `tray` fills a slot and its hash word is 0: a table offering a ' // &
                     'generation writes its hash there') > 0, 'naming the generation: ' // msg)

    ! A word holding another hash.
    call fill(whole)
    t(HEADER + 5) = 7
    call bind(whole, r, st, msg)
    call check_status(st, GUATIAO_STAT_FLOOR_MISMATCH, 'a word holding another hash')
    if (P == 8) then
      call check(index(msg, 'generation 2 of `tray` was built from another declaration (0x00000007, expected ' // &
                       '0xfffffffe)') > 0, 'naming the generation: ' // msg)
    else
      call check(index(msg, 'generation 2 of `tray` was built from another declaration (0x00000007') > 0, &
                 'naming the generation: ' // msg)
    end if

    ! A size ending inside a generation.
    call fill(ends(0) + P)
    call bind(whole, r, st, msg)
    call check_status(st, GUATIAO_STAT_FLOOR_MISMATCH, 'a size inside a generation')
    sizes = itoa(int(ends(0))) // ', ' // itoa(int(ends(1))) // ' or ' // itoa(int(ends(2)))
    call check(index(msg, 'the table is ' // itoa(int(ends(0) + P)) // ' bytes, which is where no generation of the ' // &
                     'kind ends: ' // sizes // ' bytes, or more than ' // itoa(int(ends(2)))) > 0, &
               'naming the sizes it could have: ' // msg)

    ! Smaller than the kind was born.
    call fill(whole)
    call bind(ends(0) - P, r, st, msg)
    call check_status(st, GUATIAO_STAT_FLOOR_MISMATCH, 'a table smaller than generation 0')

    ! A newer table: what lies past this side's generations is never read.
    call fill(whole + 2 * P)
    t(HEADER + 7) = 99
    t(HEADER + 8) = 16
    call bind(whole + 2 * P, r, st, msg)
    call check(st == GUATIAO_OK .and. r%generations() == 3 .and. r%has(6) .and. .not. r%has(7) .and. &
               .not. r%has(8), 'a newer table is taken up to this side''s generations ' // msg)
    older%name = 'tray'
    older%floor_hash = FLOOR
    older%size = ends(1)
    older%generations = [G1]
    older%words = [3]
    call fill(whole)
    t(HEADER + 5) = 99
    call guatiao_bind_table(c_loc(t), whole, c_null_ptr, older, r, st, msg)
    call check(st == GUATIAO_OK .and. r%generations() == 2 .and. r%has(4) .and. .not. r%has(6), &
               'an older reader reads nothing past its own generations ' // msg)
  contains
    ! The table with every word and slot filled, its header saying `size`.
    subroutine fill(size)
      integer(c_size_t), intent(in) :: size
      type(gt_kind_header), pointer :: head
      t = 16
      t(HEADER + 3) = guatiao_generation_word(G1)
      t(HEADER + 5) = guatiao_generation_word(G2)
      t(1:HEADER) = 0
      call c_f_pointer(c_loc(t), head)
      head%struct_size = int(size, c_int32_t)
      head%floor_hash = FLOOR
    end subroutine

    subroutine bind(holder, r, st, msg)
      integer(c_size_t), intent(in) :: holder
      type(guatiao_remote), intent(inout) :: r
      integer, intent(out) :: st
      character(:), allocatable, intent(inout) :: msg
      msg = ''
      call guatiao_bind_table(c_loc(t), holder, c_null_ptr, k, r, st, msg)
    end subroutine
  end subroutine

  ! ---- helpers -----------------------------------------------------------

  subroutine refused(document, says)
    character(*), intent(in) :: document, says
    character(:), allocatable :: text, msg
    integer :: st
    msg = ''
    call guatiao_kinds_source(document, 'k_kinds', 'k.kinds.json', text, st, msg)
    call check(st /= GUATIAO_OK .and. index(msg, says) > 0 .and. len(text) == 0, 'refused, saying ' // says // &
               ': ' // msg)
  end subroutine

  function itoa(i) result(s)
    integer, intent(in) :: i
    character(:), allocatable :: s
    character(12) :: b
    write (b, '(i0)') i
    s = trim(b)
  end function

  function upper(s) result(r)
    character(*), intent(in) :: s
    character(len(s)) :: r
    integer :: i
    r = s
    do i = 1, len(r)
      if (r(i:i) >= 'a' .and. r(i:i) <= 'z') r(i:i) = achar(iachar(r(i:i)) - 32)
    end do
  end function

  ! A uint32 as guatiao-kind writes its int32 bits.
  function bits(h) result(s)
    integer(int64), intent(in) :: h
    character(:), allocatable :: s
    character(24) :: b
    if (h > 2147483647_int64) then
      write (b, '(i0)') h - 4294967296_int64
      s = trim(b) // '_c_int32_t  ! '
      write (b, '(i0)') h
      s = s // trim(b)
    else
      write (b, '(i0)') h
      s = trim(b) // '_c_int32_t'
    end if
  end function

end program test_generations
