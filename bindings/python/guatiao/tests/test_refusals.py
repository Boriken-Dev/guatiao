# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""The map `guatiao_schema_validate` writes for a refused value, against
the shared vectors every implementation reads: `key`, `expected`, and the
`keyword` that refused with its `limit`."""

from __future__ import annotations

import ctypes
import json
from pathlib import Path

import pytest

from guatiao import Value, _abi, _lib

_CASES = json.loads(
    (
        Path(__file__).resolve().parents[4]
        / "crates"
        / "guatiao"
        / "tests"
        / "vectors"
        / "refusals.json"
    ).read_text(encoding="utf-8")
)["cases"]

_OK, _BAD_VALUE = 0, int(_abi.Status.ERR_BAD_VALUE)


def _refusal(schema, value):
    lib = _lib.core()
    with Value(schema) as s, Value(value) as v:
        out = _abi.Value()
        status = lib.guatiao_schema_validate(
            ctypes.byref(s._raw),
            ctypes.byref(v._raw),
            ctypes.byref(lib.alloc),
            ctypes.byref(out),
        )
        if status == _OK:
            return None
        assert status == _BAD_VALUE
        with Value(_raw=out, alloc=lib.alloc) as detail:
            return detail.to_python()


def test_the_vectors_are_read():
    assert len(_CASES) >= 30


@pytest.mark.parametrize("case", _CASES, ids=[c["name"] for c in _CASES])
def test_every_vector(case):
    got = _refusal(case["schema"], case["value"])
    if case["refusal"] is None:
        assert got is None
        return
    assert got.pop("message")
    assert got == case["refusal"]
