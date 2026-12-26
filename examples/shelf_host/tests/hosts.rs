// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A kind that grew, across every pairing of generations: hosts in Rust
//! and in C, each built at generation 0 and at 1, over shelves in Rust
//! built at both and one in C written at generation 0, built against the
//! header of each. The shelf is read by the host, and the basket the host
//! hands over is read by the shelf: both directions follow one rule.
//!
//! - A slot of a generation the other side was built before is absent:
//!   the proxy runs its default body, and `has_slot` says no.
//! - A table written before the kind grew and built against the newer
//!   header (the C shelf) holds 0 in the word and null in the slots: the
//!   generation is not offered, and the table is taken.

extern crate alloc;

use alloc::sync::Arc;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use guatiao::library::{ProviderError, Registry};

#[path = "../../../testing/artifacts.rs"]
mod artifacts;
#[path = "../../../crates/guatiao/tests/support/c_compiler.rs"]
mod c_compiler;

/// A library under test: its file and its provider's key.
struct Library {
    file: PathBuf,
    provider: &'static str,
}

/// The library file of the crate `stem`: a dev-dependency, built beside this
/// test, or, on a musl host, one in the directory `GUATIAO_LIBRARY_DIR`
/// names.
fn rust_library(stem: &str) -> PathBuf {
    if cfg!(target_env = "musl") {
        let dir = std::env::var_os("GUATIAO_LIBRARY_DIR")
            .expect("GUATIAO_LIBRARY_DIR names a directory of libraries built for glibc");
        return PathBuf::from(dir).join(format!("lib{stem}.so"));
    }
    artifacts::library(stem).expect("a dev-dependency, built beside this test")
}

/// The shelf in Rust, built after the kind grew.
fn rust_grown() -> Library {
    Library {
        file: rust_library("shelf_library"),
        provider: "shelf_library_pantry",
    }
}

/// The shelf in Rust, built before the kind grew.
fn rust_born() -> Library {
    Library {
        file: rust_library("shelf_library_born"),
        provider: "shelf_library_born_pantry",
    }
}

/// Which header a C file is built against.
#[derive(Clone, Copy, Debug)]
enum Header {
    Born,
    Grown,
}

impl Header {
    fn dir(self) -> PathBuf {
        let kind = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../shelf_kind");
        match self {
            Header::Born => kind.join("born/include"),
            Header::Grown => kind.join("include"),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Header::Born => "born",
            Header::Grown => "grown",
        }
    }
}

fn c_source(file: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../shelf_kind/c")
        .join(file)
}

/// `-I` for guatiao's header and the kind's, as `header` has it.
fn includes(header: Header) -> Vec<std::ffi::OsString> {
    let guatiao = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../crates/guatiao/include");
    let mut args = Vec::new();
    for dir in [guatiao, header.dir()] {
        args.push("-I".into());
        args.push(dir.into_os_string());
    }
    args
}

/// A C compiler, or a skip said once per test.
fn compiler() -> Option<PathBuf> {
    let found = c_compiler::find();
    if found.is_none() {
        println!("skipped: no C compiler found (tried clang, the LLVM install path, cc, gcc)");
    }
    found
}

/// `c/shelf.c`, unedited, built against `header` into a file named for
/// `test`.
fn c_shelf(cc: &Path, header: Header, test: &str) -> Library {
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "{}shelf_c_{}_{test}{}",
        std::env::consts::DLL_PREFIX,
        header.name(),
        std::env::consts::DLL_SUFFIX
    ));
    let mut compile = c_compiler::command(cc);
    compile.args(["-shared", "-std=c11", "-Wall", "-Wextra", "-Werror"]);
    if !cfg!(windows) {
        compile.arg("-fPIC");
    }
    let compiled = compile
        .args(includes(header))
        .arg("-o")
        .arg(&out)
        .arg(c_source("shelf.c"))
        .output()
        .expect("the compiler runs");
    assert!(
        compiled.status.success(),
        "the C shelf did not compile against the {header:?} header:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    Library {
        file: out,
        provider: "c_shelf",
    }
}

/// Every shelf: in Rust at each generation, and the C one built against
/// each header.
fn shelves(cc: Option<&Path>, test: &str) -> Vec<(&'static str, Library)> {
    let mut all = vec![("rust, grown", rust_grown()), ("rust, born", rust_born())];
    if let Some(cc) = cc {
        all.push(("c, born header", c_shelf(cc, Header::Born, test)));
        all.push(("c, grown header", c_shelf(cc, Header::Grown, test)));
    }
    all
}

/// What a host found of a shelf.
#[derive(Debug, PartialEq, Eq)]
struct Found {
    /// How many of the kind's generations the shelf declares, as far as
    /// the host knows.
    generations: usize,
    count: u64,
    packed: u64,
    /// What the basket was told, in order: `apple` for `put`, `apple*2`
    /// for `put_many`.
    told: Vec<String>,
    /// `capacity`, when the host knows the slot and the shelf offers it.
    capacity: Option<u64>,
}

