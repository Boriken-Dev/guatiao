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
import threading
import types


def _shared():
    # The interpreter's, not this copy's: every copy of this module in the
    # process (one per source file, one per binding) opens and closes
    # libraries through the same lock, and counts the `sys.path` entries and
    # the `sys.dont_write_bytecode` hold in the same place, since what they
    # change (`sys.path`, `sys.modules`, `sys.meta_path`, the import caches,
    # the flag) is what every copy sees. The open libraries and their
    # handles are here too: a copy compiled under a name already in
    # `sys.modules` runs in that module's namespace and resets whatever
    # lives there. `setdefault` is one step under the GIL, so the copy that
    # gets there first decides.
    name = "_guatiao_py_shared"
    holder = types.ModuleType(name)
    # Reentrant, so an import that reaches `open_library` again on its own
    # thread does not wait for itself; blocking on it releases the GIL.
    holder.lock = threading.RLock()
    # How many open libraries use each `sys.path` entry.
    holder.path_users = {}
    # How many libraries hold `sys.dont_write_bytecode` on, and its value
    # from before the first hold.
    holder.bytecode_holds = [0, False]
    # Handle to open library, and the next handle.
    holder.open_libraries = {}
    holder.next_handle = [1]
    return sys.modules.setdefault(name, holder)


_SHARED = _shared()
_LOCK = _SHARED.lock

_open = _SHARED.open_libraries
_next = _SHARED.next_handle


def _abs(path):
    # Not resolved: what is under a library's paths is decided by where it
    # was found, so a link there to a file elsewhere is still the library's.
    return os.path.normcase(os.path.abspath(path))


def _under(file, roots):
    if not file:
        return False
    at = _abs(file)
    return any(at == root or at.startswith(root.rstrip(os.sep) + os.sep) for root in roots)


def _use_paths(paths):
    for path in reversed(paths):
        users = _SHARED.path_users.get(path, 0)
        if users == 0 and path not in sys.path:
            sys.path.insert(0, path)
        _SHARED.path_users[path] = users + 1


def _release_paths(paths):
    for path in paths:
        users = _SHARED.path_users.get(path, 0) - 1
        if users <= 0:
            _SHARED.path_users.pop(path, None)
            if path in sys.path:
                sys.path.remove(path)
        else:
            _SHARED.path_users[path] = users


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
    host's `read_file` answers: source compiled from those bytes, or a
    sourceless `.pyc` unmarshalled from them. The file is not opened again
    and no `.pyc` is written for it."""

    def __init__(self, origin, read, package, bytecode):
        self.origin = origin
        self._read = read
        self._package = package
        self._bytecode = bytecode
        self._bytes = None

    def _data(self):
        # Read once: the bytes run are the bytes a traceback shows.
        if self._bytes is None:
            self._bytes = bytes(self._read(self.origin))
        return self._bytes

    def is_package(self, fullname):
        return self._package

    def create_module(self, spec):
        return None

    def get_source(self, fullname):
        if self._bytecode:
            return None
        return self._data().decode("utf-8", "replace")

    def get_filename(self, fullname):
        return self.origin

    def get_code(self, fullname):
        data = self._data()
        if not self._bytecode:
            return compile(data, self.origin, "exec", dont_inherit=True)
        import marshal
        from importlib.util import MAGIC_NUMBER

        # A `.pyc` is a 16-byte header (magic, flags, and the source's
        # stamp or hash, which a sourceless file has nothing to match),
        # then the marshalled code.
        if data[:4] != MAGIC_NUMBER:
            raise ImportError(
                f"{self.origin} is bytecode for another version of Python",
                name=fullname,
                path=self.origin,
            )
        return marshal.loads(data[16:])

    def exec_module(self, module):
        exec(self.get_code(module.__name__), module.__dict__)


class _HostFinder:
    """First on `sys.meta_path` while a library is open: a module found
    under the library's own directories is served through `_HostSource`, as
    source or as a sourceless `.pyc`. Anything else found there (a compiled
    extension module, a module inside a zip) cannot be run from the bytes
    read, so it is refused while the host checks the files it reads, and
    imports as ever when it does not. The standard library, site-packages
    and every other directory are the interpreter's installation, not the
    library's, and import as ever."""

    def __init__(self, roots, paths, read, checking):
        self.roots = roots
        self.paths = list(paths)
        self.read = read
        self.checking = checking

    def find_spec(self, fullname, path=None, target=None):
        from importlib.machinery import PathFinder, SourceFileLoader, SourcelessFileLoader
        from importlib.util import spec_from_file_location

        search = self.paths if path is None else [p for p in path if _under(p, self.roots)]
        if not search:
            return None
        spec = PathFinder.find_spec(fullname, search)
        if spec is None:
            return None
        if spec.loader is None or (spec.origin is None and spec.submodule_search_locations):
            # A namespace package: its modules come back here one by one.
            return None
        origin = spec.origin if spec.has_location else None
        if origin and _under(origin, self.roots):
            bytecode = isinstance(spec.loader, SourcelessFileLoader)
            if bytecode or isinstance(spec.loader, SourceFileLoader):
                package = os.path.splitext(os.path.basename(origin))[0] == "__init__"
                return spec_from_file_location(
                    fullname,
                    origin,
                    loader=_HostSource(origin, self.read, package, bytecode),
                    submodule_search_locations=[os.path.dirname(origin)] if package else None,
                )
        if self.checking is not None and self.checking():
            what = type(spec.loader).__name__
            raise ImportError(
                f"`{fullname}` ({origin or 'no file'}) is under the library's own paths and "
                f"is loaded by {what}, which runs a file by its path and not the bytes the "
                "host's check is shown: refused while the host checks the files it reads",
                name=fullname,
                path=origin,
            )
        return None


