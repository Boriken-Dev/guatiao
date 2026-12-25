# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""Shelves written in Python against the shelf kind after it grew:
`Pantry` writes every slot, `Plain` leaves `capacity` unwritten. Each
packs through `put_many` where the basket it is handed offers it."""

from __future__ import annotations

from typing import Any

from guatiao import provide
from shelf_kind import Shelf

__version__ = "1.0.0"
__all__ = ["Pantry", "Plain"]

ITEMS = ("apple", "pear", "fig")


class Plain(provide.Provider, Shelf):
    def count(self) -> int:
        return len(ITEMS)

    def pack(self, basket: Any) -> int:
        with basket:
            many = basket.has("put_many")
            for item in ITEMS:
                if many:
                    basket.put_many(item, 2)
                else:
                    basket.put(item)
                    basket.put(item)
        return 2 * len(ITEMS)


class Pantry(Plain):
    def capacity(self) -> int:
        return 12
