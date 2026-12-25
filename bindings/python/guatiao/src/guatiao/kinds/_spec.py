# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""A kind described for Python: its table's `ctypes.Structure`, its
`FLOOR_HASH`, and what each slot takes and answers."""

from __future__ import annotations

import ctypes
import functools
import re
import threading
from typing import Any, Callable, Sequence

from .. import _abi
from ..errors import Gone, Unsupported, check, raise_for_status
from . import _serve
from ._shapes import (
    BYTES_MUT, Scope, Shape, _ObjectShape, answer_shape, discard_provider_error, sensitive_answer,
)
from ._table import FloorMismatch

_WORD = ctypes.sizeof(ctypes.c_void_p)

#: What a `Remote` or an `Object` answers itself, so no method may be
#: called it. A slot is found by its position, so the Python name of a
#: method is free to differ from the header's. `close` is not here: an
#: `Object` whose kind has a `close` slot calls that slot, and `destroy()`
#: is its own.
RESERVED = frozenset({"has", "kind", "ctx", "size", "generations"})


#: What completing a deferred kind sets.
_COMPLETED = ("methods", "_by_name", "struct", "floor", "words", "ends", "whole")


def _generations_in_order(kind: str, methods: Sequence["Method"], generations: Sequence[int]) -> None:
    """The generations of `methods` follow one another, from 1 with none left
    out, a later slot is optional, and `generations` holds one hash for each
    after the first: what a kind that grew keeps, in the library's words."""
    last = 0
    for i, m in enumerate(methods):
        where = f"`{kind}.{m.name}`"
        if i == 0 and m.since > 0:
            raise TypeError(
                f"{where}: since is {m.since} on the first slot: a kind is born with at least one slot, "
                f"of generation 0"
            )
        if m.since < last:
            raise TypeError(
                f"{where} is of generation {m.since}, after a slot of generation {last}: "
                f"a generation's slots come after every earlier generation's"
            )
        if m.since > last + 1:
            raise TypeError(
                f"{where}: since is {m.since}, after generation {last}: "
                f"generations are numbered from 1 with none left out"
            )
        if m.since > 0 and m.required:
            raise TypeError(
                f"{where} is required and of generation {m.since}: "
                f"a slot added after a kind was born may be absent, so it is optional"
            )
        last = m.since
    if len(generations) != last:
        if last == 0:
            why = "no slot says `since`: a kind that never grew has no `generations`"
        else:
            why = (
                f"the slots reach generation {last}, and the kind holds {len(generations)} "
                f"generation hashes: one for each generation after the first"
            )
        raise TypeError(f"`{kind}`: {why}")


