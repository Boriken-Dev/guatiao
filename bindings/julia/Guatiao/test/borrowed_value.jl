# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

# Nothing given for a value a slot borrows: a `ValueRef` argument's
# `nothing` is a null value, what an `Option<T>` argument of a Rust kind
# reads as `None`; a `Union{ValueRef,Nothing}` argument's `nothing` is no
# value at all, and a null value is given as `Value(nothing)`.

module BorrowedValueTests

using Test
using Guatiao
using Guatiao: GString, GProviderError
import ..TARGET, ..REPO

const KEEPER_DOCUMENT = joinpath(REPO, "examples", "keeper_library", "keeper.kinds.json")

@kind Keeper floor_hash = 2387063185 begin
    @required @fallible keep(value::ValueRef)::String
    @required @fallible keep_if(value::Union{ValueRef,Nothing})::String
end

said(v) = Guatiao.isnull(v) ? "null" : "number $(v[])"

struct Says <: Keeper end
keep(::Says, value) = said(value)
keep_if(::Says, value) = value === nothing ? "nothing" : said(value)

"Calls `keep` through the table with a null pointer, as a caller taking it for nullable would."
function keep_given_no_value(reg, id)
    table, _, ctx = Guatiao.provider_table(reg, id; kind = "keeper")
    slot = unsafe_load(Ptr{Ptr{Cvoid}}(table + 8))
    out = Ref(Guatiao.NO_STRING)
    err = Ref(GProviderError(0, Guatiao.NO_STRING))
    return GC.@preserve out err ccall(slot, UInt32, (Ptr{Cvoid}, Ptr{Cvoid}, Ptr{GString}, Ptr{GProviderError}),
        ctx, C_NULL, out, err)
end

@testset "a Julia keeper served and called" begin
    reg = Registry("julia-keeper", "0.1")
    lib = Guatiao.Library("julia_keeper", "0.1.0"; providers = [Says])
    Guatiao.register_library(reg, lib)
    k = Guatiao.bind(reg, "julia_keeper_says", Keeper)
    @test keep(k, nothing) == "null"
    @test keep(k, 7) == "number 7"
    @test keep_if(k, nothing) == "nothing"
    @test keep_if(k, Value(nothing)) == "null"
    @test keep_if(k, 7) == "number 7"
    @test keep_given_no_value(reg, "julia_keeper_says") == UInt32(Guatiao.NullArgument)
    close(reg)
    close(lib)
end

@testset "the kind read from its description is the one declared" begin
    kinds = Guatiao.kinds_of(read(KEEPER_DOCUMENT, String))
    K = kinds["keeper"]
    @test [s.name for s in Guatiao.kind(K).slots] == [s.name for s in Guatiao.kind(Keeper).slots]
    @test [[sh.type for sh in s.args] for s in Guatiao.kind(K).slots] == [[nothing], [Nothing]]
    @test Guatiao.kind(K).floor_hash == Guatiao.kind(Keeper).floor_hash
end

@testset "a Rust keeper's Option<i64> reads nothing as None" begin
    reg = Registry("julia-keeper-rust", "0.1")
    Guatiao.scan_dir(reg, TARGET; rules = "kind=keeper")
    document = Guatiao.kind_descriptions(reg, "keeper_library_keeps")
    kinds = Base.invokelatest(Guatiao.kinds_of, document)
    close(document)
    into = parentmodule(kinds["keeper"])
    k = Base.invokelatest(Guatiao.bind, reg, "keeper_library_keeps", kinds["keeper"])
    @test Base.invokelatest(getfield(into, :keep), k, nothing) == "none"
    @test Base.invokelatest(getfield(into, :keep), k, 7) == "number 7"
    @test Base.invokelatest(getfield(into, :keep_if), k, nothing) == "nothing"
    @test Base.invokelatest(getfield(into, :keep_if), k, Value(nothing)) == "null"
    @test keep_given_no_value(reg, "keeper_library_keeps") == UInt32(Guatiao.NullArgument)
    close(reg)
end

end
