! This Source Code Form is subject to the terms of the Mozilla Public
! License, v. 2.0. If a copy of the MPL was not distributed with this
! file, You can obtain one at https://mozilla.org/MPL/2.0/.

!> The shelf kinds after they grew, from Fortran: a host over the Rust
!> shelves built after the kind grew and before it, handing over a basket
!> with `put_many` and one without; and a shelf written here, with and
!> without `capacity`, read by Rust's shelf_caller built at each
!> generation, which hands it a Rust basket.
program test_grown
  use, intrinsic :: iso_c_binding
  use, intrinsic :: iso_fortran_env, only: int64
  use guatiao
  use shelf_kinds
  use shelf_checks
  use grown_shelves
  implicit none

  type(guatiao_registry) :: host

  call setup('../../../target/debug')
  call the_kinds_are_the_header()
  host = guatiao_open_registry('fortran-shelves', '0.1')
  call host%scan_dir(library_dir(), rules=['kind=shelf'])
  call a_host_after_the_kind_grew_over_a_library_after_it()
  call a_host_after_the_kind_grew_over_a_library_before_it()
  call a_basket_without_put_many_offers_generation_1_with_a_null_slot()
  call rust_reads_a_fortran_shelf_at_each_generation()
  call finish('shelf_grown')

contains

  ! ---- the kinds --------------------------------------------------------

  subroutine the_kinds_are_the_header()
    character(:), allocatable :: text
    integer :: words
    text = header_text('../include/shelf_kind.h')
    call check(len(text) > 0, 'the header is read')
    call check(iand(int(SHELF_FLOOR_HASH, int64), 4294967295_int64) == header_define(text, 'shelf_vtable_FLOOR_HASH'), &
               'shelf: the floor hash is the header''s')
    call check(iand(int(BASKET_FLOOR_HASH, int64), 4294967295_int64) == &
               header_define(text, 'basket_vtable_FLOOR_HASH'), 'basket: the floor hash is the header''s')
    call check(iand(int(SHELF_GENERATION_1, int64), 4294967295_int64) == header_define(text, 'SHELF_GENERATION_1'), &
               'shelf: generation 1''s hash is the header''s')
    call check(iand(int(BASKET_GENERATION_1, int64), 4294967295_int64) == &
               header_define(text, 'BASKET_GENERATION_1'), 'basket: generation 1''s hash is the header''s')
    words = header_table_words(text, 'shelf_vtable')
    call check(int(shelf_kind_size()) == 8 + int(c_sizeof(c_null_funptr)) * words, 'shelf: the table is the header''s size')
    words = header_table_words(text, 'basket_vtable')
    call check(int(basket_kind_size()) == 8 + int(c_sizeof(c_null_funptr)) * words, &
               'basket: the table is the header''s size')
    call check(guatiao_generation_word(SHELF_GENERATION_1) == 2999282920_int64, 'the word holds the hash as a uintptr_t')
  end subroutine

  integer(c_size_t) function shelf_kind_size()
    type(guatiao_kind) :: k
    k = shelf_kind()
    shelf_kind_size = k%size
  end function

  integer(c_size_t) function basket_kind_size()
    type(guatiao_kind) :: k
    k = basket_kind()
    basket_kind_size = k%size
  end function

  ! ---- a host at generation 1 -------------------------------------------

  subroutine new_basket(b, state, many)
    class(basket), allocatable, intent(out) :: b
    type(told_state), pointer, intent(in) :: state
    logical, intent(in) :: many
    allocate(recording :: b)
    select type (b)
    type is (recording)
      b%state => state
      b%many = many
    end select
  end subroutine

  subroutine a_host_after_the_kind_grew_over_a_library_after_it()
    type(shelf_remote) :: s
    type(told_state), pointer :: state
    class(basket), allocatable :: b
    type(guatiao_error), allocatable :: error
    integer(int64) :: n
    integer :: st
    call shelf_bind(host, 'shelf_library_pantry', s, st)
    call check(st == GUATIAO_OK, 'grown over grown: bound')
    if (st /= GUATIAO_OK) return
    call check(s%generations() == 2, 'grown over grown: the table declares both generations')
    call check(s%has('count') .and. s%has('pack') .and. s%has('capacity'), 'grown over grown: every slot')
    call s%capacity(n, error)
    call check(.not. allocated(error) .and. n == 12_int64, 'grown over grown: capacity')
    allocate(state)
    call new_basket(b, state, .true.)
    call s%pack(b, n, error)
    call check(.not. allocated(error) .and. n == 6_int64, 'grown over grown: packed')
    call check(told_is(state, 2), 'grown over grown: the library put the items in through put_many')
    call check(state%destroyed, 'grown over grown: the library let the basket go')
  end subroutine

  subroutine a_host_after_the_kind_grew_over_a_library_before_it()
    type(shelf_remote) :: s
    type(told_state), pointer :: state
    class(basket), allocatable :: b
    type(guatiao_error), allocatable :: error
    integer(int64) :: n
    integer :: st
    call shelf_bind(host, 'shelf_library_born_pantry', s, st)
    call check(st == GUATIAO_OK, 'grown over born: bound')
    if (st /= GUATIAO_OK) return
    call check(s%generations() == 1, 'grown over born: the table declares generation 0 alone')
    call check(s%has('count') .and. .not. s%has('capacity'), 'grown over born: no capacity')
    call s%capacity(n, error)
    call check(allocated(error), 'grown over born: capacity refused')
    if (allocated(error)) call check(error%status == GUATIAO_ERR_UNSUPPORTED, 'grown over born: as unsupported')
    deallocate(error)
    call s%count(n, error)
    call check(.not. allocated(error) .and. n == 3_int64, 'grown over born: count')
    allocate(state)
    call new_basket(b, state, .true.)
    call s%pack(b, n, error)
    call check(.not. allocated(error) .and. n == 6_int64, 'grown over born: packed')
    call check(told_is(state, 0), 'grown over born: the older library knows put alone')
  end subroutine

  subroutine a_basket_without_put_many_offers_generation_1_with_a_null_slot()
    type(shelf_remote) :: s
    type(told_state), pointer :: state
    class(basket), allocatable :: b
    type(guatiao_error), allocatable :: error
    integer(int64) :: n
    integer :: st
    type(guatiao_kind) :: k
    type(guatiao_remote) :: r
    type(recording), target :: plain
    allocate(state)
    plain%state => state
    ! The table such a basket is served through: the word filled, the slot null.
    k = basket_kind_of(plain)
    call guatiao_bind_table(k%object_table, k%size, c_null_ptr, basket_kind(), r, st)
    call check(st == GUATIAO_OK .and. r%generations() == 2 .and. .not. r%has(4) .and. r%has(2), &
               'a basket without put_many declares generation 1 and leaves the slot null')
    call shelf_bind(host, 'shelf_library_pantry', s, st)
    if (st /= GUATIAO_OK) return
    call new_basket(b, state, .false.)
    call s%pack(b, n, error)
    call check(.not. allocated(error) .and. n == 6_int64, 'a basket without put_many: packed')
    call check(told_is(state, 0), 'a basket without put_many: the Rust default body put the items one at a time')
  end subroutine

  ! ---- a shelf written in Fortran, read by Rust ---------------------------

  subroutine rust_reads_a_fortran_shelf_at_each_generation()
    type(guatiao_library) :: lib
    type(pantry), pointer :: capped, uncapped
    type(guatiao_value) :: report, item
    integer :: st, i
    allocate(capped, uncapped)
    lib = guatiao_new_library('fortran_shelves', '0.1.0')
    call lib%single('pantry', [shelf_serving(capped, capacity=.true.)])
    call lib%single('uncapped', [shelf_serving(uncapped)])
    call guatiao_register_library(host, lib, stat=st)
    call check(st == GUATIAO_OK, 'the Fortran shelves are registered')
    if (st /= GUATIAO_OK) return

    call rust_reads(host, 'fortran_shelves_pantry', 'shelf_caller_run', report, st)
    call check(st == GUATIAO_OK, 'Rust after the kind grew reads the Fortran shelf')
    item = report%key('generations')
    call check(item%int_or(0_int64) == 2, 'Rust after: two generations declared')
    item = report%key('count')
    call check(item%int_or(0_int64) == 3, 'Rust after: count')
    item = report%key('packed')
    call check(item%int_or(0_int64) == 6, 'Rust after: packed')
    item = report%key('capacity')
    call check(item%int_or(0_int64) == 12, 'Rust after: capacity')
    item = report%key('told')
    call check(item%length() == 3, 'Rust after: told three times')
    do i = 1, 3
      item = report%at('told', i)
      call check_text(item%string_or(''), trim(ITEMS(i)) // '*2', 'Rust after: told through put_many')
    end do

    call rust_reads(host, 'fortran_shelves_uncapped', 'shelf_caller_run', report, st)
    call check(st == GUATIAO_OK, 'Rust after the kind grew reads the shelf without capacity')
    item = report%key('generations')
    call check(item%int_or(0_int64) == 2, 'without capacity: two generations declared')
    item = report%key('capacity')
    call check(item%is_null(), 'without capacity: a slot left null says no')

    call rust_reads(host, 'fortran_shelves_pantry', 'shelf_caller_run_born', report, st)
    call check(st == GUATIAO_OK, 'Rust before the kind grew reads the Fortran shelf')
    item = report%key('generations')
    call check(item%int_or(0_int64) == 1, 'Rust before: one generation, as far as it knows')
    item = report%key('packed')
    call check(item%int_or(0_int64) == 6, 'Rust before: packed')
    item = report%key('capacity')
    call check(item%is_null(), 'Rust before: no capacity')
    item = report%key('told')
    call check(item%length() == 6, 'Rust before: told six times')
    do i = 1, 6
      item = report%at('told', i)
      call check_text(item%string_or(''), trim(ITEMS((i + 1) / 2)), 'Rust before: told through put')
    end do

    ! Rust's basket after the kind grew has put_many; the one built before
    ! it does not, and is read as generation 0 alone.
    call check(seen == 3, 'each pack saw a basket')
    call check(all(seen_generations(1:3) == [2, 2, 1]), 'the baskets declare 2, 2 and 1 generations')
    call check(all(seen_many(1:3) .eqv. [.true., .true., .false.]), 'put_many where the basket has it')
  end subroutine
end program test_grown
