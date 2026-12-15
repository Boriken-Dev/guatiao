// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A Lua host's verified loading through its own callback: a check over
//! the exact bytes, refusing and accepting, with the race probe.

extern crate alloc;

use std::path::{Path, PathBuf};

use guatiao_source_lua::mlua::prelude::*;

#[path = "../../guatiao/tests/support/c_compiler.rs"]
mod c_compiler;

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn library_name(base: &str) -> String {
    format!(
        "{}{base}{}",
        std::env::consts::DLL_PREFIX,
        std::env::consts::DLL_SUFFIX
    )
}

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("verified-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// `source` (a file of the crate's C tests) built as the library `id` in
/// `dir`, with each of `defines`; `None` without a C compiler.
fn build(source: &str, dir: &Path, id: &str, defines: &[String]) -> Option<PathBuf> {
    let cc = c_compiler::find()?;
    let out = dir.join(library_name(id));
    let mut command = c_compiler::command(&cc);
    command.args(["-shared", "-std=c11", "-Wall", "-Wextra", "-Werror"]);
    if !cfg!(windows) {
        command.arg("-fPIC");
    }
    for define in defines {
        command.arg(format!("-D{define}"));
    }
    let built = command
        .arg("-I")
        .arg(repo().join("crates/guatiao/include"))
        .arg("-I")
        .arg(repo().join("examples/greeter_kind/include"))
        .arg("-o")
        .arg(&out)
        .arg(repo().join("crates/guatiao/tests/c_consumer").join(source))
        .output()
        .expect("the compiler runs");
    assert!(
        built.status.success(),
        "{source} did not build:\n{}",
        String::from_utf8_lossy(&built.stderr)
    );
    Some(out)
}

/// The checked marker library and its replacement, each initialiser
/// appending its id to the marker file; `library` is a copy of the first.
struct Pair {
    dir: PathBuf,
    marker: PathBuf,
    library: PathBuf,
    replacement: PathBuf,
}

fn pair(name: &str) -> Option<Pair> {
    let dir = scratch(name);
    let marker = dir.join("marker.txt");
    let id = |id: &str| {
        build(
            "ctor_marker.c",
            &dir.join("build"),
            id,
            &[
                format!(
                    "MARKER_FILE=\"{}\"",
                    marker.to_string_lossy().replace('\\', "/")
                ),
                format!("MARKER_ID=\"{id}\""),
            ],
        )
    };
    std::fs::create_dir_all(dir.join("build")).ok()?;
    let checked = id("verified_checked")?;
    let replacement = id("verified_swapped")?;
    let library = dir.join(library_name("library"));
    std::fs::copy(&checked, &library).expect("a copy of the checked library");
    Some(Pair {
        dir,
        marker,
        library,
        replacement,
    })
}

fn ran(marker: &Path) -> Vec<String> {
    std::fs::read_to_string(marker)
        .map(|t| t.lines().map(str::to_string).collect())
        .unwrap_or_default()
}

/// A Lua state with `guatiao`, `replace_with(path, from)` (copies one file
/// over another, from Rust: Luau has no `io`) and `read_file(path)`.
fn state() -> Lua {
    let lua = Lua::new();
    let module = guatiao_source_lua::module(&lua).expect("the module");
    lua.globals().set("guatiao", module).expect("set");
    lua.globals()
        .set(
            "replace_with",
            lua.create_function(|_, (path, from): (String, String)| {
                std::fs::copy(from, path).map_err(LuaError::external)?;
                Ok(())
            })
            .expect("replace_with"),
        )
        .expect("set");
    lua.globals()
        .set(
            "read_file",
            lua.create_function(|lua, path: String| {
                lua.create_string(std::fs::read(path).map_err(LuaError::external)?)
            })
            .expect("read_file"),
        )
        .expect("set");
    lua
}

fn run(lua: &Lua, globals: &[(&str, String)], code: &str) {
    for (k, v) in globals {
        lua.globals().set(*k, v.as_str()).expect("set");
    }
    if let Err(e) = lua.load(code).exec() {
        panic!("{e}");
    }
}

fn skipped(what: &str) {
    println!("skipped: no C compiler for {what}");
}

#[test]
fn a_refusing_check_over_the_c_greeter_loads_nothing_and_an_accepting_one_loads_it() {
    let dir = scratch("greeter");
    let Some(file) = build("greeter_in_c.c", &dir, "c_greeter", &[]) else {
        return skipped("the C greeter");
    };
    let lua = state();
    run(
        &lua,
        &[("file", file.display().to_string())],
        r#"
        local seen = {}
        local reg = guatiao.registry("lua-verify-refuse", "1.0")
        reg:set_verify(function(f)
            seen[#seen + 1] = f
            error("c_greeter is not pinned")
        end)
        local loaded, why = reg:load_file(file)
        assert(loaded == nil, "a refused library loaded")
        assert(why:find("c_greeter is not pinned", 1, true), why)
        assert(#seen == 1 and seen[1].role == "library", "shown once, as a library")
        assert(seen[1].data == read_file(file), "the exact bytes")
        local hex = seen[1].sha256:gsub(".", function(c) return ("%02x"):format(c:byte()) end)
        assert(seen[1].digest == "sha256:" .. hex, "the digest names the hash")
        assert(why:find(seen[1].digest, 1, true), "the refusal names the digest: " .. why)
        assert(#reg:providers() == 0, "nothing loaded")

        local digest
        reg:set_verify(function(f) digest = f.digest; return true end)
        local ok = reg:load_file(file)
        assert(ok, "an accepted library loads")
        assert(ok.verified.digest == digest, "the report names the digest")
        assert(#ok.verified.allowances == 0, "a load with every check on needed no allowance")
        assert(#reg:providers("greeter") > 0, "the greeter serves")
        reg:close()
        "#,
    );
}

#[test]
fn the_race_probe_the_check_replaces_the_file_and_the_checked_bytes_map() {
    let Some(p) = pair("race") else {
        return skipped("the marker library");
    };
    let checked = std::fs::read(&p.library).unwrap();
    let lua = state();
    run(
        &lua,
        &[
            ("file", p.library.display().to_string()),
            ("replacement", p.replacement.display().to_string()),
            ("copies", p.dir.join("copies").display().to_string()),
        ],
        r#"
        local shown = {}
        local reg = guatiao.registry("lua-verify-race", "1.0")
        -- A copy is never held, so the swap succeeds on every platform.
        reg:set_verify(function(f)
            shown[#shown + 1] = f.data
            replace_with(f.path, replacement)
            return true
        end, { placement = "copy", dir = copies })
        local loaded = reg:load_file(file)
        assert(loaded and loaded.id == "verified_checked", "the checked library mapped")
        assert(read_file(loaded.verified.copy) == shown[1], "the copy holds the bytes checked")
        assert(#shown == 1)
        assert(read_file(file) == read_file(replacement), "the file was replaced inside the check")
        reg:close()
        "#,
    );
    assert_eq!(
        std::fs::read(&p.library).unwrap(),
        std::fs::read(&p.replacement).unwrap()
    );
    assert_ne!(checked, std::fs::read(&p.library).unwrap());
    assert_eq!(ran(&p.marker), ["verified_checked"]);
}

#[test]
fn the_same_swap_with_no_check_maps_the_replacement() {
    let Some(p) = pair("control") else {
        return skipped("the marker library");
    };
    std::fs::copy(&p.replacement, &p.library).unwrap();
    let lua = state();
    run(
        &lua,
        &[("file", p.library.display().to_string())],
        r#"
        local reg = guatiao.registry("lua-verify-control", "1.0")
        local loaded = reg:load_file(file)
        assert(loaded.id == "verified_swapped" and loaded.verified == nil)
        reg:close()
        "#,
    );
    assert_eq!(ran(&p.marker), ["verified_swapped"]);
}

#[test]
fn a_refused_library_never_runs_and_an_accepted_one_does() {
    let Some(p) = pair("marker") else {
        return skipped("the marker library");
    };
    let lua = state();
    run(
        &lua,
        &[("file", p.library.display().to_string())],
        r#"
        local reg = guatiao.registry("lua-verify-marker", "1.0")
        reg:set_verify(function(f) return false, "bad bytes" end)
        local loaded, why = reg:load_file(file)
        assert(loaded == nil and why:find("bad bytes", 1, true), tostring(why))
        reg:set_verify(function(f) return false end)
        assert(reg:load_file(file) == nil, "false refuses")
        reg:set_verify(function(f) return true end)
        assert(reg:load_file(file).id == "verified_checked")
        reg:set_verify(nil)
        reg:close()
        "#,
    );
    assert_eq!(ran(&p.marker), ["verified_checked"]);
}

#[test]
fn a_setting_the_core_cannot_take_is_refused_and_changes_nothing() {
    let lua = state();
    run(
        &lua,
        &[],
        r#"
        local reg = guatiao.registry("lua-verify-bad", "1.0")
        local function accept() end
        assert(not pcall(reg.set_verify, reg, accept, { allow = { "everything" } }))
        assert(not pcall(reg.set_verify, reg, accept, { placement = "copy" }))
        assert(not pcall(reg.set_verify, reg, accept, { placement = "nowhere" }))
        assert(not pcall(reg.set_verify, reg, "not a function"))
        reg:close()
        "#,
    );
}

#[test]
fn replacing_the_setting_and_closing_the_registry_free_the_check() {
    let lua = state();
    run(
        &lua,
        &[],
        r#"
        local weak = setmetatable({}, { __mode = "k" })
        local function holder()
            local token = {}
            weak[token] = true
            return function(f) return token end
        end
        local function live()
            collectgarbage("collect")
            collectgarbage("collect")
            local n = 0
            for _ in pairs(weak) do n = n + 1 end
            return n
        end
        local reg = guatiao.registry("lua-verify-release", "1.0")
        reg:set_verify(holder())
        assert(live() == 1, "the check is held")
        reg:set_verify(holder())
        assert(live() == 1, "replacing the setting freed the first")
        reg:set_verify(nil)
        assert(live() == 0, "clearing the setting freed the second")
        reg:set_verify(holder())
        reg:close()
        assert(live() == 0, "closing the registry freed the last")
        "#,
    );
}

/// Only `true` accepts: a check answering nothing, a number, text or a
/// table refuses, saying what it answered, and nothing of the library runs.
#[test]
fn a_check_answering_anything_but_true_refuses() {
    let Some(p) = pair("answers") else {
        return skipped("the marker library");
    };
    let lua = state();
    run(
        &lua,
        &[("file", p.library.display().to_string())],
        r#"
        local reg = guatiao.registry("lua-verify-answers", "1.0")
        for _, case in ipairs({
            { function(f) end, "nothing" },
            { function(f) return nil end, "nil" },
            { function(f) return 1.5 end, "number" },
            { function(f) return "yes" end, "string" },
            { function(f) return {} end, "table" },
        }) do
            reg:set_verify(case[1])
            local loaded, why = reg:load_file(file)
            assert(loaded == nil, case[2] .. " accepted")
            assert(why:find("answered " .. case[2] .. ", not true", 1, true), why)
        end
        reg:set_verify(function(f) return true end)
        assert(reg:load_file(file).id == "verified_checked")
        reg:close()
        "#,
    );
    assert_eq!(ran(&p.marker), ["verified_checked"]);
}

#[path = "../../../testing/artifacts.rs"]
mod artifacts;

/// The check is bound to the Lua host's thread: a library the Lua source
/// reads on its engine's own thread is refused in words, the check never
/// shown its files and nothing aborting; with no check it loads.
#[test]
fn a_source_reading_on_its_engine_thread_is_refused_in_words() {
    let Some(source) = artifacts::library("guatiao_source_lua") else {
        println!("skipped: the source's own file is not built (cargo build first)");
        return;
    };
    let dir = scratch("engine-thread");
    std::fs::write(
        dir.join("lua_vl.guatiao"),
        "type = \"lua\"\nmodule = \"lua_vl\"\nkinds = [\"greeter\"]\nversion = \"1.0.0\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("lua_vl.lua"),
        "local Hi = { kinds = { \"greeter\" } }\n\
         function Hi:greet(name) return { greeting = \"hi, \" .. name } end\n\
         return { providers = { hi = Hi } }\n",
    )
    .unwrap();
    let kinds = repo()
        .join("examples/greeter_kind/include/greeter_kind.kinds.json")
        .display()
        .to_string();
    let lua = state();
    run(
        &lua,
        &[
            ("source", source.display().to_string()),
            ("dir", dir.display().to_string()),
            ("kinds", kinds),
            ("copies", dir.join("copies").display().to_string()),
        ],
        r#"
        guatiao.kinds(kinds)
        local shown = {}
        local reg = guatiao.registry("lua-verify-engine", "1.0")
        reg:set_verify(function(f)
            shown[#shown + 1] = f.path
            return true
        end, { placement = "copy", dir = copies })
        local added, err = pcall(reg.add_source_file, reg, source, { dirs = { dir }, kinds = { kinds } })
        local why
        if added then
            local changed = reg:refresh()
            assert(#changed.loaded == 0, "a library read on the engine's thread loaded")
            why = changed.refused[1] and changed.refused[1].reason
        else
            why = tostring(err)
        end
        assert(why and why:find("own thread", 1, true), "refused in words: " .. tostring(why))
        for _, path in ipairs(shown) do
            assert(not path:find("lua_vl.lua", 1, true), "the module was shown off its thread")
        end
        reg:close()

        local plain = guatiao.registry("lua-verify-engine-plain", "1.0")
        plain:add_source_file(source, { dirs = { dir }, kinds = { kinds } })
        local changed = plain:refresh()
        assert(#changed.loaded == 1, "with no check it loads")
        plain:close()
        "#,
    );
    drop(lua);
    let _ = std::fs::remove_dir_all(&dir);
}
