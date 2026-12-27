# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

# Secrets: wiping_alloc(), is_sensitive, show hiding [sensitive], reveal(f, n),
# wipe!, and @sensitive on a kind's slots.

using GreeterKind, JlGreeter

const SENSITIVE_SECRET = "hunter2-secret"

# ---- a watching allocator: counts blocks freed while still holding the secret ----

const WATCH_LOCK = ReentrantLock()
const WATCH_HELD = Ref(0)
const WATCH_BYTES = Vector{UInt8}(SENSITIVE_SECRET)

function watch_alloc_fn(ctx::Ptr{Cvoid}, size::Csize_t, align::Csize_t)::Ptr{Cvoid}
    base = unsafe_load(binding_alloc())
    return ccall(base.alloc, Ptr{Cvoid}, (Ptr{Cvoid}, Csize_t, Csize_t), base.ctx, size, align)
end

function watch_free_fn(ctx::Ptr{Cvoid}, p::Ptr{Cvoid}, size::Csize_t, align::Csize_t)::Cvoid
    if p != C_NULL && size >= length(WATCH_BYTES)
        bytes = unsafe_wrap(Vector{UInt8}, Ptr{UInt8}(p), Int(size))
        n = length(WATCH_BYTES)
        for i in 1:(length(bytes) - n + 1)
            if @view(bytes[i:i+n-1]) == WATCH_BYTES
                lock(WATCH_LOCK) do
                    WATCH_HELD[] += 1
                end
                break
            end
        end
    end
    base = unsafe_load(binding_alloc())
    ccall(base.free, Cvoid, (Ptr{Cvoid}, Ptr{Cvoid}, Csize_t, Csize_t), base.ctx, p, size, align)
    return nothing
end

function watching_alloc()
    a = Ptr{GAlloc}(Libc.calloc(1, sizeof(GAlloc)))
    unsafe_store!(a, GAlloc(sizeof(GAlloc), C_NULL,
        @cfunction(watch_alloc_fn, Ptr{Cvoid}, (Ptr{Cvoid}, Csize_t, Csize_t)),
        @cfunction(watch_free_fn, Cvoid, (Ptr{Cvoid}, Ptr{Cvoid}, Csize_t, Csize_t)), C_NULL, UInt32(0)))
    return a
end

# ---- kinds and providers for sensitive slots -----------------------------------

module SensitiveKinds
using Guatiao: @kind, @required, @fallible, @sensitive, ValueRef, MapRef, ListRef, Lent, Taken

@kind SensitiveVault floor_hash = 3988188681 name = "vault" begin
    @required @fallible @sensitive read_secret(key::String)::ValueRef
    @required @fallible @sensitive all_secrets()::MapRef
    @required @fallible @sensitive secret_pin()::String
    @required vault_name()::String
end

@kind PlainSensitiveVault floor_hash = 3988188681 name = "vault_unmarked" begin
    @required @fallible read_secret(key::String)::ValueRef
    @required @fallible all_secrets()::MapRef
    @required @fallible secret_pin()::String
    @required vault_name()::String
end

@kind SensitiveProbe floor_hash = 5151 name = "sensitive_probe" begin
    @required @fallible @sensitive probe(key::String, blob::Vector{UInt8}, tree::ValueRef, handed::Taken{MapRef}, items::Taken{ListRef})::Bool
    @required @sensitive quiet()::String
end

@kind BorrowAndLend floor_hash = 77 name = "borrow_and_lend" begin
    @required @fallible inspect_and_mark(borrowed::ValueRef, lent::Lent{MapRef})::Bool
end
end

using .SensitiveKinds: SensitiveVault, PlainSensitiveVault, BorrowAndLend, SensitiveProbe,
    read_secret, all_secrets, secret_pin, vault_name, inspect_and_mark, probe, quiet

struct VaultKeeper <: SensitiveVault end
function SensitiveKinds.read_secret(::VaultKeeper, key::String)
    isempty(key) && throw(GuatiaoError(Guatiao.BadValue, "nobody's secret"))
    return Dict("key" => key, "secret" => SENSITIVE_SECRET)
end
SensitiveKinds.all_secrets(::VaultKeeper) = Dict("secret" => SENSITIVE_SECRET)
SensitiveKinds.secret_pin(::VaultKeeper) = SENSITIVE_SECRET
SensitiveKinds.vault_name(::VaultKeeper) = "keeper"