class Method:
    """One slot of a kind: the method's name, what it takes, what it
    answers, and whether it can fail (a `guatiao_provider_error *err`
    after everything else).

    `args` are shapes: `STR`, `MAP`, `taken(MAP)`, `lent(LISTENER)` and
    the rest. `returns` is a shape, an object kind, or `None` for a slot
    that answers nothing. `required` marks a method every table must fill;
    a provider may leave any other slot null, and a caller then finds it
    absent. `arg_names` and `doc` are what a description of
    the kind says of it (`kinds.describe_kinds`); unnamed arguments are
    `arg0`, `arg1`, ...

    `sensitive` marks a slot whose answer is a secret: a caller names the
    wiping allocator for it and gets a tree or a string back as a `Value`
    kept there, never as Python data. It is not part of the floor hash.

    `since` is the generation the slot came in, for a kind that grew: 0
    for a slot the kind was born with, else from 1. Such a slot is
    optional, as a table built before it existed has no place for it.
    """

    def __init__(
        self,
        name: str,
        args: Sequence[Shape] = (),
        returns: Any = None,
        *,
        fallible: bool = False,
        required: bool = False,
        arg_names: Sequence[str] = (),
        doc: "str | None" = None,
        sensitive: bool = False,
        since: int = 0,
    ) -> None:
        if not isinstance(since, int) or isinstance(since, bool) or since < 0:
            raise TypeError(f"`{name}`: since is {since!r}, a generation from 1, or 0 for a slot the kind was born with")
        for shape in args:
            if getattr(shape, "is_object", False):
                raise TypeError(
                    f"`{name}`: an object argument is taken(kind) or lent(kind), not the kind itself"
                )
            if not isinstance(shape, Shape) or shape.c_arg is None:
                raise TypeError(f"`{name}`: {shape!r} is not an argument")
        self.name = name
        self.args = tuple(args)
        self.returns = answer_shape(returns) if returns is not None else None
        self.sensitive = bool(sensitive)
        if self.sensitive and self.returns is not None:
            self.returns = sensitive_answer(self.returns)
        self.fallible = fallible
        self.required = required
        names = list(arg_names) + [f"arg{i}" for i in range(len(arg_names), len(self.args))]
        if len(names) != len(self.args):
            raise TypeError(f"`{name}`: {len(arg_names)} names for {len(self.args)} arguments")
        for i in range(len(arg_names), len(names)):
            if names[i] in arg_names:
                raise TypeError(
                    f"`{name}`: argument {i} is not named, and `{names[i]}`, the name made up for it, "
                    f"is argument {list(arg_names).index(names[i])}'s: name every argument"
                )
        self.arg_names = tuple(names)
        self.doc = doc
        self.since = since

    def slot_type(self) -> Any:
        """The slot's function-pointer type, for a struct written by hand."""
        return ctypes.CFUNCTYPE(ctypes.c_uint32, *self.prototype())

    def prototype(self) -> "list[Any]":
        """The slot's argument types, as the kind's C header declares them."""
        types: "list[Any]" = [ctypes.c_void_p]
        types += [shape.c_arg for shape in self.args]
        if self.returns is not None:
            types.append(ctypes.POINTER(self.returns.c_out))
        if self.fallible:
            types.append(ctypes.POINTER(_abi.ProviderError))
        return types

    def __repr__(self) -> str:
        return f"<guatiao.kinds.Method {self.name}>"


