# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""A registry's verified loading, through the binding's own callback: a
check over the exact bytes, refusing and accepting, with the race probe."""

from __future__ import annotations

import hashlib
import shutil
from pathlib import Path

import pytest

from guatiao import _lib, errors

try:
    _lib.core()
except _lib.LibraryNotFound:
    pytest.skip("no guatiao library built", allow_module_level=True)

from guatiao import Allowance, Checked, Placement, Registry, Role

import native


def _marker_pair(tmp_path: Path):
    """The checked library and its replacement, compiled to ids of their
    own and left as `library` and `replacement`; each initialiser appends
    its id to `marker`."""
    marker = tmp_path / "marker.txt"
    checked = native.build_marker(tmp_path / "build", "verified_checked", marker)
    swapped = native.build_marker(tmp_path / "build", "verified_swapped", marker)
    if checked is None or swapped is None:
        pytest.skip("no C compiler to build the marker library with")
    library = tmp_path / ("library" + checked.suffix)
    shutil.copy(checked, library)
    return library, swapped, marker


def _ran(marker: Path) -> "list[str]":
    return marker.read_text().split() if marker.exists() else []


def _digest(path: Path) -> str:
    return "sha256:" + hashlib.sha256(path.read_bytes()).hexdigest()


def test_a_refusing_check_over_the_c_greeter_loads_nothing(tmp_path):
    built = native.build_c_greeter(tmp_path / "c-greeter")
    if built is None:
        pytest.skip("no C compiler to build the C greeter with")
    file = built / native.library_name("c_greeter")
    seen: "list[Checked]" = []

    def check(checked: Checked) -> None:
        seen.append(checked)
        raise RuntimeError("c_greeter is not pinned")

    with Registry("verify-refuse", "1.0") as reg:
        reg.set_verify(check)
        report = reg.load_file(str(file))
        assert "c_greeter is not pinned" in report["failed"], report
        assert report["digest"] == _digest(file)
        assert reg.libraries() == []
    assert [c.role for c in seen] == [Role.LIBRARY]
    assert seen[0].data == file.read_bytes()
    assert seen[0].sha256 == hashlib.sha256(file.read_bytes()).digest()
    assert Path(seen[0].path).name == file.name


def test_an_accepting_check_over_the_c_greeter_loads_it_and_the_report_says_so(tmp_path):
    built = native.build_c_greeter(tmp_path / "c-greeter")
    if built is None:
        pytest.skip("no C compiler to build the C greeter with")
    file = built / native.library_name("c_greeter")
    with Registry("verify-accept", "1.0") as reg:
        reg.set_verify(lambda checked: True)
        report = reg.load_file(str(file))
        verified = report["loaded"]["verified"]
        assert verified["digest"] == _digest(file)
        assert verified["allowances"] == []
        assert any(p["id"].startswith("c_greeter") for p in reg.providers("greeter"))


def test_the_race_probe_the_check_replaces_the_file_and_the_checked_bytes_map(tmp_path):
    library, replacement, marker = _marker_pair(tmp_path)
    checked_bytes = library.read_bytes()
    seen: "list[bytes]" = []

    def check(checked: Checked) -> bool:
        seen.append(checked.data)
        # A copy is never held, so the swap succeeds on every platform.
        Path(checked.path).write_bytes(replacement.read_bytes())
        return True

    with Registry("verify-race", "1.0") as reg:
        reg.set_verify(check, placement=Placement.COPY, dir=str(tmp_path / "copies"))
        report = reg.load_file(str(library))
        loaded = report["loaded"]
        assert loaded["id"] == "verified_checked", report
        assert Path(loaded["verified"]["copy"]).read_bytes() == checked_bytes
    assert seen == [checked_bytes]
    assert library.read_bytes() == replacement.read_bytes(), "the file was replaced"
    assert _ran(marker) == ["verified_checked"]


def test_the_same_swap_without_a_check_maps_the_replacement(tmp_path):
    library, replacement, marker = _marker_pair(tmp_path)
    library.write_bytes(replacement.read_bytes())
    with Registry("verify-control", "1.0") as reg:
        report = reg.load_file(str(library))
        assert report["loaded"]["id"] == "verified_swapped", report
        assert "verified" not in report["loaded"]
    assert _ran(marker) == ["verified_swapped"]


def test_a_refused_library_never_runs_and_an_accepted_one_does(tmp_path):
    library, _replacement, marker = _marker_pair(tmp_path)
    with Registry("verify-marker", "1.0") as reg:
        reg.set_verify(lambda checked: False)
        report = reg.load_file(str(library))
        assert "failed" in report
        assert _ran(marker) == [], "no initialiser ran"
        reg.set_verify(lambda checked: True)
        assert reg.load_file(str(library))["loaded"]["id"] == "verified_checked"
        assert _ran(marker) == ["verified_checked"]
        reg.set_verify(None)


def test_a_check_may_refuse_with_a_status_of_its_own(tmp_path):
    library, _replacement, _marker = _marker_pair(tmp_path)

    def check(checked: Checked) -> None:
        raise errors.BadValue(int(errors.BadValue.STATUS), "bad bytes")

    with Registry("verify-status", "1.0") as reg:
        reg.set_verify(check)
        report = reg.load_file(str(library))
        assert "bad bytes" in report["failed"]


def test_a_setting_the_core_cannot_take_is_refused_and_changes_nothing(tmp_path):
    with Registry("verify-bad", "1.0") as reg:
        with pytest.raises(errors.BadValue):
            reg.set_verify(lambda c: None, allow=Allowance(64))
        with pytest.raises(errors.BadValue):
            reg.set_verify(lambda c: None, placement=Placement.COPY)  # no dir
        with pytest.raises(errors.BadValue):
            reg.set_verify(lambda c: None, placement=2)  # type: ignore[arg-type]
        assert reg._verifying is None


def test_every_allowance_is_a_bit_the_header_names():
    text = (Path(__file__).resolve().parents[4] / "crates/guatiao/include/guatiao.h").read_text()
    import re

    names = dict(re.findall(r"#define GUATIAO_(VERIFY_ALLOW_[A-Z_]+|ROLE_[A-Z]+|PLACEMENT_[A-Z]+) (\d+)", text))
    assert {int(v) for k, v in names.items() if k.startswith("VERIFY_ALLOW_")} == {int(w) for w in Allowance if w}
    for role in Role:
        assert names[f"ROLE_{role.name}"] == str(int(role))
    for placement in Placement:
        assert names[f"PLACEMENT_{placement.name}"] == str(int(placement))


def test_releasing_the_registry_frees_the_callback_state(tmp_path):
    from guatiao import registry as registry_module

    reg = Registry("verify-release", "1.0")
    reg.set_verify(lambda c: True)
    first = reg._verifying
    reg.set_verify(lambda c: True)
    assert first.released == 1, "replacing the setting released the first"
    assert first not in registry_module._HELD
    second = reg._verifying
    assert second.released == 0
    assert second in registry_module._HELD
    reg.close()
    assert second.released == 1, "freeing the registry released the second"
    assert reg._verifying is None
    assert second not in registry_module._HELD


def test_only_true_accepts_and_any_other_answer_refuses_naming_it(tmp_path):
    library, _replacement, marker = _marker_pair(tmp_path)
    with Registry("verify-answers", "1.0") as reg:
        for answer in (None, 0, 1, "", "looks fine", {"ok": True}):
            reg.set_verify(lambda checked, answer=answer: answer)  # type: ignore[misc]
            report = reg.load_file(str(library))
            assert f"answered {answer!r}, not True" in report.get("failed", ""), report
        assert _ran(marker) == [], "no answer but True ran anything"
        reg.set_verify(lambda checked: True)
        assert reg.load_file(str(library))["loaded"]["id"] == "verified_checked"


def _read_through_host(reg: Registry, path: Path) -> "tuple[int, str]":
    """Reads `path` through `reg`'s host block, as a source does on a thread
    of its own: the status and the words."""
    import ctypes

    from guatiao import _abi
    from guatiao.registry import _make_str

    info = _abi.HostInfo.from_address(reg.host())
    services = _abi.HostServices.from_address(info.services)
    view, _keep = _make_str(str(path).encode("utf-8"))
    out = _abi.Value()
    err = _abi.ProviderError()
    status = services.read_file(
        services.ctx, view, ctypes.byref(reg._alloc), ctypes.byref(out), ctypes.byref(err)
    )
    words = ctypes.string_at(err.message.ptr, err.message.len).decode() if err.message.len else ""
    if status == 0:
        _lib.core().guatiao_value_free(ctypes.byref(out))
    return status, words


def test_the_callbacks_live_until_the_core_releases_them_after_a_late_read(tmp_path):
    import gc
    import threading

    from guatiao import registry as registry_module

    script = tmp_path / "lib.script"
    script.write_bytes(b"script")
    inside, let_go = threading.Event(), threading.Event()
    threads: "list[int]" = []

    def check(checked: Checked) -> bool:
        threads.append(threading.get_ident())
        inside.set()
        assert let_go.wait(20)
        return True

    reg = Registry("verify-late-read", "1.0")
    reg.set_verify(check, placement=Placement.COPY, dir=str(tmp_path / "copies"))
    state = reg._verifying
    answers: "list[tuple[int, str]]" = []
    reader = threading.Thread(target=lambda: answers.append(_read_through_host(reg, script)))
    reader.start()
    assert inside.wait(20), "the check was called"
    reg.set_verify(None)
    del check
    gc.collect()
    assert state.released == 0, "a read still holds the setting"
    assert state in registry_module._HELD, "its callbacks are kept for it"
    let_go.set()
    reader.join(20)
    assert answers == [(0, "")]
    assert threads == [reader.ident], "called on the reading thread"
    assert state.released == 1, "released once the read let go"
    assert state not in registry_module._HELD
    reg.close()


def test_a_check_calling_its_own_registry_is_answered_busy(tmp_path):
    built = native.build_c_greeter(tmp_path / "c-greeter")
    if built is None:
        pytest.skip("no C compiler to build the C greeter with")
    file = built / native.library_name("c_greeter")
    seen: "list[str]" = []
    with Registry("verify-busy", "1.0") as reg:

        def check(checked: Checked) -> bool:
            try:
                reg.libraries()
                seen.append("answered")
            except errors.Busy:
                seen.append("busy")
            return True

        reg.set_verify(check)
        assert "loaded" in reg.load_file(str(file))
    assert seen == ["busy"]


@pytest.mark.skipif(not hasattr(__import__("os"), "add_dll_directory"), reason="Windows only")
def test_a_file_open_for_writing_loads_only_when_unheld_is_allowed(tmp_path):
    library, _replacement, _marker = _marker_pair(tmp_path)
    writer = open(library, "ab")
    try:
        with Registry("verify-unheld-strict", "1.0") as reg:
            reg.set_verify(lambda c: True)
            report = reg.load_file(str(library))
            assert "unheld" in report["failed"], report

        def release_writer(checked: Checked) -> bool:
            writer.close()
            return True

        with Registry("verify-unheld-allowed", "1.0") as reg:
            reg.set_verify(release_writer, allow=Allowance.UNHELD)
            report = reg.load_file(str(library))
            assert report["loaded"]["verified"]["allowances"] == ["unheld"], report
    finally:
        writer.close()
