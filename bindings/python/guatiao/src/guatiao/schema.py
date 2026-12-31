# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""What a schema says about a value: here, which parts are secrets, and
what decides who receives them."""

from __future__ import annotations

import contextlib
import ctypes
from collections.abc import Iterator
from typing import Any

from . import _abi, _lib
from .errors import Bound, SecretPlace, SecretsRefused, check
from .value import Ref, Value, _make_str, _reading

__all__ = ["destinations_changed", "differences", "redact", "secret_places", "unredact"]


def redact(
    schema: Any,
    value: Any,
    placeholder: str = "[redacted]",
    *,
    alloc: "_abi.Alloc | None" = None,
) -> Value:
    """A copy of `value` with every secret replaced by `placeholder`.

    A secret is a field whose schema sets `x-sensitive` or `writeOnly`, at
    any depth: in a nested object, in every element of a list, in a
    variant's arm. Where the schema stops describing the value -- a key it
    does not declare, say -- the value is hidden too, since nothing says it
    is not a secret. Local `$ref`s are followed.

    `schema` and `value` are `Value`s or `Ref`s, or what `Value(...)`
    takes. The copy is a new `Value` the caller closes. Raises `WrongKind`
    for a schema that is not a map."""
    lib = _lib.core()
    alloc_struct = alloc if alloc is not None else lib.alloc
    owned = []
    reads = contextlib.ExitStack()
    try:
        pointers = []
        for item in (schema, value):
            if isinstance(item, Ref):
                pointers.append(reads.enter_context(_reading(item)))
            else:
                built = Value(item)
                owned.append(built)
                pointers.append(ctypes.byref(built._raw))
        view, _buf = _make_str(placeholder.encode("utf-8"))
        out = _abi.Value()
        check(
            lib.guatiao_schema_redact(
                pointers[0], pointers[1], view, ctypes.byref(alloc_struct), ctypes.byref(out)
            )
        )
        return Value(_raw=out, alloc=alloc_struct)
    finally:
        reads.close()
        for built in owned:
            built.close()


@contextlib.contextmanager
def _nodes(*items: Any) -> "Iterator[list[Any]]":
    """A pointer per item for one call: a `Ref`'s own node, or a tree built
    from anything else and closed after."""
    owned = []
    with contextlib.ExitStack() as reads:
        try:
            pointers = []
            for item in items:
                if isinstance(item, Ref):
                    pointers.append(reads.enter_context(_reading(item)))
                else:
                    built = Value(item)
                    owned.append(built)
                    pointers.append(ctypes.byref(built._raw))
            yield pointers
        finally:
            for built in owned:
                built.close()


def _bounds(raw: "_abi.Value", alloc: "_abi.Alloc") -> "list[Bound]":
    """The `[{key, by}]` in `raw`, which is freed even when reading fails."""
    with Value(_raw=raw, alloc=alloc) as listed:
        return [Bound(item["key"], item.get("by")) for item in listed.to_python()]


def unredact(
    schema: Any,
    submitted: Any,
    stored: Any,
    placeholder: str = "[redacted]",
    *,
    alloc: "_abi.Alloc | None" = None,
) -> Value:
    """`submitted` with the secrets a form left untouched put back from
    `stored`, unless a destination that binds one changed.

    **A schema with no `x-destination` protects nothing**: whoever may
    submit the form sends the stored password to a host of their choosing.
    Mark each host, port and address.

    The write-back half of `redact`: a form shows `stored` through
    `redact`, and what comes back holds `placeholder` wherever the person
    did not retype a secret. Every secret position (exactly those `redact`
    replaces, including what the schema does not describe) holding
    `placeholder` takes the value at the same position in `stored`; a
    secret holding anything else is kept as typed, and everything else is
    kept as submitted. `redact` then `unredact` with the form unchanged
    returns `stored`. Local `$ref`s are followed.

    Positions pair by object key and by the arm a variant selects; a list's
    elements by the field their schema marks `x-identity`. With no such
    field they pair by content: an element as redaction shows it, so no
    secret counts, an undeclared key not counting, and a declared key left
    out, null or empty, or holding its default being one and the same. A
    content one element of each list has pairs them wherever they stand; one
    several have pairs each with its own place, only when those places are
    the same in both lists, not counting an added one that holds no
    placeholder; then one element left over on each side, at one
    place, pairs. Anything else pairs with nothing and is refused: two
    entries edited in one call, or one moved and edited.

    Raises `SecretsRefused`, a `BadValue`, naming every placeholder that is
    refused: one bound by a field marked `x-destination` that changed,
    appeared or was taken out, and one `stored` has nothing for (a key it
    lacks, an element that pairs with nothing, another arm). `BadValue`
    alone is a tree nested too deep, `WrongKind` a schema that is not a
    map. `schema`, `submitted` and `stored` are `Value`s or `Ref`s, or what
    `Value(...)` takes. The result is a new `Value` the caller closes."""
    lib = _lib.core()
    alloc_struct = alloc if alloc is not None else lib.alloc
    with _nodes(schema, submitted, stored) as pointers:
        view, _buf = _make_str(placeholder.encode("utf-8"))
        out = _abi.Value()
        refused = _abi.Value()
        status = lib.guatiao_schema_unredact(
            *pointers,
            view,
            ctypes.byref(alloc_struct),
            ctypes.byref(out),
            ctypes.byref(refused),
        )
        if refused.tag != _abi.Tag.ABSENT:
            raise SecretsRefused(_bounds(refused, alloc_struct))
        check(status)
        return Value(_raw=out, alloc=alloc_struct)


def destinations_changed(
    schema: Any,
    submitted: Any,
    stored: Any,
    placeholder: str = "[redacted]",
    *,
    alloc: "_abi.Alloc | None" = None,
) -> "list[Bound]":
    """Every secret of `submitted` that a changed destination binds, in the
    document's order: what `unredact` refuses by, refusing nothing.

    For a host that lets some people keep a secret on a change, restores
    secrets its own way, or keeps them apart from the settings. Listed are
    each secret a changed destination binds, typed new or left as
    `placeholder`; each value marked `x-secret-name` one binds, and each
    such name that changed itself (its `by` is then its own path); and each
    `placeholder` nothing is stored for, with `by` `None`. An empty list
    means `unredact` refuses nothing. Paths only, never a value.

    `schema`, `submitted` and `stored` are `Value`s or `Ref`s, or what
    `Value(...)` takes. Raises `WrongKind` for a schema that is not a map."""
    lib = _lib.core()
    alloc_struct = alloc if alloc is not None else lib.alloc
    with _nodes(schema, submitted, stored) as pointers:
        view, _buf = _make_str(placeholder.encode("utf-8"))
        out = _abi.Value()
        check(
            lib.guatiao_schema_destinations_changed(
                *pointers, view, ctypes.byref(alloc_struct), ctypes.byref(out)
            )
        )
        return _bounds(out, alloc_struct)


def secret_places(
    schema: Any,
    value: Any,
    *,
    alloc: "_abi.Alloc | None" = None,
) -> "list[SecretPlace]":
    """Where the secrets of `value` stand: every place `redact` replaces,
    in the document's order, as `SecretPlace(key, declared)`.

    For a host that keeps secrets apart from its settings. `key` is the
    path (`relays[0].key`), empty for the whole value; `declared` is `True`
    where the schema marks a secret and `False` where nothing describes the
    value (a key it does not declare, a value no arm takes, a map or a list
    where a scalar is named), which the host may decide by a rule of its
    own. A place is listed whatever it holds, a null included; a secret
    that is a map or a list is one place. Paths only, never a value; local
    `$ref`s are followed.

    `schema` and `value` are `Value`s or `Ref`s, or what `Value(...)` takes.
    Raises `WrongKind` for a schema that is not a map, `BadValue` for a tree
    nested too deep."""
    lib = _lib.core()
    alloc_struct = alloc if alloc is not None else lib.alloc
    with _nodes(schema, value) as pointers:
        out = _abi.Value()
        check(
            lib.guatiao_schema_secret_places(
                *pointers, ctypes.byref(alloc_struct), ctypes.byref(out)
            )
        )
        with Value(_raw=out, alloc=alloc_struct) as listed:
            return [SecretPlace(item["key"], item["declared"]) for item in listed.to_python()]


def differences(
    schema: Any,
    value: Any,
    baseline: Any = None,
    placeholder: str = "***",
    *,
    alloc: "_abi.Alloc | None" = None,
) -> Value:
    """Where `value` differs from `baseline`, or from the schema's defaults
    when `baseline` is `None`.

    A list of maps `{"path": [segments], "key": "tls.ca", "value": ..,
    "default": ..}`; `value` and `default` are left out where that side
    has nothing. An object's declared fields, an open map's keys and the
    fields of a variant that kept its arm are places of their own;
    anything else (a number, text, a list, a tuple such as a duration, a
    variant that changed arm) is one place, compared whole. A field a side
    leaves out reads as its schema default. A secret that differs is
    listed with `placeholder` on each side, never its value. Local `$ref`s
    are followed.

    `schema`, `value` and `baseline` are `Value`s or `Ref`s, or what
    `Value(...)` takes. The result is a new `Value` the caller closes.
    Raises `WrongKind` for a schema that is not a map."""
    lib = _lib.core()
    alloc_struct = alloc if alloc is not None else lib.alloc
    owned = []
    reads = contextlib.ExitStack()
    try:
        pointers: list[Any] = []
        for item in (schema, value, baseline):
            if item is None:
                pointers.append(None)
            elif isinstance(item, Ref):
                pointers.append(reads.enter_context(_reading(item)))
            else:
                built = Value(item)
                owned.append(built)
                pointers.append(ctypes.byref(built._raw))
        view, _buf = _make_str(placeholder.encode("utf-8"))
        out = _abi.Value()
        check(
            lib.guatiao_schema_differences(
                pointers[0],
                pointers[1],
                pointers[2],
                view,
                ctypes.byref(alloc_struct),
                ctypes.byref(out),
            )
        )
        return Value(_raw=out, alloc=alloc_struct)
    finally:
        reads.close()
        for built in owned:
            built.close()
