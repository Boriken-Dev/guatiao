! This Source Code Form is subject to the terms of the Mozilla Public
! License, v. 2.0. If a copy of the MPL was not distributed with this
! file, You can obtain one at https://mozilla.org/MPL/2.0/.

!> A basket and a shelf written in Fortran against the shelf kinds as
!> they were born, before `capacity` and `put_many`.
module born_shelves
  use, intrinsic :: iso_fortran_env, only: int64
  use guatiao
  use shelf_kinds
  use shelf_checks, only: told_state, tell, ITEMS
  implicit none
  private

  public :: recording, pantry, seen, seen_generations, seen_many

  !> A basket keeping what it is told.
  type, extends(basket) :: recording
    type(told_state), pointer :: state => null()
  contains
    procedure :: put => recording_put
    procedure :: destroy => recording_destroy
  end type

  !> A shelf of the three items, packing through `put`: the kind it knows
  !> has nothing else.
  type, extends(shelf) :: pantry
  contains
    procedure :: count => pantry_count
    procedure :: pack => pantry_pack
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

  subroutine pantry_pack(self, basket_in, answer, error)
    class(pantry), intent(inout) :: self
    class(basket), allocatable, intent(inout) :: basket_in
    integer(int64), intent(out) :: answer
    type(guatiao_error), allocatable, intent(out) :: error
    integer :: i
    answer = 0
    if (seen < size(seen_many)) then
      seen = seen + 1
      ! Of a kind that never grew, the remote answers through its table.
      select type (basket_in)
      type is (basket_remote)
        seen_generations(seen) = basket_in%r%generations()
        seen_many(seen) = basket_in%has('put_many')
      end select
    end if
    do i = 1, size(ITEMS)
      call basket_in%put(trim(ITEMS(i)), error)
      if (.not. allocated(error)) call basket_in%put(trim(ITEMS(i)), error)
      if (allocated(error)) return
    end do
    answer = 2 * size(ITEMS)
  end subroutine

end module born_shelves
