# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

# The registry against a real build: scanning, answers, instances, retire,
# collect and unload, and sources.

using GreeterKind
using SHA

const TARGET = library_dir()

function scanned()
    reg = Registry("julia-tests", "0.1")
    Guatiao.scan_dir(reg, TARGET; rules = "kind=greeter")
    return reg
end
ids(list) = [p["id"] for p in list]

@testset "scans by rule and lists the providers" begin
    Registry("julia-tests", "0.1") do reg
        report = Guatiao.scan_dir(reg, TARGET; rules = "kind=greeter")
        @test any(p -> occursin("derived_greeter", p), report["loaded"])
        @test any(p -> occursin("hello_library", p), report["loaded"])
        @test "derived_greeter_hello" in ids(Guatiao.providers(reg, "greeter"))
        @test "hello_library_greeter" in ids(Guatiao.providers(reg, "greeter"))
    end
end

@testset "answers the documented fields for the best provider" begin
    reg = scanned()
    best = Guatiao.best(reg, "greeter")
    for field in ("key", "id", "version", "library", "display_name", "from", "kinds", "has_config", "vtable_size")
        @test haskey(best, field)
    end
    @test "greeter" in best["kinds"]
    why = Guatiao.why_not(reg, "nothing-claims-this-kind")
    @test why["available"] === false && why["why"] == "nothing-claims-it"
    e = try Guatiao.provider(reg, "nonesuch") catch e; e end
    @test e isa GuatiaoError && e.status == Guatiao.NotFound
    close(reg)
end

@testset "answers a single table, and a table per kind" begin
    reg = scanned()
    table, size, _ = Guatiao.provider_table(reg, "hello_library_greeter")
    @test table != C_NULL && size > 0
    @test Guatiao.provider_table(reg, "derived_greeter_hello")[1] == C_NULL
    @test Guatiao.provider_table(reg, "derived_greeter_hello"; kind = "greeter")[1] != C_NULL
    @test Guatiao.provider_table(reg, "derived_greeter_hello"; kind = "codec")[1] == C_NULL
    @test GreeterKind.count(Guatiao.bind(reg, "derived_greeter_hello", Counter)) isa Int64
    close(reg)
end

@testset "a provider's meta is a copy carrying its form" begin
    reg = scanned()
    meta = Guatiao.provider_meta(reg, "derived_greeter_shouter")
    close(reg)
    @test [s["id"] for s in meta["form"]["sections"][]] == ["words", "volume"]
    close(meta)
    reg = scanned()
    @test Guatiao.provider_meta(reg, "derived_greeter_hello") === nothing
    e = try Guatiao.provider_meta(reg, "nobody") catch e; e end
    @test e isa GuatiaoError && e.status == Guatiao.NotFound
    close(reg)
end

const DOCUMENT = joinpath(REPO, "examples", "greeter_kind", "include", "greeter_kind.kinds.json")

same_spec(a, b) = (a.name, a.floor_hash, a.object, a.size, a.floor) == (b.name, b.floor_hash, b.object, b.size, b.floor) &&
    all(((x, y),) -> (x.name, x.fallible, x.required, x.answer === nothing, [(s.kind, s.mode) for s in x.args]) ==
                     (y.name, y.fallible, y.required, y.answer === nothing, [(s.kind, s.mode) for s in y.args]),
        zip(a.slots, b.slots))

"What a refusal says, through the LoadError a macro's error arrives in."
refusal(e) = sprint(showerror, e isa LoadError ? e.error : e)

@testset "a kind loaded from its description is the kind @kind declares" begin
    loaded = Guatiao.kinds_of(read(DOCUMENT, String))
    @test sort(collect(keys(loaded))) == ["conversation", "counter", "greeter", "listener", "wide"]
    for (name, K) in ("greeter" => Greeter, "listener" => Listener, "conversation" => Conversation,
                      "counter" => Counter, "wide" => Wide)
        @test same_spec(Guatiao.kind(loaded[name]), Guatiao.kind(K))
    end
    # The text is read by the library, and refused naming where.
    e = try Guatiao.kinds_of("{\"kinds\": 3}") catch e; e end
    @test e isa GuatiaoError && e.status == Guatiao.BadValue && occursin("kinds", e.message)
    bad = Dict("kinds" => [Dict("name" => "k", "floor_hash" => 1, "object" => false,
        "slots" => [Dict("name" => "x", "required" => true, "fallible" => false,
                         "args" => [Dict("name" => "a", "type" => "list", "pass" => "borrowed")])])])
    # Plain data is declared as @kind declares it: a list may be borrowed.
    @test haskey(Guatiao.kinds_of(bad), "k")