class _NoBytecode:
    """Stands in for the finder when no host reads the library's files: the
    default importer then loads its modules, and must not write `__pycache__`
    beside them while the library is open."""

    def __init__(self):
        held = _SHARED.bytecode_holds
        if not held[0]:
            held[1] = sys.dont_write_bytecode
        held[0] += 1
        sys.dont_write_bytecode = True

    def release(self):
        held = _SHARED.bytecode_holds
        held[0] -= 1
        if not held[0]:
            sys.dont_write_bytecode = held[1]


def _unhook(finder):
    if isinstance(finder, _NoBytecode):
        finder.release()
    elif finder is not None and finder in sys.meta_path:
        sys.meta_path.remove(finder)


def _forget_host(scope):
    if scope is not None:
        from guatiao import host as host_module

        host_module.detach(scope)


def open_library(module_name, version, kinds, paths, host, read, checking):
    """Opens one library, `_open_library` holding the interpreter's lock:
    what an open changes (`sys.path`, `sys.modules`, `sys.meta_path`, the
    import caches) is the interpreter's, and is not safe to change from two
    threads at once."""
    with _LOCK:
        return _open_library(module_name, version, kinds, paths, host, read, checking)


def _open_library(module_name, version, kinds, paths, host, read, checking):
    """Imports `module_name` afresh from `paths`, the module being the
    library, and answers the address of its library descriptor and a
    handle that `close_library` takes. `read` is the host's file read (None
    for none, and then no bytecode is written for the library): while the library is open, the modules under `paths` are read
    through it. `checking` answers whether the host checks what it reads
    (None for never). `host` is the address of the
    `guatiao_host_info` of the host loading it (0 for none): code under
    `paths` reaches that host through `guatiao.host`, while the module
    loads and afterwards."""
    roots = [_abs(p) for p in paths]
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
            finder = _HostFinder(roots, paths, read, checking)
            sys.meta_path.insert(0, finder)
        else:
            finder = _NoBytecode()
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
    with _LOCK:
        library, modules, roots, paths, scope, finder = _open.pop(handle)
    try:
        # Outside the lock: the library's own close may wait on a thread
        # that opens or closes a library.
        library.close()
    finally:
        with _LOCK:
            _unhook(finder)
            _forget_host(scope)
            _drop_modules(roots, only=modules)
            _release_paths(paths)
