# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""Where a value's secrets stand: the shared vectors every language runs, and
what the answer shows."""

from __future__ import annotations

import json
from pathlib import Path

import pytest

from counting import Counting
from guatiao import SecretPlace, Value, WrongKind, redact, secret_places

VECTORS = (
    Path(__file__).resolve().parents[4]
    / "crates" / "guatiao" / "tests" / "vectors" / "secret_places.json"
)
CASES = json.loads(VECTORS.read_text(encoding="utf-8"))["cases"]


def places(listed):
    return [SecretPlace(item["key"], item["declared"]) for item in listed]


def test_the_file_holds_cases():
    assert len(CASES) > 0


@pytest.mark.parametrize("case", CASES, ids=lambda case: case["name"])
def test_every_vector(case):
    found = secret_places(case["schema"], case["value"])
    assert found == places(case["places"])
    with redact(case["schema"], case["value"], case["placeholder"]) as hidden:
        assert hidden.to_python() == case["redacted"]
    # No value is in the answer; every secret of the file starts so.
    assert "s3cret" not in f"{found!r} {found}"


def test_a_place_is_a_path_and_a_flag():
    schema = {
        "type": "object",
        "properties": {"password": {"type": "string", "x-sensitive": True}},
    }
    with Value({"password": "s3cret-1", "extra": 1}) as value:
        found = secret_places(schema, value)
    assert found == [SecretPlace("password", True), SecretPlace("extra", False)]
    assert found[0].key == "password"
    assert found[1].declared is False


def test_a_schema_that_is_no_map_is_refused():
    with pytest.raises(WrongKind):
        secret_places(5, {})


def test_every_block_is_freed():
    counting = Counting()
    for case in CASES:
        found = secret_places(case["schema"], case["value"], alloc=counting.alloc)
        assert found == places(case["places"])
        assert counting.live == 0, case["name"]
