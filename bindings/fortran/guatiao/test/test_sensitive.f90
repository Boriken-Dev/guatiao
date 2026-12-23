module test_sensitive_mod
  use, intrinsic :: iso_c_binding, only: c_associated, c_f_pointer, c_f_procpointer, c_funloc, c_funptr, &
    c_char, c_int32_t, c_loc, c_null_ptr, c_ptr, c_size_t, c_sizeof
  use, intrinsic :: iso_fortran_env, only: int8, int64
  use guatiao
  use guatiao_c
  use guatiao_kinds
  use guatiao_native, only: gt_view
  use guatiao_serde
  use guatiao_wire
  use harness, only: check, check_text, check_status
  use vaults
  implicit none
  private

  public :: watch_state, watching_allocator, set_text, push_text
  public :: memory_vault, memory_vault_plain, minimal_vault
  public :: ts_all_c, ts_pin_c, zero_owned, zero_value, zero_provider_error
  public :: seen, probe_map, probe_lent, probe_remote, ptr_bytes
  public :: capture_text, check_zero_copy, check_claims_during_reveal, lend_during_reveal
  public :: ts_all_refusing, refuse_watch

  ! What the reveal callbacks below read and write: an internal procedure
  ! cannot be an actual argument under flang on Windows ARM64.
  character(:), allocatable :: seen
  type(guatiao_value) :: probe_map, probe_lent
  type(vault_remote), pointer :: probe_remote => null()
  character(kind=c_char), pointer :: ptr_bytes(:) => null()

  character(*), parameter, public :: SECRET_LITERAL = 'hunter2-SECRET'
  character(*), parameter :: REFUSAL_WORDS = 'refused for hunter2-SECRET'

  abstract interface
    function ts_all_c(ctx, out, err) bind(c) result(st)
      import c_ptr, c_int32_t
      type(c_ptr), value :: ctx, out, err
      integer(c_int32_t) :: st
    end function

    function ts_pin_c(ctx, out) bind(c) result(st)
      import c_ptr, c_int32_t
      type(c_ptr), value :: ctx, out
      integer(c_int32_t) :: st
    end function
  end interface

  interface
    function ts_malloc(sz) bind(c, name='malloc') result(p)
      import c_size_t, c_ptr
      integer(c_size_t), value :: sz
      type(c_ptr) :: p
    end function

    subroutine ts_free(p) bind(c, name='free')
      import c_ptr
      type(c_ptr), value :: p
    end subroutine
  end interface

  type :: watch_state
    integer :: allocs = 0
    integer :: frees = 0
    integer :: saw_secret = 0
    type(gt_alloc) :: table = gt_alloc()
  end type

  type(watch_state), target, save :: refuse_watch

  type, extends(vault) :: memory_vault
    integer :: calls = 0
    logical :: fail_all = .false.
    logical :: use_watch = .false.
    logical :: share_answer = .false.
    type(watch_state), pointer :: ans_watch => null()
    type(guatiao_value) :: kept_answer, kept_pin, captured
    integer :: captured_reveal_st = GUATIAO_OK
    integer :: captured_set_st = GUATIAO_OK
  contains
    procedure :: read => mv_read
    procedure :: all => mv_all
    procedure :: items => mv_items
    procedure :: pin => mv_pin
    procedure :: opt_pin => mv_opt_pin
    procedure :: label => mv_label
    procedure :: plain_map => mv_plain_map
    procedure :: touch => mv_touch
  end type

  type, extends(vault_plain) :: memory_vault_plain
  contains
    procedure :: read => mvp_read
    procedure :: all => mvp_all
    procedure :: items => mvp_items
    procedure :: pin => mvp_pin
    procedure :: opt_pin => mvp_opt_pin
    procedure :: label => mvp_label
    procedure :: plain_map => mvp_plain_map
    procedure :: touch => mvp_touch
  end type

  type, extends(vault) :: minimal_vault
  contains
    procedure :: read => min_read
    procedure :: all => min_all
    procedure :: items => min_items
    procedure :: pin => min_pin
    procedure :: label => min_label
    procedure :: plain_map => min_plain_map
    procedure :: touch => min_touch
  end type

