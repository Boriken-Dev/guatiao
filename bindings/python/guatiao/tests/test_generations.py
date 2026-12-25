# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""A kind that grew: its description read and written, the shared vectors,
every case of reading a table, and the shelf kind served and called across
both of its generations, from Python and from Rust, both ways round."""

from __future__ import annotations

import copy
import ctypes
import importlib.util
import json
import re
import sys
import types
from typing import Any

import pytest

from guatiao import _lib

try:
    _lib.core()
except _lib.LibraryNotFound:
    pytest.skip("no guatiao library built", allow_module_level=True)

import native

from guatiao import BadValue, Unsupported, _abi, kinds, provide  # noqa: E402
from guatiao.kinds import U64, FloorMismatch, KindProtocol, _description, _serve, since  # noqa: E402
from guatiao.kinds._shapes import _make_local, binding_alloc  # noqa: E402
from guatiao.registry import Registry  # noqa: E402
from guatiao.value import Value, _make_str  # noqa: E402

_TARGET_DEBUG = native.library_dir()
_VECTORS = json.loads(
    (native.REPO / "crates" / "guatiao-derive" / "tests" / "vectors" / "floor_hash.json").read_text(encoding="utf-8")
)
_GROWN = native.REPO / "examples" / "shelf_kind" / "include" / "shelf_kind.kinds.json"
_BORN = native.REPO / "examples" / "shelf_kind" / "born" / "include" / "shelf_kind.kinds.json"
_ITEMS = ("apple", "pear", "fig")


def _document(path: Any) -> "dict[str, Any]":
    return json.loads(path.read_text(encoding="utf-8"))


def _without_docs(document: "dict[str, Any]") -> "dict[str, Any]":
    out = copy.deepcopy(document)
    for kind in out["kinds"]:
        kind.pop("doc", None)
        for slot in kind["slots"]:
            slot.pop("doc", None)
    return out


def _written(tmp_path: Any, name: str, path: Any) -> types.ModuleType:
    """The module `python -m guatiao.kinds` writes from the document at
    `path`, imported under `name`."""
    module = tmp_path / f"{name}.py"
    module.write_text(kinds.generate(_document(path), source=path.name), encoding="utf-8")
    spec = importlib.util.spec_from_file_location(name, module)
    assert spec is not None and spec.loader is not None
    written = importlib.util.module_from_spec(spec)
    sys.modules[name] = written
    spec.loader.exec_module(written)
    return written


@pytest.fixture(scope="module")
def grown(tmp_path_factory: Any) -> Any:
    yield _written(tmp_path_factory.mktemp("grown"), "shelf_kind_grown", _GROWN)
    del sys.modules["shelf_kind_grown"]


@pytest.fixture(scope="module")
def born(tmp_path_factory: Any) -> Any:
    yield _written(tmp_path_factory.mktemp("born"), "shelf_kind_born", _BORN)
    del sys.modules["shelf_kind_born"]


# ---- the description --------------------------------------------------------


def test_the_hash_of_each_generation_is_the_one_rust_gives_the_shared_vectors():
    vectors = _VECTORS["generations"]
    assert len(vectors) >= 2 and any(v["object"] for v in vectors)
    for v in vectors:
        assert _description.floor_hash_of(v["object"], v["slots"]) == v["floor_hash"], v["name"]
        assert _description.generation_hashes_of(v["object"], v["slots"]) == v["generations"], v["name"]
        document = {
            "kinds": [
                {
                    "name": v["name"],
                    "floor_hash": v["floor_hash"],
                    "generations": v["generations"],
                    "object": v["object"],
                    "slots": v["slots"],
                }
            ]
        }
        kind = kinds.kinds_of(document)[v["name"]]
        assert kind.generations == tuple(v["generations"])
        assert [m.since for m in kind.methods] == [s.get("since", 0) for s in v["slots"]]
        assert kinds.describe_kinds(kind) == document, "read and written back as it was"


def test_what_the_shared_vectors_refuse_is_refused_by_the_reader_and_the_library():
    refused = _VECTORS["generations_refused"]
    assert len(refused) >= 3
    for v in refused:
        why = re.escape(v["why"])
        document = {"kinds": [{"name": v["name"], "floor_hash": 1, "object": v["object"], "slots": v["slots"]}]}
        with pytest.raises(TypeError, match=why):
            kinds.kinds_of(document)
        with pytest.raises(BadValue, match=why):
            _description.generation_hashes_of(v["object"], v["slots"])


def _shelf_document() -> "dict[str, Any]":
    """The grown document, its first kind the shelf."""
    document = _document(_GROWN)
    assert document["kinds"][0]["name"] == "shelf"
    return document


def test_generations_of_another_length_than_the_slots_reach_are_refused():
    document = _shelf_document()
    document["kinds"][0]["generations"] = []
    with pytest.raises(TypeError, match="the slots reach generation 1, and the kind holds 0 generation hashes"):
        kinds.kinds_of(document)
    del document["kinds"][0]["generations"]
    with pytest.raises(TypeError, match="the slots reach generation 1, and the kind holds 0 generation hashes"):
        kinds.kinds_of(document)
    document["kinds"][0]["generations"] = [1, 2]
    with pytest.raises(TypeError, match="the slots reach generation 1, and the kind holds 2 generation hashes"):
        kinds.kinds_of(document)
    del document["kinds"][0]["slots"][2]["since"]
    document["kinds"][0]["generations"] = [1]
    with pytest.raises(TypeError, match="no slot says `since`: a kind that never grew has no `generations`"):
        kinds.kinds_of(document)


def test_a_since_of_0_is_refused_in_a_document_and_in_a_class():
    document = _shelf_document()
    document["kinds"][0]["slots"][2]["since"] = 0
    with pytest.raises(TypeError, match="since is 0: a slot the kind was born with says no `since`"):
        kinds.kinds_of(document)
    with pytest.raises(TypeError, match="a generation is numbered from 1"):
        since(0)


def test_a_kind_class_marks_a_later_slot_and_the_library_hashes_it():
    class Tray(KindProtocol, kind="tray"):
        def count(self) -> U64: ...

        @since(1)
        def capacity(self) -> U64: ...

    slots = [
        {"name": "count", "required": True, "fallible": False, "args": [], "answer": {"type": "u64"}},
        {"name": "capacity", "required": False, "fallible": False, "since": 1, "args": [], "answer": {"type": "u64"}},
    ]
    assert Tray.kind.generations == tuple(_description.generation_hashes_of(False, slots)) != ()
    assert [m.since for m in Tray.kind.methods] == [0, 1]
    assert Tray.kind.words[0][0] == "tray_generation_1"


def test_a_later_slot_marked_required_is_refused_with_words():
    with pytest.raises((TypeError, BadValue), match="a slot added after a kind was born may be absent"):

        class Late(KindProtocol, kind="late", is_object=True):
            def a(self) -> U64: ...

            @since(1)
            @kinds.required
            def b(self) -> U64: ...

        Late.kind.methods


def test_the_written_module_marks_each_later_slot_and_describes_as_the_document(grown, born):
    text = kinds.generate(_document(_GROWN))
    assert "generations=(2999282920,)" in text and "    @since(1)\n" in text
    assert "from guatiao.kinds import" in text and "since" in text.split("from guatiao.kinds import", 1)[1].split("\n")[0]
    assert _without_docs(kinds.describe_kinds(grown.Shelf)) == _without_docs(_document(_GROWN))
    assert _without_docs(kinds.describe_kinds(born.Shelf)) == _without_docs(_document(_BORN))
    assert "since" not in kinds.generate(_document(_BORN)), "a kind that never grew is written as it was"


# ---- reading a table --------------------------------------------------------


class _Full:
    def count(self) -> int:
        return 3

    def pack(self, basket: Any) -> int:
        basket.destroy()
        return 0

    def capacity(self) -> int:
        return 12


def _table_bytes(kind: Any, cls: type, extra: int = 0) -> Any:
    """A copy of the table this binding serves `kind` with through `cls`,
    `extra` zero bytes longer, its header saying so."""
    table = _serve.table_for(kind, cls)
    size = ctypes.sizeof(table) + extra
    buffer = (ctypes.c_uint8 * size)()
    ctypes.memmove(buffer, ctypes.addressof(table), ctypes.sizeof(table))
    ctypes.cast(buffer, ctypes.POINTER(_abi.KindHeader)).contents.struct_size = size
    return buffer


def _word(buffer: Any, at: int) -> Any:
    return ctypes.c_size_t.from_address(ctypes.addressof(buffer) + at)


def test_a_table_of_every_generation_is_taken_with_its_words(grown):
    kind = grown.Shelf.kind
    buffer = _table_bytes(kind, _Full)
    (field, at, hash_) = kind.words[0]
    assert _word(buffer, at).value == hash_ == 2999282920, "the table built here holds the word"
    remote = kind.bind(ctypes.addressof(buffer), len(buffer), None)
    assert remote.generations == 2 and remote.has("capacity")


def test_a_table_ending_before_a_generation_lacks_its_slots(grown):
    kind = grown.Shelf.kind
    buffer = _table_bytes(kind, _Full)
    ctypes.cast(buffer, ctypes.POINTER(_abi.KindHeader)).contents.struct_size = kind.floor
    remote = kind.bind(ctypes.addressof(buffer), len(buffer), None)
    assert remote.generations == 1 and remote.has("count") and not remote.has("capacity")
    with pytest.raises(Unsupported, match="has no `capacity`"):
        remote.capacity()


def test_a_word_of_0_beside_null_slots_is_a_generation_not_offered(grown):
    kind = grown.Shelf.kind
    buffer = _table_bytes(kind, _Full)
    at = kind.words[0][1]
    _word(buffer, at).value = 0
    _word(buffer, at + ctypes.sizeof(ctypes.c_void_p)).value = 0
    remote = kind.bind(ctypes.addressof(buffer), len(buffer), None)
    assert remote.generations == 1 and not remote.has("capacity")


def test_a_word_of_0_beside_a_filled_slot_is_refused_naming_the_generation(grown):
    kind = grown.Shelf.kind
    buffer = _table_bytes(kind, _Full)
    _word(buffer, kind.words[0][1]).value = 0
    with pytest.raises(FloorMismatch, match="generation 1 of `shelf` fills a slot and its hash word is 0"):
        kind.bind(ctypes.addressof(buffer), len(buffer), None)


def test_a_word_holding_another_hash_is_refused_naming_the_generation(grown):
    kind = grown.Shelf.kind
    buffer = _table_bytes(kind, _Full)
    _word(buffer, kind.words[0][1]).value = 7
    with pytest.raises(FloorMismatch, match="generation 1 of `shelf` was built from another declaration"):
        kind.bind(ctypes.addressof(buffer), len(buffer), None)


def test_a_size_ending_inside_a_generation_is_refused_naming_the_sizes(grown):
    kind = grown.Shelf.kind
    buffer = _table_bytes(kind, _Full)
    inside = kind.floor + ctypes.sizeof(ctypes.c_void_p)
    with pytest.raises(FloorMismatch, match=f"is {inside} bytes, which is where no generation of the kind ends"):
        kind.bind(ctypes.addressof(buffer), inside, None)


def test_a_newer_table_is_taken_and_nothing_past_this_sides_generations_is_read(grown, born):
    # Generation 2's word and slot, past what this side knows: whatever they
    # hold, nothing reads them.
    kind = grown.Shelf.kind
    word = ctypes.sizeof(ctypes.c_void_p)
    buffer = _table_bytes(kind, _Full, extra=2 * word)
    _word(buffer, kind.whole).value = 0xDEAD
    _word(buffer, kind.whole + word).value = 1
    ctx = _serve.hold(_Full())
    try:
        remote = kind.bind(ctypes.addressof(buffer), len(buffer), ctx)
        assert remote.generations == 2 and remote.capacity() == 12
        older = born.Shelf.kind.bind(ctypes.addressof(buffer), len(buffer), ctx)
        assert older.generations == 1 and older.count() == 3
        assert not hasattr(older, "capacity"), "a slot past the reader's own is no method of its"
    finally:
        _serve.release(ctx)


def test_a_slot_left_null_in_a_generation_offered_is_absent(grown):
    class CountsOnly:
        def count(self) -> int:
            return 3

        def pack(self, basket: Any) -> int:
            return 0

    kind = grown.Shelf.kind
    buffer = _table_bytes(kind, CountsOnly)
    assert _word(buffer, kind.words[0][1]).value == kind.generations[0], "every word filled"
    remote = kind.bind(ctypes.addressof(buffer), len(buffer), None)
    assert remote.generations == 2 and not remote.has("capacity")
    with pytest.raises(Unsupported):
        remote.capacity()


def test_a_kind_that_never_grew_is_served_as_it_was(born):
    kind = born.Shelf.kind
    assert kind.words == () and kind.floor == kind.whole == ctypes.sizeof(_serve.table_for(kind, _Full))


# ---- a host at each generation over a library at each -----------------------


class Recording:
    """A basket the host hands over: `put_many` too unless `put_only`."""

    def __init__(self) -> None:
        self.told: "list[str]" = []

    def put(self, item: str) -> None:
        self.told.append(item)


class RecordingMany(Recording):
    def put_many(self, item: str, times: int) -> None:
        self.told.append(f"{item}*{times}")


_LIBRARIES = {"grown": "shelf_library_pantry", "born": "shelf_library_born_pantry"}


@pytest.fixture()
def shelves():
    with Registry("py-generations", "0.1") as registry:
        registry.scan_dir(_TARGET_DEBUG, rules="kind=shelf")
        yield registry


def test_a_host_after_the_kind_grew_over_a_library_after_it(shelves, grown):
    shelf = shelves.bind(_LIBRARIES["grown"], grown.Shelf)
    assert shelf.generations == 2 and shelf.has("capacity") and shelf.capacity() == 12
    basket = RecordingMany()
    assert shelf.pack(basket) == 6
    assert basket.told == [f"{i}*2" for i in _ITEMS]


def test_a_host_after_the_kind_grew_over_a_library_before_it(shelves, grown):
    shelf = shelves.bind(_LIBRARIES["born"], grown.Shelf)
    assert shelf.generations == 1 and not shelf.has("capacity")
    with pytest.raises(Unsupported, match="has no `capacity`"):
        shelf.capacity()
    basket = RecordingMany()
    assert shelf.pack(basket) == 6
    assert basket.told == [i for i in _ITEMS for _ in range(2)], "the older library knows `put` alone"


def test_a_host_before_the_kind_grew_over_a_library_after_it(shelves, born):
    shelf = shelves.bind(_LIBRARIES["grown"], born.Shelf)
    assert shelf.generations == 1 and shelf.count() == 3
    basket = Recording()
    assert shelf.pack(basket) == 6
    # The library's `put_many` finds the basket lacking it and runs its
    # default body, through `put`.
    assert basket.told == [i for i in _ITEMS for _ in range(2)]


def test_a_host_before_the_kind_grew_over_a_library_before_it(shelves, born):
    shelf = shelves.bind(_LIBRARIES["born"], born.Shelf)
    assert shelf.generations == 1 and shelf.count() == 3
    basket = Recording()
    assert shelf.pack(basket) == 6
    assert basket.told == [i for i in _ITEMS for _ in range(2)]


def test_a_basket_of_the_grown_kind_without_put_many_offers_generation_1_with_a_null_slot(shelves, grown):
    shelf = shelves.bind(_LIBRARIES["grown"], grown.Shelf)
    basket = Recording()
    assert shelf.pack(basket) == 6
    assert basket.told == [i for i in _ITEMS for _ in range(2)], "the Rust default body ran"


# ---- a shelf written in Python, read by Rust at each generation -------------

#: What each Python shelf's `pack` found of the basket it was handed: how
#: many generations it declares, and whether it offers `put_many`.
_SEEN: "list[tuple[int, bool]]" = []


def _pantry(kind_module: Any, *, capacity: bool) -> type:
    """A shelf written in Python against `kind_module`'s kinds, offering
    `capacity` when asked to, and packing through `put_many` where the
    basket it is handed offers it."""
    knows_many = "put_many" in kind_module.Basket.kind._by_name

    class Pantry(provide.Provider, kind_module.Shelf):
        def count(self) -> int:
            return len(_ITEMS)

        def pack(self, basket: Any) -> int:
            with basket:
                many = knows_many and basket.has("put_many")
                _SEEN.append((basket.generations, many))
                for item in _ITEMS:
                    if many:
                        basket.put_many(item, 2)
                    else:
                        basket.put(item)
                        basket.put(item)
            return 2 * len(_ITEMS)

    if capacity:
        Pantry.capacity = lambda self: 12  # type: ignore[attr-defined]
    return Pantry


def _registered(registry: Registry, name: str, kind_module: Any, *, capacity: bool) -> str:
    module = types.ModuleType(name)
    module.__version__ = "1"  # type: ignore[attr-defined]
    module.__all__ = ["Pantry"]  # type: ignore[attr-defined]
    module.Pantry = _pantry(kind_module, capacity=capacity)  # type: ignore[attr-defined]
    registry.register_library(module)
    return f"{name}_pantry"


def _rust_reads(registry: Registry, key: str, function: str) -> Any:
    """What `shelf_caller`'s `function` reports of the shelf filed under `key`."""
    lib = ctypes.CDLL(str(native.REPO / _TARGET_DEBUG / native.library_name("shelf_caller")))
    run = getattr(lib, function)
    run.argtypes = [ctypes.c_void_p, _abi.Str, ctypes.POINTER(_abi.Value)]
    run.restype = ctypes.c_uint32
    view, _buf = _make_str(key.encode("utf-8"))
    out = _abi.Value()
    status = run(registry.host(), view, ctypes.byref(out))
    assert status == _abi.Status.OK, status
    _make_local(out, alloc=binding_alloc())
    with Value(_raw=out, alloc=binding_alloc()) as report:
        return report.to_python()


