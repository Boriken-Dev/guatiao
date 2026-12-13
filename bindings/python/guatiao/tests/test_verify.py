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

from guatiao import Checked, Placement, Registry, Role, Weakening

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
        assert verified["weakened"] == []
        assert any(p["id"].startswith("c_greeter") for p in reg.providers("greeter"))


def test_the_race_probe_the_check_replaces_the_file_and_the_checked_bytes_map(tmp_path):
    library, replacement, marker = _marker_pair(tmp_path)
    checked_bytes = library.read_bytes()
    seen: "list[bytes]" = []

    def check(checked: Checked) -> None:
        seen.append(checked.data)
        # A copy is never held, so the swap succeeds on every platform.
        Path(checked.path).write_bytes(replacement.read_bytes())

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
        reg.set_verify(lambda checked: None)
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
            reg.set_verify(lambda c: None, allow=Weakening(64))
        with pytest.raises(errors.BadValue):
            reg.set_verify(lambda c: None, placement=Placement.COPY)  # no dir
        with pytest.raises(errors.BadValue):
            reg.set_verify(lambda c: None, placement=2)  # type: ignore[arg-type]
        assert reg._verifying is None


def test_every_weakening_is_a_bit_the_header_names():
    text = (Path(__file__).resolve().parents[4] / "crates/guatiao/include/guatiao.h").read_text()
    import re

    names = dict(re.findall(r"#define GUATIAO_(VERIFY_ALLOW_[A-Z_]+|ROLE_[A-Z]+|PLACEMENT_[A-Z]+) (\d+)", text))
    assert {int(v) for k, v in names.items() if k.startswith("VERIFY_ALLOW_")} == {int(w) for w in Weakening if w}
    for role in Role:
        assert names[f"ROLE_{role.name}"] == str(int(role))
    for placement in Placement:
        assert names[f"PLACEMENT_{placement.name}"] == str(int(placement))


def test_releasing_the_registry_frees_the_callback_state(tmp_path):
    reg = Registry("verify-release", "1.0")
    reg.set_verify(lambda c: None)
    first = reg._verifying
    reg.set_verify(lambda c: None)
    assert first.released == 1, "replacing the setting released the first"
    second = reg._verifying
    assert second.released == 0
    reg.close()
    assert second.released == 1, "freeing the registry released the second"
    assert reg._verifying is None


@pytest.mark.skipif(not hasattr(__import__("os"), "add_dll_directory"), reason="Windows only")
def test_a_file_open_for_writing_loads_only_when_unheld_is_allowed(tmp_path):
    library, _replacement, _marker = _marker_pair(tmp_path)
    writer = open(library, "ab")
    try:
        with Registry("verify-unheld-strict", "1.0") as reg:
            reg.set_verify(lambda c: None)
            report = reg.load_file(str(library))
            assert "unheld" in report["failed"], report

        def release_writer(checked: Checked) -> None:
            writer.close()

        with Registry("verify-unheld-allowed", "1.0") as reg:
            reg.set_verify(release_writer, allow=Weakening.UNHELD)
            report = reg.load_file(str(library))
            assert report["loaded"]["verified"]["weakened"] == ["unheld"], report
    finally:
        writer.close()
