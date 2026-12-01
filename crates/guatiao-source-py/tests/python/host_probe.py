# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""A library whose slots ask the host that loaded it for providers: the
kinds declared here hash as `tests/host_services.rs` declares them."""

from __future__ import annotations

from typing import Protocol

from guatiao import NotFound, host, provide
from guatiao.kinds import I64, KindProtocol, fallible, required

__version__ = "0.1.0"
__all__ = ["Asker"]


class Echoer(KindProtocol, Protocol, kind="echoer"):
    """Echoes text; served by the host."""

    @required
    def echo(self, text: str) -> str: ...


class Relay(KindProtocol, Protocol, kind="relay"):
    """Asks the host."""

    @required
    @fallible
    def relay(self, text: str) -> str: ...

    @required
    def count(self, kind: str) -> I64: ...

    @required
    def knows(self, key: str) -> bool: ...

    @required
    @fallible
    def keys(self, kind: str) -> str: ...

    @required
    @fallible
    def must_get(self, key: str) -> str: ...

    @required
    def seen_at_load(self) -> I64: ...


# What the host listed while this module loaded: a lookup then sees only
# the libraries registered before this one.
SEEN_AT_LOAD = len(host.providers("echoer"))


class Asker(provide.Provider, Relay):
    def relay(self, text: str) -> str:
        for view in host.providers(Echoer):
            if view.available():
                return str(host.bind(view, Echoer).echo(text))
        raise NotFound("no echoer is available")

    def count(self, kind: str) -> int:
        return len(host.providers(kind))

    def knows(self, key: str) -> bool:
        try:
            host.get(key)
        except NotFound:
            return False
        return True

    def keys(self, kind: str) -> str:
        return ",".join(view.key for view in host.providers(kind))

    def must_get(self, key: str) -> str:
        return host.get(key).key

    def seen_at_load(self) -> int:
        return SEEN_AT_LOAD
