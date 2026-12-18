# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""A secret in Python: built in the wiping allocator, never shown by
`repr`, read as a view over the tree's own memory, and answered by a slot
its kind marks `@sensitive` as a `Value` kept there rather than a `str`.

That the wiping allocator overwrites what it frees is the library's, and
is proven by its own tests; these check that Python puts a secret there
and keeps it there."""

from __future__ import annotations

import ctypes
import threading
from typing import Protocol

import pytest

from guatiao import Map, NotFound, Value, _abi, _lib, wiping_alloc
from guatiao.kinds import (
    Kind,
    KindProtocol,
    Lent,
    Method,
    Taken,
    SensitiveText,
    ValueAnswer,
    _description,
    _serve,
    describe_kinds,
    fallible,
    generate,
    kinds_of,
    required,
    sensitive,
    shapes,
)
from guatiao.kinds._shapes import _move_out

SECRET = "hunter2-SECRET"


def _lives_in_wiping(node: "_abi.Value") -> bool:
    arm = {_abi.Tag.STRING: "text", _abi.Tag.MAP: "map", _abi.Tag.BYTES: "bytes"}[node.tag]
    return bool(_lib.core().guatiao_alloc_is_wiping(getattr(node.payload, arm).alloc))


def test_the_wiping_allocator_is_the_librarys_and_the_default_is_not():
    core = _lib.core()
    assert core.guatiao_alloc_is_wiping(ctypes.byref(wiping_alloc()))
    assert not core.guatiao_alloc_is_wiping(ctypes.byref(core.alloc))
    assert wiping_alloc() is wiping_alloc(), "filled once, kept for every tree built there"


def test_an_allocator_the_caller_wrote_is_wiping_when_it_claims_the_bit():
    core = _lib.core()
    base = wiping_alloc()
    alloc_type = _abi.Alloc._fields_[2][1]
    free_type = _abi.Alloc._fields_[3][1]
    release_type = _abi.Alloc._fields_[4][1]
    callbacks = (
        alloc_type(lambda _c, size, align: base.alloc(base.ctx, size, align)),
        free_type(lambda _c, ptr, size, align: base.free(base.ctx, ptr, size, align)),
    )

    def make(flags: int) -> "_abi.Alloc":
        return _abi.Alloc(
            ctypes.sizeof(_abi.Alloc), 1234, callbacks[0], callbacks[1], release_type(), flags
        )

    claiming, plain = make(_abi.ALLOC_WIPES), make(0)
    assert core.guatiao_alloc_is_wiping(ctypes.byref(claiming))
    assert not core.guatiao_alloc_is_wiping(ctypes.byref(plain))
    assert Value({"token": SECRET}, alloc=claiming).is_sensitive
    assert not Value({"token": SECRET}, alloc=plain).is_sensitive
    unknown = make(0x8000_0000)
    assert not core.guatiao_alloc_is_wiping(ctypes.byref(unknown)), "an unknown bit is refused"


def test_a_value_built_in_the_wiping_allocator_is_never_shown():
    secret = Value({"user": "alice", "password": SECRET}, alloc=wiping_alloc())
    assert secret.is_sensitive
    assert _lives_in_wiping(secret._raw)
    shown = [repr(secret), str(secret), repr(secret.as_map()["password"]), repr(secret.clone())]
    for text in shown:
        assert "hunter2" not in text, text
    assert repr(secret) == "<guatiao.Value [sensitive]>"
    assert secret.clone().is_sensitive, "a copy stays in the wiping allocator"
    plain = Value({"user": "alice"})
    assert not plain.is_sensitive
    assert "alice" in repr(plain)


def test_a_secret_is_read_where_it_lives_and_the_view_ends_with_the_block():
    secret = Value(SECRET, alloc=wiping_alloc())
    with secret.reveal() as view:
        assert isinstance(view, memoryview)
        assert view.readonly
        assert view.tobytes() == SECRET.encode()
        assert ctypes.addressof(view.obj) == secret._raw.payload.text.ptr, "no copy was made"
    with pytest.raises(ValueError):
        view.tobytes()
    with Value(b"\x00\x01", alloc=wiping_alloc()).reveal() as raw:
        assert raw.tobytes() == b"\x00\x01"
    with pytest.raises(TypeError):
        with Value({"a": 1}).reveal():
            pass


class Vault(KindProtocol, Protocol, kind="py_vault"):
    """A store of secrets."""

    @required
    @fallible
    @sensitive
    def read(self, key: str) -> ValueAnswer: ...

    @required
    @sensitive
    def pin(self) -> SensitiveText: ...

    @required
    def name(self) -> str: ...

    @required
    def touch(self, map: Lent[Map]) -> None: ...

    @required
    def keep(self, value: Taken[Value]) -> None: ...


class PlainVault(KindProtocol, Protocol, kind="py_plain_vault"):
    """The same slots, none marked."""

    @required
    @fallible
    def read(self, key: str) -> ValueAnswer: ...

    @required
    def pin(self) -> str: ...

    @required
    def name(self) -> str: ...

    @required
    def touch(self, map: Lent[Map]) -> None: ...

    @required
    def keep(self, value: Taken[Value]) -> None: ...


class Keeper:
    # Whether `touch` keeps a slice of the lent map's token, and the slice.
    peek = False
    kept: "memoryview | None" = None
    # A value of the caller's `touch` tries to reveal and change while the
    # caller has lent it, and what each attempt came to.
    captured: "Value | None" = None
    outcomes: "list[str]" = []

    def read(self, key: str) -> ValueAnswer:
        return {"key": key, "secret": SECRET}

    def pin(self) -> str:
        return SECRET

    def name(self) -> str:
        return "keeper"

    def touch(self, map: Map) -> None:
        if self.captured is not None:
            self.outcomes = []
            try:
                with self.captured.as_map()["token"].reveal():
                    self.outcomes.append("revealed")
            except BufferError:
                self.outcomes.append("refused")
            try:
                self.captured.as_map()["user"] = "bob"
                self.outcomes.append("changed")
            except BufferError:
                self.outcomes.append("refused")
        if self.peek:
            with map["token"].reveal() as view:
                self.kept = view[:]

    def keep(self, value: Value) -> None:
        value.close()


def test_the_mark_is_not_in_the_floor_hash():
    assert Vault.kind.floor_hash == PlainVault.kind.floor_hash


def test_a_sensitive_slot_answers_a_value_kept_in_the_wiping_allocator():
    raw = _serve.serve(Vault.kind, Keeper())
    try:
        vault = Vault.kind.bind(raw.table, raw.size, raw.ctx)
        answer = vault.read("k")
        assert isinstance(answer, Value) and answer.is_sensitive
        assert _lives_in_wiping(answer._raw)
        assert "hunter2" not in repr(answer)
        with answer.as_map()["secret"].reveal() as view:
            assert view.tobytes() == SECRET.encode()
        pin = vault.pin()
        assert isinstance(pin, Value), "a sensitive text answer is not a str"
        assert _lives_in_wiping(pin._raw)
        with pin.reveal() as view:
            assert view.tobytes() == SECRET.encode()
        assert vault.name() == "keeper"
        answer.close()
        pin.close()
    finally:
        _serve.release(raw.ctx)

    raw = _serve.serve(PlainVault.kind, Keeper())
    try:
        plain = PlainVault.kind.bind(raw.table, raw.size, raw.ctx)
        assert plain.pin() == SECRET
        assert not plain.read("k").is_sensitive
    finally:
        _serve.release(raw.ctx)


def test_the_description_says_which_slots_are_sensitive_and_reads_back():
    document = describe_kinds(Vault)
    slots = {s["name"]: s for s in document["kinds"][0]["slots"]}
    assert slots["read"].get("sensitive") is True
    assert slots["pin"].get("sensitive") is True
    assert "sensitive" not in slots["name"]
    read = kinds_of(document)["py_vault"]
    assert [m.sensitive for m in read.methods] == [True, True, False, False, False]
    assert read.floor_hash == Vault.kind.floor_hash
    module = generate(document)
    assert "    @sensitive\n    def pin(self) -> SensitiveText" in module
    assert "sensitive" in module.split("from guatiao.kinds import ", 1)[1].splitlines()[0]
    assert "sensitive" not in str(describe_kinds(PlainVault))
    assert _description.slot_description(read.methods[2]) == slots["name"]


class Watching:
    """The library's default allocator, wrapped to count the blocks freed
    while still holding the secret."""

    def __init__(self) -> None:
        base = _lib.core().alloc
        self.freed = 0
        self.held = 0
        alloc_type = _abi.Alloc._fields_[2][1]
        free_type = _abi.Alloc._fields_[3][1]
        release_type = _abi.Alloc._fields_[4][1]

        def _alloc(_ctx, size, align):
            return base.alloc(base.ctx, size, align)

        def _free(_ctx, ptr, size, align):
            self.freed += 1
            if ptr and SECRET.encode() in ctypes.string_at(ptr, size):
                self.held += 1
            base.free(base.ctx, ptr, size, align)

        self._callbacks = (alloc_type(_alloc), free_type(_free))
        self.alloc = _abi.Alloc(
            ctypes.sizeof(_abi.Alloc), None, self._callbacks[0], self._callbacks[1], release_type(), 0
        )


def test_sensitive_refusal_keeps_only_status_and_placeholder():
    class Refusing(Keeper):
        def read(self, key):
            raise NotFound(SECRET)

    for kind, message in [(Vault.kind, "[sensitive]"), (PlainVault.kind, SECRET)]:
        raw = _serve.serve(kind, Refusing())
        try:
            with pytest.raises(NotFound) as refused:
                kind.bind(raw.table, raw.size, raw.ctx).read("key")
            error = refused.value
            assert error.status == _abi.Status.ERR_NOT_FOUND
            assert error.message == message
            assert error.args == (f"ERR_NOT_FOUND: {message}",)
            assert str(error) == error.args[0]
            assert repr(error) == f"NotFound({error.args[0]!r})"
        finally:
            _serve.release(raw.ctx)


def test_provider_builds_a_sensitive_refusal_in_the_wiping_allocator():
    class Refusing(Keeper):
        def read(self, key):
            raise NotFound(SECRET)

    raw = _serve.serve(Vault.kind, Refusing())
    key = ctypes.create_string_buffer(b"key")
    err = _abi.ProviderError()
    try:
        table = Vault.kind.struct.from_address(raw.table)
        assert table.read(raw.ctx, _abi.Str(ctypes.addressof(key), 3),
                          ctypes.byref(_abi.Value()), ctypes.byref(err)) == _abi.Status.ERR_NOT_FOUND
        assert err.message.len == len(SECRET)
        assert _lib.core().guatiao_alloc_is_wiping(err.message.alloc)
    finally:
        node = _abi.Value(tag=_abi.Tag.STRING, payload=_abi.Payload(text=err.message))
        _lib.core().guatiao_value_wipe(ctypes.byref(node))
        _serve.release(raw.ctx)


def test_sensitive_infallible_refusal_logs_only_the_placeholder(caplog):
    class Refusing(Keeper):
        def pin(self):
            raise NotFound(SECRET)

    raw = _serve.serve(Vault.kind, Refusing())
    try:
        with pytest.raises(NotFound, match=r"\[sensitive\]"):
            Vault.kind.bind(raw.table, raw.size, raw.ctx).pin()
        assert "[sensitive]" in caplog.text
        assert SECRET not in caplog.text
    finally:
        _serve.release(raw.ctx)


def test_sensitive_slot_builds_arguments_in_the_wiping_allocator():
    class Checking:
        def check(self, borrowed_map, borrowed_list, borrowed_value, taken_value, existing):
            try:
                return (borrowed_map.is_sensitive and borrowed_list.is_sensitive
                        and borrowed_value.is_sensitive and taken_value.is_sensitive
                        and not existing.is_sensitive)
            finally:
                taken_value.close()

    kind = Kind("sensitive_args", floor_hash=0, methods=[Method(
        "check", [shapes.MAP, shapes.LIST, shapes.VALUE, shapes.taken(shapes.VALUE), shapes.VALUE],
        returns=shapes.BOOL, sensitive=True,
    )])
    raw = _serve.serve(kind, Checking())
    try:
        with Value(SECRET) as existing:
            assert kind.bind(raw.table, raw.size, raw.ctx).check(
                {"key": SECRET}, [SECRET], SECRET, SECRET, existing,
            )
    finally:
        _serve.release(raw.ctx)


@pytest.mark.parametrize(("shape", "obj", "arm"), [
    (shapes.TEXT, SECRET, "text"),
    (shapes.VALUE, SECRET, None),
    (shapes.MAP, {"key": SECRET}, "map"),
    (shapes.LIST, [SECRET], "list"),
])
def test_sensitive_refusal_wipes_its_foreign_answer_and_message(shape, obj, arm):
    answer, message = Watching(), Watching()
    answer_node = _move_out(Value(obj, alloc=answer.alloc))
    message_node = _move_out(Value(SECRET, alloc=message.alloc))
    method = Method("read", returns=shape, fallible=True, sensitive=True)
    kind = Kind("sensitive_refusal", floor_hash=0, methods=[method])

    @method.slot_type()
    def refuse(_ctx, out, err):
        out[0] = answer_node if arm is None else getattr(answer_node.payload, arm)
        err.contents.status = _abi.Status.ERR_NOT_FOUND
        err.contents.message = message_node.payload.text
        return _abi.Status.ERR_NOT_FOUND

    table = kind.struct(header=_abi.KindHeader(ctypes.sizeof(kind.struct), kind.floor_hash), read=refuse)
    try:
        with pytest.raises(NotFound):
            kind.bind(ctypes.addressof(table), ctypes.sizeof(table), None).read()
        assert message.freed == 1
        assert message.held == 0
        assert answer.freed > 0
        assert answer.held == 0
    finally:
        for watcher, node in [(answer, answer_node), (message, message_node)]:
            if not watcher.freed:
                _lib.core().guatiao_value_wipe(ctypes.byref(node))


def test_wipe_overwrites_a_tree_in_an_allocator_that_does_not():
    control = Watching()
    Value({"password": SECRET, SECRET: b"x"}, alloc=control.alloc).close()
    assert control.held >= 2, "the watcher sees a secret freed as it was"

    watching = Watching()
    secret = Value({"password": SECRET, SECRET: b"x"}, alloc=watching.alloc)
    secret.wipe()
    assert watching.held == 0
    assert secret.is_null()
    secret.close()


def test_a_secret_copied_into_a_plain_tree_stays_in_the_wiping_allocator():
    secret = Value(SECRET, alloc=wiping_alloc())
    plain = Value({"user": "alice"})
    plain.as_map()["token"] = secret
    items = Value(["a"])
    items.as_list()[0] = secret
    built = Value(secret)
    for holder in (plain, items, built):
        assert holder.is_sensitive, repr(holder)
        assert "hunter2" not in repr(holder)
    with plain.as_map()["token"].reveal() as view:
        assert view.tobytes() == SECRET.encode()
    for v in (plain, items, built, secret):
        v.close()


def test_a_revealed_view_keeps_its_bytes_and_refuses_what_would_free_them():
    v = Value({"token": SECRET, "user": "alice"}, alloc=wiping_alloc())
    with v.as_map()["token"].reveal() as view:
        kept = view[0:14]
        with pytest.raises(BufferError):
            v.close()
        with pytest.raises(BufferError):
            v.wipe()
        with pytest.raises(BufferError):
            v.as_map()["more"] = "x"
        with pytest.raises(BufferError):
            v.as_map()["user"] = "bob"
    # A slice outlives the block: the block stays, and the tree with it.
    with pytest.raises(BufferError):
        v.close()
    assert bytes(kept) == SECRET.encode()
    del kept
    v.as_map()["user"] = "bob"
    v.close()


def test_a_slice_keeps_the_tree_alive_after_its_value_is_dropped():
    def a_slice() -> memoryview:
        v = Value(SECRET, alloc=wiping_alloc())
        with v.reveal() as view:
            return view[0:7]

    kept = a_slice()
    import gc

    gc.collect()
    assert bytes(kept) == SECRET.encode()[0:7]


def test_a_secret_in_a_lent_map_stays_in_the_wiping_allocator():
    raw = _serve.serve(PlainVault.kind, Keeper())
    try:
        vault = PlainVault.kind.bind(raw.table, raw.size, raw.ctx)
        plain = Value({"user": "alice"})
        plain.as_map()["token"] = Value(SECRET, alloc=wiping_alloc())
        vault.touch(plain.as_map())
        assert plain.is_sensitive
        assert _lives_in_wiping(plain.as_map()["token"]._require_node())
        assert "hunter2" not in repr(plain)
        plain.close()
    finally:
        _serve.release(raw.ctx)


def test_a_value_is_not_handed_over_or_lent_while_a_slice_of_its_reveal_lives():
    raw = _serve.serve(PlainVault.kind, Keeper())
    try:
        vault = PlainVault.kind.bind(raw.table, raw.size, raw.ctx)
        secret = Value(SECRET, alloc=wiping_alloc())
        with secret.reveal() as view:
            kept = view[:]
        with pytest.raises(BufferError):
            vault.keep(secret)
        plain = Value({"user": "alice"})
        plain.as_map()["token"] = Value(SECRET, alloc=wiping_alloc())
        with plain.as_map()["token"].reveal() as view:
            lent = view[:]
        with pytest.raises(BufferError):
            vault.touch(plain.as_map())
        assert kept.tobytes() == SECRET.encode()
        assert lent.tobytes() == SECRET.encode()
        kept.release()
        lent.release()
        del kept, lent
        vault.keep(secret)
        assert secret.is_absent()
        vault.touch(plain.as_map())
        plain.close()
    finally:
        _serve.release(raw.ctx)


def test_a_slice_a_provider_keeps_of_a_lent_argument_reads_its_own_copy():
    keeper = Keeper()
    keeper.peek = True
    raw = _serve.serve(PlainVault.kind, keeper)
    try:
        vault = PlainVault.kind.bind(raw.table, raw.size, raw.ctx)
        plain = Value({"user": "alice"})
        plain.as_map()["token"] = Value(SECRET, alloc=wiping_alloc())
        vault.touch(plain.as_map())
        # The caller's tree goes; what the provider kept is its own.
        plain.close()
        assert keeper.kept is not None
        assert keeper.kept.tobytes() == SECRET.encode()
        keeper.kept.release()
        keeper.kept = None
    finally:
        _serve.release(raw.ctx)


@pytest.mark.parametrize("ending", ["guatiao_value_free", "guatiao_value_wipe"])
def test_a_reveal_on_another_thread_while_a_value_ends_is_refused(monkeypatch, ending):
    # The other thread reveals at the one moment that matters: after the
    # value was checked, before its tree is freed. ctypes lets go of the GIL
    # around the call, so this is when another thread can run.
    core = _lib.core()
    real = getattr(core, ending)
    secret = Value(SECRET, alloc=wiping_alloc())
    seen: "list[object]" = []

    def reveal() -> None:
        try:
            with secret.reveal() as view:
                seen.append(view.tobytes())
        except (BufferError, ValueError) as e:
            seen.append(type(e))

    def racing(ptr: object) -> int:
        if not seen:
            other = threading.Thread(target=reveal)
            other.start()
            other.join()
        return int(real(ptr))

    monkeypatch.setattr(core, ending, racing)
    if ending == "guatiao_value_free":
        secret.close()
    else:
        secret.wipe()
    assert seen == [BufferError]


@pytest.mark.parametrize("second", ["close", "wipe"])
def test_a_value_is_freed_once_when_two_threads_end_it(monkeypatch, second):
    # The other thread ends the value while this one frees it: refused, and
    # the tree is freed once.
    core = _lib.core()
    real = core.guatiao_value_free
    secret = Value(SECRET, alloc=wiping_alloc())
    frees: "list[int]" = []
    seen: "list[object]" = []

    def other() -> None:
        try:
            getattr(secret, second)()
            seen.append("ended")
        except BufferError:
            seen.append(BufferError)

    def racing(ptr: object) -> int:
        frees.append(1)
        if len(frees) == 1:
            thread = threading.Thread(target=other)
            thread.start()
            thread.join()
        return int(real(ptr))

    monkeypatch.setattr(core, "guatiao_value_free", racing)
    monkeypatch.setattr(core, "guatiao_value_wipe", racing)
    secret.close()
    assert seen == [BufferError]
    assert len(frees) == 1
    secret.close()  # closed once, and closing again is nothing


def test_a_value_is_not_revealed_while_another_thread_changes_it(monkeypatch):
    core = _lib.core()
    real = core.guatiao_map_set
    secret = Value({"token": SECRET}, alloc=wiping_alloc())
    seen: "list[object]" = []

    def reveal() -> None:
        try:
            with secret.as_map()["token"].reveal() as view:
                seen.append(view.tobytes())
        except BufferError as e:
            seen.append(type(e))

    def racing(*args: object) -> int:
        if not seen:
            thread = threading.Thread(target=reveal)
            thread.start()
            thread.join()
        return int(real(*args))

    monkeypatch.setattr(core, "guatiao_map_set", racing)
    secret.as_map()["user"] = "alice"
    assert seen == [BufferError]
    secret.close()


def test_a_value_lent_to_a_call_is_not_revealed_or_changed_by_a_provider_holding_it():
    keeper = Keeper()
    raw = _serve.serve(PlainVault.kind, keeper)
    try:
        vault = PlainVault.kind.bind(raw.table, raw.size, raw.ctx)
        plain = Value({"user": "alice"})
        plain.as_map()["token"] = Value(SECRET, alloc=wiping_alloc())
        keeper.captured = plain
        vault.touch(plain.as_map())
        assert keeper.outcomes == ["refused", "refused"]
        keeper.captured = None
        # Lent no longer: both go through.
        with plain.as_map()["token"].reveal() as view:
            assert view.tobytes() == SECRET.encode()
        plain.as_map()["user"] = "bob"
        plain.close()
    finally:
        _serve.release(raw.ctx)