struct PlainVaultKeeper <: PlainSensitiveVault end
function SensitiveKinds.read_secret(::PlainVaultKeeper, key::String)
    isempty(key) && throw(GuatiaoError(Guatiao.BadValue, "nobody's secret"))
    return Dict("key" => key, "secret" => SENSITIVE_SECRET)
end
SensitiveKinds.all_secrets(::PlainVaultKeeper) = Dict("secret" => SENSITIVE_SECRET)
SensitiveKinds.secret_pin(::PlainVaultKeeper) = SENSITIVE_SECRET
SensitiveKinds.vault_name(::PlainVaultKeeper) = "keeper"

struct NativeVaultKeeper <: SensitiveVault end
function SensitiveKinds.read_secret(::NativeVaultKeeper, key::String)
    isempty(key) && throw(GuatiaoError(Guatiao.BadValue, "nobody's secret"))
    return Value(Dict("key" => key, "secret" => SENSITIVE_SECRET); alloc = wiping_alloc())
end
SensitiveKinds.all_secrets(::NativeVaultKeeper) = Value(Dict("secret" => SENSITIVE_SECRET); alloc = wiping_alloc())
SensitiveKinds.secret_pin(::NativeVaultKeeper) = Value(SENSITIVE_SECRET; alloc = wiping_alloc())
SensitiveKinds.vault_name(::NativeVaultKeeper) = "native"

struct Prober <: SensitiveProbe
    check_fn::Function
end
function SensitiveKinds.probe(p::Prober, key::String, blob::Vector{UInt8}, tree, handed, items)
    p.check_fn(key, blob, tree, handed, items)
    return true
end
SensitiveKinds.quiet(::Prober) = throw(GuatiaoError(Guatiao.BadValue, SENSITIVE_SECRET))

struct LendProber <: BorrowAndLend
    check_fn::Function
end
function SensitiveKinds.inspect_and_mark(p::LendProber, borrowed::ValueRef, lent::MapRef)
    p.check_fn(borrowed, lent)
    return true
end

# ---- tests ---------------------------------------------------------------------

@testset "an allocator the caller wrote is wiping when it claims the bit" begin
    claiming = watching_alloc()
    @test !Guatiao.guatiao_alloc_is_wiping(claiming)
    plain = Value("x"; alloc = claiming)
    @test !is_sensitive(plain)
    close(plain)
    old = unsafe_load(claiming)
    unsafe_store!(claiming, GAlloc(old.struct_size, old.ctx, old.alloc, old.free, old.release, Guatiao.ALLOC_WIPES))
    @test Guatiao.guatiao_alloc_is_wiping(claiming)
    secret = Value("x"; alloc = claiming)
    @test is_sensitive(secret)
    close(secret)
    unsafe_store!(claiming, GAlloc(old.struct_size, old.ctx, old.alloc, old.free, old.release, UInt32(0x80000000)))
    @test !Guatiao.guatiao_alloc_is_wiping(claiming)
    Libc.free(claiming)
end

@testset "wiping_alloc, is_sensitive, and show" begin
    @test Guatiao.guatiao_alloc_is_wiping(wiping_alloc())
    @test !Guatiao.guatiao_alloc_is_wiping(binding_alloc())

    secret = Value(Dict("secret" => SENSITIVE_SECRET, "count" => 2); alloc = wiping_alloc())
    @test is_sensitive(secret)
    @test is_sensitive(secret["secret"])
    @test is_sensitive(secret["count"])
    @test sprint(show, secret) == "Guatiao.Value([sensitive])"
    @test !occursin(SENSITIVE_SECRET, sprint(show, secret))

    # Copying a secret into the default allocator keeps it in the wiping allocator.
    copied = Value(secret)
    @test is_sensitive(copied)
    @test sprint(show, copied) == "Guatiao.Value([sensitive])"
    close(copied)

    # A plain map carrying a sensitive node reports sensitive on the map and child.
    outer = Value(Dict("pub" => "visible"))
    outer["sec"] = secret
    @test is_sensitive(outer)
    @test !is_sensitive(outer["pub"])
    @test is_sensitive(outer["sec"])
    @test sprint(show, outer) == "Guatiao.Value([sensitive])"
    close(outer)
    close(secret)

    plain = Value(Dict("user" => "alice"))
    @test !is_sensitive(plain)
    @test occursin("alice", sprint(show, plain))
    close(plain)

    # Wire and redact accept wiping_alloc() too.
    w = from_wire(to_wire(Value(SENSITIVE_SECRET)); alloc = wiping_alloc())
    @test is_sensitive(w)
    @test reveal(collect, w) == codeunits(SENSITIVE_SECRET)
    close(w)

    r = redact(Dict("type" => "object", "properties" => Dict("s" => Dict("type" => "string", "x-sensitive" => true))),
        Dict("s" => SENSITIVE_SECRET); alloc = wiping_alloc())
    @test is_sensitive(r) && r["s"][] == "[redacted]"
    close(r)
