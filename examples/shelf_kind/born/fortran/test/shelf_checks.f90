! This Source Code Form is subject to the terms of the Mozilla Public
! License, v. 2.0. If a copy of the MPL was not distributed with this
! file, You can obtain one at https://mozilla.org/MPL/2.0/.

!> What the shelf tests share at either generation: counted checks, the
!> build of the workspace (GUATIAO_LIBRARY, else the target directory of
!> the checkout), the items a shelf packs, what a basket was told, and the
!> Rust shelf_caller reading a shelf filed in a registry.
module shelf_checks
  use, intrinsic :: iso_c_binding
  use, intrinsic :: iso_fortran_env, only: output_unit, int64
  use guatiao
  use guatiao_c, only: gt_str, gt_value
  use guatiao_loader, only: gt_dl_open, gt_dl_sym, gt_library_file_names
  implicit none
  private

  public :: check, check_text, finish, setup, library_dir, header_text, told_state, tell, told_is, &
            rust_reads, ITEMS, header_define, header_table_words

  !> What a shelf packs, two of each.
  character(*), parameter :: ITEMS(3) = [character(5) :: 'apple', 'pear', 'fig']

  !> What a basket was told, shared by every copy of it: the basket itself
  !> is handed over and destroyed by the side it went to.
  type :: told_state
    type(guatiao_text), allocatable :: told(:)
    logical :: destroyed = .false.
  end type

  integer :: passed = 0, failed = 0
  character(:), allocatable :: target_dir

