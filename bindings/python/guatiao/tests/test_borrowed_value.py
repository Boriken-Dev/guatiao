# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""`None` given for a value a slot borrows: a null value, and no value at
all where the slot is nullable, both ways round."""

from __future__ import annotations

import copy
import importlib.util
import sys
from typing import Any, Optional

import pytest

from guatiao import _lib

try:
    _lib.core()
except _lib.LibraryNotFound:
    pytest.skip("no guatiao library built", allow_module_level=True)

import native

from guatiao import NullArgument, Ref, Value, _abi, kinds  # noqa: E402
from guatiao.kinds import _serve  # noqa: E402
from guatiao.kinds.shapes import VALUE, nullable  # noqa: E402
from guatiao.registry import Registry  # noqa: E402

#: The keeper kind, as `examples/keeper_library` declares it: `keep` takes a
#: value, `keep_if` a value that may be none.
KEEPER = {
    "kinds": [
        {
            "name": "keeper",
            "floor_hash": 2387063185,
            "object": False,
            "doc": "Says which value it was lent for the call.",
            "slots": [
                {
                    "name": "keep",
                    "required": True,
                    "fallible": True,
                    "args": [{"name": "value", "type": "value", "pass": "borrowed"}],
                    "answer": {"type": "text"},
                    "doc": "What it was given, as text.",
                },
                {
                    "name": "keep_if",
                    "required": True,
                    "fallible": True,
                    "args": [{"name": "value", "type": "value", "pass": "borrowed", "nullable": True}],
                    "answer": {"type": "text"},
                    "doc": "What it was given, as text, or that it was given nothing.",
                },
            ],
        }
    ]
}


def _without(document: Any, *keys: str) -> Any:
    """`document` with `keys` left out of every kind and slot."""
    out = copy.deepcopy(document)
    for kind in out["kinds"]:
        for key in keys:
            kind.pop(key, None)
        for slot in kind["slots"]:
            for key in keys:
                slot.pop(key, None)
    return out


def _says(value: Ref) -> str:
    return f"{_abi.Tag(value.tag).name.lower()} {value.to_python()}"


class Says:
    def keep(self, value: Ref) -> str:
        return _says(value)

    def keep_if(self, value: Optional[Ref]) -> str:
        return "nothing" if value is None else _says(value)


def _served(kind: Any, target: Any = None) -> Any:
    raw = _serve.serve(kind, target if target is not None else Says())
    return raw, kind.bind(raw.table, raw.size, raw.ctx)


@pytest.fixture()
def keeper():
    kind = kinds.kinds_of(KEEPER)["keeper"]
    raw, remote = _served(kind)
    try:
        yield remote
    finally:
        _serve.release(raw.ctx)


def test_none_is_a_null_value_where_the_slot_takes_a_value(keeper):
    assert keeper.keep(None) == "null None"
    assert keeper.keep(3) == "number 3"


def test_none_is_no_value_where_the_slot_is_nullable(keeper):
    assert keeper.keep_if(None) == "nothing"
    assert keeper.keep_if(3) == "number 3"
    with Value.null() as none:
        assert keeper.keep_if(none) == "null None"


def test_a_null_pointer_for_a_slot_that_is_not_nullable_is_refused():
    # A caller whose `keep` is nullable sends a null pointer for `None`;
    # a provider whose `keep` is not refuses it.
    loose = copy.deepcopy(KEEPER)
    loose["kinds"][0]["slots"][0]["args"][0]["nullable"] = True
    strict = kinds.kinds_of(KEEPER)["keeper"]
    caller = kinds.kinds_of(loose)["keeper"]
    raw = _serve.serve(strict, Says())
    try:
        remote = caller.bind(raw.table, raw.size, raw.ctx)
        with pytest.raises(NullArgument, match="argument is null"):
            remote.keep(None)
    finally:
        _serve.release(raw.ctx)


def test_the_flag_is_read_written_and_annotated(tmp_path):
    kind = kinds.kinds_of(KEEPER)["keeper"]
    assert [m.args[0] for m in kind.methods] == [VALUE, nullable(VALUE)]
    assert kinds.describe_kinds(kind) == _without(KEEPER, "doc")
    text = kinds.generate(KEEPER, source="keeper.kinds.json")
    assert "def keep(self, value: Ref) -> str:" in text
    assert "def keep_if(self, value: Optional[Ref]) -> str:" in text
    module = tmp_path / "keeper_kind.py"
    module.write_text(text, encoding="utf-8")
    spec = importlib.util.spec_from_file_location("keeper_kind", module)
    assert spec is not None and spec.loader is not None
    written = importlib.util.module_from_spec(spec)
    sys.modules["keeper_kind"] = written
    try:
        spec.loader.exec_module(written)
        # The class's `Optional[Ref]` is the nullable argument it was written from.
        assert kinds.describe_kinds(written.Keeper) == KEEPER
        raw, remote = _served(written.Keeper.kind)
        try:
            assert (remote.keep(None), remote.keep_if(None)) == ("null None", "nothing")
        finally:
            _serve.release(raw.ctx)
    finally:
        del sys.modules["keeper_kind"]


@pytest.fixture()
def rust_keeper():
    with Registry("py-keeper", "0.1") as registry:
        registry.scan_dir(native.library_dir(), rules="kind=keeper")
        if not registry.providers("keeper"):
            pytest.skip("keeper_library is not built")
        yield registry


def test_a_rust_option_reads_none_as_none(rust_keeper):
    carried = rust_keeper.kind_descriptions("keeper_library_keeps")
    # The same slots; the hash is the one the library carries.
    assert _without(carried, "floor_hash") == _without(KEEPER, "floor_hash")
    keeper = rust_keeper.bind("keeper_library_keeps", kinds.kinds_of(carried)["keeper"])
    assert keeper.keep(None) == "none"
    assert keeper.keep(7) == "number 7"
    assert keeper.keep_if(None) == "nothing"
    assert keeper.keep_if(7) == "number 7"
    with Value.null() as none:
        assert keeper.keep_if(none) == "null"
