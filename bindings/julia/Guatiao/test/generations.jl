# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

# A kind that grew: its declaration and description, the shared vectors,
# a table read at every generation, hosts at each generation over the
# Rust shelf libraries of both, and Julia shelves read by Rust through
# shelf_caller, each at both generations.

using Libdl
using Guatiao: GObject, GStr, GValue

"The shelf kinds after they grew, as `examples/shelf_kind/include/shelf_kind.h` declares them."
module GrownShelf
using Guatiao: @kind, Taken
@kind Basket floor_hash = 2948259170 generations = [2973962051] object = true begin
    @required @fallible put(item::String)::Nothing
    @since 1 @fallible put_many(item::String, times::UInt64)::Nothing
end
@kind Shelf floor_hash = 1144830774 generations = [2999282920] begin
    @required count()::UInt64
    @required @fallible pack(basket::Taken{Basket})::UInt64
    @since 1 capacity()::UInt64
end
end

"The same kinds as they were born, as `examples/shelf_kind/born/include/shelf_kind.h` declares them."
module BornShelf
using Guatiao: @kind, Taken
@kind Basket floor_hash = 2948259170 object = true begin
    @required @fallible put(item::String)::Nothing
end
@kind Shelf floor_hash = 1144830774 begin
    @required count()::UInt64
    @required @fallible pack(basket::Taken{Basket})::UInt64
end
end

const ITEMS = ["apple", "pear", "fig"]

# ---- baskets a Julia host hands over ------------------------------------------------

"A basket after the kind grew, offering `put_many` too."
struct Many <: GrownShelf.Basket
    told::Vector{String}
end
GrownShelf.put(b::Many, item::String) = (push!(b.told, item); nothing)
GrownShelf.put_many(b::Many, item::String, times::UInt64) = (push!(b.told, "$item*$times"); nothing)

"A basket after the kind grew whose author wrote `put` alone."
struct PutOnly <: GrownShelf.Basket
    told::Vector{String}
end
GrownShelf.put(b::PutOnly, item::String) = (push!(b.told, item); nothing)

"A basket as the kind was born."
struct BornBasket <: BornShelf.Basket
    told::Vector{String}
end
BornShelf.put(b::BornBasket, item::String) = (push!(b.told, item); nothing)

# ---- shelves written in Julia -------------------------------------------------------

"What each Julia shelf's `pack` saw of the basket it was handed: generations, and whether it offers put_many."
const SEEN = Tuple{Int,Bool}[]

"A shelf after the kind grew, packing through `put_many` where the basket offers it."
struct Capped <: GrownShelf.Shelf end
"The same with no `capacity`: its author wrote none."
struct Uncapped <: GrownShelf.Shelf end
GrownShelf.count(::Union{Capped,Uncapped}) = UInt64(3)
GrownShelf.capacity(::Capped) = UInt64(12)
function GrownShelf.pack(::Union{Capped,Uncapped}, basket)
    many = Guatiao.has(basket, :put_many)
    push!(SEEN, (Guatiao.generations(basket), many))
    for item in ITEMS
        if many
            GrownShelf.put_many(basket, item, UInt64(2))
        else
            GrownShelf.put(basket, item)
            GrownShelf.put(basket, item)
        end
    end
    close(basket)
    return UInt64(6)
end

"A shelf as the kind was born."
struct Plain <: BornShelf.Shelf end
BornShelf.count(::Plain) = UInt64(3)
function BornShelf.pack(::Plain, basket)
    push!(SEEN, (Guatiao.generations(basket), false))
    for item in ITEMS
        BornShelf.put(basket, item)
        BornShelf.put(basket, item)
    end
    close(basket)
    return UInt64(6)
end

# ---- helpers --------------------------------------------------------------------------

