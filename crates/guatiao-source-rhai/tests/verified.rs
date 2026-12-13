// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Verified loading: a script is read through its host, so the host's
//! check is shown the bytes that run, and a refusal runs nothing.

mod common;

use common::*;
use guatiao::value::convert::TryAsRef;

const CODE: &str = r#"
const VERSION = "1.0.0";
let p = #{ kinds: ["greeter"], greet: |name| #{ greeting: "checked " + name } };
#{ providers: #{ p: p } }
"#;

/// `put` with the manifest stating the version, so the script is read only
/// when the library is opened (a manifest without one has the engine read
/// it at listing too, each read checked on its own).
fn put_versioned(dir: &std::path::Path, id: &str) {
    put(dir, id, CODE);
    std::fs::write(
        dir.join(format!("{id}.guatiao")),
        format!("type = \"rhai\"\nmodule = \"{id}\"\nversion = \"1.0.0\"\nkinds = [\"greeter\"]\n"),
    )
    .expect("written");
}

/// The check is shown the manifest, the kind document and the script as
/// files, and the script it was shown runs, though it replaced the file on
/// disk with text that does not parse.
#[test]
fn a_script_runs_the_text_its_check_was_shown() {
    let dir = scratch("verified-swap");
    put_versioned(&dir, "rhai_checked");
    let (registry, seen) = checking(&dir, "rhai_checked.rhai", None);
    let mut registry = serving_in(registry, &config(&dir, None));
    let changed = registry.refresh();
    assert!(changed.refused.is_empty(), "{changed:?}");
    let answer = greeter(&registry, "rhai_checked_p")
        .greet("ana")
        .expect("greeted");
    assert_eq!(
        answer.get("greeting").and_then(TryAsRef::<str>::try_as_ref),
        Some("checked ana")
    );
    assert_eq!(
        std::fs::read(dir.join("rhai_checked.rhai")).unwrap(),
        b"not a library",
        "the script was replaced inside the check"
    );
    let seen = seen.lock().unwrap();
    for file in [
        "file:rhai_checked.guatiao",
        "file:rhai_checked.rhai",
        "file:greeter_kind.kinds.json",
    ] {
        assert!(seen.iter().any(|s| s == file), "{file}: {seen:?}");
    }
    drop(seen);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A script or manifest the check refuses leaves the library unloaded, the
/// refresh reporting the check's words.
#[test]
fn a_script_the_check_refuses_never_runs() {
    for refused in ["rhai_refused.rhai", "rhai_refused.guatiao"] {
        let dir = scratch(&format!("verified-{refused}"));
        put_versioned(&dir, "rhai_refused");
        let (registry, _) = checking(&dir, "", Some(refused));
        let mut registry = serving_in(registry, &config(&dir, None));
        let changed = registry.refresh();
        assert!(changed.loaded.is_empty(), "{refused}: {changed:?}");
        let words = format!("{refused} is not pinned");
        assert!(
            changed
                .refused
                .iter()
                .any(|r| r.reason.contains(&words) && r.reason.contains("the host's check")),
            "{refused}: {changed:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