class Kind:
    """A kind's table, for calling one (`bind`) and for serving one from
    Python objects.

    `methods` are the slots in declaration order, as the header lists
    them, and `floor_hash` is the `<table>_FLOOR_HASH` the header defines,
    passed in as written there. The table's `ctypes.Structure` is built
    from them (`header`, then `destroy` for an object kind, then one slot
    per method), or given as `struct` when one is already written; each
    method is then checked against its field, so a description that
    disagrees with the struct fails here and not in a call.

    A kind that grew has methods with a `since`, and `generations`, the
    hash of each generation after the first (`<KIND>_GENERATION_<n>` in
    its header): each such generation starts with a pointer-sized field
    `<name>_generation_<n>` holding it, then its slots.
    """

    _pending: "tuple[Any, Callable[[], Sequence[Method]]]"

    def __init__(
        self,
        name: str,
        struct: Any = None,
        *,
        floor_hash: int,
        methods: Sequence[Method],
        is_object: bool = False,
        doc: "str | None" = None,
        generations: Sequence[int] = (),
    ) -> None:
        self.name = name
        self.doc = doc
        self.floor_hash = int(floor_hash)
        self.generations = tuple(int(h) for h in generations)
        self.is_object = bool(is_object)
        # A kind class's own method bodies: placeholders, never slots.
        self.stubs: dict[str, Any] = {}
        self._complete(struct, methods)

    @classmethod
    def deferred(
        cls,
        name: str,
        struct: Any = None,
        *,
        floor_hash: int,
        build: "Callable[[], Sequence[Method]]",
        is_object: bool = False,
        doc: "str | None" = None,
        generations: Sequence[int] = (),
    ) -> "Kind":
        """A kind whose methods are made by `build` the first time they are
        looked at: what a kind that names itself, or one named by a kind
        still to be defined, is built as (its slots hold the kind before it
        has methods). The name and whether it is an object kind are known at
        once."""
        kind = object.__new__(cls)
        kind.name = name
        kind.doc = doc
        kind.floor_hash = int(floor_hash)
        kind.generations = tuple(int(h) for h in generations)
        kind.is_object = bool(is_object)
        kind.stubs = {}
        kind._pending = (struct, build)
        return kind

    def __getattr__(self, attr: str) -> Any:
        # Only a deferred kind lacks these, and only until it is complete.
        pending = self.__dict__.get("_pending")
        if pending is None or attr not in _COMPLETED:
            raise AttributeError(attr)
        struct, build = pending
        del self.__dict__["_pending"]
        try:
            self._complete(struct, build())
        except BaseException:
            for half in _COMPLETED:
                self.__dict__.pop(half, None)
            self.__dict__["_pending"] = pending
            raise
        return getattr(self, attr)

    def _complete(self, struct: Any, methods: Sequence[Method]) -> None:
        name = self.name
        self.methods = tuple(methods)
        self._by_name = {m.name: m for m in self.methods}
        # A kind is built here with no description to check, and without
        # the library.
        if not self.methods:
            raise TypeError(f"`{name}`: a kind needs at least one slot; an empty table serves nothing")
        for m in self.methods:
            if m.name in RESERVED or m.name.startswith("_"):
                raise TypeError(
                    f"`{m.name}` is a remote's own, which a method of that name would hide; "
                    f"name it otherwise (`{m.name}_`): a slot is found by position"
                )
            twice = [n for i, n in enumerate(m.arg_names) if n in m.arg_names[:i]]
            if twice:
                raise TypeError(f"`{name}.{m.name}`: an argument names `{twice[0]}` a second time")
            if m.name == "header":
                raise TypeError(f"`{name}.header`: the table's first field is its `header`; name the method otherwise")
            if re.fullmatch(rf"{re.escape(name)}_generation_[0-9]+", m.name):
                raise TypeError(
                    f"`{name}.{m.name}`: the table's field of that name holds a generation's hash; "
                    f"name the method otherwise"
                )
            if not self.is_object and any(shape is BYTES_MUT for shape in m.args):
                raise TypeError(f"`{name}.{m.name}`: bytes written in place cross on an object kind only")
            # An object's table is checked where it arrives, which only a
            # fallible slot can refuse.
            if not m.fallible:
                objects = [i for i, shape in enumerate(m.args) if isinstance(shape, _ObjectShape)]
                if objects:
                    raise TypeError(
                        f"`{name}.{m.name}`: argument {objects[0]}, an object, crosses on a fallible slot only"
                    )
                if isinstance(m.returns, _ObjectShape):
                    raise TypeError(f"`{name}.{m.name}`: an object answer crosses on a fallible slot only")
        _generations_in_order(name, self.methods, self.generations)
        layout: "list[tuple[str, Any]]" = []
        reached = 0
        for m in self.methods:
            if m.since > reached:
                reached = m.since
                layout.append((f"{name}_generation_{reached}", None))
            layout.append((m.name, m))
        if struct is None:
            built: "list[tuple[str, Any]]" = [("header", _abi.KindHeader)]
            if self.is_object:
                built.append(("destroy", ctypes.CFUNCTYPE(None, ctypes.c_void_p)))
            built += [(field, ctypes.c_size_t if m is None else m.slot_type()) for field, m in layout]
            struct = type(f"{name}_vtable", (ctypes.Structure,), {"_fields_": built})
        self.struct: Any = struct
        fields = dict(struct._fields_)
        names = [f[0] for f in struct._fields_]
        if not names or names[0] != "header" or fields["header"] is not _abi.KindHeader:
            raise TypeError(f"{struct.__name__}'s first field is not a guatiao_kind_header named `header`")
        expected = ["header"] + (["destroy"] if self.is_object else []) + [field for field, _ in layout]
        if names != expected:
            raise TypeError(f"{struct.__name__} declares {names}, the methods describe {expected}")
        if self.is_object:
            destroy = fields["destroy"]
            if list(destroy._argtypes_) != [ctypes.c_void_p] or destroy._restype_ is not None:
                raise TypeError(f"{struct.__name__}.destroy is not `void (*)(void *ctx)`")
        for method in self.methods:
            slot = fields[method.name]
            if list(slot._argtypes_) != method.prototype() or slot._restype_ is not ctypes.c_uint32:
                raise TypeError(
                    f"{struct.__name__}.{method.name} is not the prototype the method describes"
                )
        #: Each later generation's word: its field, where it sits, its hash.
        self.words: "tuple[tuple[str, int, int], ...]" = tuple(
            (field, getattr(struct, field).offset, self.generations[int(field.rsplit("_", 1)[1]) - 1])
            for field, m in layout
            if m is None
        )
        for field, _at, _hash in self.words:
            word = fields[field]
            if ctypes.sizeof(word) != _WORD or hasattr(word, "_argtypes_") or hasattr(word, "_fields_"):
                raise TypeError(f"{struct.__name__}.{field} is not a pointer-sized integer, `uintptr_t`")
        #: Where each slot ends: a table that ends before it lacks it.
        self.ends = {m.name: getattr(struct, m.name).offset + _WORD for m in self.methods}
        #: The whole table this side knows.
        self.whole = ctypes.sizeof(struct)
        # Generation 0: a smaller table is refused.
        self.floor = self.words[0][1] if self.words else self.whole

    def slot_type(self, name: str) -> Any:
        return dict(self.struct._fields_)[name]

    def implemented(self, cls: type, name: str) -> bool:
        """Whether `cls` implements the slot `name` itself, rather than
        inheriting the kind class's placeholder."""
        found = getattr(cls, name, None)
        return callable(found) and found is not self.stubs.get(name)

    def method(self, name: str) -> Method:
        return self._by_name[name]

    def declared(self, table_ptr: Any, size: int) -> int:
        """How many of this kind's generations the table at `table_ptr`
        declares, counting no further than this side's own, reading no more
        than `size` bytes (at least `floor`).

        `FloorMismatch` for a size ending inside a generation, a word
        holding another generation's hash (two authors appended different
        slots), or a word of 0 beside a filled slot. A word of 0 with every
        slot of its generation null is a generation not offered: what a
        table written before the kind grew holds when built against a newer
        header."""
        words = self.words
        if not words:
            return 1

        def read(at: int) -> int:
            return int(ctypes.c_size_t.from_address(int(table_ptr) + at).value)

        def end_of(generation: int) -> int:
            return words[generation][1] if generation < len(words) else self.whole

        if size < self.whole and size != self.floor and not any(
            end_of(g) == size for g in range(1, len(words) + 1)
        ):
            ends = [self.floor] + [end_of(g) for g in range(1, len(words) + 1)]
            listed = ", ".join(str(e) for e in ends[:-1]) + f" or {ends[-1]}"
            raise FloorMismatch(
                f"the table is {size} bytes, which is where no generation of the kind ends: "
                f"{listed} bytes, or more than {ends[-1]}"
            )
        declared = 1
        for i, (_field, at, expected) in enumerate(words):
            generation = i + 1
            end = end_of(generation)
            if size < end:
                break
            found = read(at)
            if found == expected:
                declared = generation + 1
            elif found != 0:
                raise FloorMismatch(
                    f"generation {generation} of `{self.name}` was built from another declaration "
                    f"({found:#010x}, expected {expected:#010x})"
                )
            elif any(read(slot) != 0 for slot in range(at + _WORD, end, _WORD)):
                raise FloorMismatch(
                    f"generation {generation} of `{self.name}` fills a slot and its hash word is 0: "
                    f"a table offering a generation writes its hash there"
                )
        return declared

    def bind(self, table_ptr: Any, size: int, ctx: Any) -> "Remote":
        """A caller's handle on a table of this kind, answered by a
        registry (`Registry.provider_table`) or by another call."""
        return Remote(self, table_ptr, size, ctx)

    def __repr__(self) -> str:
        return f"<guatiao.kinds.Kind {self.name}>"