end

@testset "unredact puts untouched secrets back" begin
    schema = Dict("type" => "object", "properties" => Dict(
        "user" => Dict("type" => "string"),
        "password" => Dict("type" => "string", "x-sensitive" => true),
        "recovery" => Dict("type" => "array", "items" => Dict("type" => "string", "x-sensitive" => true))))
    stored = Dict("user" => "ana", "password" => "hunter2", "recovery" => ["r1", "r2"])
    shown = redact(schema, stored)
    same = unredact(schema, shown, stored)
    @test same["password"][] == "hunter2" && same["recovery"][2][] == "r2" && same["user"][] == "ana"
    close(same); close(shown)

    form = Dict("user" => "ana", "password" => "new", "recovery" => ["[redacted]", "typed"])
    back = unredact(schema, form, stored)
    @test back["password"][] == "new" && back["recovery"][1][] == "r1" && back["recovery"][2][] == "typed"
    close(back)

    star = unredact(schema, Dict("password" => "*"), stored; placeholder = "*")
    @test star["password"][] == "hunter2"
    close(star)

    more = Dict("recovery" => ["[redacted]", "[redacted]", "[redacted]"])
    e = try unredact(schema, more, stored); nothing catch e; e end
    @test e isa SecretsRefused && Guatiao.status(e) == Guatiao.BadValue
    @test e.refused == [Guatiao.Bound("recovery[$i]") for i in 0:2]
    e = try unredact(5, form, stored); nothing catch e; e end
    @test e isa GuatiaoError && e.status == Guatiao.WrongKind
end

@testset "reveal reads without copying and ends with the block" begin
    secret = Value(SENSITIVE_SECRET; alloc = wiping_alloc())
    ptr = GC.@preserve secret unsafe_load(Guatiao.payload_ptr(Guatiao.GString, Guatiao.root_node(secret))).ptr
    kept_view = nothing
    reveal(secret) do bytes
        kept_view = bytes
        @test bytes isa Guatiao.RevealedBytes
        @test bytes isa AbstractVector{UInt8}
        @test bytes == codeunits(SENSITIVE_SECRET)
        @test bytes.ptr == ptr
        @test_throws Exception pointer(bytes)
        @test_throws ArgumentError (bytes[1] = UInt8('X'))
        @test !occursin(SENSITIVE_SECRET, sprint(show, bytes))
        # No printing path prints the bytes, as text or as hex.
        shown = [
            sprint(show, MIME"text/plain"(), bytes),
            repr(MIME"text/plain"(), bytes),
            sprint(print, bytes),
            string(bytes),
            sprint(summary, bytes),
            sprint(io -> display(TextDisplay(io), bytes)),
        ]
        for s in shown
            @test !occursin(SENSITIVE_SECRET, s)
            @test !occursin("0x68", s)
            @test !occursin("104", s)
            @test occursin(string(length(SENSITIVE_SECRET)), s)
        end
    end
    @test_throws InvalidStateException length(kept_view)
    @test_throws InvalidStateException kept_view[1]
    @test kept_view.ptr == C_NULL && kept_view.len == 0
    @test occursin("ended", sprint(show, kept_view))
    close(secret)

    # Numbers and bytes are revealable too; empty slices and maps/lists behave cleanly.
    list_secret = Value([SENSITIVE_SECRET]; alloc = wiping_alloc())
    @test reveal(collect, list_secret[1]) == codeunits(SENSITIVE_SECRET)
    close(list_secret)

    num = Value(NumberText("12345"); alloc = wiping_alloc())
    @test reveal(collect, num) == codeunits("12345")
    close(num)

    raw = Value(UInt8[0x00, 0x01, 0xff]; alloc = wiping_alloc())
    @test reveal(collect, raw) == UInt8[0x00, 0x01, 0xff]
    close(raw)

    for empty_val in (Value(""; alloc = wiping_alloc()), Value(UInt8[]; alloc = wiping_alloc()))
        @test reveal(bytes -> (length(bytes), collect(bytes)), empty_val) == (0, UInt8[])
        close(empty_val)
    end

    for bad in (Value(Dict("a" => 1)), Value([1]), Value(true), Value(nothing))
        @test_throws GuatiaoError reveal(identity, bad)
        close(bad)
    end
