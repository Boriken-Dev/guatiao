! This Source Code Form is subject to the terms of the Mozilla Public
! License, v. 2.0. If a copy of the MPL was not distributed with this
! file, You can obtain one at https://mozilla.org/MPL/2.0/.

!> The shelf kinds as they were born, from Fortran: a host over the Rust
!> shelves built after the kind grew and before it, handing over a basket
!> with no generation past the first; and a shelf written here read by
!> the Rust shelf_caller built at each generation, which hands it a Rust
!> basket.
program test_born
  use, intrinsic :: iso_c_binding
  use, intrinsic :: iso_fortran_env, only: int64
  use guatiao
  use shelf_kinds
  use shelf_checks
  use born_shelves
  implicit none

  type(guatiao_registry) :: host

  call setup('../../../../target/debug')
  call the_kinds_are_the_header()
  host = guatiao_open_registry('fortran-shelves-born', '0.1')
  call host%scan_dir(library_dir(), rules=['kind=shelf'])
  call a_host_before_the_kind_grew_over('shelf_library_pantry', 'born over grown')
  call a_host_before_the_kind_grew_over('shelf_library_born_pantry', 'born over born')
  call rust_reads_a_fortran_shelf_at_each_generation()
  call finish('shelf_born')

contains

  subroutine the_kinds_are_the_header()
    character(:), allocatable :: text
    type(guatiao_kind) :: k
    text = header_text('../include/shelf_kind.h')
    call check(len(text) > 0, 'the header is read')
    call check(iand(int(SHELF_FLOOR_HASH, int64), 4294967295_int64) == header_define(text, 'shelf_vtable_FLOOR_HASH'), &
               'shelf: the floor hash is the header''s')
    call check(iand(int(BASKET_FLOOR_HASH, int64), 4294967295_int64) == &
               header_define(text, 'basket_vtable_FLOOR_HASH'), 'basket: the floor hash is the header''s')
    call check(index(text, 'GENERATION') == 0, 'the header was born: no generation past the first')
    k = shelf_kind()
    call check(int(k%size) == 8 + int(c_sizeof(c_null_funptr)) * header_table_words(text, 'shelf_vtable'), &
               'shelf: the table is the header''s size')
    call check(.not. allocated(k%generations), 'shelf: a kind that never grew holds no generations')
    k = basket_kind()
    call check(int(k%size) == 8 + int(c_sizeof(c_null_funptr)) * header_table_words(text, 'basket_vtable'), &
               'basket: the table is the header''s size')
  end subroutine

  subroutine a_host_before_the_kind_grew_over(key, what)
    character(*), intent(in) :: key, what
    type(shelf_remote) :: s
    type(told_state), pointer :: state
    class(basket), allocatable :: b
    type(guatiao_error), allocatable :: error
    integer(int64) :: n
    integer :: st
    call shelf_bind(host, key, s, st)
    call check(st == GUATIAO_OK, what // ': bound')
    if (st /= GUATIAO_OK) return
    call check(s%r%generations() == 1, what // ': one generation, as far as this side knows')
    call check(s%has('count') .and. s%has('pack') .and. .not. s%has('capacity'), what // ': the slots it knows')
    call s%count(n, error)
    call check(.not. allocated(error) .and. n == 3_int64, what // ': count')
    allocate(state)
    allocate(recording :: b)
    select type (b)
    type is (recording)
      b%state => state
    end select
    call s%pack(b, n, error)
    call check(.not. allocated(error) .and. n == 6_int64, what // ': packed')
    ! A grown library finds the basket lacking put_many and runs its
    ! default body, through put.
    call check(told_is(state, 0), what // ': the items went in through put')
    call check(state%destroyed, what // ': the library let the basket go')
  end subroutine

  subroutine rust_reads_a_fortran_shelf_at_each_generation()
    type(guatiao_library) :: lib
    type(pantry), pointer :: p
    type(guatiao_value) :: report, item
    character(*), parameter :: RUNS(2) = [character(21) :: 'shelf_caller_run', 'shelf_caller_run_born']
    integer :: st, i, j
    allocate(p)
    lib = guatiao_new_library('fortran_shelves_born', '0.1.0')
    call lib%single('pantry', [shelf_serving(p)])
    call guatiao_register_library(host, lib, stat=st)
    call check(st == GUATIAO_OK, 'the Fortran shelf is registered')
    if (st /= GUATIAO_OK) return
    do j = 1, 2
      call rust_reads(host, 'fortran_shelves_born_pantry', trim(RUNS(j)), report, st)
      call check(st == GUATIAO_OK, trim(RUNS(j)) // ' reads the Fortran shelf')
      item = report%key('generations')
      call check(item%int_or(0_int64) == 1, trim(RUNS(j)) // ': one generation declared')
      item = report%key('count')
      call check(item%int_or(0_int64) == 3, trim(RUNS(j)) // ': count')
      item = report%key('packed')
      call check(item%int_or(0_int64) == 6, trim(RUNS(j)) // ': packed')
      item = report%key('capacity')
      call check(item%is_null(), trim(RUNS(j)) // ': no capacity')
      item = report%key('told')
      call check(item%length() == 6, trim(RUNS(j)) // ': told six times')
      do i = 1, 6
        item = report%at('told', i)
        call check_text(item%string_or(''), trim(ITEMS((i + 1) / 2)), trim(RUNS(j)) // ': told through put')
      end do
    end do
    ! Each Rust basket is read as the generation this side knows.
    call check(seen == 2, 'each pack saw a basket')
    call check(all(seen_generations(1:2) == [1, 1]), 'the baskets declare one generation here')
    call check(.not. any(seen_many(1:2)), 'no put_many in a kind that never grew')
  end subroutine

end program test_born
