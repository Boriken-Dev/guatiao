# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

# A registry's verified loading through the binding's own callback: a
# check over the exact bytes, refusing and accepting, and the race probe.

using SHA

digest_of(path) = "sha256:" * bytes2hex(sha256(read(path)))

"""
The checked marker library and its replacement, compiled to ids of their
own: each initialiser appends its id to `marker`. `library` is a copy of
the checked one. `nothing` without a C compiler.
"""
function marker_pair()
    dir = scratch("verify")
    marker = joinpath(dir, "marker.txt")
    build(id) = build_c(joinpath(C_CONSUMER, "ctor_marker.c"), joinpath(dir, "build"), id;
        defines = ["MARKER_FILE=\"$(replace(marker, '\\' => '/'))\"", "MARKER_ID=\"$id\""])
    checked = build("verified_checked")
    swapped = build("verified_swapped")
    (checked === nothing || swapped === nothing) && return nothing
    library = joinpath(dir, "library" * splitext(checked)[2])
    cp(checked, library)
    return (; dir, marker, library, replacement = swapped)
end

ran(marker) = isfile(marker) ? split(read(marker, String)) : String[]

@testset "a refusing check over the C greeter loads nothing" begin
    greeter = build_c_greeter()
    if greeter === nothing
        @test_skip "no C compiler"
    else
        file = joinpath(greeter, Guatiao.library_filename("c_greeter"))
        seen = Guatiao.Checked[]
        Registry("julia-verify-refuse", "1.0") do reg
            Guatiao.set_verify!(reg, c -> (push!(seen, c); error("c_greeter is not pinned")))
            report = Guatiao.load_file(reg, file)
            @test occursin("c_greeter is not pinned", report["failed"])
            @test report["digest"] == digest_of(file)
            @test isempty(Guatiao.libraries(reg))
        end
        @test [c.role for c in seen] == [:library]
        @test seen[1].data == read(file)
        @test Guatiao.digest(seen[1]) == digest_of(file)
        @test basename(seen[1].path) == Guatiao.library_filename("c_greeter")
    end
end

@testset "an accepting check over the C greeter loads it and the report says so" begin
    greeter = build_c_greeter()
    if greeter === nothing
        @test_skip "no C compiler"
    else
        file = joinpath(greeter, Guatiao.library_filename("c_greeter"))
        Registry("julia-verify-accept", "1.0") do reg
            Guatiao.set_verify!(reg, c -> true)
            report = Guatiao.load_file(reg, file)
            @test report["loaded"]["verified"]["digest"] == digest_of(file)
            @test report["loaded"]["verified"]["allowances"] == []
            @test !isempty(Guatiao.providers(reg, "greeter"))
        end
    end
end

@testset "the race probe: the check replaces the file and the checked bytes map" begin
    p = marker_pair()
    if p === nothing
        @test_skip "no C compiler"
    else
        checked_bytes = read(p.library)
        replacement = read(p.replacement)
        shown = Vector{Vector{UInt8}}()
        Registry("julia-verify-race", "1.0") do reg
            Guatiao.set_verify!(reg, c -> (push!(shown, c.data); write(c.path, replacement); true);
                placement = :copy, dir = joinpath(p.dir, "copies"))
            report = Guatiao.load_file(reg, p.library)
            @test report["loaded"]["id"] == "verified_checked"
            @test read(report["loaded"]["verified"]["copy"]) == checked_bytes
        end
        @test shown == [checked_bytes]
        @test read(p.library) == replacement
        @test ran(p.marker) == ["verified_checked"]
    end
end

@testset "the same swap with no check maps the replacement" begin
    p = marker_pair()
    if p === nothing
        @test_skip "no C compiler"
    else
        write(p.library, read(p.replacement))
        Registry("julia-verify-control", "1.0") do reg
            report = Guatiao.load_file(reg, p.library)
            @test report["loaded"]["id"] == "verified_swapped"
            @test !haskey(report["loaded"], "verified")
        end
        @test ran(p.marker) == ["verified_swapped"]
    end
end

@testset "a refused library never runs and an accepted one does" begin
    p = marker_pair()
    if p === nothing
        @test_skip "no C compiler"
    else
        Registry("julia-verify-marker", "1.0") do reg
            Guatiao.set_verify!(reg, c -> false)
            @test haskey(Guatiao.load_file(reg, p.library), "failed")
            Guatiao.set_verify!(reg, c -> throw(GuatiaoError(Guatiao.BadValue, "bad bytes")))
            @test occursin("bad bytes", Guatiao.load_file(reg, p.library)["failed"])
            @test isempty(ran(p.marker))
            Guatiao.set_verify!(reg, c -> true)
            @test Guatiao.load_file(reg, p.library)["loaded"]["id"] == "verified_checked"
            @test ran(p.marker) == ["verified_checked"]
            Guatiao.set_verify!(reg, nothing)
        end
    end
end

@testset "a setting the core cannot take is refused and changes nothing" begin
    Registry("julia-verify-bad", "1.0") do reg
        accept = c -> true
        @test_throws GuatiaoError Guatiao.set_verify!(reg, accept; allow = [:everything])
        @test_throws GuatiaoError Guatiao.set_verify!(reg, accept; placement = :copy)
        @test_throws GuatiaoError Guatiao.set_verify!(reg, accept; placement = :nowhere)
        @test reg.verifying === nothing
        @test isempty(Guatiao.VERIFY_STATES)
    end
end

@testset "replacing the setting and closing the registry free the callback state" begin
    reg = Registry("julia-verify-release", "1.0")
    Guatiao.set_verify!(reg, c -> true)
    first_state = reg.verifying
    Guatiao.set_verify!(reg, c -> true)
    @test first_state.released
    second_state = reg.verifying
    @test !second_state.released
    close(reg)
    @test second_state.released
    @test isempty(Guatiao.VERIFY_STATES)
end

@testset "the header names the placement, role and allowance codes" begin
    text = read(HEADER, String)
    named = Dict(m.captures[1] => parse(Int, m.captures[2])
                 for m in eachmatch(r"#define GUATIAO_(VERIFY_ALLOW_[A-Z_]+|ROLE_[A-Z]+|PLACEMENT_[A-Z]+) (\d+)", text))
    @test sort([v for (k, v) in named if startswith(k, "VERIFY_ALLOW_")]) == sort(collect(values(Guatiao.VERIFY_ALLOW)))
    for (i, role) in enumerate(Guatiao.VERIFY_ROLES)
        @test named["ROLE_" * uppercase(String(role))] == i - 1
    end
    for (placement, code) in Guatiao.VERIFY_PLACEMENTS
        @test named["PLACEMENT_" * uppercase(String(placement))] == code
    end
end
include("verify_threads.jl")