class Remote:
    """Calls a kind's table: each method of the kind is a method here,
    converting its arguments and its answer.

    Valid while the table's library is: until it is unloaded, or, once
    retired, collected. A slot the provider left null, or one of a
    generation its table was built before, raises `guatiao.Unsupported`;
    `has(name)` asks first, and `generations` is how many of the kind's
    generations the table declares (1 for one built as the kind was born).
    A refusal raises the `GuatiaoError` its status names, with the
    provider's own words in `.message`.
    """

    def __init__(self, kind: Kind, table_ptr: Any, size: int, ctx: Any, *, scope: "Scope | None" = None) -> None:
        if not table_ptr:
            raise FloorMismatch(f"no {kind.name} table")
        if size < kind.floor:
            raise FloorMismatch(f"the {kind.name} table is {size} bytes, smaller than the kind's {kind.floor}")
        header = ctypes.cast(table_ptr, ctypes.POINTER(_abi.KindHeader)).contents
        if header.struct_size < kind.floor:
            raise FloorMismatch(
                f"the {kind.name} table declares {header.struct_size} bytes, smaller than the kind's {kind.floor}"
            )
        if header.floor_hash != kind.floor_hash:
            raise FloorMismatch(
                f"the table's floor_hash {header.floor_hash} is not the {kind.name} kind's {kind.floor_hash}"
            )
        # What both the descriptor and the table declare; nothing past it is read.
        reach = min(int(size), int(header.struct_size))
        self.generations = kind.declared(table_ptr, reach)
        self._reach = reach
        self.kind = kind
        self.size = int(size)
        self.ctx = ctx
        self._table_ptr = table_ptr
        self._table: Any = ctypes.cast(table_ptr, ctypes.POINTER(kind.struct)).contents
        self._scope = scope

    def _check(self) -> None:
        if self._scope is not None:
            self._scope._check_open()

    def _slot(self, name: str) -> Any:
        if self.kind.ends[name] > self._reach:
            return None
        fn = getattr(self._table, name)
        return fn if fn else None

    def has(self, name: str) -> bool:
        """Whether the table fills the slot for `name`: no for one it leaves
        null, and for one of a generation the table was built before."""
        self._check()
        return self._slot(name) is not None

    def __getattr__(self, name: str) -> Any:
        kind = self.__dict__.get("kind")
        if kind is None or name not in kind._by_name:
            raise AttributeError(name)
        return functools.partial(self._call, kind._by_name[name])

    def _call(self, method: Method, *args: Any) -> Any:
        self._check()
        if len(args) != len(method.args):
            raise TypeError(f"`{method.name}` takes {len(method.args)} arguments, {len(args)} given")
        fn = self._slot(method.name)
        if fn is None:
            raise Unsupported(
                int(_abi.Status.ERR_UNSUPPORTED),
                f"this {self.kind.name} table has no `{method.name}`",
            )
        scope = Scope(sensitive=method.sensitive)
        try:
            c_args: "list[Any]" = [None] * len(args)
            # Handed-over arguments last: a conversion that fails before
            # them leaves the caller's trees where they were.
            for i, shape in enumerate(method.args):
                if not shape.takes:
                    c_args[i] = shape.pass_(args[i], scope)
            for i, shape in enumerate(method.args):
                if shape.takes:
                    c_args[i] = shape.pass_(args[i], scope)
            extra: "list[Any]" = []
            out = None
            if method.returns is not None:
                out = method.returns.out_slot(scope)
                extra.append(ctypes.byref(out))
            err = None
            if method.fallible:
                err = _abi.ProviderError()
                extra.append(ctypes.byref(err))
            status = fn(self.ctx, *c_args, *extra)
            scope.called()
            # Answered or refused; the slot's own refusal wins over the
            # settle's, which is otherwise the call's error.
            settled = scope.settle()
            if status != _abi.Status.OK:
                if method.sensitive:
                    if err is not None:
                        discard_provider_error(err)
                    if method.returns is not None:
                        method.returns.drop(out)
                    raise_for_status(status, "[sensitive]")
                if err is not None:
                    check(status, err)
                raise_for_status(status, f"`{method.name}` failed, which its kind says it cannot")
            if settled != _abi.Status.OK:
                if method.returns is not None:
                    method.returns.drop(out)
                if settled == _abi.Status.ERR_BAD_VALUE:
                    raise_for_status(
                        settled,
                        f"`{method.name}` wrote a key that is not UTF-8 into the map it was lent; the entry was removed",
                    )
                raise_for_status(settled, f"moving what `{method.name}` put into a lent tree into that tree's allocator")
            return method.returns.answer(out, scope) if method.returns is not None else None
        finally:
            scope.close()

    def __repr__(self) -> str:
        return f"<guatiao.kinds.Remote {self.kind.name}>"