end

@testset "reveal guards against closing, wiping, mutating, handing over, and lending" begin
    reg_guard = Registry("julia-sensitive-lend", "0.1")
    Guatiao.register_library(reg_guard, Guatiao.Library("julia_sensitive_guard_kind", "0.1.0"; providers = [VaultKeeper]))
    # Also test GreeterKind.check (lent) and greet_from (taken) via a Julia provider.
    Guatiao.register_library(reg_guard, JlGreeter)
    g = Guatiao.bind(reg_guard, "JlGreeter_hello", Greeter)

    v = Value(Dict("name" => "bo", "secret" => SENSITIVE_SECRET); alloc = wiping_alloc())
    reveal(v["secret"]) do _
        @test_throws InvalidStateException close(v)
        @test_throws InvalidStateException wipe!(v)
        @test_throws InvalidStateException (v["extra"] = "x")
        @test_throws InvalidStateException delete!(v, "name")
        @test_throws InvalidStateException empty!(v)
        @test_throws InvalidStateException merge!(v, Value(Dict("x" => 1)))
        @test_throws InvalidStateException GreeterKind.check(g, v)
        @test_throws InvalidStateException GreeterKind.greet_from(g, v)
        # Nested reveal on the same Value is allowed.
        @test reveal(bytes -> bytes == codeunits("bo"), v["name"])
        # Another task cannot close or wipe while reveal holds it.
        @test fetch(@async try close(v); :ok catch e; e end) isa InvalidStateException
        @test fetch(@async try wipe!(v); :ok catch e; e end) isa InvalidStateException
    end
    @test isopen(v)

    # A view borrowed via FFI.borrow counts against the owning Value.
    borrowed = Guatiao.FFI.borrow(v, () -> Guatiao.require_node(v["secret"]))
    reveal(borrowed) do bytes
        @test bytes == codeunits(SENSITIVE_SECRET)
        @test_throws InvalidStateException close(v)
        @test_throws InvalidStateException wipe!(v)
    end
    close(v)

    # A view not backed by a Value (a registry's borrowed schema) uses a private wiping copy.
    schema_view = Guatiao.provider_config(reg_guard, "JlGreeter_shouter")
    reveal(schema_view["properties"]["prefix"]["type"]) do bytes
        @test bytes == codeunits("string")
        close(reg_guard)
        @test bytes == codeunits("string")
    end
end

@testset "lending a value refuses reveal, close, wipe, and borrowing the same value" begin
    v = Value(Dict("name" => "bo", "secret" => SENSITIVE_SECRET); alloc = wiping_alloc())
    probed = Ref(false)
    prober = LendProber() do borrowed, lent
        probed[] = true
        @test_throws InvalidStateException reveal(identity, v["secret"])
        @test_throws InvalidStateException close(v)
        @test_throws InvalidStateException wipe!(v)
        @test_throws InvalidStateException (v["x"] = 1)
        # A view lent to the callee can itself be revealed (private copy).
        @test reveal(bytes -> bytes == codeunits(SENSITIVE_SECRET), lent["secret"])
        lent["checked"] = "yes"
    end
    table = Guatiao.table_for(BorrowAndLend, LendProber)
    ctx = Guatiao.hold(prober)
    remote = Guatiao.bind(BorrowAndLend, table, Guatiao.kind(BorrowAndLend).size, ctx)
    try
        other = Value(Dict("k" => "v"))
        @test inspect_and_mark(remote, other, v) === true
        @test probed[]
        @test v["checked"][] == "yes"
        # Passing the same Value as both borrowed and lent in one call is refused.
        @test_throws InvalidStateException inspect_and_mark(remote, v, v)
        close(other)
    finally
        Guatiao.release(ctx)
        close(v)
    end
end