/// What a shelf packing one item at a time tells a basket.
fn one_at_a_time() -> Vec<String> {
    ["apple", "apple", "pear", "pear", "fig", "fig"]
        .map(String::from)
        .to_vec()
}

/// What a shelf of generation 1 tells a basket of generation 1.
fn at_once() -> Vec<String> {
    ["apple*2", "pear*2", "fig*2"].map(String::from).to_vec()
}

type Told = Arc<Mutex<Vec<String>>>;

/// A host built against the kind after it grew.
mod grown {
    use super::*;
    use shelf_kind::{Basket, BasketOffers, Shelf, ShelfSlot, ShelfWrapper};

    /// The basket this host hands over: it offers `put_many`.
    struct Recording(Told);

    impl BasketOffers for Recording {}

    impl Basket for Recording {
        fn put(&mut self, item: &str) -> Result<(), ProviderError> {
            self.0.lock().unwrap().push(item.to_string());
            Ok(())
        }

        fn put_many(&mut self, item: &str, times: u64) -> Result<(), ProviderError> {
            self.0.lock().unwrap().push(format!("{item}*{times}"));
            Ok(())
        }
    }

    pub(super) fn host(library: &Library) -> Found {
        let mut registry = Registry::new("shelf-host", env!("CARGO_PKG_VERSION"));
        registry.load_file(&library.file).expect("the file loads");
        let offer = registry
            .offer::<dyn Shelf>(library.provider)
            .expect("filed under its key")
            .expect("the table validates");
        let generations = offer.generations();
        let shelf = offer.default_instance().expect("its ctx is its instance");
        assert!(shelf.has_slot(ShelfSlot::Count) && shelf.has_slot(ShelfSlot::Pack));
        let told = Told::default();
        let packed = shelf
            .pack(Recording(Arc::clone(&told)).into_object())
            .expect("packed");
        let capacity = shelf
            .has_slot(ShelfSlot::Capacity)
            .then(|| shelf.capacity());
        if capacity.is_none() {
            assert_eq!(shelf.capacity(), 0, "the slot's default body");
        }
        let told = told.lock().unwrap().clone();
        Found {
            generations,
            count: shelf.count(),
            packed,
            told,
            capacity,
        }
    }

    /// A shelf passing calls on to the one a library serves, written
    /// against generation `G` of the kind.
    struct Lent<const G: u32>(Arc<dyn Shelf>);

    impl<const G: u32> ShelfWrapper for Lent<G> {
        const KNOWS: u32 = G;
        fn inner(&self) -> &dyn Shelf {
            &*self.0
        }
    }

    /// Whether a `Lent<G>` over `library`'s shelf offers `capacity`, and
    /// what it answers.
    pub(super) fn wrapped<const G: u32>(library: &Library) -> (bool, u64) {
        let mut registry = Registry::new("shelf-host", env!("CARGO_PKG_VERSION"));
        registry.load_file(&library.file).expect("the file loads");
        let inner = registry
            .offer::<dyn Shelf>(library.provider)
            .expect("filed under its key")
            .expect("the table validates")
            .shared()
            .expect("its ctx is its instance");
        let lent = Lent::<G>(inner);
        let shelf: &dyn Shelf = &lent;
        assert_eq!(shelf.count(), 3);
        (shelf.has_slot(ShelfSlot::Capacity), shelf.capacity())
    }
}

/// A host built against the kind as it was born.
mod born {
    use super::*;
    use shelf_kind_born::{Basket, Shelf, ShelfSlot};

    /// The basket this host hands over: it knows `put` alone.
    struct Recording(Told);

    impl Basket for Recording {
        fn put(&mut self, item: &str) -> Result<(), ProviderError> {
            self.0.lock().unwrap().push(item.to_string());
            Ok(())
        }
    }

    pub(super) fn host(library: &Library) -> Found {
        let mut registry = Registry::new("shelf-host", env!("CARGO_PKG_VERSION"));
        registry.load_file(&library.file).expect("the file loads");
        let offer = registry
            .offer::<dyn Shelf>(library.provider)
            .expect("filed under its key")
            .expect("the table validates");
        let generations = offer.generations();
        let shelf = offer.default_instance().expect("its ctx is its instance");
        assert!(shelf.has_slot(ShelfSlot::Count) && shelf.has_slot(ShelfSlot::Pack));
        let told = Told::default();
        let packed = shelf
            .pack(Recording(Arc::clone(&told)).into_object())
            .expect("packed");
        let told = told.lock().unwrap().clone();
        Found {
            generations,
            count: shelf.count(),
            packed,
            told,
            capacity: None,
        }
    }
}