end

@testset "a kind lending records, and one opening it, are refused by name and the rest declared" begin
    units = Dict("name" => "units", "type" => "records", "record" => "Unit", "layout" => 2401305515)
    run = Dict("name" => "run", "floor_hash" => 4180370995, "object" => true,
        "slots" => [Dict("name" => "pull", "required" => true, "fallible" => true, "args" => [units],
                         "answer" => Dict("type" => "u64"))])
    converter = Dict("name" => "converter", "floor_hash" => 2, "object" => false,
        "slots" => [Dict("name" => "open", "required" => true, "fallible" => true, "args" => [],
                         "answer" => Dict("type" => "object", "kind" => "run"))])
    plain = Dict("name" => "plain", "floor_hash" => 3, "object" => false,
        "slots" => [Dict("name" => "n", "required" => true, "fallible" => false, "args" => [],
                         "answer" => Dict("type" => "u32"))])
    document = Dict("kinds" => [converter, run, plain])
    why = "slot `pull` takes records (`Unit`), which only Rust and C carry"
    @test Guatiao.only_rust_and_c(document["kinds"]) ==
          Dict("run" => why, "converter" => "`converter` opens a `run`: $why")
    loaded = @test_logs (:warn, "the kind converter is not declared in Julia: `converter` opens a `run`: $why") (:warn,
        "the kind run is not declared in Julia: $why") Guatiao.kinds_of(document)
    @test collect(keys(loaded)) == ["plain"]
    # Records where none crosses are refused as the library refuses them.
    provider = Dict("kinds" => [merge(run, Dict("object" => false))])
    @test occursin("on an object kind only", refusal(try Guatiao.kinds_of(provider) catch e; e end))
end

@testset "@kind refuses what no trait declares, with no description and no library" begin
    declare(slots; object = false) = try
        macroexpand(@__MODULE__, :(@kind K floor_hash = 1 object = $object $slots))
        nothing
    catch e
        refusal(e)
    end
    @test occursin("K.header: the table's first field", declare(:(begin header()::Nothing end)))
    @test declare(:(begin sum(items::ListRef)::Int64 end)) === nothing
    @test occursin("K.fill(dst): bytes written in place cross on an object kind only",
        declare(:(begin fill(dst::Lent{Vector{UInt8}})::UInt end)))
    @test declare(:(begin fill(dst::Lent{Vector{UInt8}})::UInt end); object = true) === nothing
    @test occursin("K.read(l): an object crosses on a fallible slot only", declare(:(begin read(l::Lent{Listener})::Nothing end)))
    @test occursin("K.give(l): an object crosses on a fallible slot only", declare(:(begin give(l::Taken{Listener})::Nothing end)))
    @test occursin("K.open answer: an object crosses on a fallible slot only", declare(:(begin open()::Listener end)))
    @test declare(:(begin @fallible open(l::Lent{Listener})::Listener end)) === nothing
    @test occursin("K: a kind needs at least one slot; an empty table serves nothing", declare(:(begin end)))
    @test occursin("an empty table serves nothing", declare(:(begin end); object = true))
    @test occursin("K.add: an argument names n a second time", declare(:(begin add(n::UInt32, n::UInt32)::UInt32 end)))
    @test declare(:(begin add(n::UInt32, m::UInt32)::UInt32 end)) === nothing
end

@testset "a host binds a kind from what the library carries" begin
    reg = scanned()
    document = Guatiao.kind_descriptions(reg, "derived_greeter_hello")
    @test [k["name"] for k in document["kinds"][]] == ["greeter", "listener", "conversation", "counter", "wide"]
    kinds = Base.invokelatest(Guatiao.kinds_of, document)
    close(document)
    into = parentmodule(kinds["greeter"])
    g = Base.invokelatest(Guatiao.bind, reg, "derived_greeter_hello", kinds["greeter"])
    answer = Base.invokelatest(getfield(into, :greet), g, "ana")
    @test answer["greeting"][] == "hello, ana"
    close(answer)
    @test Guatiao.kind_descriptions(reg, "hello_library_greeter") === nothing
    e = try Guatiao.kind_descriptions(reg, "nobody") catch e; e end
    @test e isa GuatiaoError && e.status == Guatiao.NotFound
    close(reg)