@testset "wipe! overwrites a tree in an allocator that does not" begin
    ctrl_alloc = watching_alloc()
    lock(WATCH_LOCK) do
        WATCH_HELD[] = 0
    end
    Value(Dict("password" => SENSITIVE_SECRET, SENSITIVE_SECRET => UInt8[1]); alloc = ctrl_alloc) |> close
    @test lock(() -> WATCH_HELD[], WATCH_LOCK) >= 2
    Libc.free(ctrl_alloc)

    w_alloc = watching_alloc()
    lock(WATCH_LOCK) do
        WATCH_HELD[] = 0
    end
    secret = Value(Dict("password" => SENSITIVE_SECRET, SENSITIVE_SECRET => UInt8[1]); alloc = w_alloc)
    @test wipe!(secret) === secret
    @test lock(() -> WATCH_HELD[], WATCH_LOCK) == 0
    @test Guatiao.isnull(secret)
    @test isopen(secret)
    close(secret)
    @test !isopen(secret)
    @test_throws InvalidStateException wipe!(secret)
    Libc.free(w_alloc)
end

@testset "@sensitive slots answer a Value in the wiping allocator" begin
    @test Guatiao.kind(SensitiveVault).floor_hash == Guatiao.kind(PlainSensitiveVault).floor_hash
    @test [s.sensitive for s in Guatiao.kind(SensitiveVault).slots] == [true, true, true, false]
    @test [s.sensitive for s in Guatiao.kind(PlainSensitiveVault).slots] == [false, false, false, false]

    reg = Registry("julia-vault", "0.1")
    lib = Guatiao.Library("julia_vault", "0.1.0"; providers = [VaultKeeper, PlainVaultKeeper, NativeVaultKeeper])
    Guatiao.register_library(reg, lib)

    for key in ("julia_vault_vault_keeper", "julia_vault_native_vault_keeper")
        vault = Guatiao.bind(reg, key, SensitiveVault)
        ans = read_secret(vault, "k")
        @test ans isa Value && is_sensitive(ans)
        @test Guatiao.guatiao_alloc_is_wiping(ans.alloc)
        @test !occursin(SENSITIVE_SECRET, sprint(show, ans))
        @test reveal(bytes -> bytes == codeunits(SENSITIVE_SECRET), ans["secret"])
        close(ans)

        all_map = all_secrets(vault)
        @test all_map isa Value && is_sensitive(all_map)
        @test Guatiao.guatiao_alloc_is_wiping(all_map.alloc)
        @test reveal(bytes -> bytes == codeunits(SENSITIVE_SECRET), all_map["secret"])
        close(all_map)

        pin = secret_pin(vault)
        @test pin isa Value && is_sensitive(pin)
        @test Guatiao.guatiao_alloc_is_wiping(pin.alloc)
        @test reveal(bytes -> bytes == codeunits(SENSITIVE_SECRET), pin)
        close(pin)

        lbl = vault_name(vault)
        @test lbl isa String && lbl in ("keeper", "native")

        # A sensitive slot's refusal keeps its status and never its words.
        e = try read_secret(vault, "") catch e; e end
        @test e isa GuatiaoError && e.status == Guatiao.BadValue && e.message == "[sensitive]"
        @test !occursin("nobody", sprint(showerror, e)) && !occursin("nobody", sprint(show, e))
    end

    plain = Guatiao.bind(reg, "julia_vault_plain_vault_keeper", PlainSensitiveVault)
    e = try read_secret(plain, "") catch e; e end
    @test e isa GuatiaoError && e.status == Guatiao.BadValue && occursin("nobody's secret", e.message)
    plain_pin = secret_pin(plain)
    @test plain_pin isa String && plain_pin == SENSITIVE_SECRET
    plain_read = read_secret(plain, "k")
    @test plain_read isa Value && !is_sensitive(plain_read)
    close(plain_read)

    close(reg)
    close(lib)
end

