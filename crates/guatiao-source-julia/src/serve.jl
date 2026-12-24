# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

# The Julia half of guatiao-source-julia, evaluated once into `Main` when
# Julia starts. Each function takes one String, its fields separated by NUL,
# and answers a String: "ok\n" and the answer, or "error\n" and Julia's own
# words. Nothing raised leaves it: an uncaught error ends the process.
module __GuatiaoSourceJulia

const GUATIAO = Ref{Module}()
# The library each package opened is, by the id the source listed.
const LIBRARIES = Dict{String,Any}()

function answer(f)
    try
        return "ok\n" * f()
    catch e
        words = try
            Base.invokelatest(sprint, showerror, e)
        catch
            "an error Julia could not describe ($(typeof(e)))"
        end
        return "error\n" * replace(words, '\0' => ' ')
    end
end

fields(request::String) = String.(split(request, '\0'))

# A global of a module this function may just have loaded: such a name is
# seen only in the newest world.
latest(mod::Module, name::Symbol) = Base.invokelatest(getglobal, mod, name)

function add_load_path(dirs)
    for dir in dirs
        isempty(dir) || dir in LOAD_PATH || push!(LOAD_PATH, dir)
    end
end

# project, library, load path...: loads the Julia binding; answers nothing.
function boot(request::String)
    answer() do
        f = fields(request)
        project, library = f[1], f[2]
        VERSION >= v"1.10" || error("Julia $VERSION is older than 1.10, the oldest the Julia binding runs on")
        isempty(project) || Base.set_active_project(project)
        add_load_path(f[3:end])
        guatiao = Base.require(Main, :Guatiao)
        isempty(library) || Base.invokelatest(latest(guatiao, :use_library), library)
        GUATIAO[] = guatiao
        ""
    end
end

# id, version, load path...: answers the descriptor's address, the
# library's version and the package's directory. A library closed before is
# built again from its providers, which gives each a new instance: the
# module is the one already loaded.
function open_library(request::String)
    answer() do
        f = fields(request)
        id, version = f[1], f[2]
        add_load_path(f[3:end])
        names = split(id, '.')
        all(Base.isidentifier, names) || error("`$id` is not the name of a Julia module")
        mod = Base.require(Main, Symbol(names[1]))
        for name in names[2:end]
            inner = Base.invokelatest(isdefined, mod, Symbol(name)) ? latest(mod, Symbol(name)) : nothing
            inner isa Module || error("$(join(fullname(mod), '.')) has no module $name")
            mod = inner
        end
        guatiao = GUATIAO[]
        lib = Base.invokelatest(latest(guatiao, :library_of), mod; version = isempty(version) ? nothing : version)
        if lib.closed
            lib = Base.invokelatest(latest(guatiao, :Library), lib.id, lib.version; providers = lib.providers, meta = lib.meta)
        end
        entry = Base.invokelatest(latest(guatiao, :entry), lib)
        info = ccall(entry, Ptr{Cvoid}, (Ptr{Cvoid},), C_NULL)
        info == C_NULL && error("$id answered no library")
        LIBRARIES[id] = lib
        string(UInt(info)) * "\n" * lib.version * "\n" * something(pkgdir(mod), "")
    end
end

# id: lets each provider's one instance go; the descriptor answers no
# library from then on.
function close_library(request::String)
    answer() do
        lib = pop!(LIBRARIES, request, nothing)
        lib === nothing || Base.invokelatest(close, lib)
        ""
    end
end

end # module