end

@testset "builds an instance, and lends its configuration schema" begin
    reg = scanned()
    schema = Guatiao.provider_config(reg, "derived_greeter_shouter")
    @test Guatiao.tag(schema) === :map
    @test_throws ArgumentError (schema["x"] = 1)
    @test Guatiao.provider_config(reg, "derived_greeter_hello") === nothing
    inst = Guatiao.create(reg, "derived_greeter_shouter", Dict("prefix" => "hey"))
    @test inst.ctx != C_NULL
    g = Guatiao.bind(inst, Greeter)
    @test startswith(GreeterKind.greet(g, "ana")["greeting"][], "hey")
    close(inst)
    close(inst)
    @test_throws InvalidStateException GreeterKind.greet(g, "ana")
    close(reg)
    @test_throws InvalidStateException schema[]
end

@testset "the import search is the library's until the host names path" begin
    reg = Guatiao.Registry("julia-tests", "0.1")
    @test Guatiao.import_search(reg) === :library
    Guatiao.set_import_search!(reg, :path)
    @test Guatiao.import_search(reg) === :path
    @test_throws GuatiaoError Guatiao.set_import_search!(reg, :everywhere)
    @test Guatiao.import_search(reg) === :path
    close(reg)
end

@testset "keys, ranks and re-keys" begin
    reg = scanned()
    Guatiao.set_priority!(reg, "derived_greeter_hello", 7)
    @test Guatiao.priority(reg, "derived_greeter_hello") == 7
    Guatiao.keyed_by!(reg, "%id@%version")
    @test any(p -> startswith(p["key"], "derived_greeter_hello@"), Guatiao.providers(reg, "greeter"))
    @test_throws GuatiaoError Guatiao.keyed_by!(reg, "%nonsense")
    close(reg)
end

@testset "retires a library and frees its key" begin
    reg = scanned()
    Guatiao.retire!(reg, "derived_greeter")
    @test !("derived_greeter_hello" in ids(Guatiao.providers(reg, "greeter")))
    @test "hello_library_greeter" in ids(Guatiao.providers(reg, "greeter"))
    again = Guatiao.scan_dir(reg, TARGET; rules = "kind=greeter")
    @test any(p -> occursin("derived_greeter", p), again["loaded"])
    e = try Guatiao.retire!(reg, "derived_greeter_hello") catch e; e end
    @test e isa GuatiaoError && e.status == Guatiao.NotFound
    close(reg)
end

@testset "unloads only when the library agrees" begin
    reg = scanned()
    inst = Guatiao.create(reg, "derived_greeter_shouter", Dict("prefix" => "hey"))
    e = try Guatiao.unload!(reg, "derived_greeter") catch e; e end
    @test e isa GuatiaoError && e.status == Guatiao.Busy
    close(inst)
    Guatiao.unload!(reg, "derived_greeter")
    @test !("derived_greeter" in ids(Guatiao.libraries(reg)))
    e = try Guatiao.unload!(reg, "derived_greeter") catch e; e end
    @test e isa GuatiaoError && e.status == Guatiao.NotFound
    close(reg)
end

@testset "collects a retired library once nothing of it is alive" begin
    reg = scanned()
    @test Guatiao.collect!(reg) == []
    inst = Guatiao.create(reg, "derived_greeter_shouter", Dict("prefix" => "hey"))
    Guatiao.retire!(reg, "derived_greeter")
    @test Guatiao.collect!(reg) == []
    close(inst)
    @test Guatiao.collect!(reg) == ["derived_greeter"]
    @test Guatiao.collect!(reg) == []
    close(reg)
end


"The catalog library written in C copied into a directory of its own; `nothing` without a compiler."
build_catalog_library() = (dir = scratch("catalog"); (dir, build_c(joinpath(C_CONSUMER, "catalog_library.c"), dir, "julia_catalog_library")))

