# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""Kind tables built over Python objects, and the `ctx` each call names.

A table is built once per kind and class and kept for the life of the
process: C may hold its address for as long as anything it served is
alive, and a table is a few pointers. A `ctx` is the address of a byte
this module owns, one per live object, so it is a real, aligned address
that names nothing once the object is dropped; a call naming it then
answers `GUATIAO_ERR_GONE` rather than reaching a freed object.
"""

from __future__ import annotations

import ctypes
import logging
import threading
from typing import Any

from .. import _abi
from ..errors import GuatiaoError
from ..value import Ref, Value, wiping_alloc
from ._shapes import Scope, _move_out

_log = logging.getLogger("guatiao.kinds")

_lock = threading.Lock()
_live: "dict[int, tuple[Any, Any]]" = {}
_tables: "dict[tuple[int, type], tuple[Any, list[Any], Any]]" = {}


class _Gone(Exception):
    pass


def hold(obj: Any) -> int:
    """A `ctx` naming `obj` until `release(ctx)`."""
    byte = ctypes.create_string_buffer(1)
    ctx = ctypes.addressof(byte)
    with _lock:
        _live[ctx] = (obj, byte)
    return ctx


def release(ctx: Any) -> Any:
    """Lets go of what `ctx` names; harmless for one already released."""
    with _lock:
        held = _live.pop(int(ctx or 0), None)
    return held[0] if held else None


def held(ctx: Any) -> Any:
    if not ctx:
        raise _Gone(int(_abi.Status.ERR_NULL))
    with _lock:
        found = _live.get(int(ctx))
    if found is None:
        raise _Gone(int(_abi.Status.ERR_GONE))
    return found[0]


def live() -> int:
    """How many objects a C caller can still reach through a `ctx`."""
    with _lock:
        return len(_live)


def status_of(exc: BaseException, *, include_message: bool = True) -> "tuple[int, str]":
    """The status and words a refusal crosses with."""
    if isinstance(exc, GuatiaoError):
        return exc.status, (exc.message or "") if include_message else ""
    if isinstance(exc, NotImplementedError):
        return int(_abi.Status.ERR_UNSUPPORTED), str(exc) if include_message else ""
    return int(_abi.Status.ERR_INTERNAL), f"{type(exc).__name__}: {exc}" if include_message else ""


def write_err(err: Any, status: int, message: str, *, sensitive: bool = False) -> None:
    """Fills a `guatiao_provider_error *`, its message owned text the
    caller frees through the allocator it records."""
    if not err:
        return
    target = err.contents
    target.status = status
    target.message = _abi.String()
    if message:
        try:
            value = Value(message, alloc=wiping_alloc()) if sensitive else Value.string(message)
            target.message = _move_out(value).payload.text
        except BaseException:
            pass


def _refuse(exc: BaseException, err: Any, where: str, *, sensitive: bool) -> int:
    if isinstance(exc, _Gone):
        status, message = exc.args[0], "the object this call names is gone"
    else:
        status, message = status_of(exc, include_message=err is not None)
    if status == int(_abi.Status.OK):
        status = int(_abi.Status.ERR_INTERNAL)
    if err is None:
        if sensitive:
            _log.error("%s cannot fail and raised: [sensitive]", where)
        else:
            _log.error("%s cannot fail and raised", where, exc_info=exc)
    else:
        write_err(err, status, message, sensitive=sensitive)
    return int(status)


def _shim(kind: Any, method: Any) -> Any:
    proto = kind.slot_type(method.name)
    shapes = method.args
    n = len(shapes)
    answer = method.returns
    where = f"`{kind.name}.{method.name}`"

    def shim(ctx: Any, *rest: Any) -> int:
        scope = Scope()
        err = rest[-1] if method.fallible else None
        status = int(_abi.Status.OK)
        received: "list[Any]" = []
        try:
            values: "list[Any]" = [None] * n
            # What was handed over is taken first, every argument of it
            # even past a refusal, so the call owns, and frees, all of it.
            refused: "BaseException | None" = None
            for i, shape in enumerate(shapes):
                if shape.takes:
                    try:
                        values[i] = shape.receive(rest[i], scope)
                        received.append(values[i])
                    except BaseException as exc:
                        refused = refused or exc
            if refused is not None:
                try:
                    raise refused
                finally:
                    refused = None
            target = held(ctx)
            for i, shape in enumerate(shapes):
                if not shape.takes:
                    values[i] = shape.receive(rest[i], scope)
            result = getattr(target, method.name)(*values)
            if answer is not None:
                answer.write(rest[n], result)
        except BaseException as exc:  # nothing may cross back into C
            # Let go now, not when the collector runs: an object goes back
            # to its caller's library, which may not outlive that. This
            # holds when the method itself raised: it gives up everything
            # it was handed, and one it kept answers GONE.
            for got in received:
                owner: Any = got.owner if isinstance(got, Ref) else got
                if hasattr(owner, "destroy"):
                    # A taken object: its kind may have a `close` slot.
                    owner.destroy()
                else:
                    owner.close()
            status = _refuse(exc, err, where, sensitive=method.sensitive)
        try:
            scope.close()
        except BaseException as exc:
            if status == int(_abi.Status.OK):
                status = _refuse(exc, err, where, sensitive=method.sensitive)
        return status

    return proto(shim)


def _destroy_shim(kind: Any) -> Any:
    proto = kind.slot_type("destroy")

    def destroy(ctx: Any) -> None:
        try:
            release(ctx)
        except BaseException:  # nothing may cross back into C
            _log.exception("`%s.destroy` raised", kind.name)

    return proto(destroy)


def table_for(kind: Any, cls: type) -> Any:
    """The table serving `kind` through objects of `cls`, built on first
    use: a slot for each method `cls` defines, null for the rest, so a
    Rust caller runs the kind's own default for an optional one. Every
    generation of a kind that grew is declared, its word holding its hash."""
    key = (id(kind), cls)
    with _lock:
        found = _tables.get(key)
    if found is not None:
        return found[0]
    missing = [m.name for m in kind.methods if m.required and not kind.implemented(cls, m.name)]
    if missing:
        raise TypeError(
            f"{cls.__name__} does not implement {', '.join(missing)}, which the {kind.name} kind requires"
        )
    table = kind.struct()
    table.header = _abi.KindHeader(
        struct_size=ctypes.sizeof(kind.struct), floor_hash=kind.floor_hash
    )
    for field, _at, hash_ in kind.words:
        setattr(table, field, hash_)
    keep = []
    if kind.is_object:
        slot = _destroy_shim(kind)
        keep.append(slot)
        table.destroy = slot
    for method in kind.methods:
        if kind.implemented(cls, method.name):
            slot = _shim(kind, method)
            keep.append(slot)
            setattr(table, method.name, slot)
    with _lock:
        # Another thread may have built one meanwhile; the first stays.
        found = _tables.setdefault(key, (table, keep, kind))
    return found[0]


def serve(kind: Any, obj: Any, scope: "Scope | None" = None) -> "_abi.Object":
    """`obj` as a `guatiao_object` of `kind`: held until its holder calls
    `destroy`, or, lent, until `scope` closes."""
    table = table_for(kind, type(obj))
    ctx = hold(obj)
    if scope is not None:
        scope.after(lambda: release(ctx))
    return _abi.Object(
        table=ctypes.addressof(table), size=ctypes.sizeof(kind.struct), ctx=ctx
    )
