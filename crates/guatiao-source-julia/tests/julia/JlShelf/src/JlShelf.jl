# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"Shelves of a kind that grew: `capacity` and the basket's `put_many` came at generation 1."
module JlShelf

using Guatiao

@kind Basket floor_hash = 2948259170 generations = [2973962051] object = true begin
    @required @fallible put(item::String)::Nothing
    @since 1 @fallible put_many(item::String, times::UInt64)::Nothing
end

@kind Shelf floor_hash = 1144830774 generations = [2999282920] begin
    @required count()::UInt64
    @required @fallible pack(basket::Taken{Basket})::UInt64
    @since 1 capacity()::UInt64
end

"A shelf with a capacity."
struct Pantry <: Shelf end
"The same with no `capacity`: its author wrote none."
struct Bare <: Shelf end

count(::Union{Pantry,Bare}) = UInt64(3)
capacity(::Pantry) = UInt64(12)

"Puts `seen <generations> <has put_many>`, then each item twice, through `put_many` where the basket offers it."
function pack(::Union{Pantry,Bare}, basket)
    many = Guatiao.has(basket, :put_many)
    put(basket, "seen $(Guatiao.generations(basket)) $many")
    for item in ("apple", "pear", "fig")
        if many
            put_many(basket, item, UInt64(2))
        else
            put(basket, item)
            put(basket, item)
        end
    end
    close(basket)
    return UInt64(6)
end

@provider Pantry
@provider Bare

end # module JlShelf
