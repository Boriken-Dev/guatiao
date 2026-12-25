# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""A shelf written in Python against the shelf kind as it was born: its
`capacity` is no slot of that kind and is never served."""

from __future__ import annotations

from typing import Any

from guatiao import provide
from shelf_kind_born import Shelf

__version__ = "1.0.0"
__all__ = ["Pantry"]

ITEMS = ("apple", "pear", "fig")


class Pantry(provide.Provider, Shelf):
    def count(self) -> int:
        return len(ITEMS)

    def pack(self, basket: Any) -> int:
        with basket:
            for item in ITEMS:
                basket.put(item)
                basket.put(item)
        return 2 * len(ITEMS)

    def capacity(self) -> int:
        return 12
