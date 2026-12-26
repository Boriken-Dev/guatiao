# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""A stored secret does not follow a changed destination: the shared vectors
every language runs, and what a refusal says."""

from __future__ import annotations

import json
import pickle
import traceback
from pathlib import Path

import pytest

from counting import Counting
from guatiao import (
    BadValue, Bound, SecretsRefused, Value, WrongKind, destinations_changed, unredact,
)

VECTORS = (
    Path(__file__).resolve().parents[4]
    / "crates" / "guatiao" / "tests" / "vectors" / "destinations.json"
)
CASES = json.loads(VECTORS.read_text(encoding="utf-8"))["cases"]
REFUSED = [case for case in CASES if "refused" in case]


def bounds(listed):
    return [Bound(item["key"], item.get("by")) for item in listed]


def given(case):
    return case["schema"], case["submitted"], case["stored"], case["placeholder"]


def test_the_file_holds_cases():
    assert len(CASES) > 0
    assert len(REFUSED) > 0


@pytest.mark.parametrize("case", CASES, ids=lambda case: case["name"])
def test_every_vector(case):
    assert destinations_changed(*given(case)) == bounds(case["changed"])
    if "refused" in case:
        with pytest.raises(SecretsRefused) as excinfo:
            unredact(*given(case))
        assert excinfo.value.refused == bounds(case["refused"])
    else:
        with unredact(*given(case)) as value:
            assert value.to_python() == case["value"]


@pytest.mark.parametrize("case", REFUSED, ids=lambda case: case["name"])
def test_no_refusal_shows_a_secret(case):
    with pytest.raises(SecretsRefused) as excinfo:
        unredact(*given(case))
    error = excinfo.value
    shown = "".join(traceback.format_exception_only(type(error), error))
    shown += f"{error} {error!r} {error.refused!r} {destinations_changed(*given(case))!r}"
    # Every secret of the file starts so.
    assert "s3cret" not in shown
    for bound in error.refused:
        assert bound.key in str(error)


def test_a_refusal_is_a_bad_value_and_pickles():
    error = SecretsRefused([Bound("server.password", "server.host"), Bound("token")])
    assert isinstance(error, BadValue)
    assert error.status == BadValue.STATUS
    assert error.message == (
        "these secrets have to be typed again: 'server.password' ('server.host' changed), "
        "'token' (nothing is stored for it)"
    )
    copy = pickle.loads(pickle.dumps(error))
    assert copy.refused == error.refused
    assert str(copy) == str(error)


def test_another_failure_is_no_refusal():
    # Nested past the walk's bound, a position the schema does describe.
    deep: object = "x"
    schema: object = {"type": "string"}
    for _ in range(200):
        deep = [deep]
        schema = {"type": "array", "items": schema}
    with pytest.raises(BadValue) as excinfo:
        unredact(schema, deep, deep)
    assert not isinstance(excinfo.value, SecretsRefused)
    with pytest.raises(WrongKind):
        unredact(5, {}, {})
    with pytest.raises(WrongKind):
        destinations_changed(5, {}, {})


def test_every_block_is_freed():
    counting = Counting()
    for case in CASES:
        destinations_changed(*given(case), alloc=counting.alloc)
        if "refused" in case:
            with pytest.raises(SecretsRefused):
                unredact(*given(case), alloc=counting.alloc)
        else:
            unredact(*given(case), alloc=counting.alloc).close()
        assert counting.live == 0, case["name"]


def test_values_are_taken_as_they_are():
    case = REFUSED[0]
    with Value(case["schema"]) as schema, Value({"form": case["submitted"]}) as doc:
        with pytest.raises(SecretsRefused):
            unredact(schema, doc.as_map()["form"], case["stored"], case["placeholder"])