contains

  !> GUATIAO_LIBRARY, else `default` (the checkout's target/debug from the
  !> package's directory), which the library is then opened from.
  subroutine setup(default)
    character(*), intent(in) :: default
    target_dir = default
    if (len(env('GUATIAO_LIBRARY')) == 0) call guatiao_use_library(default)
  end subroutine

  subroutine check(ok, what)
    logical, intent(in) :: ok
    character(*), intent(in) :: what
    if (ok) then
      passed = passed + 1
    else
      failed = failed + 1
      write (output_unit, '(a)') '  FAIL ' // what
    end if
  end subroutine

  subroutine check_text(got, want, what)
    character(*), intent(in) :: got, want, what
    call check(got == want .and. len(got) == len(want), what // ': got "' // got // '", want "' // want // '"')
  end subroutine

  subroutine finish(name)
    character(*), intent(in) :: name
    write (output_unit, '(a,a,i0,a,i0,a,i0,a)') name, ': ', passed, ' passed, ', failed, ' failed, ', 0, ' skipped'
    if (failed > 0) error stop 1
  end subroutine

  !> Appends `what` to what the basket was told.
  subroutine tell(state, what)
    type(told_state), intent(inout) :: state
    character(*), intent(in) :: what
    type(guatiao_text), allocatable :: grown(:)
    integer :: n
    n = 0
    if (allocated(state%told)) n = size(state%told)
    allocate(grown(n + 1))
    if (n > 0) grown(1:n) = state%told
    grown(n + 1)%text = what
    call move_alloc(grown, state%told)
  end subroutine

  !> Whether the basket was told each item `times` at once (`apple*2`),
  !> or, with `times` 0, each item twice through `put`.
  logical function told_is(state, times) result(ok)
    type(told_state), intent(in) :: state
    integer, intent(in) :: times
    character(16) :: n
    integer :: i
    ok = .false.
    if (.not. allocated(state%told)) return
    write (n, '(i0)') times
    if (times > 0) then
      if (size(state%told) /= size(ITEMS)) return
      do i = 1, size(ITEMS)
        if (state%told(i)%text /= trim(ITEMS(i)) // '*' // trim(n)) return
      end do
    else
      if (size(state%told) /= 2 * size(ITEMS)) return
      do i = 1, size(ITEMS)
        if (state%told(2 * i - 1)%text /= trim(ITEMS(i)) .or. state%told(2 * i)%text /= trim(ITEMS(i))) return
      end do
    end if
    ok = .true.
  end function

  !> What `function` of Rust's shelf_caller (`shelf_caller_run` or
  !> `shelf_caller_run_born`) reports of the shelf `key` names in `host`.
  subroutine rust_reads(host, key, function, report, status)
    type(guatiao_registry), intent(in) :: host
    character(*), intent(in) :: key, function
    type(guatiao_value), intent(inout) :: report
    integer, intent(out) :: status
    abstract interface
      function caller_i(h, key, out) bind(c) result(status)
        import :: c_ptr, gt_str, c_int32_t
        type(c_ptr), value :: h
        type(gt_str), value :: key
        type(c_ptr), value :: out
        integer(c_int32_t) :: status
      end function
    end interface
    procedure(caller_i), pointer :: run
    type(c_ptr) :: lib
    type(gt_value), pointer :: node
    character(:), allocatable, target :: k
    type(gt_str) :: view
    status = GUATIAO_ERR_NOT_FOUND
    lib = gt_dl_open(library_file(library_dir(), 'shelf_caller'))
    if (.not. c_associated(lib)) return
    call c_f_procpointer(gt_dl_sym(lib, function), run)
    if (.not. associated(run)) return
    k = key
    view%ptr = c_loc(k)
    view%len = len(k, kind=c_size_t)
    allocate(node)
    status = int(run(host%host(), view, c_loc(node)))
    report = guatiao_value_from_raw(c_loc(node))
    deallocate(node)
  end subroutine

  !> The directory holding the workspace's libraries: GUATIAO_LIBRARY, or
  !> the directory of the file it names.
  function library_dir() result(dir)
    character(:), allocatable :: dir
    integer :: cut
    logical :: holds
    dir = env('GUATIAO_LIBRARY')
    if (len(dir) == 0) then
      dir = target_dir
      return
    end if
    inquire (file=library_file(dir, 'guatiao'), exist=holds)
    if (holds) return
    ! achar(92) is the backslash: flang's preprocessing pass doubles one written as a literal.
    cut = max(index(dir, '/', back=.true.), index(dir, achar(92), back=.true.))
    if (cut > 1) then
      dir = dir(1:cut - 1)
    else
      dir = '.'
    end if
  end function

  function env(name) result(value)
    character(*), intent(in) :: name
    character(:), allocatable :: value
    integer :: n, st
    call get_environment_variable(name, length=n, status=st)
    if (st /= 0 .or. n == 0) then
      value = ''
      return
    end if
    allocate(character(n) :: value)
    call get_environment_variable(name, value)
  end function

  function library_file(dir, stem) result(path)
    character(*), intent(in) :: dir, stem
    character(:), allocatable :: path
    character(:), allocatable :: first, second
    logical :: macos
    call gt_library_file_names(stem, first, second)
    path = dir // '/' // first
    ! macOS keeps its system libraries in the dyld cache; this file is on every release.
    inquire (file='/System/Library/CoreServices/SystemVersion.plist', exist=macos)
    if (macos) path = dir // '/' // second
  end function

  !> The text of the file at `path`, read a byte at a time: flang on
  !> Windows answers -1 to inquire(size=).
  function header_text(path) result(text)
    character(*), intent(in) :: path
    character(:), allocatable :: text
    character :: one
    integer :: unit, size, ios
    text = ''
    open (newunit=unit, file=path, access='stream', form='unformatted', status='old', action='read', iostat=ios)
    if (ios /= 0) return
    size = 0
    do
      read (unit, pos=size + 1, iostat=ios) one
      if (ios /= 0) exit
      size = size + 1
    end do
    deallocate(text)
    allocate(character(size) :: text)
    if (size > 0) read (unit, pos=1) text
    close (unit)
  end function

  !> The number a `#define NAME <digits>` line of `text` gives, or -1.
  integer(int64) function header_define(text, name) result(v)
    character(*), intent(in) :: text, name
    character(:), allocatable :: tail
    integer :: at, j
    v = -1
    at = index(text, '#define ' // name // ' ')
    if (at == 0) return
    tail = text(at + len('#define ' // name // ' '):)
    v = 0
    do j = 1, len(tail)
      if (tail(j:j) < '0' .or. tail(j:j) > '9') exit
      v = v * 10_int64 + int(iachar(tail(j:j)) - iachar('0'), int64)
    end do
  end function

  !> How many pointer-sized words follow the header in the header's
  !> `typedef struct <table> { ... }`: a slot per function pointer, and a
  !> `uintptr_t` per later generation.
  integer function header_table_words(text, table) result(n)
    character(*), intent(in) :: text, table
    character(:), allocatable :: body
    integer :: at
    n = -1
    at = index(text, 'typedef struct ' // table // ' {')
    if (at == 0) return
    body = text(at:)
    body = body(:index(body, '} ' // table // ';'))
    n = count_of(body, '(*') + count_of(body, 'uintptr_t ')
  end function

  integer function count_of(text, what) result(n)
    character(*), intent(in) :: text, what
    integer :: at, from
    n = 0
    from = 1
    do
      at = index(text(from:), what)
      if (at == 0) exit
      n = n + 1
      from = from + at + len(what) - 1
    end do
  end function

end module shelf_checks
