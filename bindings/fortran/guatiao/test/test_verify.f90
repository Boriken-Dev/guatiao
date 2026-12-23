! This Source Code Form is subject to the terms of the Mozilla Public
! License, v. 2.0. If a copy of the MPL was not distributed with this
! file, You can obtain one at https://mozilla.org/MPL/2.0/.

!> A registry's verified loading through the binding's own callback: a
!> check over the exact bytes, refusing and accepting, and the race probe.
module verify_probe
  use, intrinsic :: iso_fortran_env, only: int8
  use guatiao
  implicit none

  !> What the check does and what it was shown.
  type :: probe
    !> 3 refuses the Rhai script only; 0 accepts, 1 refuses with words, 2 replaces the file with `replacement`, then accepts.
    integer :: mode = 0
    integer :: calls = 0
    integer :: last_role = -1
    !> How many times the Rhai script was shown, and as which role.
    integer :: script_calls = 0
    integer :: script_role = -1
    character(:), allocatable :: last_path, last_digest, last_data, replacement
  end type

contains

  subroutine the_check(file, context, accept, status, words)
    type(guatiao_checked_file), intent(in) :: file
    class(*), pointer, intent(in) :: context
    logical, intent(out) :: accept
    integer, intent(inout) :: status
    character(:), allocatable, intent(inout) :: words
    accept = .true.
    select type (p => context)
    type is (probe)
      if (index(file%path, 'rhai_greeter.rhai') > 0) then
        p%script_calls = p%script_calls + 1
        p%script_role = file%role
        if (p%mode == 3) then
          accept = .false.
          status = GUATIAO_ERR_REFUSED
          words = 'rhai_greeter.rhai is not pinned'
          return
        end if
      end if
      p%calls = p%calls + 1
      p%last_role = file%role
      p%last_path = file%path
      p%last_digest = file%digest
      p%last_data = transfer(file%data, repeat(' ', size(file%data)))
      select case (p%mode)
      case (1)
        accept = .false.
        status = GUATIAO_ERR_REFUSED
        words = 'the library is not pinned'
      case (2)
        call write_over(file%path, p%replacement)
      end select
    end select
  end subroutine

  subroutine write_over(path, text)
    character(*), intent(in) :: path, text
    integer :: u
    open (newunit=u, file=path, access='stream', form='unformatted', status='replace', action='write')
    write (u) text
    close (u)
  end subroutine
end module verify_probe

program test_verify
  use, intrinsic :: iso_c_binding
  use harness
  use guatiao
  use guatiao_loader, only: gt_library_file_names
  use verify_probe
  implicit none

  call setup()
  call a_refusing_check_over_the_c_greeter_loads_nothing()
  call an_accepting_check_loads_the_c_greeter_and_says_so()
  call the_race_probe_maps_the_bytes_checked_not_the_replacement()
  call the_same_swap_with_no_check_maps_the_replacement()
  call a_refused_library_never_runs_and_an_accepted_one_does()
  call a_setting_the_core_cannot_take_is_refused_and_changes_nothing()
  call replacing_the_setting_and_closing_the_registry_free_the_check()
  call a_script_source_is_checked_on_its_engines_thread()
  call finish('verify')