#[test]
fn a_rust_host_of_generation_1_takes_a_shelf_of_either() {
    let cc = compiler();
    for (shelf, library) in shelves(cc.as_deref(), "rust_grown") {
        let found = grown::host(&library);
        println!("Rust host, generation 1, over {shelf}: {found:?}");
        let want = if shelf == "rust, grown" {
            // Both sides at generation 1: the shelf calls the basket's
            // `put_many`, and offers `capacity`.
            Found {
                generations: 2,
                count: 3,
                packed: 6,
                told: at_once(),
                capacity: Some(12),
            }
        } else {
            // A shelf built before the kind grew, or written then and built
            // against the newer header: generation 1 is not offered.
            Found {
                generations: 1,
                count: 3,
                packed: 6,
                told: one_at_a_time(),
                capacity: None,
            }
        };
        assert_eq!(found, want, "{shelf}");
    }
}

/// A wrapper offers a slot when the shelf it wraps does and it was written
/// knowing the slot's generation; otherwise it runs the slot's default body.
#[test]
fn a_wrapper_offers_capacity_where_the_shelf_and_its_knowledge_do() {
    assert_eq!(
        grown::wrapped::<1>(&rust_born()),
        (false, 0),
        "over a table built before the kind grew"
    );
    assert_eq!(grown::wrapped::<1>(&rust_grown()), (true, 12));
    assert_eq!(
        grown::wrapped::<0>(&rust_grown()),
        (false, 0),
        "written before the kind grew: the default body, not the shelf's"
    );
}

#[test]
fn a_rust_host_of_generation_0_takes_a_shelf_of_either() {
    let cc = compiler();
    for (shelf, library) in shelves(cc.as_deref(), "rust_born") {
        // The newer shelf calls `put_many` on a basket built before it
        // existed: absent, so its default body puts one at a time.
        let found = born::host(&library);
        println!("Rust host, generation 0, over {shelf}: {found:?}");
        assert_eq!(
            found,
            Found {
                generations: 1,
                count: 3,
                packed: 6,
                told: one_at_a_time(),
                capacity: None,
            },
            "{shelf}"
        );
    }
}

/// Builds `c/host.c` against `header`, beside guatiao's shared library,
/// which it links.
fn c_host(cc: &Path, header: Header) -> Option<(PathBuf, PathBuf)> {
    let Some(dll) = artifacts::library_exporting(
        "guatiao",
        &["guatiao_registry_new", "guatiao_registry_load_file"],
    ) else {
        println!(
            "skipped: no guatiao shared library with the registry beside this test; \
             `cargo build -p guatiao --features load` builds one"
        );
        return None;
    };
    let dir = dll.parent().expect("a file in a directory").to_path_buf();
    let out = dir.join(format!(
        "shelf_host_c_{}{}",
        header.name(),
        std::env::consts::EXE_SUFFIX
    ));
    let mut compile = c_compiler::command(cc);
    compile
        .args(["-std=c11", "-Wall", "-Wextra", "-Werror"])
        .args(includes(header))
        .arg("-o")
        .arg(&out)
        .arg(c_source("host.c"));
    if cfg!(windows) {
        compile.arg(dll.with_extension("dll.lib"));
    } else {
        compile.arg(format!("-L{}", dir.display())).args([
            "-lguatiao",
            "-lpthread",
            "-Wl,-rpath,$ORIGIN",
        ]);
    }
    let compiled = compile.output().expect("the compiler runs");
    assert!(
        compiled.status.success(),
        "the C host did not compile or link against the {header:?} header:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    Some((out, dir))
}

/// What the C host printed over `library`.
fn c_host_over(host: &Path, dir: &Path, library: &Library) -> String {
    let run = Command::new(host)
        .arg(&library.file)
        .arg(library.provider)
        .current_dir(dir)
        .output()
        .expect("the host was just built");
    let stdout = String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n");
    assert!(
        run.status.success(),
        "the C host failed over {}:\n{stdout}\n{}",
        library.file.display(),
        String::from_utf8_lossy(&run.stderr)
    );
    stdout
}

#[test]
fn one_c_host_built_against_either_header_takes_a_shelf_of_either() {
    let Some(cc) = compiler() else {
        return;
    };
    let singles = "packed 6: apple apple pear pear fig fig";
    let Some((born, dir)) = c_host(&cc, Header::Born) else {
        return;
    };
    let (grown, _) = c_host(&cc, Header::Grown).expect("built as the other");
    for (shelf, library) in shelves(Some(&cc), "c_host") {
        // Built before the kind grew, the host knows neither generation 1
        // nor `put_many`: every shelf packs one at a time.
        let said = c_host_over(&born, &dir, &library);
        println!("C host, born header, over {shelf}:\n{said}");
        assert_eq!(said, format!("count 3\n{singles}\n"), "{shelf}");

        let said = c_host_over(&grown, &dir, &library);
        println!("C host, grown header, over {shelf}:\n{said}");
        let want = if shelf == "rust, grown" {
            "generations 2\ncount 3\npacked 6: apple*2 pear*2 fig*2\ncapacity 12\n".to_string()
        } else {
            format!("generations 1\ncount 3\n{singles}\ncapacity absent\n")
        };
        assert_eq!(said, want, "{shelf}");
    }
}