@testset "kind descriptions carry the sensitive mark and load back" begin
    doc = Dict(
        "kinds" => [
            Dict(
                "name" => "vault",
                "floor_hash" => 3988188681,
                "object" => false,
                "slots" => [
                    Dict("name" => "read", "required" => true, "fallible" => true, "sensitive" => true,
                        "args" => [Dict("name" => "key", "type" => "str")],
                        "answer" => Dict("type" => "value")),
                    Dict("name" => "all", "required" => true, "fallible" => true, "sensitive" => true,
                        "args" => Any[], "answer" => Dict("type" => "map")),
                    Dict("name" => "pin", "required" => true, "fallible" => true, "sensitive" => true,
                        "args" => Any[], "answer" => Dict("type" => "text")),
                    Dict("name" => "name", "required" => true, "fallible" => false,
                        "args" => Any[], "answer" => Dict("type" => "text")),
                ],
            ),
        ],
    )
    decls = Guatiao.kind_declarations(doc)
    text = string(decls[1])
    @test count("@sensitive", text) == 3

    loaded = Guatiao.kinds_of(doc)
    K = loaded["vault"]
    @test [s.sensitive for s in Guatiao.kind(K).slots] == [true, true, true, false]
    @test Guatiao.kind(K).floor_hash == Guatiao.kind(SensitiveVault).floor_hash

    reg = Registry("julia-described-vault", "0.1")
    lib = Guatiao.Library("julia_described_vault", "0.1.0"; providers = [VaultKeeper])
    Guatiao.register_library(reg, lib)
    vault = Base.invokelatest(Guatiao.bind, reg, "julia_described_vault_vault_keeper", K)
    into = parentmodule(K)
    pin = Base.invokelatest(getfield(into, :pin), vault)
    @test pin isa Value && is_sensitive(pin)
    @test reveal(bytes -> bytes == codeunits(SENSITIVE_SECRET), pin)
    close(pin)
    @test Base.invokelatest(getfield(into, :name), vault) == "keeper"
    close(reg)
    close(lib)
end

@enum SecretColor secret_red secret_green

@testset "decode errors name the tag of a secret, never its text" begin
    secret = Value("hunter2"; alloc = wiping_alloc())
    e = try decode(SecretColor, secret) catch e; e end
    @test e isa GuatiaoError
    @test !occursin("hunter2", e.message)
    @test occursin("string", e.message)
    close(secret)

    for (text, T) in (("99999999999999999999", Int8), ("1.5", Int), ("1e999", Float64))
        num = Value(NumberText(text); alloc = wiping_alloc())
        e = try decode(T, num) catch e; e end
        @test e isa GuatiaoError
        @test !occursin(text, e.message)
        close(num)
    end

    # A value that is not a secret still says what it held.
    plain = Value("hunter2")
    e = try decode(SecretColor, plain) catch e; e end
    @test e isa GuatiaoError && occursin("hunter2", e.message)
    close(plain)
end

@testset "to_wire builds a secret's bytes in the wiping allocator" begin
    secret = Value(Dict("secret" => SENSITIVE_SECRET); alloc = wiping_alloc())
    out = Guatiao.wire_root(secret)
    @test Guatiao.guatiao_alloc_is_wiping(Guatiao.recorded_alloc(out))
    Guatiao.free_root(out)
    @test from_wire(to_wire(secret)) isa Value
    close(secret)

    plain = Value(Dict("name" => "bo"))
    out = Guatiao.wire_root(plain)
    @test !Guatiao.guatiao_alloc_is_wiping(Guatiao.recorded_alloc(out))
    Guatiao.free_root(out)
    close(plain)
end

# ---- a served slot called directly: where does the provider build its answer ----

# Calls slot `i` of `SensitiveVault` served by `T` the way a caller in any
# language does: the carrier is `root`'s payload (or `root`, for a value),
# naming `named` or nothing. Returns the answer's root and the status.
function call_served(::Type{T}, i::Int, tag::Integer, named::Ptr{GAlloc}; key::String = "k") where {T}
    table = Guatiao.table_for(SensitiveVault, T)
    spec = Guatiao.kind(SensitiveVault)
    f = unsafe_load(Ptr{Ptr{Cvoid}}(table + Guatiao.slot_offset(spec, i)))
    ctx = Guatiao.hold(T())
    root = Guatiao.new_root()
    unsafe_store!(root, Guatiao.node_of(tag, Guatiao.GMap(C_NULL, 0, 0, named)))
    out = tag == Guatiao.TAG_ABSENT ? root : root + Guatiao.PAYLOAD
    err = Ref(Guatiao.GProviderError(0, Guatiao.NO_STRING))
    status = GC.@preserve key err begin
        if i == 1
            ccall(f, UInt32, (Ptr{Cvoid}, Guatiao.GStr, Ptr{Cvoid}, Ref{Guatiao.GProviderError}), ctx, Guatiao.gstr(key), out, err)
        else
            ccall(f, UInt32, (Ptr{Cvoid}, Ptr{Cvoid}, Ref{Guatiao.GProviderError}), ctx, out, err)
        end
    end
    Guatiao.release(ctx)
    return root, status