def destroy_raw(raw: "_abi.Object") -> None:
    """Calls an object's `destroy` slot, the first after its header."""
    if raw.table and raw.size >= 8 + _WORD:
        slot = ctypes.cast(raw.table + 8, ctypes.POINTER(ctypes.c_void_p)).contents
        if slot.value:
            ctypes.CFUNCTYPE(None, ctypes.c_void_p)(slot.value)(raw.ctx)


class Object(Remote):
    """An object of an object kind that this side owns: a `Remote` whose
    `destroy()` calls its `destroy` slot, once, as leaving a `with` block
    and the collector do. `close()` is `destroy()` too, unless the kind has
    a slot named `close`, which it then calls. Handed to a slot that takes
    it, it is the callee's, and destroying it here does nothing.

    A call after `destroy()` or the hand-over raises `Gone`. A `destroy()`
    while another thread is inside a call does not wait for it (that call
    may be waiting on this very thread): the object is closed to new calls
    at once and the last call running calls the `destroy` slot as it
    returns."""

    def __init__(self, kind: Kind, raw: "_abi.Object") -> None:
        if not kind.is_object:
            raise TypeError(f"{kind.name} is not an object kind")
        self._raw = _abi.Object.from_buffer_copy(raw)
        self._open = False
        self._lock = threading.Lock()
        #: Calls running now; the slot `destroy` waits for the last.
        self._busy = 0
        #: `destroy()` came while calls were running.
        self._doomed = False
        # A table that is not the kind's is refused and the object left
        # alone: its slot after the header need not be a `destroy`.
        super().__init__(kind, raw.table, raw.size, raw.ctx)
        if "close" in kind._by_name:
            # The instance's own attribute is found before the class's method.
            self.__dict__["close"] = functools.partial(self._call, kind._by_name["close"])
        self._open = True

    def _check(self) -> None:
        if not self._open:
            raise Gone(
                int(_abi.Status.ERR_GONE), "this object is destroyed, or was handed over"
            )

    def _raw_view(self) -> "_abi.Object":
        with self._lock:
            self._check()
            return self._raw

    def _release(self) -> "_abi.Object":
        with self._lock:
            self._check()
            self._open = False
            return self._raw

    def _call(self, method: Method, *args: Any) -> Any:
        with self._lock:
            self._check()
            self._busy += 1
        try:
            return super()._call(method, *args)
        finally:
            with self._lock:
                self._busy -= 1
                last = self._doomed and self._busy == 0
                if last:
                    self._doomed = False
            if last:
                destroy_raw(self._raw)

    def destroy(self) -> None:
        """Calls the object's `destroy` slot, once; nothing after that, or
        after the object was handed over. With a call running on another
        thread, the last such call to return does it."""
        lock = self.__dict__.get("_lock")
        if lock is None:
            return
        with lock:
            if not self.__dict__.get("_open", False):
                return
            self._open = False
            if self._busy:
                self._doomed = True
                return
        destroy_raw(self._raw)

    def close(self) -> None:
        """`destroy()`, for an object whose kind has no `close` slot."""
        self.destroy()

    def __del__(self) -> None:
        try:
            self.destroy()
        except Exception:
            pass

    def __enter__(self) -> "Object":
        return self

    def __exit__(self, *_exc: object) -> None:
        self.destroy()

    def __repr__(self) -> str:
        return f"<guatiao.kinds.Object {self.kind.name}>"


def live_objects() -> int:
    """How many Python objects a C caller can still reach: objects and
    instances handed out and not yet destroyed or released."""
    return _serve.live()