@testset "the catalog lists every provider of a directory and builds none" begin
    dir, file = build_catalog_library()
    if file === nothing
        absent_greeter(:c_catalog, "no C compiler: the catalog library is not built")
    else
        Registry("julia-catalog", "1.0") do reg
            report = Guatiao.scan_dir(reg, dir)
            @test isempty(report["failed"]) && length(report["loaded"]) == 1
            catalog = Dict(e["id"] => e for e in Guatiao.catalog(reg))
            @test sort!(collect(keys(catalog))) == ["catalog_configured", "catalog_implied", "catalog_plain", "catalog_unavailable"]
            digest = "sha256:" * bytes2hex(SHA.sha256(read(file)))

            configured = catalog["catalog_configured"]
            @test configured["kinds"] == ["counter"]
            @test configured["display_name"] == "Configured, with a form"
            @test configured["version"] == "2.0"
            @test configured["library"] == "catalog_library"
            @test configured["library_version"] == "1.0"
            @test configured["digest"] == digest
            @test configured["available"] === true && !haskey(configured, "reason")
            @test configured["config"]["required"] == ["host", "port"]
            @test configured["meta"]["form"]["sections"] == [Dict("id" => "net", "title" => "Network")]

            implied = catalog["catalog_implied"]
            @test implied["version"] == "1.0" && !haskey(implied, "meta")
            @test implied["config"]["properties"]["token"]["x-sensitive"] === true

            unavailable = catalog["catalog_unavailable"]
            @test unavailable["available"] === false && unavailable["reason"] == "no device here"
            @test !haskey(unavailable, "config") && unavailable["has_config"] === false
            @test catalog["catalog_plain"]["available"] === true

            # Listing asked the library for nothing: its count says so, and so
            # does its refusal of the first instance asked for afterwards.
            built = Libdl.dlsym(Libdl.dlopen(file), :catalog_built)
            @test ccall(built, Cint, ()) == 0
            e = try Guatiao.create(reg, "catalog_configured", Dict("host" => "localhost", "port" => 8080)) catch e; e end
            @test e isa GuatiaoError && e.message == "built nothing: the first create this library was asked"
            @test ccall(built, Cint, ()) == 1
        end
    end
end

@testset "a catalog names why a library has no digest" begin
    dir, file = build_catalog_library()
    if file === nothing
        absent_greeter(:c_catalog, "no C compiler: the catalog library is not built")
    else
        Registry("julia-catalog", "1.0") do reg
            Guatiao.load_file(reg, file)
            # Another file at the path, before anything asked: renaming a
            # mapped file works on every platform, where overwriting one does not.
            mv(file, joinpath(dir, "moved_away.bin"))
            write(file, "not the library")
            catalog = Guatiao.catalog(reg)
            @test length(catalog) == 4
            for entry in catalog
                @test !haskey(entry, "digest")
                @test entry["digest_error"] == "the file changed since it was loaded"
            end
        end
    end
end

@testset "refuses use once closed, and closes twice quietly" begin
    reg = Registry("julia-tests", "0.1")
    close(reg)
    @test_throws InvalidStateException Guatiao.libraries(reg)
    close(reg)
    @test !isopen(reg)
end

@testset "serves libraries that come and go from a source file" begin
    shelf = build_c_source("julia_shelf_a")
    if shelf === nothing
        absent_greeter(:c_source, "no C compiler: the source written in C is not built")
    else
        controls = Libdl.dlopen(shelf)
        take = Libdl.dlsym(controls, :shelf_take)
        put = Libdl.dlsym(controls, :shelf_put)
        refuse = Libdl.dlsym(controls, :shelf_refuse)
        closed = Libdl.dlsym(controls, :shelf_closed)
        Registry("julia-sources", "0.1") do reg
            name = Guatiao.add_source_file!(reg, shelf, Dict("ids" => ["shelf_a", "shelf_b"]))
            @test name == shelf
            @test Guatiao.libraries(reg) == []
            first = Guatiao.refresh!(reg)
            @test [s["id"] for s in first["loaded"]] == ["shelf_a", "shelf_b"]
            @test GreeterKind.count(Guatiao.bind(reg, "shelf_a_counter", Counter)) == 1
            @test Guatiao.refresh!(reg) == Dict("loaded" => [], "retired" => [], "skipped" => [], "refused" => [])
            ccall(take, Cvoid, (Cint,), 1)
            @test [s["id"] for s in Guatiao.refresh!(reg)["retired"]] == ["shelf_b"]
            Guatiao.collect!(reg)
            @test ccall(closed, Cint, (Cint,), 1) == 1
            ccall(refuse, Cvoid, (Bool,), true)
            ccall(put, Cvoid, (Cint,), 2)
            @test Guatiao.refresh!(reg)["refused"] == [Dict("source" => name, "id" => "shelf_c", "why" => "the shelf refuses, says C")]
        end
    end
