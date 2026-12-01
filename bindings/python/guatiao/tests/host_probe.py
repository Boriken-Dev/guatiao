# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""A library whose slots ask their host for providers: the greeters the
host has loaded, found by kind or by key, bound and called."""

from __future__ import annotations

from typing import Protocol

from greeter_kind import Greeter

from guatiao import NotFound, host, provide
from guatiao.kinds import I64, KindProtocol, fallible, required

__version__ = "1.0.0"
__all__ = ["Asker"]

#: What the library saw while its module loaded: a lookup at load time sees
#: only the libraries registered before it.
SEEN_AT_LOAD: "list[str]" = []


class Relay(KindProtocol, Protocol, kind="relay", floor_hash=770011):
    """Asks the host."""

    @required
    @fallible
    def greet_through(self, name: str) -> str:
        """The first available greeter's greeting for `name`."""

    @required
    def count(self, kind: str) -> I64:
        """How many providers of `kind` the host lists."""

    @required
    def knows(self, key: str) -> bool:
        """Whether the host files a provider under `key`."""

    @required
    @fallible
    def keys(self, kind: str) -> str:
        """The keys of the providers of `kind`, comma separated."""

    @required
    @fallible
    def must_get(self, key: str) -> str:
        """The provider filed under `key`: refused (`NotFound`) when none."""


class Asker(provide.Provider, Relay):
    def greet_through(self, name: str) -> str:
        for view in host.providers(Greeter):
            if view.available():
                with host.bind(view, Greeter).greet(name) as answer:
                    return str(answer.to_python()["greeting"])
        raise NotFound("no greeter is available")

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
