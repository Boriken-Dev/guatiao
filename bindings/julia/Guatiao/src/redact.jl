# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""
    redact(schema, value; placeholder = "[redacted]") -> Value

A copy of `value` with every field its schema marks secret
(`x-sensitive` or `writeOnly`) replaced by `placeholder`, at any depth:
in a nested object, every element of a list, a variant's arm. Where the
schema stops describing the value (a key it does not declare), the value
is hidden too. Local `\$ref`s are followed. `schema` and `value` are
`Value`s, views, or plain data. `WrongKind` for a schema that is not a
map.
"""
function redact(schema, value; placeholder::AbstractString = "[redacted]", alloc::Ptr{GAlloc} = binding_alloc())
    owned = Value[]
    shared = AbstractOwner[]
    try
        ptrs = map((schema, value)) do a
            if a isa Node
                o = owner_of(a)
                share_read!(o)
                push!(shared, o)
                return require_node(a)
            end
            v = Value(a)
            push!(owned, v)
            require_node(v)
        end
        text = String(placeholder)
        out = new_root()
        status = GC.@preserve text shared owned guatiao_schema_redact(ptrs[1], ptrs[2], gstr(text), alloc, out)
        status == 0 || (free_root(out); check(status))
        return adopt(out, alloc)
    finally
        foreach(unshare_read!, shared)
        foreach(close, owned)
    end
end

"""
    unredact(schema, submitted, stored; placeholder = "[redacted]") -> Value

`submitted` with the secrets a form left untouched put back from `stored`,
unless a destination that binds one changed.

**A schema with no `x-destination` protects nothing**: whoever may submit
the form sends the stored password to a host of their choosing. Mark each
host, port and address.

The write-back half of [`redact`](@ref). Every secret position (exactly
those `redact` replaces, whatever the schema does not describe included)
holding `placeholder` takes the value at the same position in `stored`; a
secret holding anything else is kept as typed, and everything else is kept
as submitted. `redact` then `unredact` with the form unchanged returns
`stored`. Local `\$ref`s are followed. `schema`, `submitted` and `stored`
are `Value`s, views, or plain data.

Positions pair by object key and by the arm a variant selects; a list's
elements by the field their schema marks `x-identity`. With no such field they
pair by content: an element as redaction shows it, so no secret counts, an
undeclared key not counting, and a declared key left out, null or empty, or
holding its default being one and the same. A content one element of each list
has pairs them wherever they stand; one several have pairs each with its own
place, only when those places are the same in both lists, not counting an
added one that holds no placeholder; then one element left over on each side,
at one place, pairs. Anything else pairs with nothing and is refused: two
entries edited in one call, or one moved and edited.

Throws [`SecretsRefused`](@ref), whose `Guatiao.status` is `BadValue`,
naming every placeholder that is refused: one bound by a field marked
`x-destination` that changed, appeared or was taken out, and one `stored`
has nothing for (a key it lacks, an element that pairs with nothing, another
arm). A tree nested too deep is a `GuatiaoError` `BadValue`, a schema that
is not a map one of `WrongKind`.
"""
function unredact(schema, submitted, stored; placeholder::AbstractString = "[redacted]", alloc::Ptr{GAlloc} = binding_alloc())
    return with_reads((schema, submitted, stored)) do ptrs
        text = String(placeholder)
        out = new_root()
        refused = adopt(new_root(), alloc)
        try
            status = @held refused GC.@preserve text guatiao_schema_unredact(
                ptrs..., gstr(text), alloc, out, node_ptr(refused))
            status == 0 && return adopt(out, alloc)
            free_root(out)
            is_list(refused) && throw(SecretsRefused(read_bounds(refused)))
            check(status)
        finally
            close(refused)
        end
    end
end

"""
    destinations_changed(schema, submitted, stored; placeholder = "[redacted]") -> Vector{Guatiao.Bound}

Every secret of `submitted` that a changed destination binds, in the
document's order: what [`unredact`](@ref) refuses by, refusing nothing. For
a host that lets some people keep a secret on a change, restores secrets its
own way, or keeps them apart from the settings.

Listed are each secret a changed destination binds, typed new or left as
`placeholder`; each value marked `x-secret-name` one binds, and each such
name that changed itself (its `by` is then its own path); and each
`placeholder` nothing is stored for, whose `by` is `nothing`. An empty list
means `unredact` refuses nothing. Paths only, never a value. `WrongKind` for
a schema that is not a map.
"""
function destinations_changed(schema, submitted, stored; placeholder::AbstractString = "[redacted]", alloc::Ptr{GAlloc} = binding_alloc())
    return with_reads((schema, submitted, stored)) do ptrs
        text = String(placeholder)
        out = adopt(new_root(), alloc)
        try
            check(@held out GC.@preserve text guatiao_schema_destinations_changed(
                ptrs..., gstr(text), alloc, node_ptr(out)))
            return read_bounds(out)
        finally
            close(out)
        end
    end
end

"""
    secret_places(schema, value) -> Vector{Guatiao.SecretPlace}

Where the secrets of `value` stand: every place [`redact`](@ref) replaces, in
the document's order, as a [`Guatiao.SecretPlace`](@ref) each. For a host that
keeps secrets apart from its settings.

`key` is the path (`relays[0].key`), empty for the whole value; `declared` is
`true` where the schema marks a secret and `false` where nothing describes the
value (a key it does not declare, a value no arm takes, a map or a list where a
scalar is named), which the host may decide by a rule of its own. A place is
listed whatever it holds, a null included; a secret that is a map or a list is
one place. Paths and flags only, never a value. Local `\$ref`s are followed.
`WrongKind` for a schema that is not a map, `BadValue` for a tree nested too
deep.
"""
function secret_places(schema, value; alloc::Ptr{GAlloc} = binding_alloc())
    return with_reads((schema, value)) do ptrs
        out = adopt(new_root(), alloc)
        try
            check(@held out guatiao_schema_secret_places(ptrs..., alloc, node_ptr(out)))
            return SecretPlace[SecretPlace(item["key"], item["declared"]) for item in out[]]
        finally
            close(out)
        end
    end
end

"`f` with a node for each item: a node's own, or a tree built from plain data and closed after."
function with_reads(f, items::Tuple)
    owned = Value[]
    shared = AbstractOwner[]
    try
        ptrs = map(items) do a
            if a isa Node
                o = owner_of(a)
                share_read!(o)
                push!(shared, o)
                return require_node(a)
            end
            v = Value(a)
            push!(owned, v)
            require_node(v)
        end
        return GC.@preserve shared owned f(ptrs)
    finally
        foreach(unshare_read!, shared)
        foreach(close, owned)
    end
end

is_list(v::Value) = @held v load_tag(node_ptr(v)) == TAG_LIST

"The `[{key, by}]` a refusal or a comparison wrote."
read_bounds(list::Value) = Bound[Bound(item["key"], get(item, "by", nothing)) for item in list[]]
