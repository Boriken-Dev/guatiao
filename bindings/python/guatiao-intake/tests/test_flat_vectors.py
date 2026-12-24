# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""The flat store against the shared vectors every implementation reads
(`crates/guatiao-intake/tests/vectors/flat.json`)."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest

import guatiao_intake as intake
from guatiao import LibraryNotFound, Value, WrongKind

try:
    intake.library()
except LibraryNotFound:
    pytest.skip("no guatiao_intake library built", allow_module_level=True)

_DOC = json.loads(
    (
        Path(__file__).resolve().parents[4]
        / "crates"
        / "guatiao-intake"
        / "tests"
        / "vectors"
        / "flat.json"
    ).read_text(encoding="utf-8")
)


def build(tree: list[Any]) -> Value:
    """The value a vector tree names."""
    tag, *rest = tree
    if tag == "absent":
        return Value.absent()
    if tag == "null":
        return Value.null()
    if tag == "bool":
        return Value.bool(rest[0])
    if tag == "number":
        return Value.number(rest[0])
    if tag == "string":
        return Value.string(rest[0])
    if tag == "bytes":
        return Value.bytes_(bytes.fromhex(rest[0]))
    if tag == "list":
        value = Value.list()
        for item in rest[0]:
            with build(item) as child:
                value.as_list().append(child)
        return value
    value = Value.map()
    for key, item in rest[0]:
        with build(item) as child:
            value.as_map()[key] = child
    return value


def _ids(cases: list[dict[str, Any]]) -> list[str]:
    return [c["name"] for c in cases]


def test_every_list_of_vectors_is_read():
    for form in ("cases", "reads", "refused", "texts"):
        assert len(_DOC[form]) >= 5, form


@pytest.mark.parametrize("case", _DOC["cases"], ids=_ids(_DOC["cases"]))
def test_flatten_writes_the_store_and_unflatten_reads_the_tree_back(case):
    with Value.from_python(case["schema"]) as schema, build(case["tree"]) as value:
        assert intake.flatten(schema, case["key"], value) == case["store"]
        back = intake.unflatten(schema, case["key"], case["store"])
        assert back is not None
        with back:
            assert str(back) == str(value)
        assert intake.validate_texts(schema, case["store"]) is None


@pytest.mark.parametrize("case", _DOC["reads"], ids=_ids(_DOC["reads"]))
def test_unflatten_reads_what_a_store_holds(case):
    with Value.from_python(case["schema"]) as schema:
        back = intake.unflatten(schema, case["key"], case["store"])
        if case["tree"] is None:
            assert back is None
            return
        assert back is not None
        with back, build(case["tree"]) as expected:
            assert str(back) == str(expected)


@pytest.mark.parametrize("case", _DOC["refused"], ids=_ids(_DOC["refused"]))
def test_flatten_refuses_what_has_no_spelling(case):
    with Value.from_python(case["schema"]) as schema, build(case["tree"]) as value:
        with pytest.raises(WrongKind):
            intake.flatten(schema, case["key"], value)


@pytest.mark.parametrize("case", _DOC["texts"], ids=_ids(_DOC["texts"]))
def test_validate_texts_names_the_entry_it_refuses(case):
    with Value.from_python(case["schema"]) as schema:
        answer = intake.validate_texts(schema, case["store"])
        if case["error"] is None or "key" not in case["error"]:
            assert answer is None
        else:
            assert answer is not None
            assert answer["key"] == case["error"]["key"]
            assert "message" in answer


def test_validate_texts_takes_a_value_and_refuses_what_is_not_a_text_store():
    with Value.from_python(
        {"type": "object", "properties": {"port": {"type": "integer"}}}
    ) as schema:
        with Value.from_python({"port": "80"}) as store:
            assert intake.validate_texts(schema, store) is None
        with Value.from_python({"port": 80}) as numbers:
            with pytest.raises(TypeError):
                intake.validate_texts(schema, numbers)
        with pytest.raises(TypeError):
            intake.validate_texts(schema, {"port": 80})
        with pytest.raises(TypeError):
            intake.validate_texts(schema, ["port"])  # type: ignore[arg-type]


def test_validate_texts_names_the_keyword_that_refused():
    with Value.from_python(
        {
            "type": "object",
            "properties": {"port": {"type": "integer", "minimum": 10, "maximum": 20}},
            "required": ["port"],
        }
    ) as schema:
        below = intake.validate_texts(schema, {"port": "5"})
        assert (below["key"], below["keyword"], below["limit"]) == (
            "port",
            "minimum",
            10,
        )
        above = intake.validate_texts(schema, {"port": "25"})
        assert (above["keyword"], above["limit"]) == ("maximum", 20)
        missing = intake.validate_texts(schema, {})
        assert (missing["keyword"], missing["limit"]) == ("required", "port")
        for answer in (below, above, missing):
            assert "5" not in answer["expected"] and "25" not in answer["message"]
