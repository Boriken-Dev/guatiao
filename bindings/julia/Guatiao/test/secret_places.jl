# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

# Where a value's secrets stand: the shared vectors every language runs, and
# what the answer shows.

vector_places(list) = [Guatiao.SecretPlace(p.key, p.declared) for p in list]

@testset "the shared vectors" begin
    file = read_json(read(joinpath(REPO, "crates", "guatiao", "tests", "vectors", "secret_places.json"), String))
    @test !isempty(file.cases)
    for c in file.cases
        @testset "$(c.name)" begin
            n = Counting()
            found = secret_places(c.schema, c.value; alloc = n.alloc)
            @test found == vector_places(c.places)
            @test live(n) == 0
            hidden = redact(c.schema, c.value; placeholder = c.placeholder)
            want = Value(c.redacted)
            @test hidden[] == want[]
            close(want)
            close(hidden)
            # No value is in the answer; every secret of the file starts so.
            @test !occursin("s3cret", string(repr(found), sprint(show, found)))
        end
    end
    @info "$(length(file.cases)) secret_places cases ran"
end

@testset "a place is a path and a flag" begin
    schema = Dict{String,Any}("type" => "object",
        "properties" => Dict{String,Any}("password" => Dict{String,Any}("type" => "string", "x-sensitive" => true)))
    # A NamedTuple keeps its keys' order, which the places follow.
    found = secret_places(schema, (password = "s3cret-1", extra = 1))
    @test found == [Guatiao.SecretPlace("password", true), Guatiao.SecretPlace("extra", false)]
    @test sprint(show, found[2]) == "'extra' (not declared)"
    e = try
        secret_places(5, Dict())
    catch e
        e
    end
    @test e isa GuatiaoError && e.status == Guatiao.WrongKind
end
