// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The interpreter, and the three calls the source makes into it.
//!
//! One interpreter for the program: initialised the first time a source is
//! added, joined when the host is itself Python, never finalised (CPython
//! cannot be initialised again reliably). Every call takes the GIL for its
//! duration and releases it after.

#![forbid(unsafe_code)]

use alloc::ffi::CString;
use std::sync::OnceLock;

use pyo3::exceptions::PyImportError;
use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyCFunction, PyDict, PyModule, PyTuple};

/// The Python half, loaded once into the interpreter.
static BRIDGE: OnceLock<Py<PyModule>> = OnceLock::new();

const SOURCE: &str = include_str!("bridge.py");

fn bridge(py: Python<'_>) -> PyResult<Bound<'_, PyModule>> {
    if let Some(module) = BRIDGE.get() {
        return Ok(module.bind(py).clone());
    }
    let code = CString::new(SOURCE).expect("the bridge's source holds no NUL");
    // Named for this copy's own static: two copies under one name would run
    // in one namespace, and each copy's code must stay its own, since copies
    // may come from different builds.
    let name = CString::new(format!(
        "_guatiao_py_bridge_{:x}",
        &BRIDGE as *const _ as usize
    ))
    .expect("a hex name holds no NUL");
    let module = PyModule::from_code(py, &code, c"guatiao_py_bridge.py", &name)?;
    // A second thread racing here built a module of its own; the first kept wins.
    let kept = BRIDGE.get_or_init(|| module.clone().unbind());
    Ok(kept.bind(py).clone())
}

/// Puts `paths` on `sys.path` of the started interpreter and points the
/// binding at `own` (this file) unless the host chose a library.
pub(crate) fn start(paths: &[String], own: Option<&str>) -> Result<(), String> {
    Python::attach(|py| -> PyResult<()> {
        crate::stack::fit(py);
        bridge(py)?.getattr("setup")?.call1((paths.to_vec(), own))?;
        Ok(())
    })
    .map_err(|e| format!("Python could not start the bridge: {e}"))
}

/// The source file of `module` under `paths`, found without importing or
/// reading anything: `None` when it has no `.py` file there.
pub(crate) fn module_file(module: &str, paths: &[String]) -> Result<Option<String>, String> {
    Python::attach(|py| -> PyResult<Option<String>> {
        crate::stack::fit(py);
        bridge(py)?
            .getattr("module_file")?
            .call1((module, paths.to_vec()))?
            .extract()
    })
    .map_err(|e| e.to_string())
}

/// The `__version__` a module's source (`origin`'s bytes, read by the
/// caller) declares as a literal, which is not imported.
pub(crate) fn literal_version(origin: &str, source: &[u8]) -> Result<String, String> {
    Python::attach(|py| -> PyResult<String> {
        crate::stack::fit(py);
        bridge(py)?
            .getattr("literal_version")?
            .call1((origin, PyBytes::new(py, source)))?
            .extract()
    })
    .map_err(|e| e.to_string())
}

/// A file of the library's own, read whole: its bytes, or why not.
pub(crate) type Reader = Box<dyn Fn(&str) -> Result<Vec<u8>, String> + Send + Sync + 'static>;

/// Whether the host checks the files it reads, asked when a module is found.
pub(crate) type Checking = Box<dyn Fn() -> bool + Send + Sync + 'static>;

/// Imports `module` from `paths` as the library a manifest describes: the
/// address of its descriptor, and the handle [`close`] takes. `host` is
/// the address of the host's description of itself, which the library's
/// code reaches through `guatiao.host`. With a `read`, the modules under
/// `paths` are read through it while the library is open, and while
/// `checking` answers yes, a module there that cannot be run from the
/// bytes read is refused.
pub(crate) fn open(
    module: &str,
    version: &str,
    kinds: &[String],
    paths: &[String],
    host: usize,
    read: Option<(Reader, Checking)>,
) -> Result<(usize, i64), String> {
    Python::attach(|py| -> PyResult<(usize, i64)> {
        crate::stack::fit(py);
        let (read, checking) = match read {
            Some((read, checking)) => (
                Some(PyCFunction::new_closure(
                    py,
                    Some(c"read"),
                    None,
                    move |args: &Bound<'_, PyTuple>,
                          _: Option<&Bound<'_, PyDict>>|
                          -> PyResult<Py<PyBytes>> {
                        let path: String = args.get_item(0)?.extract()?;
                        let bytes = read(&path).map_err(PyImportError::new_err)?;
                        Ok(PyBytes::new(args.py(), &bytes).unbind())
                    },
                )?),
                Some(PyCFunction::new_closure(
                    py,
                    Some(c"checking"),
                    None,
                    move |_: &Bound<'_, PyTuple>, _: Option<&Bound<'_, PyDict>>| -> bool {
                        checking()
                    },
                )?),
            ),
            None => (None, None),
        };
        bridge(py)?
            .getattr("open_library")?
            .call1((
                module,
                version,
                kinds.to_vec(),
                paths.to_vec(),
                host,
                read,
                checking,
            ))?
            .extract()
    })
    .map_err(|e| e.to_string())
}

/// Lets one opened library go. What Python raises is dropped: the registry
/// has already let it go, and there is nobody left to tell.
pub(crate) fn close(handle: i64) {
    let _ = Python::attach(|py| -> PyResult<()> {
        crate::stack::fit(py);
        bridge(py)?.getattr("close_library")?.call1((handle,))?;
        Ok(())
    });
}