"A JSON text of plain data as `read_json` reads it."
to_json(x::NamedTuple) = "{" * join(["\"$k\":" * to_json(v) for (k, v) in pairs(x)], ",") * "}"
to_json(x::AbstractVector) = "[" * join(map(to_json, x), ",") * "]"
to_json(x::Guatiao.NumberText) = x.text
to_json(x::Bool) = string(x)
to_json(::Nothing) = "null"
function to_json(s::AbstractString)
    io = IOBuffer()
    print(io, '"')
    for c in s
        c == '"' ? print(io, "\\\"") : c == '\\' ? print(io, "\\\\") : c < ' ' ? print(io, "\\u", string(UInt16(c); base = 16, pad = 4)) :
            print(io, c)
    end
    print(io, '"')
    return String(take!(io))
end

"A kind of the vectors as a document holds it, with `generations` when given."
function vector_kind(v; generations = nothing)
    k = (name = v.name, floor_hash = hasproperty(v, :floor_hash) ? v.floor_hash : Guatiao.NumberText("0"),
         object = hasproperty(v, :object) ? v.object : false, slots = v.slots)
    generations === nothing || (k = merge(k, (generations = generations,)))
    return to_json(k)
end

"What evaluating `ex` in a module using Guatiao throws, shown; `nothing` when it does not."
function refusal(ex)
    m = Module()
    Core.eval(m, :(using Guatiao))
    try
        Core.eval(m, ex)
        return nothing
    catch e
        return sprint(showerror, e)
    end
end

"A table of the grown shelf kind in C memory: every slot and word filled, the header saying `size`."
function shelf_table(size)
    spec = Guatiao.kind(GrownShelf.Shelf)
    t = Libc.calloc(1, spec.size + 8 * sizeof(UInt))
    unsafe_store!(Ptr{Guatiao.GKindHeader}(t), Guatiao.GKindHeader(size, spec.floor_hash))
    for at in spec.offsets
        unsafe_store!(Ptr{UInt}(t + at), UInt(0x1000))   # never called: only whether it is null is read
    end
    unsafe_store!(Ptr{UInt}(t + spec.words[1]), UInt(spec.generations[1]))
    return t
end

function bound(table, size)
    try
        return Guatiao.bind(GrownShelf.Shelf, Ptr{Cvoid}(table), size, C_NULL)
    catch e
        return e
    end
end

shelf_libraries() = (workspace_library("shelf_library"), workspace_library("shelf_library_born"))

# ---- the description ------------------------------------------------------------------

@testset "the shared vectors: each generation's hash is the one Rust gives" begin
    file = read_json(read(joinpath(REPO, "crates", "guatiao-derive", "tests", "vectors", "floor_hash.json"), String))
    @test length(file.generations) >= 2 && any(v -> hasproperty(v, :object) && v.object, file.generations)
    for v in file.generations
        hashes = [parse(UInt32, h.text) for h in v.generations]
        text = vector_kind(v)
        @test Guatiao.kind_generation_hash(text, 0) == parse(UInt32, v.floor_hash.text)
        @test [Guatiao.kind_generation_hash(text, n) for n in eachindex(hashes)] == hashes
        past = try
            Guatiao.kind_generation_hash(text, length(hashes) + 1)
        catch e
            e
        end
        @test past isa GuatiaoError && past.status == Guatiao.NotFound
        # Read from a document, the kind keeps its slots' generations and its hashes.
        kinds = Guatiao.kinds_of("{\"kinds\": [" * vector_kind(v; generations = v.generations) * "]}")
        spec = Base.invokelatest(Guatiao.kind, kinds[v.name])
        @test spec.generations == hashes
        @test [s.since for s in spec.slots] == [hasproperty(s, :since) ? parse(Int, s.since.text) : 0 for s in v.slots]
    end
end

@testset "the shared vectors: what a kind that grew may not declare is refused in their words" begin
    file = read_json(read(joinpath(REPO, "crates", "guatiao-derive", "tests", "vectors", "floor_hash.json"), String))
    @test length(file.generations_refused) >= 3
    for v in file.generations_refused
        text = vector_kind(v)
        refused = try
            Guatiao.kind_generation_hash(text, 1)
        catch e
            e
        end
        @test refused isa GuatiaoError && refused.status == Guatiao.BadValue && occursin(v.why, refused.message)
        refused = try
            Guatiao.kinds_of("{\"kinds\": [$text]}")
        catch e
            e
        end
        @test refused isa GuatiaoError && occursin(v.why, refused.message)
    end
