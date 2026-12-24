// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A guatiao **source** of libraries written in Julia.
//!
//! A host adds this file with `add_source_file` and a configuration naming
//! where Julia libraries are described; each is a manifest (`*.guatiao` of
//! type `julia`) naming a package, which is the library as the Julia
//! binding's `Guatiao.library_of` reads one. A refresh lists the manifests
//! without starting Julia; the first library opened starts Julia, from an
//! installation found at run time (nothing links it), on a thread of its
//! own. A provider's slots are then Julia functions any host thread calls.
//!
//! One Julia per process, never stopped, and a module is loaded once: a
//! package changed after it was loaded keeps being served as it was, and
//! its new version needs a new process. Manifests, stamps, refresh and the
//! source table are `guatiao-bridge`'s.

#![deny(unsafe_code)]

extern crate alloc;

mod engine;
// The `extern "C"` surface: the source entry point and the descriptor a
// Julia library built.
#[allow(unsafe_code)]
mod exports;
// libjulia, opened at run time, and Julia's own thread.
#[allow(unsafe_code)]
mod julia;
mod locate;
mod runtime;
mod settings;