end

# The allocator every owned node under `p` records, for the secret's own nodes.
function allocs_under(p::Ptr{GValue})
    t = Guatiao.load_tag(p)
    own = Guatiao.recorded_alloc(p)
    t == Guatiao.TAG_MAP || return [own]
    out = [own]
    for k in Guatiao.map_keys(p)
        append!(out, allocs_under(Guatiao.map_find(p, k)))
    end
    return out
end

@testset "a Julia provider builds a sensitive answer in the allocator the carrier names, else the wiping one" begin
    slots = ((1, Guatiao.TAG_ABSENT), (2, Guatiao.TAG_MAP), (3, Guatiao.TAG_STRING))
    for T in (VaultKeeper, NativeVaultKeeper), (i, tag) in slots
        # A carrier naming nothing: built in the wiping allocator.
        root, status = call_served(T, i, tag, Ptr{GAlloc}(C_NULL))
        @test status == 0
        @test all(a -> Guatiao.guatiao_alloc_is_wiping(a), allocs_under(root))
        v = Guatiao.adopt(root)
        @test is_sensitive(v)
        close(v)

        # A carrier naming a watching allocator: built there, and nothing
        # holding the secret was freed on the way.
        w = watching_alloc()
        lock(() -> (WATCH_HELD[] = 0), WATCH_LOCK)
        root, status = call_served(T, i, tag, w)
        @test status == 0
        # A secret already in the wiping allocator is copied back into it whatever the
        # carrier names (the library's copy rule), never into an allocator that does not wipe.
        in_w = all(==(w), allocs_under(root))
        @test in_w || all(a -> Guatiao.guatiao_alloc_is_wiping(a), allocs_under(root))
        @test in_w || T === NativeVaultKeeper
        @test lock(() -> WATCH_HELD[], WATCH_LOCK) == 0
        Guatiao.adopt(root, in_w ? w : Guatiao.recorded_alloc(root)) |> close
        @test !in_w || lock(() -> WATCH_HELD[], WATCH_LOCK) >= 1   # the watcher does see a freed secret
        Libc.free(w)
    end
end

# ---- refusals, arguments and refused answers of a sensitive slot ----------------

@testset "a provider builds a sensitive slot's refusal in the wiping allocator" begin
    for T in (VaultKeeper, NativeVaultKeeper)
        table = Guatiao.table_for(SensitiveVault, T)
        f = unsafe_load(Ptr{Ptr{Cvoid}}(table + Guatiao.slot_offset(Guatiao.kind(SensitiveVault), 1)))
        ctx = Guatiao.hold(T())
        root = Guatiao.new_root()
        unsafe_store!(root, Guatiao.node_of(Guatiao.TAG_ABSENT, Guatiao.GMap(C_NULL, 0, 0, Guatiao.wiping_alloc())))
        err = Ref(Guatiao.GProviderError(0, Guatiao.NO_STRING))
        status = GC.@preserve err ccall(f, UInt32, (Ptr{Cvoid}, Guatiao.GStr, Ptr{Cvoid}, Ref{Guatiao.GProviderError}),
            ctx, Guatiao.gstr(""), root, err)
        Guatiao.release(ctx)
        @test status == UInt32(Guatiao.BadValue)
        msg = err[].message
        @test msg.len > 0 && Guatiao.guatiao_alloc_is_wiping(msg.alloc)
        Guatiao.drop_root(Guatiao.node_of(Guatiao.TAG_STRING, msg), true)
        Guatiao.free_root(root)
    end
end

@testset "a sensitive slot that cannot fail reports [sensitive], never the words" begin
    warned = String[]
    old = Guatiao.WARN[]
    Guatiao.WARN[] = msg -> push!(warned, string(msg))
    table = Guatiao.table_for(SensitiveProbe, Prober)
    ctx = Guatiao.hold(Prober((a...) -> nothing))
    remote = Guatiao.bind(SensitiveProbe, table, Guatiao.kind(SensitiveProbe).size, ctx)
    try
        e = try quiet(remote) catch e; e end
        @test e isa GuatiaoError && e.message == "[sensitive]"
        @test length(warned) == 1 && occursin("[sensitive]", warned[1])
        @test !any(w -> occursin(SENSITIVE_SECRET, w), warned)
    finally
        Guatiao.WARN[] = old
        Guatiao.release(ctx)
    end
