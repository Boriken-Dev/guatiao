# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""ctypes bindings over the guatiao C ABI.

Importing this package never touches a native library: every native call
is resolved lazily, on first use, so a consumer that only needs the
constants or wants to catch ``LibraryNotFound`` itself can import freely.
"""

from __future__ import annotations

from .errors import (
    AllocFailed,
    BadValue,
    Bound,
    Busy,
    CheckRefused,
    Gone,
    GuatiaoError,
    Internal,
    NotFound,
    NullArgument,
    SecretPlace,
    SecretsRefused,
    Unparsed,
    Unsupported,
    WrongKind,
)
from ._lib import LibraryNotFound, MissingSymbol, use_library
from .registry import Allowance, Checked, ImportSearch, Instance, Placement, Registry, Role
from .schema import destinations_changed, differences, redact, secret_places, unredact
from .value import ABSENT, List, Map, Ref, Value, wiping_alloc
from . import wire

__version__ = "0.0.0a1"

__all__ = [
    "__version__",
    "ABSENT",
    "Value",
    "Ref",
    "Map",
    "List",
    "Registry",
    "ImportSearch",
    "Placement",
    "Role",
    "Allowance",
    "Checked",
    "Instance",
    "Bound",
    "SecretPlace",
    "destinations_changed",
    "differences",
    "redact",
    "secret_places",
    "unredact",
    "wiping_alloc",
    "wire",
    "GuatiaoError",
    "BadValue",
    "SecretsRefused",
    "Unparsed",
    "AllocFailed",
    "WrongKind",
    "NotFound",
    "NullArgument",
    "Gone",
    "Unsupported",
    "Busy",
    "CheckRefused",
    "Internal",
    "LibraryNotFound",
    "MissingSymbol",
    "use_library",
]
