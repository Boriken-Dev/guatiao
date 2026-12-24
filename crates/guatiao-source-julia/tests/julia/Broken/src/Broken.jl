# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"A package that raises as it loads."
module Broken

# Not precompiled: it raises in the process that loads it, where Julia's
# words reach the refusal. A package failing to precompile is refused with
# Julia's summary of that, its own words going to the process's stderr.
__precompile__(false)

error("Broken does not load, on purpose")

end # module Broken
