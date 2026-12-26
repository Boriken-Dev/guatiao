# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

# A stored secret does not follow a changed destination: the shared vectors
# every language runs, and what a refusal says.

vector_bounds(list) = [Guatiao.Bound(b.key, hasproperty(b, :by) ? b.by : nothing) for b in list]

"What `f` throws, or `nothing`."
caught(f) =
    try
        f()
        nothing
    catch e
        e
    end

@testset "the shared vectors" begin
    file = read_json(read(joinpath(REPO, "crates", "guatiao", "tests", "vectors", "destinations.json"), String))
    @test !isempty(file.cases)
    refusals = 0
    for c in file.cases
        @testset "$(c.name)" begin
            n = Counting()
            given = (c.schema, c.submitted, c.stored)
            changed = destinations_changed(given...; placeholder = c.placeholder, alloc = n.alloc)
            @test changed == vector_bounds(c.changed)
            if hasproperty(c, :refused)
                refusals += 1
                e = caught(() -> unredact(given...; placeholder = c.placeholder, alloc = n.alloc))
                @test e isa SecretsRefused
                @test e.refused == vector_bounds(c.refused)
                # Every secret of the file starts with s3cret.
                shown = sprint(showerror, e)
                @test !occursin("s3cret", string(shown, repr(e), repr(changed)))
                @test all(b -> occursin(b.key, shown), e.refused)
            else
                back = unredact(given...; placeholder = c.placeholder, alloc = n.alloc)
                want = Value(c.value)
                @test back[] == want[]
                close(want)
                close(back)
            end
            @test live(n) == 0
        end
    end
    @test refusals > 0
end

@testset "a refusal names each secret, and another failure is none" begin
    e = SecretsRefused([Guatiao.Bound("server.password", "server.host"), Guatiao.Bound("token")])
    @test Guatiao.status(e) == Guatiao.BadValue
    @test sprint(showerror, e) == "SecretsRefused: these secrets have to be typed again: " *
        "'server.password' ('server.host' changed), 'token' (nothing is stored for it)"
    # Nested past the walk's bound, a position the schema does describe.
    deep, schema = "x", Dict{String,Any}("type" => "string")
    for _ in 1:200
        deep = Any[deep]
        schema = Dict{String,Any}("type" => "array", "items" => schema)
    end
    e = caught(() -> unredact(schema, deep, deep))
    @test e isa GuatiaoError && e.status == Guatiao.BadValue
    e = caught(() -> destinations_changed(5, Dict(), Dict()))
    @test e isa GuatiaoError && e.status == Guatiao.WrongKind
end