end

@testset "tells a source's note once" begin
    # The shelf written in C answers its configuration's `note` from its
    # table's `notes` slot.
    shelf = build_c_source("julia_shelf_note")
    if shelf === nothing
        absent_greeter(:c_source, "no C compiler: the source written in C is not built")
    else
        Registry("julia-sources", "0.1") do reg
            name = Guatiao.add_source_file!(reg, shelf, Dict("ids" => String[], "note" => "the shelf is dusty, says C"))
            notes = Guatiao.refresh!(reg)["notes"]
            # The settings given come first, then the shelf's own.
            @test [n["subject"] for n in notes] == ["ids", "note", "shelf"]
            @test notes[2] == Dict("source" => name, "subject" => "note",
                "text" => "note = \"the shelf is dusty, says C\" (no default)",
                "detail" => Dict("setting" => "note", "value" => "\"the shelf is dusty, says C\""))
            @test notes[3] == Dict("source" => name, "subject" => "shelf",
                "text" => "the shelf is dusty, says C", "detail" => Dict("said" => "by C"))
            @test !haskey(Guatiao.refresh!(reg), "notes")
        end
    end
end

@testset "refuses with the source's own words, and a file that is no source" begin
    shelf = build_c_source("julia_shelf_b")
    if shelf === nothing
        absent_greeter(:c_source, "no C compiler: the source written in C is not built")
    else
        Registry("julia-sources", "0.1") do reg
            e = try Guatiao.add_source_file!(reg, shelf, Dict()) catch e; e end
            @test e isa GuatiaoError && occursin("'ids'", e.message)
            Guatiao.add_source_file!(reg, shelf, Dict("ids" => String[]))
            e = try Guatiao.add_source_file!(reg, shelf, Dict("ids" => String[])) catch e; e end
            @test occursin("already added", e.message)
            e = try Guatiao.add_source_file!(reg, workspace_library("derived_greeter")) catch e; e end
            @test e.status == Guatiao.WrongKind
            e = try Guatiao.add_source_file!(reg, joinpath(TARGET, "no-such-file")) catch e; e end
            @test e.status == Guatiao.NotFound
        end
    end
end

@testset "answers a source file's settings before mapping it" begin
    shelf = build_c_source("julia_shelf_c")
    if shelf === nothing
        absent_greeter(:c_source, "no C compiler: the source written in C is not built")
    else
        Registry("julia-sources", "0.1") do reg
            schema = Guatiao.source_file_settings(reg, shelf)
            @test haskey(schema["properties"], "ids") && haskey(schema["properties"], "import_dirs")
            e = try Guatiao.add_source_file!(reg, shelf, Dict()) catch e; e end
            @test e isa GuatiaoError && e.status == Guatiao.BadValue && occursin("'ids'", e.message)
            e = try Guatiao.source_file_settings(reg, workspace_library("derived_greeter")) catch e; e end
            @test e.status == Guatiao.WrongKind
            e = try Guatiao.source_file_settings(reg, joinpath(TARGET, "no-such-file")) catch e; e end
            @test e.status == Guatiao.NotFound
        end
    end
end

@testset "follows the files of a watched directory" begin
    dir = scratch("watched")
    watched = mkpath(joinpath(dir, "watched"))
    aside = mkpath(joinpath(dir, "aside"))
    Registry("julia-sources", "0.1") do reg
        Guatiao.watch_dir!(reg, watched; rules = "kind=greeter")
        @test_throws GuatiaoError Guatiao.watch_dir!(reg, watched)
        @test Guatiao.refresh!(reg)["loaded"] == []
        copy = joinpath(watched, Guatiao.library_filename("hello_julia_watched"))
        cp(workspace_library("hello_library"), copy)
        @test [s["key"] for s in Guatiao.refresh!(reg)["loaded"]] == ["hello_library"]
        # A mapped image cannot be deleted on Windows; moved aside, it is gone.
        mv(copy, joinpath(aside, basename(copy)))
        @test [s["key"] for s in Guatiao.refresh!(reg)["retired"]] == ["hello_library"]
        @test Guatiao.libraries(reg) == []
    end
end
