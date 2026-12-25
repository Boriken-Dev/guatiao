! This Source Code Form is subject to the terms of the Mozilla Public
! License, v. 2.0. If a copy of the MPL was not distributed with this
! file, You can obtain one at https://mozilla.org/MPL/2.0/.

!> A basket and a shelf written in Fortran against the shelf kinds after
!> they grew.
module grown_shelves
  use, intrinsic :: iso_fortran_env, only: int64
  use guatiao
  use shelf_kinds
  use shelf_checks, only: told_state, tell, ITEMS
  implicit none
  private

  public :: recording, pantry, seen, seen_generations, seen_many

  !> A basket keeping what it is told; `many` says it has `put_many`.
  type, extends(basket) :: recording
    type(told_state), pointer :: state => null()
    logical :: many = .false.
  contains
    procedure :: put => recording_put
    procedure :: put_many => recording_put_many
    procedure :: has => recording_has
    procedure :: destroy => recording_destroy
  end type

  !> A shelf of the three items, packing through `put_many` where the
  !> basket it is handed has it.
  type, extends(shelf) :: pantry
  contains
    procedure :: count => pantry_count
    procedure :: pack => pantry_pack
    procedure :: capacity => pantry_capacity
  end type

  ! What each pantry's `pack` found of the basket it was handed: how many
  ! generations it declares, and whether it has `put_many`.
  integer :: seen_generations(8) = 0
  logical :: seen_many(8) = .false.
  integer :: seen = 0

contains

  subroutine recording_put(self, item, error)
    class(recording), intent(inout) :: self
    character(*), intent(in) :: item
    type(guatiao_error), allocatable, intent(out) :: error
    call tell(self%state, item)
  end subroutine

  subroutine recording_put_many(self, item, times, error)
    class(recording), intent(inout) :: self
    character(*), intent(in) :: item
    integer(int64), intent(in) :: times
    type(guatiao_error), allocatable, intent(out) :: error
    character(24) :: n
    write (n, '(i0)') times
    call tell(self%state, item // '*' // trim(n))
  end subroutine

  logical function recording_has(self, slot)
    class(recording), intent(in) :: self
    character(*), intent(in) :: slot
    if (slot == 'put_many') then
      recording_has = self%many
    else
      recording_has = slot == 'put'
    end if
  end function

  subroutine recording_destroy(self)
    class(recording), intent(inout) :: self
    if (associated(self%state)) self%state%destroyed = .true.
  end subroutine

  subroutine pantry_count(self, answer, error)
    class(pantry), intent(inout) :: self
    integer(int64), intent(out) :: answer
    type(guatiao_error), allocatable, intent(out) :: error
    answer = size(ITEMS)
  end subroutine

  subroutine pantry_capacity(self, answer, error)
    class(pantry), intent(inout) :: self
    integer(int64), intent(out) :: answer
    type(guatiao_error), allocatable, intent(out) :: error
    answer = 12
  end subroutine

  subroutine pantry_pack(self, basket_in, answer, error)
    class(pantry), intent(inout) :: self
    class(basket), allocatable, intent(inout) :: basket_in
    integer(int64), intent(out) :: answer
    type(guatiao_error), allocatable, intent(out) :: error
    logical :: many
    integer :: i
    answer = 0
    many = basket_in%has('put_many')
    if (seen < size(seen_many)) then
      seen = seen + 1
      seen_generations(seen) = basket_in%generations()
      seen_many(seen) = many
    end if
    do i = 1, size(ITEMS)
      if (many) then
        call basket_in%put_many(trim(ITEMS(i)), 2_int64, error)
      else
        call basket_in%put(trim(ITEMS(i)), error)
        if (.not. allocated(error)) call basket_in%put(trim(ITEMS(i)), error)
      end if
      if (allocated(error)) return
    end do
    answer = 2 * size(ITEMS)
  end subroutine

end module grown_shelves
