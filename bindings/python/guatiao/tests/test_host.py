# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""`guatiao.host`: a library written in Python asks its host for providers
from a slot, binds one and calls it. The host here is a Registry holding
the Rust greeter and the library under test."""

from __future__ import annotations

import gc
import sys
from typing import Any

import pytest

from guatiao import _lib

try:
    _lib.core()
except _lib.LibraryNotFound:
    pytest.skip("no guatiao library built", allow_module_level=True)

import native

sys.path.insert(0, str(native.GREETER_KIND_PY))

import host_probe  # noqa: E402
from greeter_kind import Greeter  # noqa: E402

from guatiao import Busy, Gone, NotFound, NullArgument, host, kinds  # noqa: E402
from guatiao.registry import Registry  # noqa: E402

_TARGET_DEBUG = native.library_dir()


@pytest.fixture()
def relay() -> Any:
    with Registry("py-host-services", "0.1") as reg:
        reg.scan_dir(_TARGET_DEBUG, rules="kind=greeter")
        reg.register_library(host_probe)
        yield reg.bind("host_probe_asker", host_probe.Relay)


def test_a_slot_finds_binds_and_calls_a_provider_of_the_host(relay: Any) -> None:
    assert relay.greet_through("ana") == "hello, ana"


def test_providers_lists_by_kind_and_a_kind_nobody_serves_is_empty(relay: Any) -> None:
    assert relay.count("greeter") >= 1
    assert "derived_greeter_hello" in relay.keys("greeter").split(",")
    assert relay.count("nobody-serves-this") == 0
    assert relay.keys("nobody-serves-this") == ""


def test_get_of_an_unknown_key_is_not_found(relay: Any) -> None:
    assert relay.knows("derived_greeter_hello") is True
    assert relay.knows("nothing_filed_here") is False
    with pytest.raises(NotFound):
        relay.must_get("nothing_filed_here")
    assert relay.must_get("derived_greeter_hello") == "derived_greeter_hello"


def test_a_call_from_code_no_host_loaded_is_refused() -> None:
    with pytest.raises(RuntimeError, match="no host loaded"):
        host.providers("greeter")


def test_a_view_says_what_the_provider_declares(relay: Any) -> None:
    with Registry("py-host-views", "0.1") as reg:
        reg.scan_dir(_TARGET_DEBUG, rules="kind=greeter")
        services = host.HostServices(reg.host())
        views = services.list("greeter")
        assert views and all("greeter" in v.kinds and v.serves(Greeter) for v in views)
        view = services.get("derived_greeter_hello")
        assert view.key == "derived_greeter_hello" and view.available()
        assert view.why_not() is None
        assert not view.serves("counter-of-nothing")
        remote = host.bind(view, Greeter)
        with remote.greet("bo") as answer:
            assert answer.to_python() == {"greeting": "hello, bo"}


def test_a_view_and_a_bound_table_hold_their_library_until_dropped() -> None:
    with Registry("py-host-pins", "0.1") as reg:
        reg.scan_dir(_TARGET_DEBUG, rules="kind=greeter")
        libraries = [lib["key"] for lib in reg.libraries()]
        key = next(k for k in libraries if "derived_greeter" in k)
        services = host.HostServices(reg.host())
        view = services.get("derived_greeter_hello")
        remote = host.bind(view, Greeter)
        with pytest.raises(Busy):
            reg.unload(key)
        del view
        gc.collect()
        with pytest.raises(Busy):
            reg.unload(key)  # the bound table still holds it
        del remote
        gc.collect()
        reg.unload(key)  # no hold is left


def test_a_host_without_services_is_refused() -> None:
    with pytest.raises((NullArgument, Gone)):
        host.HostServices(0)
