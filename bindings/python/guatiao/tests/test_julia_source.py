# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""A Python host adding the guatiao-source-julia source: Julia packages,
described by manifests, served to Python through the kinds' tables.

The source is its own workspace (`crates/guatiao-source-julia`);
`GUATIAO_JULIA_SOURCE` names the build, else its debug build is looked for.
`GUATIAO_JULIA` names the Julia installation, else `JULIA_BINDIR` or the
`julia` on PATH is used. Without either these skip and say so;
`GUATIAO_REQUIRE_ALL=1` makes that a failure. Julia runs once per process
and never stops, so every test here shares it."""

from __future__ import annotations

import os
import shutil
import sys
from pathlib import Path

import pytest

from guatiao import _lib

try:
    _lib.core()
except _lib.LibraryNotFound:
    pytest.skip("no guatiao library built", allow_module_level=True)

import native

sys.path.insert(0, str(native.GREETER_KIND_PY))

from greeter_kind import Counter, Greeter  # noqa: E402

from guatiao import GuatiaoError, Registry  # noqa: E402

_REQUIRE_ALL = os.environ.get("GUATIAO_REQUIRE_ALL") == "1"


def _skip(why: str) -> None:
    if _REQUIRE_ALL:
        pytest.fail(f"{why} (GUATIAO_REQUIRE_ALL=1)", pytrace=False)
    pytest.skip(why, allow_module_level=True)


_SOURCE = Path(
    os.environ.get("GUATIAO_JULIA_SOURCE")
    or native.REPO / "crates" / "guatiao-source-julia" / "target" / "debug" / native.library_name("guatiao_source_julia")
)
if not _SOURCE.is_file():
    _skip(f"no guatiao-source-julia build at {_SOURCE}")

_JULIA = os.environ.get("GUATIAO_JULIA", "")
if not _JULIA and not os.environ.get("JULIA_BINDIR") and shutil.which("julia") is None:
    _skip("no Julia found: set GUATIAO_JULIA to an installation, or JULIA_BINDIR, or put julia on PATH")


def _config(**more: object) -> dict[str, object]:
    config: dict[str, object] = {
        "dirs": [str(native.REPO / "examples" / "julia_provider")],
        "load_path": [
            str(native.REPO / "bindings" / "julia"),
            str(native.REPO / "examples" / "greeter_kind" / "julia"),
        ],
    }
    if _JULIA:
        config["julia"] = _JULIA
    config.update(more)
    return config


@pytest.fixture(scope="module")
def reg():
    registry = Registry("julia-source", "0.1")
    name = registry.add_source_file(_SOURCE, _config())
    changed = registry.refresh()
    assert [s["id"] for s in changed["loaded"]] == ["JlGreeter"], changed
    assert changed["refused"] == []
    assert all(s["source"] == name for s in changed["loaded"])
    yield registry
    registry.close()


def test_the_julia_greeters_are_served_and_called(reg):
    hello = reg.bind("JlGreeter_hello", Greeter)
    assert hello.greet("ana").to_python() == {"greeting": "hello, ana"}
    assert hello.shout("bo") == "HELLO, BO"
    with pytest.raises(GuatiaoError, match="nobody to greet"):
        hello.greet("")
    with pytest.raises(GuatiaoError, match="a provider bug"):
        hello.greet("panic")
    counter = reg.bind("JlGreeter_hello", Counter)
    first = counter.count()
    assert counter.count() == first + 1
    assert reg.refresh() == {"loaded": [], "retired": [], "skipped": [], "refused": []}


def test_a_second_source_asking_for_another_project_is_refused(reg, tmp_path):
    other = Registry("another-project", "0.1")
    try:
        with pytest.raises(GuatiaoError, match="already runs"):
            other.add_source_file(_SOURCE, _config(project=str(tmp_path)))
    finally:
        other.close()