contains

  type(gt_owned) function zero_owned()
    zero_owned = gt_owned(c_null_ptr, 0_c_size_t, 0_c_size_t, c_null_ptr)
  end function

  type(gt_value) function zero_value()
    zero_value = gt_value(0_c_int32_t, 0_c_int32_t, zero_owned())
  end function

  type(gt_provider_error) function zero_provider_error()
    zero_provider_error = gt_provider_error(0_c_int32_t, zero_owned())
  end function

  subroutine set_text(map, key, val)
    type(guatiao_value), intent(inout) :: map
    character(*), intent(in) :: key, val
    type(guatiao_value) :: tmp
    tmp = guatiao_of(val)
    call map%set(key, tmp)
    call tmp%wipe()
  end subroutine

  subroutine push_text(lst, val)
    type(guatiao_value), intent(inout) :: lst
    character(*), intent(in) :: val
    type(guatiao_value) :: tmp
    tmp = guatiao_of(val)
    call lst%push(tmp)
    call tmp%wipe()
  end subroutine

  type(guatiao_allocator) function watching_allocator(state)
    type(watch_state), target, intent(inout) :: state
    state%allocs = 0
    state%frees = 0
    state%saw_secret = 0
    state%table%struct_size = int(c_sizeof(state%table), c_int32_t)
    state%table%ctx = c_loc(state)
    state%table%alloc = c_funloc(watch_alloc)
    state%table%free = c_funloc(watch_free)
    state%table%release = c_funloc(watch_release)
    state%table%flags = 0
    watching_allocator%ptr = c_loc(state%table)
  end function

  function watch_alloc(ctx, size, align) bind(c) result(ptr)
    type(c_ptr), value :: ctx
    integer(c_size_t), value :: size, align
    type(c_ptr) :: ptr
    type(watch_state), pointer :: state
    integer(c_size_t) :: n
    if (c_associated(ctx)) then
      call c_f_pointer(ctx, state)
      state%allocs = state%allocs + 1
    end if
    n = max(size, 1_c_size_t)
    ptr = ts_malloc(n)
    if (.false.) ptr = c_null_ptr
  end function

  subroutine watch_free(ctx, ptr, size, align) bind(c)
    type(c_ptr), value :: ctx, ptr
    integer(c_size_t), value :: size, align
    type(watch_state), pointer :: state
    integer(int8), pointer :: bytes(:)
    integer :: n, k, i, j, m
    logical :: match
    if (c_associated(ctx)) then
      call c_f_pointer(ctx, state)
      state%frees = state%frees + 1
      m = len(SECRET_LITERAL)
      n = int(size)
      if (c_associated(ptr) .and. n >= m) then
        call c_f_pointer(ptr, bytes, [n])
        outer: do i = 1, n - m + 1
          match = .true.
          do j = 1, m
            k = iand(int(bytes(i + j - 1)), 255)
            if (k /= ichar(SECRET_LITERAL(j:j))) then
              match = .false.
              exit
            end if
          end do
          if (match) then
            state%saw_secret = state%saw_secret + 1
            exit outer
          end if
        end do outer
      end if
    end if
    if (c_associated(ptr)) call ts_free(ptr)
  end subroutine

  ! A C provider of `all` that writes a map and then refuses, both built in an
  ! allocator of its own that notices a secret freed unwiped.
  function ts_all_refusing(ctx, out, err) bind(c) result(st)
    type(c_ptr), value :: ctx, out, err
    integer(c_int32_t) :: st
    type(gt_owned), pointer :: o
    type(gt_provider_error), pointer :: e
    type(gt_value), target :: map_node, leaf, words
    type(guatiao_allocator) :: home
    integer(c_int32_t) :: ignored
    home = watching_allocator(refuse_watch)
    ignored = gt_value_map(home%ptr, c_loc(map_node))
    ignored = gt_value_string(home%ptr, gt_view(SECRET_LITERAL), c_loc(leaf))
    ignored = gt_map_set(home%ptr, c_loc(map_node), gt_view('api_key'), c_loc(leaf))
    call c_f_pointer(out, o)
    o = map_node%payload
    ignored = gt_value_string(home%ptr, gt_view(REFUSAL_WORDS), c_loc(words))
    call c_f_pointer(err, e)
    e%status = GUATIAO_ERR_NOT_FOUND
    e%message = words%payload
    st = GUATIAO_ERR_NOT_FOUND
  end function

  subroutine watch_release(ctx) bind(c)
    type(c_ptr), value :: ctx
    if (.not. c_associated(ctx)) return
  end subroutine

  recursive subroutine mv_read(self, key, answer, error)
    class(memory_vault), intent(inout) :: self
    character(*), intent(in) :: key
    type(guatiao_value), intent(inout) :: answer
    type(guatiao_error), allocatable, intent(out) :: error
    type(guatiao_value) :: n
    type(guatiao_allocator) :: walloc
    self%calls = self%calls + 1
    if (key == 'missing') then
      call guatiao_fail(error, GUATIAO_ERR_NOT_FOUND, 'missing secret ' // key)
      return
    end if
    if (self%use_watch) then
      walloc = watching_allocator(self%ans_watch)
      if (self%share_answer) then
        self%kept_answer = guatiao_map(alloc=walloc)
        call self%kept_answer%set('secret', SECRET_LITERAL)
        answer = self%kept_answer
      else
        answer = guatiao_map(alloc=walloc)
        call answer%set('secret', SECRET_LITERAL)
      end if
      return
    end if
    ! Deliberately build in the default allocator; the carrier/glue must move/wipe it.
    answer = guatiao_map()
    call set_text(answer, 'secret', 's-' // key)
    n = guatiao_of(int(self%calls, int64))
    call answer%set('count', n)
    call n%close()
  end subroutine

  recursive subroutine mv_all(self, answer, error)
    class(memory_vault), intent(inout) :: self
    type(guatiao_value), intent(inout) :: answer
    type(guatiao_error), allocatable, intent(out) :: error
    type(guatiao_value) :: sub
    type(guatiao_allocator) :: walloc
    self%calls = self%calls + 1
    if (self%fail_all) then
      call guatiao_fail(error, GUATIAO_ERR_NOT_FOUND, 'vault all refused')
      return
    end if
    if (self%use_watch) then
      walloc = watching_allocator(self%ans_watch)
      answer = guatiao_map(alloc=walloc)
      call answer%set('api_key', SECRET_LITERAL)
      sub = guatiao_map(alloc=walloc)
      call sub%set('pin', SECRET_LITERAL)
      call answer%set('nested', sub)
      call sub%wipe()
      return
    end if
    answer = guatiao_map()
    call set_text(answer, 'api_key', 'sk-live-999')
    sub = guatiao_map()
    call set_text(sub, 'pin', '4321')
    call answer%set('nested', sub)
    call sub%wipe()
  end subroutine

  recursive subroutine mv_items(self, answer, error)
    class(memory_vault), intent(inout) :: self
    type(guatiao_value), intent(inout) :: answer
    type(guatiao_error), allocatable, intent(out) :: error
    type(guatiao_allocator) :: walloc
    self%calls = self%calls + 1
    if (self%use_watch) then
      walloc = watching_allocator(self%ans_watch)
      answer = guatiao_list(alloc=walloc)
      call answer%push(SECRET_LITERAL)
      return
    end if
    answer = guatiao_list()
    call push_text(answer, 'tok-1')
    call push_text(answer, 'tok-2')
  end subroutine

  recursive subroutine mv_pin(self, answer, error)
    class(memory_vault), intent(inout) :: self
    type(guatiao_value), intent(inout) :: answer
    type(guatiao_error), allocatable, intent(out) :: error
    type(guatiao_allocator) :: walloc
    self%calls = self%calls + 1
    if (self%use_watch) then
      walloc = watching_allocator(self%ans_watch)
      if (self%share_answer) then
        self%kept_pin = guatiao_of(SECRET_LITERAL, alloc=walloc)
        answer = self%kept_pin
      else
        answer = guatiao_of(SECRET_LITERAL, alloc=walloc)
      end if
      return
    end if
    ! Return a default-allocator string to verify the carrier/glue moves it.
    answer = guatiao_of('4242')
  end subroutine

  recursive subroutine mv_opt_pin(self, answer, error)
    class(memory_vault), intent(inout) :: self
    type(guatiao_value), intent(inout) :: answer
    type(guatiao_error), allocatable, intent(out) :: error
    self%calls = self%calls + 1
    answer = guatiao_of('9999')
  end subroutine

  recursive subroutine mv_label(self, answer, error)
    class(memory_vault), intent(inout) :: self
    character(:), allocatable, intent(out) :: answer
    type(guatiao_error), allocatable, intent(out) :: error
    self%calls = self%calls + 1
    answer = 'vault-1'
  end subroutine

  recursive subroutine mv_plain_map(self, answer, error)
    class(memory_vault), intent(inout) :: self
    type(guatiao_value), intent(inout) :: answer
    type(guatiao_error), allocatable, intent(out) :: error
    self%calls = self%calls + 1
    answer = guatiao_map()
    call set_text(answer, 'name', 'public')
  end subroutine

  recursive subroutine mv_touch(self, map, error)
    class(memory_vault), intent(inout) :: self
    type(guatiao_value), intent(inout) :: map
    type(guatiao_error), allocatable, intent(out) :: error
    type(guatiao_value) :: sub
    self%calls = self%calls + 1
    if (.not. self%captured%is_closed()) then
      sub = self%captured%key('secret')
      call sub%reveal(noop_reveal, stat=self%captured_reveal_st)
      call self%captured%set('extra', 'y', stat=self%captured_set_st)
    end if
    call set_text(map, 'touched', 'secret-added')
  end subroutine

  subroutine noop_reveal(bytes)
    character(len=*), intent(in) :: bytes
    if (.false.) print *, len(bytes)
  end subroutine

  recursive subroutine mvp_read(self, key, answer, error)
    class(memory_vault_plain), intent(inout) :: self
    character(*), intent(in) :: key
    type(guatiao_value), intent(inout) :: answer
    type(guatiao_error), allocatable, intent(out) :: error
    if (key == 'missing') then
      call guatiao_fail(error, GUATIAO_ERR_NOT_FOUND, 'missing plain secret ' // key)
      return
    end if
    answer = guatiao_map()
    call set_text(answer, 'secret', 'plain-' // key)
  end subroutine

  recursive subroutine mvp_all(self, answer, error)
    class(memory_vault_plain), intent(inout) :: self
    type(guatiao_value), intent(inout) :: answer
    type(guatiao_error), allocatable, intent(out) :: error
    answer = guatiao_map()
    call set_text(answer, 'api_key', 'sk-plain')
  end subroutine

  recursive subroutine mvp_items(self, answer, error)
    class(memory_vault_plain), intent(inout) :: self
    type(guatiao_value), intent(inout) :: answer
    type(guatiao_error), allocatable, intent(out) :: error
    answer = guatiao_list()
    call push_text(answer, 'plain-tok')
  end subroutine

  recursive subroutine mvp_pin(self, answer, error)
    class(memory_vault_plain), intent(inout) :: self
    character(:), allocatable, intent(out) :: answer
    type(guatiao_error), allocatable, intent(out) :: error
    answer = '1111'
  end subroutine

  recursive subroutine mvp_opt_pin(self, answer, error)
    class(memory_vault_plain), intent(inout) :: self
    character(:), allocatable, intent(out) :: answer
    type(guatiao_error), allocatable, intent(out) :: error
    answer = '2222'
  end subroutine

  recursive subroutine mvp_label(self, answer, error)
    class(memory_vault_plain), intent(inout) :: self
    character(:), allocatable, intent(out) :: answer
    type(guatiao_error), allocatable, intent(out) :: error
    answer = 'plain-1'
  end subroutine

  recursive subroutine mvp_plain_map(self, answer, error)
    class(memory_vault_plain), intent(inout) :: self
    type(guatiao_value), intent(inout) :: answer
    type(guatiao_error), allocatable, intent(out) :: error
    answer = guatiao_map()
    call set_text(answer, 'name', 'plain')
  end subroutine

  recursive subroutine mvp_touch(self, map, error)
    class(memory_vault_plain), intent(inout) :: self
    type(guatiao_value), intent(inout) :: map
    type(guatiao_error), allocatable, intent(out) :: error
    call set_text(map, 'touched', 'plain-added')
  end subroutine

  recursive subroutine min_read(self, key, answer, error)
    class(minimal_vault), intent(inout) :: self
    character(*), intent(in) :: key
    type(guatiao_value), intent(inout) :: answer
    type(guatiao_error), allocatable, intent(out) :: error
    answer = guatiao_map()
    call set_text(answer, 'secret', key)
  end subroutine

  recursive subroutine min_all(self, answer, error)
    class(minimal_vault), intent(inout) :: self
    type(guatiao_value), intent(inout) :: answer
    type(guatiao_error), allocatable, intent(out) :: error
    answer = guatiao_map()
  end subroutine

  recursive subroutine min_items(self, answer, error)
    class(minimal_vault), intent(inout) :: self
    type(guatiao_value), intent(inout) :: answer
    type(guatiao_error), allocatable, intent(out) :: error
    answer = guatiao_list()
  end subroutine

  recursive subroutine min_pin(self, answer, error)
    class(minimal_vault), intent(inout) :: self
    type(guatiao_value), intent(inout) :: answer
    type(guatiao_error), allocatable, intent(out) :: error
    answer = guatiao_of('0000')
  end subroutine

  recursive subroutine min_label(self, answer, error)
    class(minimal_vault), intent(inout) :: self
    character(:), allocatable, intent(out) :: answer
    type(guatiao_error), allocatable, intent(out) :: error
    answer = 'minimal'
  end subroutine

  recursive subroutine min_plain_map(self, answer, error)
    class(minimal_vault), intent(inout) :: self
    type(guatiao_value), intent(inout) :: answer
    type(guatiao_error), allocatable, intent(out) :: error
    answer = guatiao_map()
  end subroutine

  recursive subroutine min_touch(self, map, error)
    class(minimal_vault), intent(inout) :: self
    type(guatiao_value), intent(inout) :: map
    type(guatiao_error), allocatable, intent(out) :: error
    call set_text(map, 'touched', 'min')
  end subroutine

  subroutine capture_text(bytes)
    character(len=*), intent(in) :: bytes
    seen = bytes
  end subroutine

  subroutine check_zero_copy(bytes)
    character(len=*), intent(in) :: bytes
    character(kind=c_char) :: was
    was = ptr_bytes(1)
    ptr_bytes(1) = 'X'
    call check(bytes(1:1) == 'X', 'reveal view aliases the node buffer directly without copy')
    ptr_bytes(1) = was
  end subroutine

  subroutine check_claims_during_reveal(bytes)
    character(len=*), intent(in) :: bytes
    type(gt_value), target :: hand_node
    integer :: cst
    call check_text(bytes, SECRET_LITERAL, 'reveal inside claim check sees secret')
    call probe_map%wipe(cst)
    call check_status(cst, GUATIAO_ERR_BUSY, 'wipe refused while reveal is running')
    call probe_map%set('extra', 'z', cst)
    call check_status(cst, GUATIAO_ERR_BUSY, 'set refused while reveal is running')
    call probe_map%remove('secret', cst)
    call check_status(cst, GUATIAO_ERR_BUSY, 'remove refused while reveal is running')
    call guatiao_hand_over(probe_map, GUATIAO_TAG_MAP, hand_node, cst)
    call check_status(cst, GUATIAO_ERR_BUSY, 'hand_over refused while reveal is running')
  end subroutine

  subroutine lend_during_reveal(bytes)
    character(len=*), intent(in) :: bytes
    type(guatiao_error), allocatable :: lerr
    call check_text(bytes, SECRET_LITERAL, 'reveal sees secret before lend attempt')
    call probe_remote%touch(probe_lent, lerr)
    call check(allocated(lerr), 'lend refused while reveal is running')
    if (allocated(lerr)) then
      call check_status(lerr%status, GUATIAO_ERR_BUSY, 'lend during reveal reports GUATIAO_ERR_BUSY')
    end if
  end subroutine

end module test_sensitive_mod

program test_sensitive
  use, intrinsic :: iso_c_binding, only: c_associated, c_f_pointer, c_f_procpointer, c_int32_t, c_loc, &
    c_null_ptr, c_ptr
  use, intrinsic :: iso_fortran_env, only: int8
  use harness
  use guatiao
  use guatiao_c
  use guatiao_kinds
  use guatiao_native, only: gt_view
  use guatiao_serde
  use guatiao_wire
  use vaults
  use test_sensitive_mod
  implicit none

  call setup()
  call test_wiping_allocator()
  call test_claimed_wiping_allocator()
  call test_sensitive_values()
  call test_wipe_overwrites_secret()
  call test_reveal()
  call test_vault_sensitive_slots()
  call finish('test_sensitive')

contains

  subroutine test_wiping_allocator()
    type(guatiao_allocator) :: w1, w2, def
    integer :: st
    character(:), allocatable :: msg

    w1 = guatiao_wiping_alloc(st, msg)
    call check_status(st, GUATIAO_OK, 'guatiao_wiping_alloc: ' // msg)
    call check(c_associated(w1%ptr), 'wiping allocator pointer is non-null')
    call check(gt_alloc_is_wiping(w1%ptr) == GUATIAO_C_TRUE, 'gt_alloc_is_wiping identifies wiping allocator')

    w2 = guatiao_wiping_alloc()
    call check(c_associated(w1%ptr, w2%ptr), 'guatiao_wiping_alloc returns the singleton wiping allocator')

    def = guatiao_default_allocator(st, msg)
    call check_status(st, GUATIAO_OK, 'guatiao_default_allocator: ' // msg)
    call check(allocated(msg) .and. msg == '', 'gt_report allocates empty errmsg on success')
    msg = 'stale error'
    def = guatiao_default_allocator(st, msg)
    call check(st == GUATIAO_OK .and. msg == '', 'gt_report clears prior errmsg on success')
    call check(.not. c_associated(w1%ptr, def%ptr), 'wiping allocator differs from default allocator')
    call check(gt_alloc_is_wiping(def%ptr) == GUATIAO_C_FALSE, 'default allocator is not wiping')
    call check(gt_alloc_is_wiping(c_null_ptr) == GUATIAO_C_FALSE, 'null pointer is not wiping')
  end subroutine

  subroutine test_claimed_wiping_allocator()
    type(watch_state), target, save :: claim_state
    type(guatiao_allocator) :: mine
    type(guatiao_value) :: plain, secret

    mine = watching_allocator(claim_state)
    call check(gt_alloc_is_wiping(mine%ptr) == GUATIAO_C_FALSE, 'an allocator with no flags is not wiping')
    plain = guatiao_of('secret', alloc=mine)
    call check(.not. plain%is_sensitive(), 'a tree in an allocator that does not claim the bit is not sensitive')
    call plain%close()
    claim_state%table%flags = GUATIAO_ALLOC_WIPES
    call check(gt_alloc_is_wiping(mine%ptr) == GUATIAO_C_TRUE, 'an allocator claiming the bit is wiping')
    secret = guatiao_of('secret', alloc=mine)
    call check(secret%is_sensitive(), 'a tree in an allocator claiming the bit is sensitive')
    call secret%close()
    claim_state%table%flags = int(z'40000000', c_int32_t)
    call check(gt_alloc_is_wiping(mine%ptr) == GUATIAO_C_FALSE, 'an unknown flag bit is refused')
  end subroutine

  subroutine test_sensitive_values()
    type(guatiao_allocator) :: w, def
    type(guatiao_value) :: m_w, l_w, s_w, b_w, m_p, l_p, s_p, n_0, c1, c2, v_json, v_wire, sub, tmp
    type(gt_value), pointer :: raw_v
    integer(int8), parameter :: raw_bytes(4) = [1_int8, 2_int8, 3_int8, 4_int8]
    integer(int8), allocatable :: wire(:)
    integer :: st
    character(:), allocatable :: msg

    w = guatiao_wiping_alloc()
    def = guatiao_default_allocator()

    m_w = guatiao_map(alloc=w, stat=st, errmsg=msg)
    call check_status(st, GUATIAO_OK, 'map in wiping alloc: ' // msg)
    call set_text(m_w, 'key', 'val')
    l_w = guatiao_list(alloc=w)
    call push_text(l_w, 'item')
    s_w = guatiao_of('secret', alloc=w)
    b_w = guatiao_of(raw_bytes, alloc=w)

    call check(m_w%is_sensitive(), 'map in wiping allocator is sensitive')
    call check(l_w%is_sensitive(), 'list in wiping allocator is sensitive')
    call check(s_w%is_sensitive(), 'string in wiping allocator is sensitive')
    call check(b_w%is_sensitive(), 'bytes in wiping allocator is sensitive')
    sub = m_w%key('key')
    call check(sub%is_sensitive(), 'borrowed child of sensitive map is sensitive')

    call c_f_pointer(s_w%raw(), raw_v)
    call check(gt_alloc_is_wiping(raw_v%payload%alloc) == GUATIAO_C_TRUE, 'payload records wiping allocator')

    m_p = guatiao_map()
    l_p = guatiao_list()
    s_p = guatiao_of('plain')
    n_0 = guatiao_null()
    call check(.not. m_p%is_sensitive(), 'default map is not sensitive')
    call check(.not. l_p%is_sensitive(), 'default list is not sensitive')
    call check(.not. s_p%is_sensitive(), 'default string is not sensitive')
    call check(.not. n_0%is_sensitive(), 'null value is not sensitive')

    c1 = m_w%clone(def)
    call check(c1%is_sensitive(), 'clone into another allocator stays in wiping allocator')
    c2 = m_p%clone(w)
    call check(c2%is_sensitive(), 'clone into wiping allocator becomes sensitive')

    tmp = guatiao_of('val')
    call c2%set('added', tmp)
    call tmp%wipe()
    sub = c2%key('added')
    call check(sub%is_sensitive(), 'value copied into sensitive map inherits wiping allocator')

    call guatiao_parse('{"token":"abc"}', GUATIAO_FORMAT_JSON, v_json, alloc=w, stat=st, errmsg=msg)
    call check_status(st, GUATIAO_OK, 'serde parse in wiping alloc: ' // msg)
    call check(v_json%is_sensitive(), 'parsed JSON tree in wiping alloc is sensitive')
    sub = v_json%key('token')
    call check(sub%is_sensitive(), 'parsed child string is sensitive')
    call check_text(sub%string_or(''), 'abc', 'parsed sensitive text value')

    call guatiao_to_wire(v_json, wire, stat=st, errmsg=msg)
    call check_status(st, GUATIAO_OK, 'to_wire from sensitive value: ' // msg)
    call guatiao_from_wire(wire, v_wire, alloc=w, stat=st, errmsg=msg)
    call check_status(st, GUATIAO_OK, 'from_wire into wiping alloc: ' // msg)
    call check(v_wire%is_sensitive(), 'wire-decoded value in wiping alloc is sensitive')
    sub = v_wire%key('token')
    call check(sub%is_sensitive(), 'wire-decoded child is sensitive')

    call m_w%close()
    call l_w%close()
    call s_w%close()
    call b_w%close()
    call m_p%close()
    call l_p%close()
    call s_p%close()
    call n_0%close()
    call c1%close()
    call c2%close()
    call v_json%close()
    call v_wire%close()
  end subroutine

  subroutine test_wipe_overwrites_secret()
    type(watch_state), target :: state
    type(guatiao_allocator) :: walloc
    type(guatiao_value) :: m, lst, m2, ro, holder, closed_v, tmp
    integer(int8) :: sbytes(len(SECRET_LITERAL))
    integer :: i, st
    character(:), allocatable :: msg

    do i = 1, len(SECRET_LITERAL)
      sbytes(i) = int(ichar(SECRET_LITERAL(i:i)), int8)
    end do

    ! Control: closing without wipe leaks the secret text to free().
    walloc = watching_allocator(state)
    m = guatiao_map(alloc=walloc, stat=st, errmsg=msg)
    call check_status(st, GUATIAO_OK, 'control map alloc: ' // msg)
    call set_text(m, 'p', SECRET_LITERAL)
    lst = guatiao_list()
    call push_text(lst, SECRET_LITERAL)
    call m%set('items', lst)
    call lst%wipe()
    call m%close()
    call check(state%allocs > 0 .and. state%frees == state%allocs, 'control close freed every block')
    call check(state%saw_secret >= 2, 'without wipe, free saw the secret bytes')

    ! With wipe(): every secret buffer is overwritten before free().
    walloc = watching_allocator(state)
    m = guatiao_map(alloc=walloc, stat=st, errmsg=msg)
    call check_status(st, GUATIAO_OK, 'wiped map alloc: ' // msg)
    call set_text(m, 'p', SECRET_LITERAL)
    lst = guatiao_list()
    call push_text(lst, SECRET_LITERAL)
    call m%set('items', lst)
    call lst%wipe()
    tmp = guatiao_of(sbytes)
    call m%set('raw', tmp)
    call tmp%wipe()
    m2 = m

    call m%wipe(st, msg)
    call check_status(st, GUATIAO_OK, 'wipe succeeded: ' // msg)
    call check(state%allocs > 0 .and. state%frees == state%allocs, 'wipe freed every block')
    call check(state%saw_secret == 0, 'wipe overwrote every secret block before free')
    call check(m%is_null(), 'wiped value handle becomes null')
    call check(.not. m%is_sensitive(), 'wiped value is no longer sensitive')
    call check(m2%is_null() .or. m2%is_closed(), 'shared handle is invalidated by wipe')
    call m%close()
    call m2%close()

    ! Edge cases: wiping a closed value fails with STAT_CLOSED; borrowed view fails with STAT_READ_ONLY.
    closed_v = guatiao_map()
    call closed_v%close()
    call closed_v%wipe(st, msg)
    call check_status(st, GUATIAO_STAT_CLOSED, 'wipe on closed value reports STAT_CLOSED')

    holder = guatiao_map()
    call set_text(holder, 'p', SECRET_LITERAL)
    ro = holder%key('p')
    call ro%wipe(st, msg)
    call check_status(st, GUATIAO_STAT_READ_ONLY, 'wipe on borrowed view reports STAT_READ_ONLY')
    call holder%close()
  end subroutine

  subroutine test_vault_sensitive_slots()
    type(guatiao_registry) :: reg
    type(guatiao_library) :: lib
    type(memory_vault), target :: mv
    type(memory_vault_plain), target :: mvp
    type(minimal_vault), target :: minv
    type(vault_remote) :: remote, min_remote
    type(vault_plain_remote) :: plain_remote
    type(guatiao_error), allocatable :: err
    type(guatiao_value) :: ans, lent, sub, child, def_out
    character(:), allocatable :: text_ans, msg
    integer :: st

    call check(VAULT_FLOOR_HASH == VAULT_PLAIN_FLOOR_HASH, 'floor hash is unaffected by sensitive mark')

    reg = guatiao_open_registry('vault_host', '1.0', stat=st, errmsg=msg)
    call check_status(st, GUATIAO_OK, 'open registry: ' // msg)
    lib = guatiao_new_library('test_vault', '1.0')
    call lib%single('main', [vault_serving(mv, opt_pin=.true.)], stat=st, errmsg=msg)
    call check_status(st, GUATIAO_OK, 'add main vault: ' // msg)
    call lib%single('plain', [vault_plain_serving(mvp)], stat=st, errmsg=msg)
    call check_status(st, GUATIAO_OK, 'add plain vault: ' // msg)
    call lib%single('minimal', [vault_serving(minv)], stat=st, errmsg=msg)
    call check_status(st, GUATIAO_OK, 'add minimal vault: ' // msg)
    call guatiao_register_library(reg, lib, stat=st, errmsg=msg)
    call check_status(st, GUATIAO_OK, 'register vault library: ' // msg)

    call vault_bind(reg, 'test_vault_main', remote, stat=st, errmsg=msg)
    call check_status(st, GUATIAO_OK, 'bind main vault: ' // msg)
    call vault_plain_bind(reg, 'test_vault_plain', plain_remote, stat=st, errmsg=msg)
    call check_status(st, GUATIAO_OK, 'bind plain vault: ' // msg)
    call vault_bind(reg, 'test_vault_minimal', min_remote, stat=st, errmsg=msg)
    call check_status(st, GUATIAO_OK, 'bind minimal vault: ' // msg)

    ! Sensitive fallible map slot (`read`).
    call remote%read('api', ans, err)
    call check(.not. allocated(err), 'vault read succeeded')
    call check(ans%is_sensitive(), 'vault read answer lives in wiping allocator')
    child = ans%key('secret')
    call check(child%is_sensitive(), 'vault read child lives in wiping allocator')
    call check_text(child%string_or(''), 's-api', 'vault read payload')
    call ans%close()

    call remote%read('missing', ans, err)
    call check(allocated(err), 'vault read failing case returns error')
    if (allocated(err)) then
      call check_status(err%status, GUATIAO_ERR_NOT_FOUND, 'vault read failure status')
      call check_text(err%message, '[sensitive]', 'a sensitive slot refuses with [sensitive], not its words')
    end if
    call plain_remote%read('missing', ans, err)
    call check(allocated(err), 'plain vault read failing case returns error')
    if (allocated(err)) then
      call check_status(err%status, GUATIAO_ERR_NOT_FOUND, 'plain vault read failure status')
      call check_text(err%message, 'missing plain secret missing', 'a plain slot keeps its words')
    end if

    call check_refused_answers_and_arguments(remote)

    ! Sensitive fallible map slot (`all`).
    call remote%all(ans, err)
    call check(.not. allocated(err), 'vault all succeeded')
    call check(ans%is_sensitive(), 'vault all answer lives in wiping allocator')
    child = ans%key('api_key')
    call check(child%is_sensitive(), 'vault all child lives in wiping allocator')
    call check_text(child%string_or(''), 'sk-live-999', 'vault all payload')
    sub = ans%key('nested')
    child = sub%key('pin')
    call check(child%is_sensitive(), 'vault all nested child lives in wiping allocator')
    call check_text(child%string_or(''), '4321', 'vault all nested payload')
    call ans%close()

    ! Sensitive list slot (`items`).
    call remote%items(ans, err)
    call check(.not. allocated(err), 'vault items succeeded')
    call check(ans%is_sensitive(), 'vault items answer lives in wiping allocator')
    child = ans%item(1)
    call check(child%is_sensitive(), 'vault items element lives in wiping allocator')
    call check_text(child%string_or(''), 'tok-1', 'vault items element text')
    call ans%close()

    ! Sensitive text slot (`pin`): returns guatiao_value kept in wiping allocator.
    call remote%pin(ans, err)
    call check(.not. allocated(err), 'vault pin succeeded')
    call check(ans%tag() == GUATIAO_TAG_STRING, 'vault pin returns string value')
    call check(ans%is_sensitive(), 'vault pin answer lives in wiping allocator')
    call check_text(ans%string_or(''), '4242', 'vault pin text')
    call ans%close()

    ! Optional sensitive text slot (`opt_pin`): served and unserved.
    call remote%opt_pin(ans, err)
    call check(.not. allocated(err), 'vault opt_pin succeeded')
    call check(ans%is_sensitive(), 'vault opt_pin answer lives in wiping allocator')
    call check_text(ans%string_or(''), '9999', 'vault opt_pin text')
    call ans%close()

    call min_remote%opt_pin(ans, err)
    call check(allocated(err), 'unserved optional sensitive slot returns error')
    if (allocated(err)) then
      call check_status(err%status, GUATIAO_ERR_UNSUPPORTED, 'unserved opt_pin reports GUATIAO_ERR_UNSUPPORTED')
    end if

    ! Unmarked slots on sensitive kind: string & default-allocator map.
    call remote%label(text_ans, err)
    call check(.not. allocated(err), 'vault label succeeded')
    call check_text(text_ans, 'vault-1', 'vault label text')

    call remote%plain_map(ans, err)
    call check(.not. allocated(err), 'vault plain_map succeeded')
    call check(.not. ans%is_sensitive(), 'unmarked map slot stays in registry allocator')
    call ans%close()

    ! Lent map keeps entries written by callee in caller's wiping allocator.
    lent = guatiao_map(alloc=guatiao_wiping_alloc())
    call set_text(lent, 'existing', 'keep')
    call remote%touch(lent, err)
    call check(.not. allocated(err), 'vault touch succeeded')
    call check(lent%is_sensitive(), 'lent sensitive map remains sensitive')
    child = lent%key('touched')
    call check(child%is_sensitive(), 'entry added during lend inherits wiping allocator')
    call check_text(child%string_or(''), 'secret-added', 'lent entry text')
    call lent%close()

    ! Unmarked kind (`vault_plain`) puts nothing in wiping allocator.
    call plain_remote%read('api', def_out, err)
    call check(.not. allocated(err), 'vault_plain read succeeded')
    call check(.not. def_out%is_sensitive(), 'vault_plain read is not sensitive')
    call def_out%close()
    call plain_remote%pin(text_ans, err)
    call check(.not. allocated(err), 'vault_plain pin succeeded')
    call check_text(text_ans, '1111', 'vault_plain pin text')

    ! Direct C-table call with uncarried (zeroed) outputs tests callee wiping fallback.
    call check_uncarried_c_calls(remote, mv)

    ! Replaced sensitive answers move via make_local when unshared (overwriting
    ! the provider's blocks) and clone when shared.
    call check_replaced_answers_and_claims(remote, mv)

    call reg%close()
  end subroutine

  subroutine test_reveal()
    type(guatiao_allocator) :: w
    type(guatiao_value) :: s, num, b, empty, m, closed_v, sub
    type(gt_value), pointer :: raw_v
    integer(int8), parameter :: raw_bytes(3) = [65_int8, 0_int8, 66_int8]
    integer :: st
    character(:), allocatable :: msg

    w = guatiao_wiping_alloc()
    s = guatiao_of(SECRET_LITERAL, alloc=w)
    seen = ''
    call s%reveal(capture_text, st, msg)
    call check_status(st, GUATIAO_OK, 'reveal on sensitive string: ' // msg)
    call check_text(seen, SECRET_LITERAL, 'reveal reads string bytes')

    ! Zero-copy view: changing the node's own byte is visible inside reveal.
    call c_f_pointer(s%raw(), raw_v)
    call c_f_pointer(raw_v%payload%ptr, ptr_bytes, [raw_v%payload%len])
    call s%reveal(check_zero_copy, st, msg)
    call check_status(st, GUATIAO_OK, 'reveal zero-copy check: ' // msg)

    num = guatiao_number('9876543210', alloc=w)
    seen = ''
    call num%reveal(capture_text, st, msg)
    call check_status(st, GUATIAO_OK, 'reveal on number: ' // msg)
    call check_text(seen, '9876543210', 'reveal reads number text')

    b = guatiao_of(raw_bytes, alloc=w)
    seen = ''
    call b%reveal(capture_text, st, msg)
    call check_status(st, GUATIAO_OK, 'reveal on bytes: ' // msg)
    call check(len(seen) == 3 .and. seen(1:1) == 'A' .and. ichar(seen(2:2)) == 0 .and. seen(3:3) == 'B', &
               'reveal reads raw bytes including NUL')

    empty = guatiao_of('', alloc=w)
    seen = 'nonempty'
    call empty%reveal(capture_text, st, msg)
    call check_status(st, GUATIAO_OK, 'reveal on empty string: ' // msg)
    call check(len(seen) == 0, 'reveal on empty string passes 0-length view')

    m = guatiao_map(alloc=w)
    call m%set('secret', SECRET_LITERAL)
    sub = m%key('secret')
    seen = ''
    call sub%reveal(capture_text, st, msg)
    call check_status(st, GUATIAO_OK, 'reveal on map child: ' // msg)
    call check_text(seen, SECRET_LITERAL, 'reveal on map child reads bytes')

    ! Claims while reveal runs on sub: wipe, set, remove, and hand_over all fail with GUATIAO_ERR_BUSY.
    probe_map = m
    call sub%reveal(check_claims_during_reveal, st, msg)
    call check_status(st, GUATIAO_OK, 'nested checks during reveal completed: ' // msg)
    call check(.not. m%is_closed(), 'value stays open after refused mutations during reveal')
    seen = ''
    call sub%reveal(capture_text, st, msg)
    call check_text(seen, SECRET_LITERAL, 'secret intact after refused claims')

    ! Wrong kind, missing path, closed value.
    call m%reveal(capture_text, st, msg)
    call check_status(st, GUATIAO_ERR_WRONG_KIND, 'reveal on map refuses with WRONG_KIND')
    sub = m%key('missing')
    call sub%reveal(capture_text, st, msg)
    call check_status(st, GUATIAO_ERR_NOT_FOUND, 'reveal on missing key refuses with NOT_FOUND')
    closed_v = guatiao_of('x', alloc=w)
    call closed_v%close()
    call closed_v%reveal(capture_text, st, msg)
    call check_status(st, GUATIAO_STAT_CLOSED, 'reveal on closed value refuses with STAT_CLOSED')

    call s%close()
    call num%close()
    call b%close()
    call empty%close()
    call m%close()
  end subroutine

  subroutine check_refused_answers_and_arguments(remote)
    type(vault_remote), intent(inout) :: remote
    type(guatiao_error), allocatable :: err
    type(guatiao_value) :: ans
    type(c_funptr), pointer :: slots(:)
    type(c_funptr) :: kept
    type(gt_value), target :: node
    type(gt_str) :: view
    type(gt_bytes_mut) :: bview
    integer(int8) :: raw(3) = [1_int8, 2_int8, 3_int8]
    integer(int8), pointer :: back(:)
    integer :: st, header, n

    ! A refusal that came after an answer: the words and the answer, each
    ! built outside the wiping allocator, are overwritten before they are freed.
    header = int(8 / c_sizeof(c_null_funptr))
    n = int(remote%r%size / c_sizeof(c_null_funptr))
    call c_f_pointer(remote%r%table, slots, [n])
    kept = slots(header + 2)
    slots(header + 2) = c_funloc(ts_all_refusing)
    refuse_watch = watch_state()
    call remote%all(ans, err)
    slots(header + 2) = kept
    call check(allocated(err), 'a refusing C provider of all returns an error')
    if (allocated(err)) then
      call check_status(err%status, GUATIAO_ERR_NOT_FOUND, 'the refusal keeps its status')
      call check_text(err%message, '[sensitive]', 'the refusal of a sensitive slot carries no words')
    end if
    call check(ans%is_closed() .or. ans%is_absent(), 'a refused answer is not handed to the caller')
    call check(refuse_watch%allocs > 0 .and. refuse_watch%frees == refuse_watch%allocs, &
               'the refused answer and its words were freed')
    call check(refuse_watch%saw_secret == 0, 'the refused answer and its words were overwritten before they were freed')

    ! What is built from text and bytes for a sensitive slot's arguments lives in the wiping allocator.
    call guatiao_wiped_text('arg-' // SECRET_LITERAL, node, view, st)
    call check_status(st, GUATIAO_OK, 'a sensitive text argument was copied')
    call check(gt_alloc_is_wiping(node%payload%alloc) == GUATIAO_C_TRUE, 'the text argument is in the wiping allocator')
    call check(view%len == len('arg-' // SECRET_LITERAL), 'the view names the whole copy')
    call guatiao_wiped_end(node)
    call check(node%tag == GUATIAO_TAG_ABSENT, 'the copy is gone once the call is over')
    call guatiao_wiped_bytes(raw, node, bview, st)
    call check_status(st, GUATIAO_OK, 'a sensitive bytes argument was copied')
    call check(gt_alloc_is_wiping(node%payload%alloc) == GUATIAO_C_TRUE, 'the bytes argument is in the wiping allocator')
    call c_f_pointer(bview%ptr, back, [3])
    back(2) = 9_int8
    raw = 0_int8
    call guatiao_wiped_back(node, raw)
    call check(raw(2) == 9_int8 .and. raw(1) == 1_int8, 'what the callee wrote into a lent buffer comes back')
    call guatiao_wiped_end(node)
  end subroutine

  subroutine check_replaced_answers_and_claims(remote, mv)
    type(vault_remote), intent(inout), target :: remote
    type(memory_vault), intent(inout) :: mv
    type(watch_state), target :: wstate
    type(guatiao_error), allocatable :: err
    type(guatiao_value) :: ans, child, sub, lent
    character(:), allocatable :: msg
    integer :: st

    mv%ans_watch => wstate
    mv%use_watch = .true.
    mv%share_answer = .false.

    ! 1. Sensitive value slot (`read` -> guatiao_settle_value)
    call remote%read('api', ans, err)
    call check(.not. allocated(err), 'watched read succeeded')
    call check(ans%is_sensitive(), 'watched read answer is sensitive')
    call check(wstate%allocs > 0 .and. wstate%frees == wstate%allocs, 'watched read freed every provider block')
    call check(wstate%saw_secret == 0, 'watched read moved and overwrote provider secret blocks')
    seen = ''
    child = ans%key('secret')
    call child%reveal(capture_text, st, msg)
    call check_status(st, GUATIAO_OK, 'reveal watched read secret: ' // msg)
    call check_text(seen, SECRET_LITERAL, 'watched read secret intact')
    call ans%close()

    ! 2. Sensitive map slot (`all` -> guatiao_settle_map / settle_tree)
    call remote%all(ans, err)
    call check(.not. allocated(err), 'watched all succeeded')
    call check(ans%is_sensitive(), 'watched all answer is sensitive')
    call check(wstate%allocs > 0 .and. wstate%frees == wstate%allocs, 'watched all freed every provider block')
    call check(wstate%saw_secret == 0, 'watched all moved and overwrote provider secret blocks')
    seen = ''
    sub = ans%key('nested')
    child = sub%key('pin')
    call child%reveal(capture_text, st, msg)
    call check_text(seen, SECRET_LITERAL, 'watched all nested secret intact')
    call ans%close()

    ! 3. Sensitive list slot (`items` -> guatiao_settle_list / settle_tree)
    call remote%items(ans, err)
    call check(.not. allocated(err), 'watched items succeeded')
    call check(ans%is_sensitive(), 'watched items answer is sensitive')
    call check(wstate%allocs > 0 .and. wstate%frees == wstate%allocs, 'watched items freed every provider block')
    call check(wstate%saw_secret == 0, 'watched items moved and overwrote provider secret blocks')
    seen = ''
    child = ans%item(1)
    call child%reveal(capture_text, st, msg)
    call check_text(seen, SECRET_LITERAL, 'watched items secret intact')
    call ans%close()

    ! 4. Sensitive text slot (`pin` -> guatiao_sensitive_string_out)
    call remote%pin(ans, err)
    call check(.not. allocated(err), 'watched pin succeeded')
    call check(ans%is_sensitive(), 'watched pin answer is sensitive')
    call check(wstate%allocs > 0 .and. wstate%frees == wstate%allocs, 'watched pin freed every provider block')
    call check(wstate%saw_secret == 0, 'watched pin moved and overwrote provider secret blocks')
    seen = ''
    call ans%reveal(capture_text, st, msg)
    call check_text(seen, SECRET_LITERAL, 'watched pin secret intact')
    call ans%close()

    ! 5. Shared answer (`refs > 1`): cloned, keeping provider's handle intact.
    mv%share_answer = .true.
    call remote%read('api', ans, err)
    call check(.not. allocated(err), 'shared read succeeded')
    call check(ans%is_sensitive(), 'shared read answer is sensitive')
    call check(wstate%frees == 0, 'shared read did not free provider handle')
    call check(.not. mv%kept_answer%is_closed(), 'shared provider map stays open')
    seen = ''
    child = mv%kept_answer%key('secret')
    call child%reveal(capture_text, st, msg)
    call check_text(seen, SECRET_LITERAL, 'shared provider map keeps secret')
    call ans%close()
    call mv%kept_answer%wipe()
    call check(wstate%saw_secret == 0, 'wiping shared provider map overwrites secret')

    call remote%pin(ans, err)
    call check(.not. allocated(err), 'shared pin succeeded')
    call check(ans%is_sensitive(), 'shared pin answer is sensitive')
    call check(wstate%frees == 0, 'shared pin did not free provider handle')
    call check(.not. mv%kept_pin%is_closed(), 'shared provider pin stays open')
    call ans%close()
    call mv%kept_pin%wipe()
    call check(wstate%saw_secret == 0, 'wiping shared provider pin overwrites secret')

    mv%use_watch = .false.
    mv%share_answer = .false.
    nullify(mv%ans_watch)

    ! 6. Lend vs reveal claims across remote%touch.
    lent = guatiao_map(alloc=guatiao_wiping_alloc())
    call lent%set('secret', SECRET_LITERAL)
    mv%captured = lent
    mv%captured_reveal_st = GUATIAO_OK
    mv%captured_set_st = GUATIAO_OK
    call remote%touch(lent, err)
    call check(.not. allocated(err), 'touch while captured succeeded')
    call check_status(mv%captured_reveal_st, GUATIAO_ERR_BUSY, 'reveal refused while value is lent to a call')
    call check_status(mv%captured_set_st, GUATIAO_ERR_BUSY, 'set refused while value is lent to a call')
    mv%captured = guatiao_absent()

    ! Lend refused while reveal is running.
    sub = lent%key('secret')
    probe_lent = lent
    probe_remote => remote
    call sub%reveal(lend_during_reveal, st, msg)
    nullify(probe_remote)
    call check_status(st, GUATIAO_OK, 'lend-during-reveal probe completed: ' // msg)
    call lent%close()
  end subroutine

  subroutine check_uncarried_c_calls(remote, mv)
    type(vault_remote), intent(in) :: remote
    type(memory_vault), intent(inout) :: mv
    procedure(ts_all_c), pointer :: f_all
    procedure(ts_pin_c), pointer :: f_pin
    type(gt_value), target :: map_node, pin_node, err_node
    type(gt_owned), target :: out_map, out_pin
    type(gt_provider_error), target :: c_err
    type(guatiao_value) :: wrapped, err_wrapped, child
    integer(c_int32_t) :: cst

    call c_f_procpointer(remote%r%slot(2), f_all)
    call c_f_procpointer(remote%r%slot(4), f_pin)

    ! Slot 2 (`all`): zeroed out_map and c_err -> callee must land answer in wiping allocator.
    out_map = zero_owned()
    c_err = zero_provider_error()
    cst = f_all(remote%r%ctx, c_loc(out_map), c_loc(c_err))
    call check_status(int(cst), GUATIAO_OK, 'uncarried C all call succeeded')
    call check(gt_alloc_is_wiping(out_map%alloc) == GUATIAO_C_TRUE, 'uncarried C all payload records wiping allocator')
    map_node = gt_value(GUATIAO_TAG_MAP, 0_c_int32_t, out_map)
    wrapped = guatiao_value_from_raw(c_loc(map_node), guatiao_wiping_alloc())
    call check(wrapped%is_sensitive(), 'uncarried C all answer uses wiping allocator')
    child = wrapped%key('api_key')
    call check_text(child%string_or(''), 'sk-live-999', 'uncarried C all payload')
    call wrapped%close()

    ! Slot 2 (`all`) error path: zeroed c_err -> callee must place error message in wiping allocator.
    mv%fail_all = .true.
    out_map = zero_owned()
    c_err = zero_provider_error()
    cst = f_all(remote%r%ctx, c_loc(out_map), c_loc(c_err))
    mv%fail_all = .false.
    call check_status(int(cst), GUATIAO_ERR_NOT_FOUND, 'uncarried C failing all returns NOT_FOUND')
    call check(gt_alloc_is_wiping(c_err%message%alloc) == GUATIAO_C_TRUE, &
               'uncarried C failing all writes error message in wiping allocator')
    err_node = gt_value(GUATIAO_TAG_STRING, 0_c_int32_t, c_err%message)
    err_wrapped = guatiao_value_from_raw(c_loc(err_node), guatiao_wiping_alloc())
    call check(err_wrapped%is_sensitive(), 'uncarried C error message value is sensitive')
    call check_text(err_wrapped%string_or(''), 'vault all refused', 'uncarried C failing all error text')
    call err_wrapped%close()

    ! Slot 4 (`pin`): sensitive text slot writes owned UTF-8 payload in wiping allocator.
    out_pin = zero_owned()
    cst = f_pin(remote%r%ctx, c_loc(out_pin))
    call check_status(int(cst), GUATIAO_OK, 'uncarried C pin call succeeded')
    call check(gt_alloc_is_wiping(out_pin%alloc) == GUATIAO_C_TRUE, 'C pin owned string uses wiping allocator')
    pin_node%tag = GUATIAO_TAG_STRING
    pin_node%payload = out_pin
    wrapped = guatiao_value_from_raw(c_loc(pin_node), guatiao_wiping_alloc())
    call check(wrapped%is_sensitive(), 'wrapped C pin value is sensitive')
    call check_text(wrapped%string_or(''), '4242', 'uncarried C pin text')
    call wrapped%close()
  end subroutine

end program test_sensitive
