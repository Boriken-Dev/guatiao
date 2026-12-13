# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""The Python half of guatiao-source-py: imports the library a manifest names,
checks it is the one the manifest describes, and lets it go again.

Runs inside the one interpreter the bridge keeps for the program. Every
function here is called holding the GIL.
"""

import importlib
import os
import sys

_open = {}
_path_users = {}
_next = [1]


def _real(path):
    return os.path.normcase(os.path.realpath(path))


def _under(file, roots):
    if not file:
        return False
    real = _real(file)
    return any(real == root or real.startswith(root + os.sep) for root in roots)


def _use_paths(paths):
    for path in reversed(paths):
        users = _path_users.get(path, 0)
        if users == 0 and path not in sys.path:
            sys.path.insert(0, path)
        _path_users[path] = users + 1


def _release_paths(paths):
    for path in paths:
        users = _path_users.get(path, 0) - 1
        if users <= 0:
            _path_users.pop(path, None)
            if path in sys.path:
                sys.path.remove(path)
        else:
            _path_users[path] = users


def _drop_modules(roots, only=None):
    for name, module in list(sys.modules.items()):
        if only is not None and only.get(name) is not module:
            continue
        if _under(getattr(module, "__file__", None), roots):
            del sys.modules[name]


def setup(paths, bridge):
    """Puts the source's shared paths first on `sys.path`, and points the
    binding at the bridge's own exports unless the host chose a library."""
    for path in reversed(paths):
        if path not in sys.path:
            sys.path.insert(0, path)
    import guatiao

    if bridge and "GUATIAO_LIBRARY" not in os.environ:
        try:
            guatiao.use_library(bridge)
        except RuntimeError:
            # The host is Python and its binding already has a library.
            pass


def _module_file(module_name, paths):
    """Where `module_name`'s source is under `paths`, found without
    importing anything."""
    from importlib.machinery import PathFinder

    parts = module_name.split(".")
    search = list(paths)
    spec = None
    for at in range(len(parts)):
        spec = PathFinder.find_spec(".".join(parts[: at + 1]), search)
        if spec is None:
            return None
        search = list(spec.submodule_search_locations or [])
    return spec.origin if spec is not None else None


def module_file(module_name, paths):
    """The source file of `module_name` under `paths`, as text, or None
    when it has no `.py` file there. Nothing is read or imported."""
    origin = _module_file(module_name, paths)
    if not origin or not origin.endswith(".py"):
        return None
    return origin


def literal_version(origin, source):
    """`__version__` as a literal in `source` (the bytes of `origin`, read
    by the caller), read with `ast` and not imported."""
    import ast

    tree = ast.parse(source, origin)
    for node in tree.body:
        if isinstance(node, ast.Assign) and any(
            isinstance(t, ast.Name) and t.id == "__version__" for t in node.targets
        ):
            if isinstance(node.value, ast.Constant) and isinstance(node.value.value, str):
                return node.value.value
            break
    raise ValueError(
        f"`{origin}`'s `__version__` is not a literal to read without importing it; "
        "put `version` in the manifest"
    )


class _HostSource:
    """Loads a module under a library's own directories from the bytes the
    host's `read_file` answers, compiled from those bytes: the file is not
    opened again and no `.pyc` is read or written for it."""

    def __init__(self, origin, read, package):
        self.origin = origin
        self._read = read
        self._package = package
        self._bytes = None

    def _data(self):
        # Read once: the bytes compiled are the bytes a traceback shows.
        if self._bytes is None:
            self._bytes = bytes(self._read(self.origin))
        return self._bytes

    def is_package(self, fullname):
        return self._package

    def create_module(self, spec):
        return None

    def get_source(self, fullname):
        return self._data().decode("utf-8", "replace")

    def get_filename(self, fullname):
        return self.origin

    def get_code(self, fullname):
        return compile(self._data(), self.origin, "exec", dont_inherit=True)

    def exec_module(self, module):
        exec(self.get_code(module.__name__), module.__dict__)


