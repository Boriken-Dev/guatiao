# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

# The check's answer (only `true` accepts), its own registry (busy), and a
# script source reading on its engine's own thread.

"The calling OS thread's id."
os_thread() = Sys.iswindows() ? Int(ccall((:GetCurrentThreadId, "kernel32"), UInt32, ())) :
    Int(ccall(:pthread_self, UInt, ()))

"The guatiao-source-rhai build: `GUATIAO_RHAI_SOURCE`, else its debug build, else `nothing` after saying why."
function rhai_source()
    target = Sys.iswindows() && Sys.ARCH == :x86_64 ? joinpath("x86_64-pc-windows-msvc", "debug") : "debug"
    named = get(ENV, "GUATIAO_RHAI_SOURCE", joinpath(REPO, "crates", "guatiao-source-rhai", "target", target,
        Guatiao.library_filename("guatiao_source_rhai")))
    isfile(named) && return named
    println("skipping the Rhai source tests: no guatiao-source-rhai build at $named (set GUATIAO_RHAI_SOURCE)")
    return nothing
end

const RHAI_KINDS = joinpath(REPO, "examples", "greeter_kind", "include", "greeter_kind.kinds.json")
const RHAI_CONFIG = Dict("dirs" => [joinpath(REPO, "examples", "rhai_provider")], "kinds" => [RHAI_KINDS])

@testset "answers other than true refuse, naming the answer" begin
    greeter = build_c_greeter()
    if greeter === nothing
        @test_skip "no C compiler"
    else
        file = joinpath(greeter, Guatiao.library_filename("c_greeter"))
        for (answer, named) in ((nothing, "nothing"), (false, "false"), (0, "0"), (1, "1"),
                                ("true", "\"true\""), ([true], "Bool[1]"))
            Registry("julia-verify-answer", "1.0") do reg
                Guatiao.set_verify!(reg, c -> answer)
                report = Guatiao.load_file(reg, file)
                @test occursin("the host's check answered $named, not true", report["failed"])
                @test isempty(Guatiao.libraries(reg))
            end
        end
        Registry("julia-verify-answer", "1.0") do reg
            Guatiao.set_verify!(reg, c -> true)
            @test haskey(Guatiao.load_file(reg, file), "loaded")
        end
    end
end

@testset "a check that calls its own registry is answered busy" begin
    greeter = build_c_greeter()
    if greeter === nothing
        @test_skip "no C compiler"
    else
        file = joinpath(greeter, Guatiao.library_filename("c_greeter"))
        Registry("julia-verify-busy", "1.0") do reg
            seen = Ref{Any}(nothing)
            Guatiao.set_verify!(reg, c -> begin
                seen[] = try
                    Guatiao.set_priority!(reg, "x", 1)
                    :answered
                catch e
                    e
                end
                true
            end)
            Guatiao.load_file(reg, file)
            @test seen[] isa GuatiaoError && seen[].status == Guatiao.Busy
        end
    end
end

@testset "the Rhai source: the check runs on the engine's thread and its answer holds" begin
    source = rhai_source()
    if source === nothing
        @test_skip "no guatiao-source-rhai build"
    else
        main = os_thread()
        for refuse in (false, true)
            seen = Tuple{Symbol,String,Int}[]
            Registry("julia-rhai-verified", "1.0") do reg
                Guatiao.set_verify!(reg, c -> begin
                    name = basename(c.path)
                    push!(seen, (c.role, name, os_thread()))
                    refuse && name == "rhai_greeter.rhai" && error("rhai_greeter.rhai is not pinned")
                    true
                end)
                Guatiao.add_source_file!(reg, source, RHAI_CONFIG)
                changed = Guatiao.refresh!(reg)
                script = filter(s -> s[2] == "rhai_greeter.rhai", seen)
                @test !isempty(script) && all(s -> s[1] == :file, script)
                @test any(s -> s[3] != main, script)
                if refuse
                    @test isempty(changed["loaded"])
                    @test any(r -> occursin("rhai_greeter.rhai is not pinned", r["why"]), changed["refused"])
                else
                    @test [l["id"] for l in changed["loaded"]] == ["rhai_greeter"]
                    @test !isempty(Guatiao.providers(reg, "greeter"))
                end
            end
        end
    end
end
