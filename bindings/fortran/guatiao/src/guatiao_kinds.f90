! This Source Code Form is subject to the terms of the Mozilla Public
! License, v. 2.0. If a copy of the MPL was not distributed with this
! file, You can obtain one at https://mozilla.org/MPL/2.0/.

!> Kinds: the root every kind's abstract type extends, a kind's
!> description, calling a table (a remote) and serving one (the boxes a
!> served `ctx` addresses, and the helpers a kind's bind(c) glue calls).
!>
!> A kind's own module, written once by its author, holds the abstract
!> type, the table mirror, the remote type and a bind(c) procedure per
!> slot; everything here is what those share.
module guatiao_kinds
  use, intrinsic :: iso_c_binding
  use, intrinsic :: iso_fortran_env, only: int8, int64, error_unit
  use guatiao_c
  use guatiao_native
  use guatiao_errors
  use guatiao_values
  use guatiao_holds
  use guatiao_host
  implicit none
  private

  public :: guatiao_impl, guatiao_kind, guatiao_serving, guatiao_remote
  public :: guatiao_bind, guatiao_bind_instance, guatiao_bind_table, guatiao_live_objects
  public :: guatiao_impl_at, guatiao_new_served, guatiao_destroy_served, guatiao_serve_object, guatiao_lend_impl, &
            guatiao_take_object, guatiao_lend_object, guatiao_end_lent_object, guatiao_failed, guatiao_warn, &
            guatiao_text_in, guatiao_map_carrier, guatiao_value_carrier, guatiao_settle_map, &
            guatiao_settle_value, guatiao_lent_map, guatiao_end_lent_map, guatiao_taken_map, &
            guatiao_borrowed_map, guatiao_borrowed_list, guatiao_borrowed_value, guatiao_string_out, &
            guatiao_sensitive_text_carrier, guatiao_sensitive_string_out, guatiao_bytes_in, &
            guatiao_list_carrier, guatiao_settle_list, guatiao_lent_list, guatiao_end_lent_list, &
            guatiao_taken_list, guatiao_lent_value, guatiao_end_lent_value, guatiao_taken_value
  public :: guatiao_call_error, guatiao_map_out, guatiao_settle_home, guatiao_string_in, &
            guatiao_lend_tree, guatiao_settle_lent, guatiao_lent_refusal, guatiao_hand_over, guatiao_object_arg, &
            guatiao_list_out, guatiao_value_out, guatiao_borrow_tree, guatiao_borrow_nullable
  public :: guatiao_wiped_text, guatiao_wiped_bytes, guatiao_wiped_back, guatiao_wiped_end, guatiao_wipe_text_out
  public :: guatiao_generation_word

  !> What every kind's abstract type extends. `destroy` runs when the side
  !> holding the object last lets it go (an instance its host destroys,
  !> an object its holder destroys); it does nothing unless overridden.
  type, abstract :: guatiao_impl
  contains
    procedure :: destroy => impl_destroy
  end type

  abstract interface
    !> Whether `impl` is of the kind (a `select type` in the kind's module).
    logical function accepts_i(impl)
      import :: guatiao_impl
      class(guatiao_impl), intent(in) :: impl
    end function
  end interface

  !> A kind, as its module describes it: the name, the header's floor
  !> hash (its uint32 bits), the whole table's size, whether it is an
  !> object kind (its first slot `destroy`), and the table every served
  !> object of it uses. A kind that grew also holds each later
  !> generation's hash (`generations`, uint32 bits) and where its word
  !> sits (`words`, numbered as `slot(i)` numbers slots); the smallest
  !> table a remote accepts ends before the first word, else it is the
  !> whole table.
  type :: guatiao_kind
    character(:), allocatable :: name
    integer(c_int32_t) :: floor_hash = 0
    integer(c_size_t) :: size = 0
    logical :: object = .false.
    type(c_ptr) :: object_table = c_null_ptr
    procedure(accepts_i), pointer, nopass :: accepts => null()
    integer(c_int32_t), allocatable :: generations(:)
    integer, allocatable :: words(:)
  end type

  !> An object serving a kind through a table built for it. `owned`:
  !> closed and deallocated when what serves it is destroyed. A served
  !> object is moved into `kept`, never copied: a copy of an object
  !> holding a counted handle would release it twice.
  type :: guatiao_serving
    class(guatiao_impl), pointer :: impl => null()
    type(guatiao_kind) :: kind
    type(c_ptr) :: table = c_null_ptr
    logical :: owned = .false.
    class(guatiao_impl), allocatable :: kept
  end type

  ! What a served ctx addresses: the objects serving each of its kinds.
  type :: gt_served
    integer :: magic = 0
    type(guatiao_serving), allocatable :: servings(:)
  end type

  integer, parameter :: MAGIC = 1735292014

  !> A table another side serves, called through: its address and size,
  !> the ctx its slots take, and a hold keeping what it came from alive
  !> (the registry, an instance) or owning the object (destroyed once,
  !> when the last copy goes or on `close`). `reach` is how far a slot is
  !> read (what the holder and the header both say, within the kind's
  !> table), `declared` how many of the kind's generations it declares,
  !> and `words` where a kind that grew keeps its hash words.
  type :: guatiao_remote
    type(c_ptr) :: table = c_null_ptr
    integer(c_size_t) :: size = 0
    type(c_ptr) :: ctx = c_null_ptr
    type(c_ptr) :: alloc = c_null_ptr   ! what answers are built in: the registry's
    type(gt_hold) :: hold
    integer(c_size_t) :: reach = 0
    integer :: declared = 1
    integer, allocatable :: words(:)
  contains
    procedure, private :: remote_assign
    generic :: assignment(=) => remote_assign
    final :: remote_final
    procedure :: slot => remote_slot
    procedure :: has => remote_has
    procedure :: generations => remote_generations
    procedure :: is_closed => remote_is_closed
    procedure :: close => remote_close
    procedure :: give => remote_give
  end type

  type, bind(c) :: table_head
    type(gt_kind_header) :: header
  end type

  integer, save :: live = 0

  !> The null value a borrowed value given nothing points at: read-only,
  !> shared by every call.
  type(gt_value), target, save :: null_node = gt_value(GUATIAO_TAG_NULL, 0, gt_owned())

contains

  recursive subroutine impl_destroy(self)
    class(guatiao_impl), intent(inout) :: self
  end subroutine

  ! ---- remotes ---------------------------------------------------------

  !> The provider under `key` as `kind`: its table for the kind, checked
  !> against the kind's floor (GUATIAO_STAT_FLOOR_MISMATCH), and its ctx.
  recursive subroutine guatiao_bind(reg, key, kind, r, stat, errmsg)
    type(guatiao_registry), intent(in) :: reg
    character(*), intent(in) :: key
    type(guatiao_kind), intent(in) :: kind
    type(guatiao_remote), intent(inout) :: r
    integer, intent(out), optional :: stat
    character(:), allocatable, intent(inout), optional :: errmsg
    type(c_ptr) :: table
    integer(c_size_t) :: size
    integer :: st
    character(:), allocatable :: msg
    call reg%provider_table(key, kind%name, table, size, st, msg)
    if (st == GUATIAO_OK) then
      call guatiao_bind_table(table, size, reg%provider_ctx(key), kind, r, st, msg)
      if (st == GUATIAO_OK) then
        call gt_hold_assign(r%hold, reg%hold)
        r%alloc = reg%alloc
      end if
    end if
    call gt_report(st, msg, stat, errmsg)
  end subroutine

  !> An instance as `kind`: the table of the provider that built it, and
  !> the instance as its ctx; the remote keeps the instance alive.
  recursive subroutine guatiao_bind_instance(inst, kind, r, stat, errmsg)
    type(guatiao_instance), intent(in) :: inst
    type(guatiao_kind), intent(in) :: kind
    type(guatiao_remote), intent(inout) :: r
    integer, intent(out), optional :: stat
    character(:), allocatable, intent(inout), optional :: errmsg
    type(c_ptr) :: reg, table
    integer(c_size_t), target :: size
    character(:), allocatable, target :: key, name
    integer :: st
    character(:), allocatable :: msg
    reg = gt_instance_reg(inst)
    if (.not. c_associated(reg)) then
      call gt_report(GUATIAO_STAT_CLOSED, 'guatiao: the instance is closed', stat, errmsg)
      return
    end if
    key = gt_instance_key(inst)
    name = kind%name
    size = 0
    table = gt_registry_provider_table(reg, gt_view(key), gt_view(name), c_loc(size))
    if (.not. c_associated(table)) then
      call gt_report(GUATIAO_ERR_NOT_FOUND, 'guatiao: "' // key // '" offers no ' // name // ' table', stat, &
                     errmsg)
      return
    end if
    call guatiao_bind_table(table, size, gt_instance_ctx(inst), kind, r, st, msg)
    if (st == GUATIAO_OK) call gt_hold_assign(r%hold, inst%hold)
    call gt_report(st, msg, stat, errmsg)
  end subroutine

  !> Any table as `kind`: GUATIAO_STAT_FLOOR_MISMATCH when it, or its
  !> header, is smaller than the kind's table or carries another floor hash.
  !> Of a kind that grew, the smaller of `size` and the header's
  !> `struct_size` must end where a generation ends (or past the last),
  !> and each generation it reaches holds its hash in its word, or 0 with
  !> every slot of it null (a generation not offered).
  recursive subroutine guatiao_bind_table(table, size, ctx, kind, r, stat, errmsg)
    type(c_ptr), intent(in) :: table, ctx
    integer(c_size_t), intent(in) :: size
    type(guatiao_kind), intent(in) :: kind
    type(guatiao_remote), intent(inout) :: r
    integer, intent(out), optional :: stat
    character(:), allocatable, intent(inout), optional :: errmsg
    type(table_head), pointer :: head
    integer(c_intptr_t), pointer :: cells(:)
    integer(c_size_t), allocatable :: ends(:)
    integer(c_size_t) :: floor, reach, ptr, header
    integer(c_intptr_t) :: word
    integer :: g, ng, declared
    character(24) :: a, b
    character(:), allocatable :: listed
    ptr = c_sizeof(c_null_funptr)
    ! The 8-byte header is one pointer on a 64-bit platform, two on a 32-bit one.
    header = 8 / ptr
    ng = 0
    if (allocated(kind%generations)) ng = ubound(kind%generations, 1)
    floor = kind%size
    if (ng > 0) then
      allocate(ends(0:ng))
      do g = 0, ng - 1
        ends(g) = 8 + int(kind%words(g + 1) - 1, c_size_t) * ptr
      end do
      ends(ng) = kind%size
      floor = ends(0)
    end if
    if (.not. c_associated(table) .or. size < floor) then
      call gt_report(GUATIAO_STAT_FLOOR_MISMATCH, 'guatiao: the table is smaller than the ' // kind%name // &
                     ' kind''s', stat, errmsg)
      return
    end if
    call c_f_pointer(table, head)
    if (int(head%header%struct_size, c_size_t) < floor) then
      call gt_report(GUATIAO_STAT_FLOOR_MISMATCH, 'guatiao: the table declares a size smaller than the ' // &
                     kind%name // ' kind''s', stat, errmsg)
      return
    end if
    if (head%header%floor_hash /= kind%floor_hash) then
      write (a, '(i0)') iand(int(head%header%floor_hash, int64), 4294967295_int64)
      write (b, '(i0)') iand(int(kind%floor_hash, int64), 4294967295_int64)
      call gt_report(GUATIAO_STAT_FLOOR_MISMATCH, 'guatiao: the table''s floor hash ' // trim(a) // &
                     ' is not the ' // kind%name // ' kind''s ' // trim(b), stat, errmsg)
      return
    end if
    ! What both the holder and the header say; nothing past it is read.
    reach = min(size, int(head%header%struct_size, c_size_t))
    declared = 1
    if (ng > 0) then
      if (reach < kind%size .and. .not. any(ends == reach)) then
        listed = ''
        do g = 0, ng
          write (a, '(i0)') ends(g)
          if (g == ng) then
            listed = listed // ' or ' // trim(a)
          else if (g > 0) then
            listed = listed // ', ' // trim(a)
          else
            listed = trim(a)
          end if
        end do
        write (b, '(i0)') reach
        call gt_report(GUATIAO_STAT_FLOOR_MISMATCH, 'guatiao: the table is ' // trim(b) // ' bytes, which is ' // &
                       'where no generation of the kind ends: ' // listed // ' bytes, or more than ' // trim(a), &
                       stat, errmsg)
        return
      end if
      call c_f_pointer(table, cells, [min(reach, kind%size) / ptr])
      do g = 1, ng
        if (reach < ends(g)) exit
        word = cells(header + kind%words(g))
        if (word == guatiao_generation_word(kind%generations(g))) then
          declared = g + 1
        else if (word /= 0) then
          call gt_report(GUATIAO_STAT_FLOOR_MISMATCH, 'guatiao: generation ' // itoa(g) // ' of `' // kind%name // &
                         '` was built from another declaration (' // hex(word) // ', expected ' // &
                         hex(guatiao_generation_word(kind%generations(g))) // ')', stat, errmsg)
          return
        else if (any(cells(header + kind%words(g) + 1:ends(g) / ptr) /= 0)) then
          call gt_report(GUATIAO_STAT_FLOOR_MISMATCH, 'guatiao: generation ' // itoa(g) // ' of `' // kind%name // &
                         '` fills a slot and its hash word is 0: a table offering a generation writes its hash ' // &
                         'there', stat, errmsg)
          return
        end if
      end do
    end if
    r%table = table
    r%size = size
    r%ctx = ctx
    r%reach = min(reach, kind%size)
    r%declared = declared
    if (allocated(r%words)) deallocate(r%words)
    if (ng > 0) r%words = kind%words
    call gt_report(GUATIAO_OK, '', stat, errmsg)
  contains
    recursive function itoa(i) result(t)
      integer, intent(in) :: i
      character(:), allocatable :: t
      character(12) :: d
      write (d, '(i0)') i
      t = trim(d)
    end function

    ! As C's %#010x: 0x and at least eight lowercase hex digits.
    recursive function hex(w) result(t)
      integer(c_intptr_t), intent(in) :: w
      character(:), allocatable :: t
      character(24) :: d
      integer :: k
      write (d, '(z0.8)') w
      do k = 1, len_trim(d)
        if (d(k:k) >= 'A' .and. d(k:k) <= 'F') d(k:k) = achar(iachar(d(k:k)) + 32)
      end do
      t = '0x' // trim(d)
    end function
  end subroutine

  !> What the word starting a generation holds in a table offering it:
  !> its hash (the uint32's bits) as a C `uintptr_t`.
  recursive function guatiao_generation_word(hash) result(w)
    integer(c_int32_t), intent(in) :: hash
    integer(c_intptr_t) :: w
    if (c_intptr_t == c_int32_t) then
      w = int(hash, c_intptr_t)
    else
      w = int(iand(int(hash, int64), 4294967295_int64), c_intptr_t)
    end if
  end function

  !> The `i`th slot after the header (from 1), or null when the table
  !> leaves it empty or has no such slot.
  recursive function remote_slot(self, i) result(f)
    class(guatiao_remote), intent(in) :: self
    integer, intent(in) :: i
    type(c_funptr) :: f
    type(c_funptr), pointer :: slots(:)
    integer(c_size_t) :: n, header, limit
    f = c_null_funptr
    if (self%hold%is_closed() .and. associated(self%hold%box)) return
    if (.not. c_associated(self%table)) return
    ! The 8-byte header is one pointer on a 64-bit platform, two on a 32-bit one.
    header = 8 / c_sizeof(c_null_funptr)
    limit = self%size
    if (self%reach > 0) limit = min(limit, self%reach)
    n = limit / c_sizeof(c_null_funptr)
    if (int(i, c_size_t) + header > n) return
    ! A generation's hash word is never a slot.
    if (allocated(self%words)) then
      if (any(self%words == i)) return
    end if
    call c_f_pointer(self%table, slots, [n])
    f = slots(header + i)
  end function

  recursive logical function remote_has(self, i)
    class(guatiao_remote), intent(in) :: self
    integer, intent(in) :: i
    remote_has = c_associated(self%slot(i))
  end function

  !> How many of its kind's generations the table declares, counting no
  !> further than the kind this side knows: 1 for one built as the kind
  !> was born, `n + 1` when `n` is the last it offers.
  recursive integer function remote_generations(self)
    class(guatiao_remote), intent(in) :: self
    remote_generations = self%declared
  end function

  recursive logical function remote_is_closed(self)
    class(guatiao_remote), intent(in) :: self
    remote_is_closed = .not. c_associated(self%table)
    if (associated(self%hold%box)) remote_is_closed = remote_is_closed .or. self%hold%is_closed()
  end function

  !> A copy shares what the hold counts; see `reg_assign` for why the
  !> assignment is written out.
  recursive subroutine remote_assign(lhs, rhs)
    class(guatiao_remote), intent(inout) :: lhs
    type(guatiao_remote), intent(in) :: rhs
    lhs%table = rhs%table
    lhs%size = rhs%size
    lhs%ctx = rhs%ctx
    lhs%alloc = rhs%alloc
    lhs%reach = rhs%reach
    lhs%declared = rhs%declared
    if (allocated(lhs%words)) deallocate(lhs%words)
    if (allocated(rhs%words)) lhs%words = rhs%words
    call gt_hold_assign(lhs%hold, rhs%hold)
  end subroutine

  impure elemental subroutine remote_final(self)
    type(guatiao_remote), intent(inout) :: self
    call gt_hold_drop(self%hold)
  end subroutine

  !> Destroys an object this side owns, once; nothing for a provider's
  !> table or a lent object.
  recursive subroutine remote_close(self)
    class(guatiao_remote), intent(inout) :: self
    if (associated(self%hold%box)) then
      if (self%hold%box%what == GT_HOLD_OBJECT .or. self%hold%box%what == GT_HOLD_LENT) call self%hold%close()
    end if
  end subroutine

  !> Hands an object this side owns to another side, as the struct that
  !> crosses: the other side destroys it from now, and this remote reads
  !> closed. GUATIAO_ERR_WRONG_KIND for what this side does not own.
  recursive subroutine remote_give(self, obj, stat)
    class(guatiao_remote), intent(inout) :: self
    type(gt_object), intent(out) :: obj
    integer, intent(out) :: stat
    stat = GUATIAO_ERR_WRONG_KIND
    if (.not. associated(self%hold%box)) return
    if (self%hold%box%what /= GT_HOLD_OBJECT .or. self%hold%is_closed()) return
    obj%table = self%table
    obj%size = self%size
    obj%ctx = self%ctx
    call self%hold%give_up()
    stat = GUATIAO_OK
  end subroutine

  !> An object another side handed over (by value): this side owns it,
  !> and destroys it when the last copy of the remote goes or on close.
  recursive subroutine guatiao_take_object(obj, kind, r, stat)
    type(gt_object), intent(in) :: obj
    type(guatiao_kind), intent(in) :: kind
    type(guatiao_remote), intent(inout) :: r
    integer, intent(out) :: stat
    call guatiao_bind_table(obj%table, obj%size, obj%ctx, kind, r, stat)
    if (stat == GUATIAO_OK) then
      call gt_hold_take(r%hold, gt_new_hold(GT_HOLD_OBJECT, table=obj%table, size=obj%size, ctx=obj%ctx))
    else if (c_associated(obj%table)) then
      ! Refused, but handed over all the same: destroyed here.
      call gt_hold_take(r%hold, gt_new_hold(GT_HOLD_OBJECT, table=obj%table, size=obj%size, ctx=obj%ctx))
      call r%hold%close()
    end if
  end subroutine

  !> An object another side lent for one call (`const guatiao_object *`):
  !> never destroyed here; guatiao_end_lent_object ends it.
  recursive subroutine guatiao_lend_object(ptr, kind, r, stat)
    type(c_ptr), intent(in) :: ptr
    type(guatiao_kind), intent(in) :: kind
    type(guatiao_remote), intent(inout) :: r
    integer, intent(out) :: stat
    type(gt_object), pointer :: obj
    stat = GUATIAO_ERR_NULL
    if (.not. c_associated(ptr)) return
    call c_f_pointer(ptr, obj)
    call guatiao_bind_table(obj%table, obj%size, obj%ctx, kind, r, stat)
    if (stat == GUATIAO_OK) call gt_hold_take(r%hold, gt_new_hold(GT_HOLD_LENT))
  end subroutine

  !> The call that lent an object returned: every copy reads closed.
  recursive subroutine guatiao_end_lent_object(r)
    type(guatiao_remote), intent(inout) :: r
    call r%hold%close()
  end subroutine

  ! ---- served boxes ----------------------------------------------------

  !> A box for `servings`, its address the ctx their tables' slots take.
  recursive function guatiao_new_served(servings) result(ctx)
    type(guatiao_serving), intent(in) :: servings(:)
    type(c_ptr) :: ctx
    type(gt_served), pointer :: box
    allocate(box)
    box%magic = MAGIC
    allocate(box%servings(size(servings)))
    box%servings = servings
    ctx = c_loc(box)
  end function

  !> The object serving `kind` behind `ctx`, or null.
  recursive function guatiao_impl_at(ctx, kind) result(impl)
    type(c_ptr), intent(in) :: ctx
    character(*), intent(in) :: kind
    class(guatiao_impl), pointer :: impl
    type(gt_served), pointer :: box
    integer :: i
    nullify(impl)
    if (.not. c_associated(ctx)) return
    call c_f_pointer(ctx, box)
    if (box%magic /= MAGIC) return
    do i = 1, size(box%servings)
      if (box%servings(i)%kind%name == kind) then
        impl => box%servings(i)%impl
        return
      end if
    end do
  end function

  !> Releases what `ctx` holds: each owned object closed (unless `close`
  !> says not: a copy served for one lent call) and deallocated, then the
  !> box.
  recursive subroutine guatiao_destroy_served(ctx, close)
    type(c_ptr), intent(in) :: ctx
    logical, intent(in), optional :: close
    type(gt_served), pointer :: box
    integer :: i
    logical :: closing
    if (.not. c_associated(ctx)) return
    call c_f_pointer(ctx, box)
    if (box%magic /= MAGIC) return
    box%magic = 0
    closing = .true.
    if (present(close)) closing = close
    do i = 1, size(box%servings)
      if (.not. box%servings(i)%owned) cycle
      if (allocated(box%servings(i)%kept)) then
        if (closing) call box%servings(i)%kept%destroy()
        deallocate(box%servings(i)%kept)
      else if (associated(box%servings(i)%impl)) then
        if (closing) call box%servings(i)%impl%destroy()
        deallocate(box%servings(i)%impl)
      end if
    end do
    if (any(box%servings%kind%object) .and. any(box%servings%owned)) live = live - 1
    deallocate(box)
  end subroutine

  !> Serves `impl` (moved: it is deallocated here) as an object of
  !> `kind`, answering the struct that crosses. Its holder destroys it.
  recursive subroutine guatiao_serve_object(impl, kind, obj)
    class(guatiao_impl), allocatable, intent(inout) :: impl
    type(guatiao_kind), intent(in) :: kind
    type(gt_object), intent(out) :: obj
    type(gt_served), pointer :: box
    allocate(box)
    box%magic = MAGIC
    allocate(box%servings(1))
    call move_alloc(impl, box%servings(1)%kept)
    box%servings(1)%impl => box%servings(1)%kept
    box%servings(1)%kind = kind
    box%servings(1)%table = kind%object_table
    box%servings(1)%owned = .true.
    obj%table = kind%object_table
    obj%size = kind%size
    obj%ctx = c_loc(box)
    live = live + 1
  end subroutine

  !> Serves `impl` for one call another side is lent it for: nothing is
  !> moved or copied; end it with guatiao_destroy_served(ctx, close=.false.)
  !> once the call returns.
  recursive subroutine guatiao_lend_impl(impl, kind, obj)
    class(guatiao_impl), intent(in), target :: impl
    type(guatiao_kind), intent(in) :: kind
    type(gt_object), intent(out) :: obj
    type(gt_served), pointer :: box
    allocate(box)
    box%magic = MAGIC
    allocate(box%servings(1))
    box%servings(1)%impl => impl
    box%servings(1)%kind = kind
    box%servings(1)%table = kind%object_table
    obj%table = kind%object_table
    obj%size = kind%size
    obj%ctx = c_loc(box)
  end subroutine

  !> Objects this process serves that a holder has not destroyed yet.
  recursive integer function guatiao_live_objects()
    guatiao_live_objects = live
  end function

  !> An object argument a remote hands to another side: a remote this
  !> side owns is given (its object crosses as it is); any other object
  !> is served (moved into a box the other side destroys).
  recursive subroutine guatiao_object_arg(impl, remote, kind, obj, stat)
    class(guatiao_impl), allocatable, intent(inout) :: impl
    type(guatiao_remote), intent(inout), optional :: remote
    type(guatiao_kind), intent(in) :: kind
    type(gt_object), intent(out) :: obj
    integer, intent(out) :: stat
    stat = GUATIAO_OK
    if (present(remote)) then
      call remote%give(obj, stat)
      if (allocated(impl)) deallocate(impl)
      return
    end if
    if (.not. allocated(impl)) then
      stat = GUATIAO_ERR_NULL
      return
    end if
    call guatiao_serve_object(impl, kind, obj)
  end subroutine

  ! ---- a served slot's arguments and answers ---------------------------

  !> The text a `guatiao_str` argument views.
  recursive subroutine guatiao_text_in(view, text)
    type(gt_str), intent(in) :: view
    character(:), allocatable, intent(out) :: text
    call gt_copy_text(view%ptr, view%len, text)
  end subroutine

  !> The writable bytes a `guatiao_bytes_mut` views, valid for the call.
  recursive subroutine guatiao_bytes_in(view, bytes)
    type(gt_bytes_mut), intent(in) :: view
    integer(int8), pointer, intent(out) :: bytes(:)
    if (view%len == 0 .or. .not. c_associated(view%ptr)) then
      allocate(bytes(0))
      return
    end if
    call c_f_pointer(view%ptr, bytes, [view%len])
  end subroutine

  ! The allocator a carrier names, else the wiping allocator when
  ! `sensitive`, else guatiao's own heap.
  recursive function carrier_alloc(a, sensitive) result(p)
    type(c_ptr), intent(in) :: a
    logical, intent(in), optional :: sensitive
    type(c_ptr) :: p
    p = a
    if (c_associated(p)) return
    if (present(sensitive)) then
      if (sensitive) then
        p = gt_wiping_alloc()
        return
      end if
    end if
    p = gt_default_alloc()
  end function

  !> An answer to fill, over the carrier a slot's `guatiao_map *out`
  !> holds: an empty map in the allocator the caller named.
  recursive function guatiao_map_carrier(out, sensitive) result(answer)
    type(c_ptr), intent(in) :: out
    logical, intent(in), optional :: sensitive
    type(guatiao_value) :: answer
    answer = tree_carrier(out, GUATIAO_TAG_MAP, sensitive)
  end function

  !> The same for a slot's `guatiao_list *out`: an empty list.
  recursive function guatiao_list_carrier(out, sensitive) result(answer)
    type(c_ptr), intent(in) :: out
    logical, intent(in), optional :: sensitive
    type(guatiao_value) :: answer
    answer = tree_carrier(out, GUATIAO_TAG_LIST, sensitive)
  end function

  recursive function tree_carrier(out, tag, sensitive) result(answer)
    type(c_ptr), intent(in) :: out
    integer(c_int32_t), intent(in) :: tag
    logical, intent(in), optional :: sensitive
    type(guatiao_value) :: answer
    type(gt_owned), pointer :: carrier
    type(gt_value) :: node
    call c_f_pointer(out, carrier)
    node%tag = tag
    node%payload = carrier
    node%payload%alloc = carrier_alloc(carrier%alloc, sensitive)
    answer = gt_wrap(node, .false., .false., node%payload%alloc)
  end function

  !> Writes the answer over the carrier: the map filled in place, or a
  !> copy, in the carrier's allocator, of whatever the method answered
  !> instead (GUATIAO_ERR_WRONG_KIND unless it is a map).
  !> When the method refused (`failed`), what it built is freed and the
  !> carrier left as it came.
  recursive subroutine guatiao_settle_map(carrier, answer, out, stat, failed)
    type(guatiao_value), intent(inout) :: carrier
    type(guatiao_value), intent(in) :: answer
    type(c_ptr), intent(in) :: out
    integer, intent(out) :: stat
    logical, intent(in), optional :: failed
    call settle_tree(carrier, answer, out, GUATIAO_TAG_MAP, stat, failed)
  end subroutine

  !> The same for a list answer (GUATIAO_ERR_WRONG_KIND unless a list).
  recursive subroutine guatiao_settle_list(carrier, answer, out, stat, failed)
    type(guatiao_value), intent(inout) :: carrier
    type(guatiao_value), intent(in) :: answer
    type(c_ptr), intent(in) :: out
    integer, intent(out) :: stat
    logical, intent(in), optional :: failed
    call settle_tree(carrier, answer, out, GUATIAO_TAG_LIST, stat, failed)
  end subroutine

  recursive subroutine settle_tree(carrier, answer, out, tag, stat, failed)
    type(guatiao_value), intent(inout) :: carrier
    integer(c_int32_t), intent(in) :: tag
    type(guatiao_value), intent(in) :: answer
    type(c_ptr), intent(in) :: out
    integer, intent(out) :: stat
    logical, intent(in), optional :: failed
    type(gt_owned), pointer :: slot
    type(gt_value), pointer :: root
    type(gt_value), target :: copy
    type(c_ptr) :: a, p
    integer(c_int32_t) :: ignored
    logical :: moved
    call c_f_pointer(out, slot)
    call c_f_pointer(gt_root(carrier), root)
    a = root%payload%alloc
    stat = GUATIAO_OK
    if (present(failed)) then
      if (failed) then
        ignored = gt_value_free(gt_root(carrier))
        call gt_end_borrow(carrier)
        return
      end if
    end if
    if (gt_same_tree(carrier, answer)) then
      slot = root%payload
      call gt_end_borrow(carrier)
      return
    end if
    ! Answered with another tree: the carrier's own map is let go first.
    ignored = gt_value_free(gt_root(carrier))
    call gt_end_borrow(carrier)
    p = gt_node(answer)
    if (.not. c_associated(p)) then
      stat = GUATIAO_ERR_WRONG_KIND
      return
    end if
    call gt_move_tree(answer, a, tag, c_loc(copy), moved, stat)
    if (stat /= GUATIAO_OK) return
    if (moved) then
      slot = copy%payload
      return
    end if
    stat = gt_value_clone(a, p, c_loc(copy))
    if (stat /= GUATIAO_OK) return
    if (copy%tag /= tag) then
      ignored = gt_value_free(c_loc(copy))
      stat = GUATIAO_ERR_WRONG_KIND
      return
    end if
    slot = copy%payload
  end subroutine

  !> An answer to fill for a slot's `guatiao_value *out`: absent, in the
  !> allocator its carrier names (or the wiping allocator when `sensitive`).
  recursive function guatiao_value_carrier(out, sensitive) result(answer)
    type(c_ptr), intent(in) :: out
    logical, intent(in), optional :: sensitive
    type(guatiao_value) :: answer
    type(gt_value), pointer :: carrier
    type(gt_value) :: none
    call c_f_pointer(out, carrier)
    answer = guatiao_absent()
    if (c_associated(carrier%payload%alloc)) then
      answer = gt_wrap(none, .true., .false., carrier%payload%alloc)
    else if (present(sensitive)) then
      if (sensitive) answer = gt_wrap(none, .true., .false., gt_wiping_alloc())
    end if
  end function

  !> Writes the answer, in the carrier's allocator, over it: moved there
  !> when it is a root nothing else shares (every block it leaves is
  !> overwritten), else a copy, and the provider's own tree stays its own
  !> to release.
  recursive subroutine guatiao_settle_value(answer, out, stat, sensitive)
    type(guatiao_value), intent(in) :: answer
    type(c_ptr), intent(in) :: out
    integer, intent(out) :: stat
    logical, intent(in), optional :: sensitive
    type(gt_value), pointer :: slot
    type(gt_value) :: none
    type(c_ptr) :: a, p
    logical :: moved
    call c_f_pointer(out, slot)
    a = carrier_alloc(slot%payload%alloc, sensitive)
    p = gt_node(answer)
    stat = GUATIAO_OK
    if (.not. c_associated(p)) then
      slot = none
      return
    end if
    call gt_move_tree(answer, a, -1_c_int32_t, out, moved, stat)
    if (moved .or. stat /= GUATIAO_OK) return
    stat = gt_value_clone(a, p, out)
  end subroutine

  !> A map the caller lent for the call (`guatiao_map *config`, its slot
  !> comment calling it lent): writable, grown through the allocator it
  !> records; guatiao_end_lent_map writes it back.
  recursive function guatiao_lent_map(ptr) result(v)
    type(c_ptr), intent(in) :: ptr
    type(guatiao_value) :: v
    v = lent_tree(ptr, GUATIAO_TAG_MAP)
  end function

  !> A list the caller lent for the call; guatiao_end_lent_list writes
  !> it back.
  recursive function guatiao_lent_list(ptr) result(v)
    type(c_ptr), intent(in) :: ptr
    type(guatiao_value) :: v
    v = lent_tree(ptr, GUATIAO_TAG_LIST)
  end function

  recursive function lent_tree(ptr, tag) result(v)
    type(c_ptr), intent(in) :: ptr
    integer(c_int32_t), intent(in) :: tag
    type(guatiao_value) :: v
    type(gt_owned), pointer :: map
    type(gt_value) :: node
    if (.not. c_associated(ptr)) then
      v = guatiao_absent()
      return
    end if
    call c_f_pointer(ptr, map)
    node%tag = tag
    node%payload = map
    v = gt_wrap(node, .false., .false., carrier_alloc(map%alloc))
  end function

  !> The call that lent the map returned: what it holds now goes back to
  !> the caller, and every copy reads closed.
  recursive subroutine guatiao_end_lent_map(v, ptr)
    type(guatiao_value), intent(inout) :: v
    type(c_ptr), intent(in) :: ptr
    type(gt_owned), pointer :: map
    type(gt_value), pointer :: root
    if (c_associated(ptr) .and. c_associated(gt_root(v))) then
      call c_f_pointer(ptr, map)
      call c_f_pointer(gt_root(v), root)
      map = root%payload
    end if
    call gt_end_borrow(v)
  end subroutine

  !> A value the caller lent for the call (`guatiao_value *`, lent): the
  !> node itself, not an arm; writable, grown through the allocator it
  !> records; guatiao_end_lent_value writes it back.
  recursive function guatiao_lent_value(ptr) result(v)
    type(c_ptr), intent(in) :: ptr
    type(guatiao_value) :: v
    type(gt_value), pointer :: node
    if (.not. c_associated(ptr)) then
      v = guatiao_absent()
      return
    end if
    call c_f_pointer(ptr, node)
    v = gt_wrap(node, .false., .false., carrier_alloc(node%payload%alloc))
  end function

  !> The call that lent the value returned: the node, as the method left
  !> it, goes back to the caller, and every copy reads closed.
  recursive subroutine guatiao_end_lent_value(v, ptr)
    type(guatiao_value), intent(inout) :: v
    type(c_ptr), intent(in) :: ptr
    type(gt_value), pointer :: node, root
    if (c_associated(ptr) .and. c_associated(gt_root(v))) then
      call c_f_pointer(ptr, node)
      call c_f_pointer(gt_root(v), root)
      node = root
    end if
    call gt_end_borrow(v)
  end subroutine

  !> The call that lent the list returned (guatiao_end_lent_map's twin).
  recursive subroutine guatiao_end_lent_list(v, ptr)
    type(guatiao_value), intent(inout) :: v
    type(c_ptr), intent(in) :: ptr
    call guatiao_end_lent_map(v, ptr)
  end subroutine

  !> A map handed over (`guatiao_map *` neither const nor lent): the
  !> method owns it and may keep it, so it is moved out of the caller's
  !> allocators (which may go with the caller's library) into this
  !> binding's; it is freed when the last handle on it goes. A refused
  !> move frees it and is `stat` when given (absent comes back).
  recursive function guatiao_taken_map(ptr, stat) result(v)
    type(c_ptr), intent(in) :: ptr
    integer, intent(out), optional :: stat
    type(guatiao_value) :: v
    v = taken_tree(ptr, GUATIAO_TAG_MAP, stat)
  end function

  !> A list handed over, moved as guatiao_taken_map moves a map.
  recursive function guatiao_taken_list(ptr, stat) result(v)
    type(c_ptr), intent(in) :: ptr
    integer, intent(out), optional :: stat
    type(guatiao_value) :: v
    v = taken_tree(ptr, GUATIAO_TAG_LIST, stat)
  end function

  recursive function taken_tree(ptr, tag, stat) result(v)
    type(c_ptr), intent(in) :: ptr
    integer(c_int32_t), intent(in) :: tag
    integer, intent(out), optional :: stat
    type(guatiao_value) :: v
    type(gt_owned), pointer :: map
    type(gt_value), target :: node
    if (present(stat)) stat = GUATIAO_OK
    if (.not. c_associated(ptr)) then
      v = guatiao_absent()
      return
    end if
    call c_f_pointer(ptr, map)
    node%tag = tag
    node%payload = map
    v = moved_in(node, stat)
  end function

  !> A value handed over (`guatiao_value *` neither const nor lent): the
  !> node itself, moved as guatiao_taken_map moves a map.
  recursive function guatiao_taken_value(ptr, stat) result(v)
    type(c_ptr), intent(in) :: ptr
    integer, intent(out), optional :: stat
    type(guatiao_value) :: v
    type(gt_value), pointer :: from
    type(gt_value), target :: node
    if (present(stat)) stat = GUATIAO_OK
    if (.not. c_associated(ptr)) then
      v = guatiao_absent()
      return
    end if
    call c_f_pointer(ptr, from)
    node = from
    v = moved_in(node, stat)
  end function

  ! The tree at `node`, handed over: moved into this binding's allocator
  ! and owned by the handle answered.
  recursive function moved_in(node, stat) result(v)
    type(gt_value), intent(inout), target :: node
    integer, intent(out), optional :: stat
    type(guatiao_value) :: v
    integer(c_int32_t) :: st
    if (associated(gt_value_make_local)) then
      st = gt_value_make_local(c_loc(node), gt_default_alloc())
      if (st /= GUATIAO_OK) then
        st = gt_value_free(c_loc(node))
        if (present(stat)) stat = GUATIAO_ERR_ALLOC
        v = guatiao_absent()
        return
      end if
    end if
    v = gt_wrap(node, .true., .false., carrier_alloc(node%payload%alloc))
  end function

  !> A map borrowed for the call (`const guatiao_map *`): read-only;
  !> end it with gt_end_borrow.
  recursive function guatiao_borrowed_map(ptr) result(v)
    type(c_ptr), intent(in) :: ptr
    type(guatiao_value) :: v
    type(gt_owned), pointer :: map
    type(gt_value) :: node
    if (.not. c_associated(ptr)) then
      v = guatiao_absent()
      return
    end if
    call c_f_pointer(ptr, map)
    node%tag = GUATIAO_TAG_MAP
    node%payload = map
    v = gt_wrap(node, .false., .true., gt_default_alloc())
  end function

  !> A list borrowed for the call (`const guatiao_list *`): read-only;
  !> end it with gt_end_borrow.
  recursive function guatiao_borrowed_list(ptr) result(v)
    type(c_ptr), intent(in) :: ptr
    type(guatiao_value) :: v
    type(gt_owned), pointer :: list
    type(gt_value) :: node
    if (.not. c_associated(ptr)) then
      v = guatiao_absent()
      return
    end if
    call c_f_pointer(ptr, list)
    node%tag = GUATIAO_TAG_LIST
    node%payload = list
    v = gt_wrap(node, .false., .true., gt_default_alloc())
  end function

  !> A value borrowed for the call (`const guatiao_value *`): read-only.
  recursive function guatiao_borrowed_value(ptr) result(v)
    type(c_ptr), intent(in) :: ptr
    type(guatiao_value) :: v
    v = gt_borrowed(ptr, .true., gt_default_alloc())
  end function

  !> Writes `text` as a slot's `guatiao_string *out`, on guatiao's own
  !> heap (the caller frees it through the allocator it records).
  recursive subroutine guatiao_string_out(text, out, stat)
    character(*), intent(in), target :: text
    type(c_ptr), intent(in) :: out
    integer, intent(out) :: stat
    type(gt_owned), pointer :: slot
    type(gt_value), target :: node
    call c_f_pointer(out, slot)
    stat = gt_value_string(gt_default_alloc(), gt_view(text), c_loc(node))
    if (stat == GUATIAO_OK) then
      slot = node%payload
    else
      slot = gt_owned()
    end if
  end subroutine

  !> An absent value recording the wiping allocator, for a sensitive
  !> slot's text answer.
  recursive function guatiao_sensitive_text_carrier() result(answer)
    type(guatiao_value) :: answer
    type(c_ptr) :: root
    call gt_new_owned(answer, gt_wiping_alloc(), root)
  end function

  !> Writes `answer` (a string value, or absent for '') as a sensitive
  !> slot's `guatiao_string *out`, in the wiping allocator: moved there
  !> (the blocks it leaves overwritten) when it is a root nothing else
  !> shares, else copied.
  recursive subroutine guatiao_sensitive_string_out(answer, out, stat)
    type(guatiao_value), intent(in) :: answer
    type(c_ptr), intent(in) :: out
    integer, intent(out) :: stat
    type(gt_owned), pointer :: slot
    type(gt_value), target :: copy
    type(gt_value), pointer :: n
    type(c_ptr) :: p
    logical :: moved
    call c_f_pointer(out, slot)
    slot = gt_owned()
    p = gt_node(answer)
    if (.not. c_associated(p)) then
      stat = int(gt_value_string(gt_wiping_alloc(), gt_view(''), c_loc(copy)))
      if (stat == GUATIAO_OK) slot = copy%payload
      return
    end if
    call c_f_pointer(p, n)
    if (n%tag == GUATIAO_TAG_ABSENT) then
      stat = int(gt_value_string(gt_wiping_alloc(), gt_view(''), c_loc(copy)))
      if (stat == GUATIAO_OK) slot = copy%payload
      return
    end if
    if (n%tag /= GUATIAO_TAG_STRING) then
      stat = GUATIAO_ERR_WRONG_KIND
      return
    end if
    call gt_move_tree(answer, gt_wiping_alloc(), GUATIAO_TAG_STRING, c_loc(copy), moved, stat)
    if (moved) then
      slot = copy%payload
      return
    end if
    if (stat /= GUATIAO_OK) return
    stat = int(gt_value_clone(gt_wiping_alloc(), p, c_loc(copy)))
    if (stat == GUATIAO_OK) slot = copy%payload
  end subroutine

  !> The status a slot answers for `error`, its words written into the
  !> slot's `guatiao_provider_error *err` (when there is one) in guatiao's
  !> own heap (or the wiping allocator when `sensitive`). GUATIAO_OK when
  !> `error` is unallocated.
  recursive function guatiao_failed(error, err, sensitive) result(status)
    type(guatiao_error), allocatable, intent(inout) :: error
    type(c_ptr), intent(in) :: err
    logical, intent(in), optional :: sensitive
    integer(c_int32_t) :: status
    type(gt_provider_error), pointer :: e
    type(gt_value), target :: node
    type(c_ptr) :: alloc
    character(:), allocatable, target :: words
    integer(c_int32_t) :: st
    status = GUATIAO_OK
    if (.not. allocated(error)) return
    status = int(error%status, c_int32_t)
    if (status == GUATIAO_OK) status = GUATIAO_ERR_INTERNAL
    if (.not. c_associated(err)) return
    call c_f_pointer(err, e)
    e%status = status
    e%message = gt_owned()
    words = ''
    if (allocated(error%message)) words = error%message
    if (len(words) == 0) return
    alloc = gt_default_alloc()
    if (present(sensitive)) then
      if (sensitive) alloc = gt_wiping_alloc()
    end if
    st = gt_value_string(alloc, gt_view(words), c_loc(node))
    if (st == GUATIAO_OK) e%message = node%payload
    if (present(sensitive)) then
      ! The words of a sensitive slot's refusal are kept in no other copy.
      if (sensitive) then
        words = repeat(achar(0), len(words))
        error%message = repeat(achar(0), len(error%message))
      end if
    end if
  end function

  !> The status a slot with no `err` answers for `error`, whose words go
  !> to standard error.
  recursive function guatiao_warn(error, slot, sensitive) result(status)
    type(guatiao_error), allocatable, intent(inout) :: error
    character(*), intent(in) :: slot
    logical, intent(in), optional :: sensitive
    integer(c_int32_t) :: status
    logical :: quiet
    status = GUATIAO_OK
    if (.not. allocated(error)) return
    status = int(error%status, c_int32_t)
    if (status == GUATIAO_OK) status = GUATIAO_ERR_INTERNAL
    quiet = .false.
    if (present(sensitive)) quiet = sensitive
    if (quiet) then
      ! A sensitive slot that cannot fail reports no words.
      write (error_unit, '(a)') 'guatiao: ' // slot // ' failed: [sensitive]'
      if (allocated(error%message)) error%message = repeat(achar(0), len(error%message))
    else if (allocated(error%message)) then
      write (error_unit, '(a)') 'guatiao: ' // slot // ' failed: ' // error%message
    else
      write (error_unit, '(a)') 'guatiao: ' // slot // ' failed'
    end if
  end function

  ! ---- a remote call's arguments and answers ---------------------------

  !> A text argument's view, over `text`, which outlives the call.
  recursive function guatiao_string_in(text) result(v)
    character(*), intent(in), target :: text
    type(gt_str) :: v
    v = gt_view(text)
  end function

  !> A fresh answer for a remote slot's `guatiao_map *out` and the
  !> address to pass: an empty map naming `alloc` (else guatiao's heap),
  !> the carrier the callee builds its answer in.
  recursive subroutine guatiao_map_out(answer, out, alloc)
    type(guatiao_value), intent(inout) :: answer
    type(c_ptr), intent(out) :: out
    type(c_ptr), intent(in) :: alloc
    type(gt_value), pointer :: root
    type(guatiao_allocator) :: a
    a%ptr = alloc
    answer = guatiao_map(a)
    call c_f_pointer(gt_root(answer), root)
    out = c_loc(root%payload)
  end subroutine

  !> The same for a remote slot's `guatiao_list *out`: an empty list.
  recursive subroutine guatiao_list_out(answer, out, alloc)
    type(guatiao_value), intent(inout) :: answer
    type(c_ptr), intent(out) :: out
    type(c_ptr), intent(in) :: alloc
    type(gt_value), pointer :: root
    type(guatiao_allocator) :: a
    a%ptr = alloc
    answer = guatiao_list(a)
    call c_f_pointer(gt_root(answer), root)
    out = c_loc(root%payload)
  end subroutine

  !> The same for a remote slot's `guatiao_value *out`: an absent value
  !> naming `alloc` (else guatiao's heap), the address of its node.
  recursive subroutine guatiao_value_out(answer, out, alloc)
    type(guatiao_value), intent(inout) :: answer
    type(c_ptr), intent(out) :: out
    type(c_ptr), intent(in) :: alloc
    type(gt_value), pointer :: root
    call gt_new_owned(answer, carrier_alloc(alloc), out)
    call c_f_pointer(out, root)
    root%payload%alloc = carrier_alloc(alloc)
  end subroutine

  !> A tree a remote slot borrows (`const guatiao_value *`, `const
  !> guatiao_map *` or `const guatiao_list *`): for GUATIAO_TAG_MAP or
  !> GUATIAO_TAG_LIST that arm of the node `v` names, for
  !> GUATIAO_TAG_ABSENT the node itself, whatever it holds, and a null
  !> value for nothing there (absent, or no tree): what `Option<T>` reads
  !> as `None`. GUATIAO_ERR_NULL for no map or list,
  !> GUATIAO_ERR_WRONG_KIND for another kind.
  recursive subroutine guatiao_borrow_tree(v, tag, ptr, stat)
    type(guatiao_value), intent(in) :: v
    integer(c_int32_t), intent(in) :: tag
    type(c_ptr), intent(out) :: ptr
    integer, intent(out) :: stat
    type(gt_value), pointer :: n
    ptr = gt_node(v)
    stat = GUATIAO_OK
    if (c_associated(ptr)) then
      call c_f_pointer(ptr, n)
      if (n%tag /= GUATIAO_TAG_ABSENT) then
        if (tag == GUATIAO_TAG_ABSENT) return
        if (n%tag /= tag) then
          ptr = c_null_ptr
          stat = GUATIAO_ERR_WRONG_KIND
          return
        end if
        ptr = c_loc(n%payload)
        return
      end if
    end if
    if (tag == GUATIAO_TAG_ABSENT) then
      ptr = c_loc(null_node)
      return
    end if
    ptr = c_null_ptr
    stat = GUATIAO_ERR_NULL
  end subroutine

  !> A value a remote slot borrows that may be no value at all (`nullable`
  !> in its description, `Option<&Value>` in Rust): a null `ptr` for
  !> nothing there (absent, or no tree), else as guatiao_borrow_tree; a
  !> null value given is the null value.
  recursive subroutine guatiao_borrow_nullable(v, ptr, stat)
    type(guatiao_value), intent(in) :: v
    type(c_ptr), intent(out) :: ptr
    integer, intent(out) :: stat
    type(gt_value), pointer :: n
    ptr = gt_node(v)
    stat = GUATIAO_OK
    if (.not. c_associated(ptr)) return
    call c_f_pointer(ptr, n)
    if (n%tag == GUATIAO_TAG_ABSENT) ptr = c_null_ptr
  end subroutine

  !> Moves an answer into this tree's allocator, so it outlives the
  !> library: a slot that ignored the carrier built it in its own, wholly
  !> or in part. A refusal leaves the answer as it came, and is `stat`
  !> when given: the caller then frees the answer while the library is
  !> loaded.
  recursive subroutine guatiao_settle_home(answer, stat)
    type(guatiao_value), intent(inout) :: answer
    integer, intent(out), optional :: stat
    integer :: st
    if (present(stat)) stat = GUATIAO_OK
    if (.not. c_associated(gt_root(answer))) return
    st = int(gt_value_make_local(gt_root(answer), gt_box_alloc(answer)))
    if (present(stat)) stat = st
  end subroutine

  !> A tree lent to a remote slot (see guatiao_lend_tree), once the call
  !> returned, answered or refused: moved where it stands into `home`, the
  !> allocator it recorded before the call, so what the callee grew it
  !> with, or wrote over it, outlives the callee's library; a map also
  !> loses any key the callee wrote that is not UTF-8
  !> (GUATIAO_ERR_BAD_VALUE). A refused move leaves it whole, where it was.
  !> Either is `stat` when given: the error of a call that answered, as
  !> the slot's own refusal is of one that did not (guatiao_lent_refusal
  !> words it).
  recursive subroutine guatiao_settle_lent(v, tag, home, stat)
    type(guatiao_value), intent(in) :: v
    integer(c_int32_t), intent(in) :: tag
    type(c_ptr), intent(in) :: home
    integer, intent(out), optional :: stat
    type(c_ptr) :: node, alloc
    integer :: st
    integer(c_int32_t) :: moved
    character(:), allocatable :: msg
    if (present(stat)) stat = GUATIAO_OK
    call gt_writable_node(v, tag, node, alloc, st, msg, settling=.true.)
    if (st /= GUATIAO_OK) return
    call gt_claim_lent(v, -1)
    if (c_associated(home)) alloc = home
    if (tag == GUATIAO_TAG_MAP) then
      moved = gt_map_settle_lent(node, alloc)
    else
      moved = gt_value_make_local(node, alloc)
    end if
    if (present(stat)) stat = int(moved)
  end subroutine

  !> The words of a call's error when guatiao_settle_lent answered `stat`
  !> for the tree lent to `slot` as `arg`.
  recursive function guatiao_lent_refusal(stat, slot, arg) result(words)
    integer, intent(in) :: stat
    character(*), intent(in) :: slot, arg
    character(:), allocatable :: words
    if (stat == GUATIAO_ERR_BAD_VALUE) then
      words = slot // ' wrote a key that is not UTF-8 into the lent map ' // arg // '; the entry was removed'
    else
      words = 'moving what ' // slot // ' put into the lent tree ' // arg // " into that tree's allocator"
    end if
  end function

  !> The error a remote slot answered: its status and the callee's words,
  !> whose string is freed through the allocator it records.
  recursive subroutine guatiao_call_error(status, err, error, sensitive)
    integer(c_int32_t), intent(in) :: status
    type(gt_provider_error), intent(inout), target :: err
    type(guatiao_error), allocatable, intent(out) :: error
    logical, intent(in), optional :: sensitive
    type(gt_value), target :: node
    character(:), allocatable :: words
    integer(c_int32_t) :: ignored
    if (present(sensitive)) then
      if (sensitive) then
        ! A sensitive slot's words are overwritten and freed unread.
        if (err%message%cap > 0) then
          node%tag = GUATIAO_TAG_STRING
          node%payload = err%message
          ignored = gt_value_wipe(c_loc(node))
        end if
        err%message = gt_owned()
        if (status /= GUATIAO_OK) call guatiao_fail(error, int(status), '[sensitive]')
        return
      end if
    end if
    call gt_text_of_owned(err%message, words)
    if (err%message%cap > 0) then
      node%tag = GUATIAO_TAG_STRING
      node%payload = err%message
      ignored = gt_value_free(c_loc(node))
    end if
    err%message = gt_owned()
    if (status == GUATIAO_OK) return
    call guatiao_fail(error, int(status), words)
  end subroutine

  !> A copy of `text` built in the wiping allocator, as a sensitive slot's
  !> argument: `node` holds it and `view` looks at it until
  !> guatiao_wiped_end overwrites and frees it.
  recursive subroutine guatiao_wiped_text(text, node, view, stat)
    character(*), intent(in), target :: text
    type(gt_value), intent(inout), target :: node
    type(gt_str), intent(out) :: view
    integer, intent(out) :: stat
    type(gt_value) :: none
    node = none
    stat = int(gt_value_string(gt_wiping_alloc(), gt_view(text), c_loc(node)))
    if (stat /= GUATIAO_OK) return
    view%ptr = node%payload%ptr
    view%len = node%payload%len
  end subroutine

  !> The same for bytes.
  recursive subroutine guatiao_wiped_bytes(b, node, view, stat)
    integer(int8), intent(in), contiguous, target :: b(:)
    type(gt_value), intent(inout), target :: node
    type(gt_bytes_mut), intent(out) :: view
    integer, intent(out) :: stat
    type(gt_value) :: none
    node = none
    stat = int(gt_value_bytes(gt_wiping_alloc(), gt_bytes_view(b), c_loc(node)))
    if (stat /= GUATIAO_OK) return
    view%ptr = node%payload%ptr
    view%len = node%payload%len
  end subroutine

  !> What a callee wrote into a wiping copy of a writable buffer, back into `b`.
  recursive subroutine guatiao_wiped_back(node, b)
    type(gt_value), intent(in) :: node
    integer(int8), intent(inout) :: b(:)
    integer(int8), pointer :: p(:)
    if (node%payload%len == 0) return
    call c_f_pointer(node%payload%ptr, p, [int(node%payload%len)])
    b = p
  end subroutine

  !> Overwrites and frees a wiping copy.
  recursive subroutine guatiao_wiped_end(node)
    type(gt_value), intent(inout), target :: node
    type(gt_value) :: none
    integer(c_int32_t) :: ignored
    ignored = gt_value_wipe(c_loc(node))
    node = none
  end subroutine

  !> A text answer nobody reads (a refused call's), overwritten and freed.
  recursive subroutine guatiao_wipe_text_out(out)
    type(gt_owned), intent(inout) :: out
    type(gt_value), target :: node
    integer(c_int32_t) :: ignored
    if (out%cap > 0) then
      node%tag = GUATIAO_TAG_STRING
      node%payload = out
      ignored = gt_value_wipe(c_loc(node))
    end if
    out = gt_owned()
  end subroutine

  !> A tree lent to a remote slot (`guatiao_map *`, lent): the address of
  !> the map arm of the node `v` names, or a status saying why not; and in
  !> `home` the allocator the tree records, which guatiao_settle_lent
  !> moves it into once the call returns. For GUATIAO_TAG_ABSENT, a value
  !> lent (`guatiao_value *`), `v` may hold any kind and the node itself
  !> is the address.
  recursive subroutine guatiao_lend_tree(v, tag, ptr, stat, home)
    type(guatiao_value), intent(in) :: v
    integer(c_int32_t), intent(in) :: tag
    type(c_ptr), intent(out) :: ptr
    integer, intent(out) :: stat
    type(c_ptr), intent(out), optional :: home
    type(gt_value), pointer :: n
    character(:), allocatable :: msg
    type(c_ptr) :: alloc
    if (present(home)) home = c_null_ptr
    call gt_writable_node(v, tag, ptr, alloc, stat, msg)
    if (stat /= GUATIAO_OK) return
    if (present(home)) home = alloc
    call c_f_pointer(ptr, n)
    if (tag /= GUATIAO_TAG_ABSENT) ptr = c_loc(n%payload)
    call gt_claim_lent(v, 1)
  end subroutine

  !> A tree handed to a remote slot: moved out of `v` (which then reads
  !> closed) when `v` owns its whole tree, else a copy; `node` holds it,
  !> and the map arm of `node` is what crosses. For GUATIAO_TAG_ABSENT, a
  !> value handed over, `v` may hold any kind and `node` itself crosses.
  recursive subroutine guatiao_hand_over(v, tag, node, stat)
    type(guatiao_value), intent(inout) :: v
    integer(c_int32_t), intent(in) :: tag
    type(gt_value), intent(inout), target :: node
    integer, intent(out) :: stat
    type(guatiao_value) :: copy
    if (tag /= GUATIAO_TAG_ABSENT .and. v%tag() /= tag) then
      stat = GUATIAO_ERR_WRONG_KIND
      if (v%is_absent()) stat = GUATIAO_ERR_NULL
      return
    end if
    call gt_take_tree(v, c_loc(node), stat)
    if (stat == GUATIAO_OK .or. stat == GUATIAO_ERR_BUSY) return
    copy = v%clone(stat=stat)
    if (stat /= GUATIAO_OK) return
    call gt_take_tree(copy, c_loc(node), stat)
  end subroutine

end module guatiao_kinds