end

@testset "a sensitive slot's arguments built from host data arrive in the wiping allocator" begin
    seen = Dict{Symbol,Any}()
    prober = Prober() do key, blob, tree, handed, items
        seen[:key] = key
        seen[:blob] = copy(blob)
        seen[:tree] = is_sensitive(tree)
        seen[:handed] = is_sensitive(handed)
        seen[:items] = is_sensitive(items)
    end
    table = Guatiao.table_for(SensitiveProbe, Prober)
    ctx = Guatiao.hold(prober)
    remote = Guatiao.bind(SensitiveProbe, table, Guatiao.kind(SensitiveProbe).size, ctx)
    try
        @test probe(remote, SENSITIVE_SECRET, UInt8[1, 2, 3], Dict("k" => SENSITIVE_SECRET),
            Dict("a" => SENSITIVE_SECRET), [SENSITIVE_SECRET])
        @test seen[:key] == SENSITIVE_SECRET && seen[:blob] == UInt8[1, 2, 3]
        @test seen[:tree] && seen[:handed] && seen[:items]

        # A view the caller holds is copied in for a handed-over slot; the host's own Value is passed as it is.
        plain = Value(Dict("k" => "v"))
        @test probe(remote, "k", UInt8[], plain, Value(Dict("a" => 1)), Value([1]))
        @test !seen[:tree] && !seen[:handed] && !seen[:items]
        close(plain)
    finally
        Guatiao.release(ctx)
    end

    scope = Guatiao.Scope()
    s = Guatiao.pass_str(SENSITIVE_SECRET, scope, true)
    b = Guatiao.pass_bytes(codeunits(SENSITIVE_SECRET), scope, true)
    @test s.len == length(SENSITIVE_SECRET) && b.len == length(SENSITIVE_SECRET)
    held = [x for x in scope.keep if x isa Value]
    @test length(held) == 2 && all(x -> Guatiao.guatiao_alloc_is_wiping(x.alloc), held)
    @test unsafe_string(s.ptr, Int(s.len)) == SENSITIVE_SECRET
    Guatiao.close_scope(scope)
    @test all(x -> !isopen(x), held)
end

# A tree or text in an allocator that records any secret still in a block when it is freed.
function watched_answer(kind::Symbol)
    w = watching_alloc()
    v = Value(kind === :list ? [SENSITIVE_SECRET] : kind === :text ? SENSITIVE_SECRET : Dict("secret" => SENSITIVE_SECRET); alloc = w)
    root = Guatiao.take_root!(v)
    out = if kind === :map
        Ref(unsafe_load(Ptr{Guatiao.GMap}(root + Guatiao.PAYLOAD)))
    elseif kind === :list
        Ref(unsafe_load(Ptr{Guatiao.GList}(root + Guatiao.PAYLOAD)))
    elseif kind === :text
        Ref(Guatiao.arm_of(Guatiao.GString, unsafe_load(root)))
    else
        Ref(unsafe_load(root))
    end
    Libc.free(root)
    return out, w
end

@testset "a refusal frees the provider's message and answer unread, wiped" begin
    for kind in (:value, :map, :list, :text), sensitive in (true, false)
        out, w = watched_answer(kind)
        lock(() -> (WATCH_HELD[] = 0), WATCH_LOCK)
        mv = Value(SENSITIVE_SECRET; alloc = w)
        mroot = Guatiao.take_root!(mv)
        err = Ref(Guatiao.GProviderError(UInt32(Guatiao.BadValue), Guatiao.arm_of(Guatiao.GString, unsafe_load(mroot))))
        Libc.free(mroot)
        e = try Guatiao.finish_call(UInt32(Guatiao.BadValue), err, true, "vault.read", sensitive, out) catch e; e end
        @test e isa GuatiaoError && e.status == Guatiao.BadValue
        held = lock(() -> WATCH_HELD[], WATCH_LOCK)
        if sensitive
            @test e.message == "[sensitive]"
            @test held == 0
        else
            @test e.message == SENSITIVE_SECRET
            # Only the message is freed for a plain slot: the answer is the caller's to read.
            @test held >= 1
        end
        sensitive || Guatiao.drop_answer(out, false)
        Libc.free(w)
    end
end