_TWICE = [i for i in _ITEMS for _ in range(2)]


def test_rust_after_the_kind_grew_reads_a_python_shelf_at_each_generation(grown, born):
    _SEEN.clear()
    with Registry("py-generations", "0.1") as registry:
        key = _registered(registry, "py_shelf_grown", grown, capacity=True)
        assert _rust_reads(registry, key, "shelf_caller_run") == {
            "generations": 2,
            "count": 3,
            "packed": 6,
            "told": [f"{i}*2" for i in _ITEMS],
            "capacity": 12,
        }
        key = _registered(registry, "py_shelf_uncapped", grown, capacity=False)
        report = _rust_reads(registry, key, "shelf_caller_run")
        assert (report["generations"], report["capacity"]) == (2, None), "a slot left null says no"
        key = _registered(registry, "py_shelf_born", born, capacity=False)
        assert _rust_reads(registry, key, "shelf_caller_run") == {
            "generations": 1,
            "count": 3,
            "packed": 6,
            "told": _TWICE,
            "capacity": None,
        }
    # The basket Rust hands over offers `put_many`; a shelf built before
    # the kind grew reads it as its own generation.
    assert _SEEN == [(2, True), (2, True), (1, False)]


def test_rust_before_the_kind_grew_reads_a_python_shelf_at_each_generation(grown, born):
    _SEEN.clear()
    with Registry("py-generations", "0.1") as registry:
        for name, kind_module in (("py_shelf_grown", grown), ("py_shelf_born", born)):
            key = _registered(registry, name, kind_module, capacity=kind_module is grown)
            report = _rust_reads(registry, key, "shelf_caller_run_born")
            assert report == {"generations": 1, "count": 3, "packed": 6, "told": _TWICE, "capacity": None}, name
    # The basket was built before `put_many`: the grown shelf asks, is told
    # no, and puts the items one at a time.
    assert _SEEN == [(1, False), (1, False)]