end

@testset "@kind refuses what a kind that grew may not declare, in the library's words" begin
    says(ex, words) = (msg = refusal(ex); msg !== nothing && occursin(words, msg))
    @test says(:(@kind K floor_hash = 1 generations = [1] begin
            @required a()::Nothing
            @required @since 1 b()::Nothing
        end), "`k.b` is required and of generation 1: a slot added after a kind was born may be absent, so it is optional")
    @test says(:(@kind K floor_hash = 1 generations = [1] begin
            @required a()::Nothing
            @since 2 b()::Nothing
        end), "generations are numbered from 1 with none left out")
    @test says(:(@kind K floor_hash = 1 generations = [1] begin
            @required a()::Nothing
            @since 1 b()::Nothing
            c()::Nothing
        end), "a generation's slots come after every earlier generation's")
    @test says(:(@kind K floor_hash = 1 generations = [1] begin
            @since 1 a()::Nothing
        end), "a kind is born with at least one slot, of generation 0")
    @test says(:(@kind K floor_hash = 1 begin
            @required a()::Nothing
            @since 1 b()::Nothing
        end), "the slots reach generation 1, and the kind holds 0 generation hashes")
    @test says(:(@kind K floor_hash = 1 generations = [1] begin
            @required a()::Nothing
        end), "no slot says `since`: a kind that never grew has no `generations`")
    @test says(:(@kind K floor_hash = 1 generations = [1] begin
            @required a()::Nothing
            @since 0 b()::Nothing
        end), "a generation is numbered from 1")
end

@testset "the shelf kinds declared by hand are the ones their documents describe" begin
    for (dir, M) in (("examples/shelf_kind", GrownShelf), ("examples/shelf_kind/born", BornShelf))
        kinds = Guatiao.kinds_of(read(joinpath(REPO, dir, "include", "shelf_kind.kinds.json"), String))
        for (name, K) in (("shelf", M.Shelf), ("basket", M.Basket))
            a, b = Guatiao.kind(K), Base.invokelatest(Guatiao.kind, kinds[name])
            @test (a.floor_hash, a.generations, a.size, a.floor, a.offsets, a.words) ==
                  (b.floor_hash, b.generations, b.size, b.floor, b.offsets, b.words)
            @test [(s.name, s.required, s.since) for s in a.slots] == [(s.name, s.required, s.since) for s in b.slots]
        end
    end
    # A kind that never grew is laid out as it was: no word, the whole table its floor.
    spec = Guatiao.kind(BornShelf.Shelf)
    @test isempty(spec.generations) && isempty(spec.words) && spec.floor == spec.size == 8 + 2 * sizeof(UInt)
end

# ---- reading a table -----------------------------------------------------------------