contains

  !> The marker library `id`, built into build/verify under the name a scan finds; its
  !> initialiser appends the id to build/verify_marker.txt. '' without a compiler.
  function marker_library(id) result(file)
    character(*), intent(in) :: id
    character(:), allocatable :: file, first, second, q
    ! An escaped quote for the shell; achar(92), since LLVM flang's preprocessed
    ! build doubles a backslash written in a literal.
    q = achar(92) // '"'
    call gt_library_file_names(id, first, second)
    file = build_c('ctor_marker.c', 'build/verify/' // first, &
                   '-DMARKER_FILE=' // q // 'build/verify_marker.txt' // q // ' -DMARKER_ID=' // q // id // q)
  end function

  function ran() result(text)
    character(:), allocatable :: text
    call read_file('build/verify_marker.txt', text)
  end function

  subroutine fresh_marker()
    call write_file('build/verify_marker.txt', '')
  end subroutine

  function bytes_of(path) result(text)
    character(*), intent(in) :: path
    character(:), allocatable :: text
    call read_file(path, text)
  end function

  function text_at(answer, a, b, c) result(s)
    type(guatiao_value), intent(in) :: answer
    character(*), intent(in) :: a
    character(*), intent(in), optional :: b, c
    character(:), allocatable :: s
    type(guatiao_value) :: v
    v = answer%key(a)
    if (present(b)) v = v%key(b)
    if (present(c)) v = v%key(c)
    s = v%string_or('')
  end function

  subroutine a_refusing_check_over_the_c_greeter_loads_nothing()
    type(guatiao_registry) :: reg
    type(guatiao_value) :: answer, libs
    type(probe), target :: seen
    class(*), pointer :: context
    character(:), allocatable :: file, first, second
    integer :: st
    call gt_library_file_names('fortran_verify_greeter', first, second)
    file = build_c('greeter_in_c.c', 'build/verify_greeter/' // first)
    if (len(file) == 0) then
      call skip('the C greeter: no C compiler built it (set CC)')
      return
    end if
    seen%mode = 1
    context => seen
    reg = guatiao_open_registry('fortran-verify-refuse', '1.0')
    call reg%set_verify(the_check, context)
    call reg%load_file(file, answer)
    call check(index(text_at(answer, 'failed'), 'the library is not pinned') > 0, 'the check''s words come back')
    call check(index(text_at(answer, 'digest'), 'sha256:') == 1, 'the report names the digest')
    call reg%libraries(libs)
    call check(libs%length() == 0, 'nothing loaded')
    call check(seen%calls == 1 .and. seen%last_role == GUATIAO_ROLE_LIBRARY, 'shown once, as a library')
    call check(seen%last_data == bytes_of(file), 'the exact bytes')
    call check_text(seen%last_digest, text_at(answer, 'digest'), 'the digest the check saw')
    call reg%set_verify(the_check, context, stat=st)
    call reg%close()
  end subroutine

  subroutine an_accepting_check_loads_the_c_greeter_and_says_so()
    type(guatiao_registry) :: reg
    type(guatiao_value) :: answer, loaded, verified, allowances, providers
    type(probe), target :: seen
    class(*), pointer :: context
    character(:), allocatable :: file, first, second
    call gt_library_file_names('fortran_verify_greeter', first, second)
    file = build_c('greeter_in_c.c', 'build/verify_greeter/' // first)
    if (len(file) == 0) then
      call skip('the C greeter: no C compiler built it (set CC)')
      return
    end if
    context => seen
    reg = guatiao_open_registry('fortran-verify-accept', '1.0')
    call reg%set_verify(the_check, context)
    call reg%load_file(file, answer)
    loaded = answer%key('loaded')
    verified = loaded%key('verified')
    allowances = verified%key('allowances')
    call check_text(text_at(answer, 'loaded', 'verified', 'digest'), seen%last_digest, 'the report names the digest')
    call check(allowances%length() == 0, 'a load with every check on needed no allowance')
    call reg%providers('greeter', providers)
    call check(providers%length() > 0, 'the checked greeter serves')
    call reg%close()
  end subroutine

  subroutine the_race_probe_maps_the_bytes_checked_not_the_replacement()
    type(guatiao_registry) :: reg
    type(guatiao_value) :: answer
    type(probe), target :: seen
    class(*), pointer :: context
    character(:), allocatable :: checked, swapped, library, first, second, checked_bytes, copy
    call fresh_marker()
    checked = marker_library('verified_checked')
    swapped = marker_library('verified_swapped')
    if (len(checked) == 0 .or. len(swapped) == 0) then
      call skip('the marker library: no C compiler built it (set CC)')
      return
    end if
    call gt_library_file_names('library', first, second)
    library = 'build/verify/' // first
    checked_bytes = bytes_of(checked)
    call write_file(library, checked_bytes)
    seen%mode = 2
    seen%replacement = bytes_of(swapped)
    context => seen
    reg = guatiao_open_registry('fortran-verify-race', '1.0')
    ! A copy is never held, so the swap succeeds on every platform.
    call reg%set_verify(the_check, context, placement=GUATIAO_PLACEMENT_COPY, dir='build/verify/copies')
    call reg%load_file(library, answer)
    call check_text(text_at(answer, 'loaded', 'id'), 'verified_checked', 'the checked library mapped')
    copy = text_at(answer, 'loaded', 'verified', 'copy')
    call check(len(copy) > 0 .and. bytes_of(copy) == checked_bytes, 'the copy holds the bytes checked')
    call check(seen%last_data == checked_bytes, 'the check saw the bytes that map')
    call check(bytes_of(library) == seen%replacement, 'the file was replaced inside the check')
    call check(index(ran(), 'verified_checked') > 0 .and. index(ran(), 'verified_swapped') == 0, &
               'only the checked initialiser ran')
    call reg%close()
  end subroutine

  subroutine the_same_swap_with_no_check_maps_the_replacement()
    type(guatiao_registry) :: reg
    type(guatiao_value) :: answer, loaded
    character(:), allocatable :: swapped, library, first, second
    call fresh_marker()
    swapped = marker_library('verified_swapped')
    if (len(swapped) == 0) then
      call skip('the marker library: no C compiler built it (set CC)')
      return
    end if
    call gt_library_file_names('control', first, second)
    library = 'build/verify/' // first
    call write_file(library, bytes_of(swapped))
    reg = guatiao_open_registry('fortran-verify-control', '1.0')
    call reg%load_file(library, answer)
    call check_text(text_at(answer, 'loaded', 'id'), 'verified_swapped', 'the replacement mapped')
    loaded = answer%key('loaded')
    call check(.not. loaded%has('verified'), 'no verified entry')
    call reg%close()
  end subroutine

  subroutine a_refused_library_never_runs_and_an_accepted_one_does()
    type(guatiao_registry) :: reg
    type(guatiao_value) :: answer
    type(probe), target :: seen
    class(*), pointer :: context
    character(:), allocatable :: checked, library, first, second
    call fresh_marker()
    checked = marker_library('verified_checked')
    if (len(checked) == 0) then
      call skip('the marker library: no C compiler built it (set CC)')
      return
    end if
    call gt_library_file_names('library_marker', first, second)
    library = 'build/verify/' // first
    call write_file(library, bytes_of(checked))
    context => seen
    reg = guatiao_open_registry('fortran-verify-marker', '1.0')
    seen%mode = 1
    call reg%set_verify(the_check, context)
    call reg%load_file(library, answer)
    call check(answer%has('failed'), 'a refusal is reported')
    call check(len(ran()) == 0, 'no initialiser ran')
    seen%mode = 0
    call reg%load_file(library, answer)
    call check_text(text_at(answer, 'loaded', 'id'), 'verified_checked', 'accepted')
    call check(index(ran(), 'verified_checked') > 0, 'the initialiser ran')
    call reg%clear_verify()
    call reg%close()
  end subroutine

  subroutine a_setting_the_core_cannot_take_is_refused_and_changes_nothing()
    type(guatiao_registry) :: reg
    type(probe), target :: seen
    class(*), pointer :: context
    integer :: st, live
    context => seen
    reg = guatiao_open_registry('fortran-verify-bad', '1.0')
    live = guatiao_verify_live()
    call reg%set_verify(the_check, context, allow=64, stat=st)
    call check_status(st, GUATIAO_ERR_BAD_VALUE, 'an unknown allowance is refused')
    call reg%set_verify(the_check, context, placement=GUATIAO_PLACEMENT_COPY, stat=st)
    call check_status(st, GUATIAO_ERR_BAD_VALUE, 'a copy with no directory is refused')
    call reg%set_verify(the_check, context, placement=2, stat=st)
    call check_status(st, GUATIAO_ERR_BAD_VALUE, 'an unknown placement is refused')
    call check(guatiao_verify_live() == live, 'nothing was kept')
    call reg%close()
  end subroutine

  subroutine replacing_the_setting_and_closing_the_registry_free_the_check()
    type(guatiao_registry) :: reg
    type(probe), target :: seen
    class(*), pointer :: context
    integer :: live
    context => seen
    live = guatiao_verify_live()
    reg = guatiao_open_registry('fortran-verify-release', '1.0')
    call reg%set_verify(the_check, context)
    call reg%set_verify(the_check, context)
    call check(guatiao_verify_live() - live == 1, 'the replaced check went')
    call reg%close()
    call check(guatiao_verify_live() - live == 0, 'the registry freed the last')
    reg = guatiao_open_registry('fortran-verify-reassign-1', '1.0')
    call reg%set_verify(the_check, context)
    reg = guatiao_open_registry('fortran-verify-reassign-2', '1.0')
    call check(guatiao_verify_live() - live == 0, 'reassigning over a registry finalizes the previous one')
    call reg%set_verify(the_check, context)
    block
      type(guatiao_registry) :: copy
      copy = reg
      call reg%close()
      call check(guatiao_verify_live() - live == 1, 'registry stays live while copy remains')
    end block
    call reg%close()
    call check(guatiao_verify_live() - live == 0, 'registry frees its check once copies go')
  end subroutine

  !> A script source reads its library's script on its engine's own thread,
  !> so the check runs there while the host waits in refresh(): it is shown
  !> the script as a source's own file and its answer is obeyed both ways.
  !> The host's thread id has no portable Fortran spelling; reading the
  !> script is what runs off the host's thread.
  subroutine a_script_source_is_checked_on_its_engines_thread()
    use guatiao_serde, only: guatiao_parse, GUATIAO_FORMAT_JSON
    type(guatiao_value) :: config
    character(:), allocatable :: source, first, second
    character(4096) :: buf
    integer :: n, st
    logical :: exists
    call get_environment_variable('GUATIAO_RHAI_SOURCE', buf, n, st)
    if (st == 0 .and. n > 0) then
      source = buf(1:n)
    else
      call gt_library_file_names('guatiao_source_rhai', first, second)
      source = repo_path('crates/guatiao-source-rhai/target/debug/' // first)
    end if
    inquire (file=source, exist=exists)
    if (.not. exists) then
      call skip('the Rhai source is not built (GUATIAO_RHAI_SOURCE, or cargo build --manifest-path ' // &
                'crates/guatiao-source-rhai/Cargo.toml)')
      return
    end if
    call guatiao_parse('{"dirs": ["' // repo_path('examples/rhai_provider') // '"], "kinds": ["' // &
                       repo_path('examples/greeter_kind/include/greeter_kind.kinds.json') // '"]}', &
                       GUATIAO_FORMAT_JSON, config)
    call rhai_pass(source, config, .false.)
    call rhai_pass(source, config, .true.)
  end subroutine

  !> One registry (a fresh variable each: a registry variable assigned a
  !> second time double-frees under gfortran 16) loading the Rhai library
  !> under a check that accepts everything, or refuses the script.
  subroutine rhai_pass(source, config, refuse)
    character(*), intent(in) :: source
    type(guatiao_value), intent(in) :: config
    logical, intent(in) :: refuse
    type(guatiao_registry) :: reg
    type(guatiao_value) :: changed, list
    type(probe), target :: seen
    class(*), pointer :: context
    character(:), allocatable :: msg, named
    integer :: st
    seen%mode = merge(3, 0, refuse)
    context => seen
    reg = guatiao_open_registry('fortran-verify-rhai', '1.0')
    call reg%set_verify(the_check, context, placement=GUATIAO_PLACEMENT_COPY, dir='build/verify/rhai_copies')
    call reg%add_source_file(source, config, st, msg)
    call check(st == GUATIAO_OK, 'the Rhai source maps')
    if (st == GUATIAO_OK) then
      call reg%refresh(changed)
      call check(seen%script_calls > 0 .and. seen%script_role == GUATIAO_ROLE_FILE, 'the script was shown as a file')
      list = changed%key('loaded')
      if (refuse) then
        call check(list%length() == 0, 'a refused script loads nothing')
        list = changed%key('refused')
        named = ''
        if (list%length() > 0) then
          list = list%item(1)
          named = text_at(list, 'why')
        end if
        call check(index(named, 'rhai_greeter.rhai is not pinned') > 0, 'the refusal carries the check''s words')
      else
        call check(list%length() == 1, 'an accepted script loads')
      end if
    end if
    call reg%close()
  end subroutine
end program test_verify
