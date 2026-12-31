# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""`guatiao_status` as Python exceptions."""

from __future__ import annotations

import ctypes
from collections.abc import Iterable
from typing import Any, NamedTuple, Optional

from . import _abi, _lib


class GuatiaoError(RuntimeError):
    """One `guatiao_status` failure. `status` is the raw code.

    Raised with a message alone -- `BadValue("nobody to greet")` -- a
    class carries its own status, which is how a Python provider refuses
    a call with the status and words its caller reads."""

    #: The status of an error raised with a message alone.
    STATUS = int(_abi.Status.ERR_INTERNAL)

    def __init__(self, status: "int | str | None" = None, message: str = "") -> None:
        if status is None or isinstance(status, str):
            message = status if isinstance(status, str) else message
            status = type(self).STATUS
        self.status = int(status)
        self.message = message
        try:
            name = _abi.Status(self.status).name
        except ValueError:
            name = str(self.status)
        text = f"{name}: {message}" if message else name
        super().__init__(text)

    def __reduce__(self) -> "tuple[Any, tuple[Any, ...]]":
        return (type(self), (self.status, self.message))


class BadValue(GuatiaoError):
    STATUS = int(_abi.Status.ERR_BAD_VALUE)


class AllocFailed(GuatiaoError):
    STATUS = int(_abi.Status.ERR_ALLOC)


class WrongKind(GuatiaoError):
    STATUS = int(_abi.Status.ERR_WRONG_KIND)


class NotFound(GuatiaoError):
    STATUS = int(_abi.Status.ERR_NOT_FOUND)


class NullArgument(GuatiaoError):
    STATUS = int(_abi.Status.ERR_NULL)


class Unparsed(BadValue, ValueError):
    """A date, time, instant or span whose text its grammar refused.

    `form` is `"date"`, `"time"`, `"datetime"`, `"timestamp"` or
    `"span"`; `at` is the byte offset, in the UTF-8 text, where reading
    stopped; `expected` says what would have been accepted there. Neither
    quotes the text.
    """

    def __init__(self, expected: str, *, form: str, at: int) -> None:
        super().__init__(int(_abi.Status.ERR_BAD_VALUE), f"{expected} at byte {at}")
        self.expected = expected
        self.form = form
        self.at = at

    def __reduce__(self) -> "tuple[Any, tuple[Any, ...]]":
        return (_unparsed, (self.expected, self.form, self.at))


def _unparsed(expected: str, form: str, at: int) -> Unparsed:
    return Unparsed(expected, form=form, at=at)


class Bound(NamedTuple):
    """One secret and the destination that binds it. Both are paths, never
    a value."""

    #: The secret's path, `relays[0].key`.
    key: str
    #: The path of the destination that changed, `relays[0].url`; `None`
    #: where nothing is stored for the placeholder.
    by: Optional[str] = None


class SecretPlace(NamedTuple):
    """One place a value holds a secret, or something nothing describes. A
    path and a flag, never a value."""

    #: The place's path, `relays[0].key`; empty for the whole value.
    key: str
    #: `True` where the schema marks a secret; `False` where nothing
    #: describes the value, which may be no secret at all.
    declared: bool


class SecretsRefused(BadValue):
    """The secrets `unredact` would not put back. `refused` holds a `Bound`
    for each one to type again, in the document's order."""

    def __init__(self, refused: "Iterable[Bound]") -> None:
        self.refused = list(refused)
        listed = ", ".join(
            f"'{b.key}' (nothing is stored for it)" if b.by is None else f"'{b.key}' ('{b.by}' changed)"
            for b in self.refused
        )
        super().__init__(
            int(_abi.Status.ERR_BAD_VALUE), f"these secrets have to be typed again: {listed}"
        )

    def __reduce__(self) -> "tuple[Any, tuple[Any, ...]]":
        return (type(self), (self.refused,))


class Unsupported(GuatiaoError):
    """What was asked is not something the other side offers."""

    STATUS = int(_abi.Status.ERR_UNSUPPORTED)


class Busy(GuatiaoError):
    """Not now: something is still in use."""

    STATUS = int(_abi.Status.ERR_BUSY)


class CheckRefused(GuatiaoError):
    """The host's check refused a file a library asked it to read."""

    STATUS = int(_abi.Status.ERR_REFUSED)


class Gone(GuatiaoError):
    STATUS = int(_abi.Status.ERR_GONE)


class Internal(GuatiaoError):
    STATUS = int(_abi.Status.ERR_INTERNAL)


_BY_STATUS: "dict[int, type[GuatiaoError]]" = {
    _abi.Status.ERR_BAD_VALUE: BadValue,
    _abi.Status.ERR_ALLOC: AllocFailed,
    _abi.Status.ERR_WRONG_KIND: WrongKind,
    _abi.Status.ERR_NOT_FOUND: NotFound,
    _abi.Status.ERR_NULL: NullArgument,
    _abi.Status.ERR_GONE: Gone,
    _abi.Status.ERR_UNSUPPORTED: Unsupported,
    _abi.Status.ERR_BUSY: Busy,
    _abi.Status.ERR_REFUSED: CheckRefused,
    _abi.Status.ERR_INTERNAL: Internal,
}


def raise_for_status(status: int, message: str = "") -> None:
    if status == _abi.Status.OK:
        return
    raise _BY_STATUS.get(status, GuatiaoError)(status, message)


def check(status: int, err: "_abi.ProviderError | None" = None) -> None:
    """Raises unless `status` is `GUATIAO_OK`, reading and freeing
    `err.message` first -- it is an owned string the provider built."""
    message = ""
    if err is not None and err.message.len:
        message = ctypes.string_at(err.message.ptr, err.message.len).decode(
            "utf-8", "replace"
        )
        wrapper = _abi.Value(tag=int(_abi.Tag.STRING), payload=_abi.Payload(text=err.message))
        _lib.core().guatiao_value_free(ctypes.byref(wrapper))
    raise_for_status(status, message)
