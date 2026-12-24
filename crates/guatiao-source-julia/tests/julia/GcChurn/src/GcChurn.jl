# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"A greeter that allocates and collects on every call."
module GcChurn

using Guatiao
using GreeterKind
import GreeterKind: greet

"Each greeting allocates, then runs a collection, which stops every thread Julia knows."
struct Churn <: Greeter end

function greet(::Churn, name::String)
    garbage = [fill(Float64(i), 64) for i in 1:2000]
    GC.gc()
    return Dict("greeting" => "collected $(length(garbage)) for $name")
end

@provider Churn

end # module GcChurn