@testset "a table of a kind that grew is read at every generation" begin
    spec = Guatiao.kind(GrownShelf.Shelf)
    W = sizeof(UInt)
    @test spec.floor == 8 + 2W && spec.words == [8 + 2W] && spec.size == 8 + 4W

    # Every generation offered.
    t = shelf_table(spec.size)
    r = bound(t, spec.size)
    @test Guatiao.generations(r) == 2 && Guatiao.has(r, :count) && Guatiao.has(r, :capacity)

    # A table ending before generation 1: taken, its slots absent.
    t2 = shelf_table(spec.floor)
    r = bound(t2, spec.floor)
    @test Guatiao.generations(r) == 1 && Guatiao.has(r, :count) && !Guatiao.has(r, :capacity)
    refused = try
        GrownShelf.capacity(r)
    catch e
        e
    end
    @test refused isa GuatiaoError && refused.status == Guatiao.Unsupported &&
          occursin("the table ends before `capacity`, of generation 1", refused.message)
    # The holder's size bounds the reading as the header's does.
    r = bound(t, spec.floor)
    @test Guatiao.generations(r) == 1 && !Guatiao.has(r, :capacity)

    # A word of 0 with every slot of its generation null: not offered.
    unsafe_store!(Ptr{UInt}(t + spec.words[1]), UInt(0))
    unsafe_store!(Ptr{UInt}(t + spec.offsets[3]), UInt(0))
    r = bound(t, spec.size)
    @test Guatiao.generations(r) == 1 && !Guatiao.has(r, :capacity)

    # A word of 0 beside a filled slot.
    unsafe_store!(Ptr{UInt}(t + spec.offsets[3]), UInt(0x1000))
    e = bound(t, spec.size)
    @test e isa FloorMismatch && occursin("generation 1 of `shelf` fills a slot and its hash word is 0: " *
        "a table offering a generation writes its hash there", e.message)

    # A word holding another hash.
    unsafe_store!(Ptr{UInt}(t + spec.words[1]), UInt(7))
    e = bound(t, spec.size)
    @test e isa FloorMismatch && occursin("generation 1 of `shelf` was built from another declaration (0x00000007, " *
        "expected 0xb2c56ce8)", e.message)

    # A slot left null in a generation offered is absent.
    unsafe_store!(Ptr{UInt}(t + spec.words[1]), UInt(spec.generations[1]))
    unsafe_store!(Ptr{UInt}(t + spec.offsets[3]), UInt(0))
    r = bound(t, spec.size)
    @test Guatiao.generations(r) == 2 && !Guatiao.has(r, :capacity)

    # A size ending inside a generation.
    t3 = shelf_table(spec.floor + W)
    e = bound(t3, spec.floor + W)
    @test e isa FloorMismatch && occursin("the shelf table is $(spec.floor + W) bytes, which is where no generation " *
        "of the kind ends: $(spec.floor) or $(spec.size) bytes, or more than $(spec.size)", e.message)

    # Smaller than the kind was born.
    e = bound(shelf_table(spec.floor - W), spec.floor - W)
    @test e isa FloorMismatch

    # A newer table, a generation longer: nothing past this side's generations is read.
    t4 = shelf_table(spec.size + 2W)
    unsafe_store!(Ptr{UInt}(t4 + spec.size), UInt(0xdead))
    r = bound(t4, spec.size + 2W)
    @test Guatiao.generations(r) == 2 && Guatiao.has(r, :capacity)
    @test Guatiao.remote_state(r).reach == spec.size

    foreach(Libc.free, (t, t2, t3, t4))
end

@testset "a table served from Julia fills every generation's word" begin
    spec = Guatiao.kind(GrownShelf.Basket)
    for (T, many) in ((Many, true), (PutOnly, false))
        t = Guatiao.table_for(GrownShelf.Basket, T)
        @test unsafe_load(Ptr{Guatiao.GKindHeader}(t)).struct_size == spec.size
        @test unsafe_load(Ptr{UInt}(t + spec.words[1])) == UInt(spec.generations[1])
        @test (unsafe_load(Ptr{UInt}(t + spec.offsets[2])) != 0) == many
    end
    # A kind that never grew: no word, the table as it was.
    t = Guatiao.table_for(BornShelf.Basket, BornBasket)
    @test unsafe_load(Ptr{Guatiao.GKindHeader}(t)).struct_size == Guatiao.kind(BornShelf.Basket).size == 8 + 2 * sizeof(UInt)
end

# ---- hosts at each generation over the Rust libraries of both --------------------------

grown_file, born_file = shelf_libraries()
if !isfile(grown_file) || !isfile(born_file)
    @warn "skipped: GUATIAO_LIBRARY names no build of shelf_library and shelf_library_born"
    @test_skip "the Rust shelf libraries"
