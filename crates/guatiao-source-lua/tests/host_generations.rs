// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A Lua host over a kind that grew: given the shelf kinds after they grew
//! and as they were born, it reads the Rust shelf libraries of both
//! generations (`shelf_library`, `shelf_library_born`, found in
//! `GUATIAO_LIBRARY`, else a stated skip), asking each handle `has` and
//! `generations`, and hands each a basket written in Lua.

use std::path::PathBuf;

use guatiao_source_lua::mlua::prelude::*;

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn library(base: &str) -> Option<String> {
    let dir = PathBuf::from(std::env::var_os("GUATIAO_LIBRARY")?);
    let file = dir.join(format!(
        "{}{base}{}",
        std::env::consts::DLL_PREFIX,
        std::env::consts::DLL_SUFFIX
    ));
    file.is_file().then(|| file.display().to_string())
}

/// What the host script answers, run with the kinds document `kinds`.
fn run(kinds: &str, script: &str) -> Option<Vec<String>> {
    let (Some(grown), Some(born)) = (library("shelf_library"), library("shelf_library_born"))
    else {
        println!("skipped: GUATIAO_LIBRARY names no build of shelf_library and shelf_library_born");
        return None;
    };
    let lua = Lua::new();
    let module = guatiao_source_lua::module(&lua).expect("the module");
    let globals = lua.globals();
    globals.set("guatiao", module).expect("set");
    globals.set("grown_file", grown).expect("set");
    globals.set("born_file", born).expect("set");
    globals
        .set("kinds_file", repo().join(kinds).display().to_string())
        .expect("set");
    let prelude = r#"
        local kinds = guatiao.kinds(kinds_file)
        local registry = guatiao.registry("lua-generations", "1.0")
        assert(registry:load_file(grown_file))
        assert(registry:load_file(born_file))
        local grown = registry:bind("shelf_library_pantry", kinds.shelf)
        local born = registry:bind("shelf_library_born_pantry", kinds.shelf)
        -- What a basket written here was told by `pack`, joined.
        local function pack(shelf, many)
          local told = {}
          local basket = { put = function(self, item) told[#told + 1] = item end }
          if many then
            basket.put_many = function(self, item, times) told[#told + 1] = item .. "*" .. times end
          end
          assert(shelf:pack(basket) == 6)
          return table.concat(told, ",")
        end
    "#;
    let said: Vec<String> = lua
        .load(format!("{prelude}\n{script}"))
        .eval()
        .unwrap_or_else(|e| panic!("{e}"));
    Some(said)
}

const TWICE: &str = "apple,apple,pear,pear,fig,fig";

#[test]
fn a_lua_host_after_the_kind_grew_reads_libraries_of_both_generations() {
    let Some(said) = run(
        "examples/shelf_kind/include/shelf_kind.kinds.json",
        r#"
        local _, refused = pcall(function() return born:capacity() end)
        local _, unknown = pcall(function() return grown:has("weight") end)
        return {
          tostring(grown.generations), tostring(grown:has("capacity")), tostring(grown:capacity()),
          tostring(born.generations), tostring(born:has("capacity")), tostring(born:has("count")),
          tostring(refused),
          pack(grown, true), pack(born, true), pack(grown, false),
          tostring(unknown),
        }
        "#,
    ) else {
        return;
    };
    assert_eq!(said[..6], ["2", "true", "12", "1", "false", "true"]);
    assert!(
        said[6].contains("the table ends before `capacity`, of generation 1"),
        "a slot that cannot fail raises when absent: {}",
        said[6]
    );
    assert_eq!(
        said[7..10],
        ["apple*2,pear*2,fig*2", TWICE, TWICE],
        "the older library puts one at a time; a basket without `put_many` gets the \
         library's default body"
    );
    assert!(
        said[10].contains("the `shelf` kind has no slot `weight`"),
        "{}",
        said[10]
    );
}

#[test]
fn a_lua_host_before_the_kind_grew_reads_libraries_of_both_generations() {
    let Some(said) = run(
        "examples/shelf_kind/born/include/shelf_kind.kinds.json",
        r#"
        return {
          tostring(grown.generations), tostring(born.generations), tostring(grown:has("pack")),
          pack(grown, false), pack(born, false),
        }
        "#,
    ) else {
        return;
    };
    assert_eq!(said, ["1", "1", "true", TWICE, TWICE]);
}

/// A kind that grew as a document's text, its floor hash and its
/// generations' hashes.
type Grew = (String, u32, Vec<u32>);

/// The shared vectors' kinds that grew and those refused, as JSON text a
/// document holds: each kind with its expected hashes, or the words of its
/// refusal.
fn vectors() -> (Vec<Grew>, Vec<(String, String)>) {
    let text =
        std::fs::read_to_string(repo().join("crates/guatiao-derive/tests/vectors/floor_hash.json"))
            .expect("the vectors");
    let file: serde_json::Value = serde_json::from_str(&text).expect("JSON");
    let kind = |v: &serde_json::Value, generations: bool| {
        let mut k = serde_json::json!({
            "name": v["name"],
            "floor_hash": v.get("floor_hash").cloned().unwrap_or(0.into()),
            "object": v.get("object").cloned().unwrap_or(false.into()),
            "slots": v["slots"],
        });
        if generations {
            k["generations"] = v["generations"].clone();
        }
        serde_json::json!({ "kinds": [k] }).to_string()
    };
    let grew = file["generations"]
        .as_array()
        .expect("generations")
        .iter()
        .map(|v| {
            let hashes = v["generations"].as_array().expect("hashes");
            let hashes = hashes
                .iter()
                .map(|h| h.as_u64().expect("a hash") as u32)
                .collect();
            (
                kind(v, true),
                v["floor_hash"].as_u64().expect("floor") as u32,
                hashes,
            )
        })
        .collect();
    let refused = file["generations_refused"]
        .as_array()
        .expect("generations_refused")
        .iter()
        .map(|v| (kind(v, false), v["why"].as_str().expect("why").to_string()))
        .collect();
    (grew, refused)
}

#[test]
fn the_module_reads_the_shared_vectors_kinds_and_refuses_the_others_in_their_words() {
    let (grew, refused) = vectors();
    assert!(grew.len() >= 2 && refused.len() >= 3);
    for (text, floor, hashes) in grew {
        let lua = Lua::new();
        lua.globals()
            .set(
                "guatiao",
                guatiao_source_lua::module(&lua).expect("the module"),
            )
            .expect("set");
        lua.globals().set("text", text.as_str()).expect("set");
        let (got_floor, got): (u32, Vec<u32>) = lua
            .load("local _, k = next(guatiao.kinds(text)) return k.floor_hash, k.generations")
            .eval()
            .unwrap_or_else(|e| panic!("{text}: {e}"));
        assert_eq!((got_floor, got), (floor, hashes), "{text}");
    }
    for (text, why) in refused {
        let lua = Lua::new();
        lua.globals()
            .set(
                "guatiao",
                guatiao_source_lua::module(&lua).expect("the module"),
            )
            .expect("set");
        lua.globals().set("text", text.as_str()).expect("set");
        let said: String = lua
            .load("local ok, err = pcall(guatiao.kinds, text) assert(not ok) return tostring(err)")
            .eval()
            .unwrap_or_else(|e| panic!("{text}: {e}"));
        assert!(said.contains(&why), "{text}: {said}");
    }
}
