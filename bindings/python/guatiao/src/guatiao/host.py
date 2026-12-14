# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""What a library written in Python asks its host: the providers the host
has loaded, found by kind or by key, and called through a kind class.

```python
from guatiao import host
from greeter_kind import Greeter

for view in host.providers("greeter"):      # every provider claiming the kind
    if view.available():
        host.bind(view, Greeter).greet("ana")
        break
host.get("acme_hello")                       # one by key; guatiao.NotFound otherwise
```

The host a call reaches is the one that loaded the library whose code is
running: the bridge (`guatiao-source-py`) and `provide.Library.entry` each
tell this module which modules belong to which host, and a call is answered
by the host of the nearest calling frame whose module belongs to one. Two
hosts loading one library each get a module of their own from the bridge;
one module registered with two hosts (`Registry.register_library`) answers
for the host that registered it last. Called from code no host loaded as a
library, they raise `RuntimeError`.

A lookup while the library's module is being imported (`describe` time)
sees only the libraries registered before it. Look a peer up from a slot,
on every call.

A view holds a pin on its provider's library, and so does a table bound
from it: the host's `unload` answers busy until each is dropped.
"""

from __future__ import annotations

import ctypes
import os
import sys
import threading
import types
import weakref
from typing import Any, Optional, Sequence

from . import _abi, kinds
from .errors import NotFound, NullArgument, raise_for_status
from .value import _make_str

__all__ = ["HostServices", "ProviderView", "bind", "get", "providers", "services"]


def _text(view: Any) -> str:
    return ctypes.string_at(view.ptr, view.len).decode("utf-8", "replace") if view.len else ""


def _unpin(unpin: Any, ctx: Any, desc: int) -> None:
    try:
        unpin(ctx, desc)
    except Exception:  # a host that is gone has nothing left to tell
        pass


class _Hold:
    """One hold on a pinned descriptor, given back when this is dropped."""

    def __init__(self, services: "HostServices", desc: int) -> None:
        self._finalizer: "Optional[weakref.finalize[..., _Hold]]" = None
        if services._pinned:
            self._finalizer = weakref.finalize(
                self, _unpin, services._st.unpin, services._st.ctx, desc
            )
            # Not at exit: the host may already be going.
            self._finalizer.atexit = False


class ProviderView:
    """A provider a host answered with: what it declares, and whether it
    can run. `bind(view, KindClass)` calls it. Holds the pin the host gave
    it until dropped."""

    def __init__(self, services: "HostServices", desc: int, hold: _Hold) -> None:
        self._services = services
        self._desc = desc
        self._hold = hold
        self._info = _abi.ProviderInfo.from_address(desc)

    @property
    def key(self) -> str:
        """The key the host files the provider under."""
        return _text(self._info.id)

    @property
    def kinds(self) -> "tuple[str, ...]":
        """The kinds the provider serves."""
        found = self._info.kinds
        return tuple(_text(found.ptr[i]) for i in range(found.len))

    @property
    def display_name(self) -> str:
        return _text(self._info.display_name)

    @property
    def version(self) -> str:
        return _text(self._info.version)

    def serves(self, kind: Any) -> bool:
        """Whether the provider has a table for `kind` (a name or a kind
        class)."""
        return self._table(_kind_name(kind)) is not None

    def why_not(self) -> Optional[str]:
        """Why the provider cannot run here, or `None` when it can. Asked
        of the provider each time."""
        ask = self._info.available
        if not ask:
            return None
        reason = _abi.Str()
        if ask(self._info.ctx, ctypes.byref(reason)):
            return None
        return _text(reason) or "unavailable"

    def available(self) -> bool:
        """Whether the provider can run here, asked of it now."""
        return self.why_not() is None

    def _table(self, kind: str) -> "Optional[tuple[int, int]]":
        tables = self._info.tables
        first = ctypes.cast(tables.ptr, ctypes.c_void_p).value or 0
        for i in range(tables.len):
            entry = _abi.KindTable.from_address(first + i * tables.stride)
            if _text(entry.kind) == kind:
                return (entry.vtable, entry.vtable_size) if entry.vtable else None
        # A provider with no per-kind tables speaks its one `vtable` as
        # each kind it names.
        if kind in self.kinds and self._info.vtable:
            return self._info.vtable, self._info.vtable_size
        return None

    def __repr__(self) -> str:
        return f"<guatiao.host.ProviderView {self.key} {list(self.kinds)}>"


def _kind_name(kind: Any) -> str:
    return kind if isinstance(kind, str) else kinds.kind_of(kind).name


class HostServices:
    """A host's services over its `guatiao_host_info`, the pointer a
    library's entry point receives (`address`, an integer). `list` and
    `get` answer views pinned for as long as they live."""

    def __init__(self, address: int) -> None:
        if not address:
            raise NullArgument(int(_abi.Status.ERR_NULL), "the host passed no description of itself")
        info = _abi.HostInfo.from_address(address)
        if info.struct_size < ctypes.sizeof(_abi.HostInfo) or not info.services:
            raise NullArgument(int(_abi.Status.ERR_NULL), "the host offers no services")
        table = _abi.HostServices.from_address(info.services)
        if table.struct_size < ctypes.sizeof(_abi.HostServices):
            raise NullArgument(int(_abi.Status.ERR_NULL), "the host offers no services")
        self.address = address
        self._st = table
        self._pinned = bool(table.get_pinned and table.list_pinned and table.pin and table.unpin)
        if not self._pinned and not (table.get and table.list):
            raise NullArgument(int(_abi.Status.ERR_NULL), "the host offers no lookups")

    def _view(self, desc: Optional[int]) -> Optional[ProviderView]:
        """The view of an answer; one this build cannot read is given back
        (the hold made first is dropped with it)."""
        if not desc:
            return None
        hold = _Hold(self, desc)
        size = ctypes.c_uint32.from_address(desc).value
        if size < ctypes.sizeof(_abi.ProviderInfo):
            return None
        return ProviderView(self, desc, hold)

    def get(self, key: str) -> ProviderView:
        """The provider filed under `key`; `guatiao.NotFound` when nothing
        is."""
        st = self._st
        slot = st.get_pinned if self._pinned else st.get
        view, _buf = _make_str(key.encode("utf-8"))
        out = ctypes.c_void_p()
        status = slot(st.ctx, view, ctypes.byref(out))
        if status == _abi.Status.OK:
            found = self._view(out.value)
            if found is not None:
                return found
        elif status != _abi.Status.ERR_NOT_FOUND:
            raise_for_status(status, f"the host could not look up `{key}`")
        raise NotFound(int(_abi.Status.ERR_NOT_FOUND), f"no provider is filed under `{key}`")

    def list(self, kind: Any = "") -> "list[ProviderView]":
        """Every provider serving `kind` (a name or a kind class; every
        provider when empty), in the host's order, unavailable ones
        included: ask each and choose. An empty list when none does."""
        st = self._st
        slot = st.list_pinned if self._pinned else st.list
        name = _kind_name(kind) if kind else ""
        view, _buf = _make_str(name.encode("utf-8"))
        total = ctypes.c_size_t(0)
        raise_for_status(slot(st.ctx, view, None, 0, ctypes.byref(total)), "the host could not list")
        room = total.value
        found = (ctypes.c_void_p * max(room, 1))()
        written = ctypes.c_size_t(0)
        raise_for_status(slot(st.ctx, view, found, room, ctypes.byref(written)), "the host could not list")
        views = [self._view(found[i]) for i in range(min(written.value, room))]
        return [v for v in views if v is not None]

    def bind(self, view: ProviderView, kind: Any) -> Any:
        """`view` as `kind` (a kind class): the same proxy `Registry.bind`
        answers, whose methods call the provider's slots. It holds its own
        pin, so it outlives `view`. `guatiao.NotFound` when the provider
        serves no table of the kind; `guatiao.kinds.FloorMismatch` when
        the table is not the one the kind describes."""
        spec = kinds.kind_of(kind)
        table = view._table(spec.name)
        if table is None:
            raise NotFound(
                int(_abi.Status.ERR_NOT_FOUND), f"`{view.key}` serves no {spec.name} table"
            )
        if self._pinned:
            self._st.pin(self._st.ctx, view._desc)
        hold = _Hold(self, view._desc)
        remote = spec.bind(table[0], table[1], view._info.ctx)
        setattr(remote, "_hold", hold)
        return remote


# ---- which host answers a call --------------------------------------------


def _real(path: str) -> str:
    return os.path.normcase(os.path.realpath(path))


class _Scope:
    """The modules of one library, and the host that loaded it."""

    def __init__(self, address: int, roots: Sequence[str], loading: bool) -> None:
        self.address = address
        self.roots = [_real(r) for r in roots]
        self._namespaces: "list[Any]" = []
        self._ids: "set[int]" = set()
        # While the library's module is being imported, its namespaces do
        # not exist yet: the importing thread's code under `roots` is its.
        self._loading: Optional[int] = threading.get_ident() if loading else None
        self._services: Optional[HostServices] = None

    def owns(self, namespace: Any, file: Optional[str]) -> bool:
        if id(namespace) in self._ids:
            return True
        if self._loading == threading.get_ident() and file:
            real = _real(file)
            return any(real == r or real.startswith(r + os.sep) for r in self.roots)
        return False

    def services(self) -> HostServices:
        if self._services is None:
            self._services = HostServices(self.address)
        return self._services


def _registry() -> "tuple[Any, Any, Any]":
    """The list of scopes lives in this closure, not in a module attribute.
    That keeps it out of casual reach (`guatiao.host._scopes` does not
    exist); it is not a security boundary: every library shares one
    interpreter, and code in it can reach anything the process can."""
    lock = threading.Lock()
    held: "list[_Scope]" = []

    def attach(address: int, roots: Sequence[str] = (), *, loading: bool = False) -> Any:
        scope = _Scope(address, roots, loading)
        with lock:
            held.append(scope)
        return scope

    def detach(token: Any) -> None:
        with lock:
            if token in held:
                held.remove(token)

    def snapshot() -> "list[_Scope]":
        with lock:
            return list(held)

    return attach, detach, snapshot


_attach, _detach, _snapshot = _registry()
_lock = threading.Lock()


def attach(address: int, roots: Sequence[str] = (), *, loading: bool = False) -> Any:
    """Tells this module that a library is loaded by the host whose
    `guatiao_host_info` is at `address`: its modules are named by `adopt`.
    With `loading`, the calling thread's code under `roots` (files or
    directories) is the library's until `adopt`, which is how its module
    asks the host while it is being imported. Answers what `adopt` and
    `detach` take."""
    return _attach(address, roots, loading=loading)


def adopt(scope: Any, modules: Sequence[Any]) -> None:
    """Names the modules (or namespaces) of the library `scope` is."""
    with _lock:
        scope._namespaces = [getattr(m, "__dict__", m) for m in modules]
        scope._ids = {id(n) for n in scope._namespaces}
        scope._loading = None


def detach(token: Any) -> None:
    """Forgets what `attach` told, once the library is closed."""
    _detach(token)


def services() -> HostServices:
    """The services of the host that loaded the library whose code is
    calling: the nearest calling frame that belongs to one."""
    frame: Optional[types.FrameType] = sys._getframe(1)
    scopes: "list[_Scope]" = _snapshot()
    while frame is not None:
        namespace = frame.f_globals
        file = namespace.get("__file__")
        for scope in reversed(scopes):
            if scope.owns(namespace, file):
                return scope.services()
        frame = frame.f_back
    raise RuntimeError(
        "guatiao.host: no host loaded the code that is calling as a library"
    )


def providers(kind: Any = "") -> "list[ProviderView]":
    """Every provider the host has loaded that serves `kind` (a name or a
    kind class; all when empty), in its order, unavailable ones included.
    Empty when none does."""
    return services().list(kind)


def get(key: str) -> ProviderView:
    """The provider the host files under `key`; `guatiao.NotFound` when
    nothing is."""
    return services().get(key)


def bind(view: ProviderView, kind: Any) -> Any:
    """`view` called as `kind`, a kind class: see `HostServices.bind`."""
    return view._services.bind(view, kind)