class _HostFinder:
    """First on `sys.meta_path` while a library is open: a module found
    under the library's own directories is served through `_HostSource`.
    The standard library, site-packages and every other directory are the
    interpreter's installation, not the library's, and import as ever."""

    def __init__(self, roots, paths, read):
        self.roots = roots
        self.paths = list(paths)
        self.read = read

    def find_spec(self, fullname, path=None, target=None):
        from importlib.machinery import PathFinder
        from importlib.util import spec_from_file_location

        spec = PathFinder.find_spec(fullname, self.paths if path is None else list(path))
        origin = getattr(spec, "origin", None) if spec is not None else None
        if (
            spec is None
            or not spec.has_location
            or not origin
            or not origin.endswith(".py")
            or not _under(origin, self.roots)
        ):
            return None
        package = os.path.basename(origin) == "__init__.py"
        return spec_from_file_location(
            fullname,
            origin,
            loader=_HostSource(origin, self.read, package),
            submodule_search_locations=[os.path.dirname(origin)] if package else None,
        )


def _unhook(finder):
    if finder is not None and finder in sys.meta_path:
        sys.meta_path.remove(finder)


def _forget_host(scope):
    if scope is not None:
        from guatiao import host as host_module

        host_module.detach(scope)


def open_library(module_name, version, kinds, paths, host, read):
    """Imports `module_name` afresh from `paths`, the module being the
    library, and answers the address of its library descriptor and a
    handle that `close_library` takes. `read` is the host's file read (None
    for none): while the library is open, the modules under `paths` are read
    through it. `host` is the address of the
    `guatiao_host_info` of the host loading it (0 for none): code under
    `paths` reaches that host through `guatiao.host`, while the module
    loads and afterwards."""
    roots = [_real(p) for p in paths]
    top = module_name.split(".")[0]
    held = sys.modules.get(top)
    if held is not None:
        where = getattr(held, "__file__", None)
        if not _under(where, roots):
            raise ImportError(
                f"`{top}` is already imported from {where or 'the interpreter itself'}, "
                f"and the library would import it from {', '.join(paths)}"
            )
    # A fresh import: what an open library imported keeps its own modules,
    # and a new one gets new ones.
    _drop_modules(roots)
    _use_paths(paths)
    importlib.invalidate_caches()
    scope = None
    finder = None
    try:
        if read is not None:
            finder = _HostFinder(roots, paths, read)
            sys.meta_path.insert(0, finder)
        if host:
            from guatiao import host as host_module

            scope = host_module.attach(host, roots, loading=True)
        from guatiao.provide import library_of

        module = importlib.import_module(module_name)
        library = library_of(module)
        if library.version != version:
            raise ValueError(
                f"the manifest says version `{version}`, and `{module_name}.__version__` is `{library.version}`"
            )
        if sorted(set(kinds)) != sorted(set(library.kinds)):
            raise ValueError(
                f"the manifest's kinds {sorted(set(kinds))} are not the library's {sorted(set(library.kinds))}"
            )
    except BaseException:
        _unhook(finder)
        _forget_host(scope)
        _drop_modules(roots)
        _release_paths(paths)
        raise
    # A copy: resolving a path lets another thread run, and import.
    modules = {
        name: module
        for name, module in list(sys.modules.items())
        if _under(getattr(module, "__file__", None), roots)
    }
    # This library's own module, whatever another thread has imported
    # under the same name since.
    modules[module_name] = module
    handle = _next[0]
    _next[0] += 1
    if scope is not None:
        host_module.adopt(scope, list(modules.values()))
    _open[handle] = (library, modules, roots, paths, scope, finder)
    return library.info_address, handle


def close_library(handle):
    """Lets the library go: its own instances, the modules its open
    imported (never a newer copy), and its paths once nothing else uses
    them."""
    library, modules, roots, paths, scope, finder = _open.pop(handle)
    try:
        library.close()
    finally:
        _unhook(finder)
        _forget_host(scope)
        _drop_modules(roots, only=modules)
        _release_paths(paths)