else
    reg = Registry("julia-generations", "0.1")
    Guatiao.scan_dir(reg, library_dir(); rules = "kind=shelf")

    @testset "a host after the kind grew reads libraries of both generations" begin
        grown = Guatiao.bind(reg, "shelf_library_pantry", GrownShelf.Shelf)
        born = Guatiao.bind(reg, "shelf_library_born_pantry", GrownShelf.Shelf)
        @test Guatiao.generations(grown) == 2 && Guatiao.generations(born) == 1
        @test Guatiao.has(grown, :capacity) && GrownShelf.capacity(grown) == 12
        @test !Guatiao.has(born, :capacity) && GrownShelf.count(born) == 3
        refused = try
            GrownShelf.capacity(born)
        catch e
            e
        end
        @test refused isa GuatiaoError && refused.status == Guatiao.Unsupported
        # The newer library packs through put_many where the basket offers it.
        b = Many(String[])
        @test GrownShelf.pack(grown, b) == 6 && b.told == ["apple*2", "pear*2", "fig*2"]
        # A basket offering put alone: the Rust library runs the kind's default body through put.
        b = PutOnly(String[])
        @test GrownShelf.pack(grown, b) == 6 && b.told == repeat(ITEMS; inner = 2)
        # The older library knows put alone.
        b = Many(String[])
        @test GrownShelf.pack(born, b) == 6 && b.told == repeat(ITEMS; inner = 2)
    end

    @testset "a host before the kind grew reads libraries of both generations" begin
        for key in ("shelf_library_pantry", "shelf_library_born_pantry")
            s = Guatiao.bind(reg, key, BornShelf.Shelf)
            @test Guatiao.generations(s) == 1 && BornShelf.count(s) == 3
            b = BornBasket(String[])
            # A grown library finds the basket lacking put_many and puts one at a time.
            @test BornShelf.pack(s, b) == 6 && b.told == repeat(ITEMS; inner = 2)
        end
    end
    close(reg)
end

# ---- Julia shelves read by Rust ---------------------------------------------------------

caller_file = workspace_library("shelf_caller")
if !isfile(caller_file)
    @warn "skipped: GUATIAO_LIBRARY names no build of shelf_caller"
    @test_skip "shelf_caller"
else
    "What shelf_caller's `run` answers of the provider under `key`."
    function shelf_report(reg, run::Symbol, key::String)
        caller = Libdl.dlopen(caller_file)
        f = Libdl.dlsym(caller, run)
        out = Guatiao.new_root()
        host = Guatiao.host(reg)
        status = GC.@preserve key begin
            gs = Guatiao.gc_safe_enter()
            s = ccall(f, UInt32, (Ptr{Cvoid}, GStr, Ptr{GValue}), host, Guatiao.gstr(key), out)
            Guatiao.gc_safe_leave(gs)
            s
        end
        @test status == 0
        return Value(out)[]
    end

    own = Registry("julia-shelves", "0.1")
    Guatiao.register_library(own, Guatiao.Library("julia_shelves", "0.1.0"; providers = [Capped, Uncapped, Plain]))
    empty!(SEEN)

    @testset "Rust after the kind grew reads a Julia shelf at each generation" begin
        r = shelf_report(own, :shelf_caller_run, "julia_shelves_capped")
        @test r["generations"] == 2 && r["count"] == 3 && r["packed"] == 6 && r["capacity"] == 12
        @test r["told"] == ["apple*2", "pear*2", "fig*2"]
        r = shelf_report(own, :shelf_caller_run, "julia_shelves_uncapped")
        @test r["generations"] == 2 && r["capacity"] === nothing
        r = shelf_report(own, :shelf_caller_run, "julia_shelves_plain")
        @test r["generations"] == 1 && r["packed"] == 6 && r["capacity"] === nothing
        @test r["told"] == repeat(ITEMS; inner = 2)
    end

    @testset "Rust before the kind grew reads a Julia shelf at each generation" begin
        for key in ("julia_shelves_capped", "julia_shelves_plain")
            r = shelf_report(own, :shelf_caller_run_born, key)
            @test r["generations"] == 1 && r["count"] == 3 && r["packed"] == 6 && r["capacity"] === nothing
            @test r["told"] == repeat(ITEMS; inner = 2)
        end
    end

    @testset "each Julia shelf read the Rust basket it was handed at its generation" begin
        # After the kind grew: two grown baskets with put_many, the Plain shelf's
        # read as generation 0; before: baskets of one generation.
        @test SEEN == [(2, true), (2, true), (1, false), (1, false), (1, false)]
    end
    close(own)
end
