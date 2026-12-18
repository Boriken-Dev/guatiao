# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""Points the test suite at a workspace build when nothing else does."""

from __future__ import annotations

import os
from pathlib import Path

import pytest

_REPO_ROOT = Path(__file__).resolve().parents[4]


def _default_library_dir() -> Path:
    return _REPO_ROOT / "target" / "debug"


os.environ.setdefault("GUATIAO_LIBRARY", str(_default_library_dir()))


@pytest.hookimpl(tryfirst=True)
def pytest_configure(config: pytest.Config) -> None:
    """Keeps `tmp_path` under the checkout, unless `--basetemp` names a place.

    Verified loading refuses a copy directory another account can write to,
    and the system temp may grant that.
    """
    if config.option.basetemp is None:
        base = _REPO_ROOT / "target" / "tmp" / "python-tests"
        # pytest makes the directory itself, not its parents: a build whose
        # target directory is elsewhere leaves none here.
        base.parent.mkdir(parents=True, exist_ok=True)
        config.option.basetemp = base
