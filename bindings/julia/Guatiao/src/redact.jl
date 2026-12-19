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

`submitted` with the secrets a form left untouched put back from `stored`:
the write-back half of [`redact`](@ref). Every secret position (exactly
those `redact` replaces, whatever the schema does not describe included)
holding `placeholder` takes the value at the same position in `stored`; a
secret holding anything else is kept as typed, and everything else is kept
as submitted. Positions pair by object key, by list index and by the arm a
variant selects. `redact` then `unredact` with the form unchanged returns
`stored`. Local `\$ref`s are followed. `schema`, `submitted` and `stored`
are `Value`s, views, or plain data. `BadValue` for a placeholder at a
secret position `stored` has no value for, `WrongKind` for a schema that is
not a map.
"""
function unredact(schema, submitted, stored; placeholder::AbstractString = "[redacted]", alloc::Ptr{GAlloc} = binding_alloc())
    owned = Value[]
    shared = AbstractOwner[]
    try
        ptrs = map((schema, submitted, stored)) do a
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
        status = GC.@preserve text shared owned guatiao_schema_unredact(ptrs[1], ptrs[2], ptrs[3], gstr(text), alloc, out)
        status == 0 || (free_root(out); check(status))
        return adopt(out, alloc)
    finally
        foreach(unshare_read!, shared)
        foreach(close, owned)
    end
end
