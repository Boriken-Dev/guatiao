# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

# The shared vectors of kinds that grew, through the kind check: the
# kinds of `generations` agree with vector_kinds.hpp, and each of
# `generations_refused` is refused in its words.
#
#   cmake -DVECTORS=<floor_hash.json> -DCHECK=<GuatiaoKindCheck.cmake>
#         -DHEADER=<vector_kinds.hpp> -DWORK=<dir> -P generation_vectors.cmake

cmake_minimum_required(VERSION 3.19)
file(READ "${VECTORS}" vectors)
file(MAKE_DIRECTORY "${WORK}")

# Runs the check of `header` against a description holding `kinds` (JSON
# text of a list); `out` gets its output, `failed` whether it refused.
function(_gv_check kinds header out failed)
  file(WRITE "${WORK}/vectors.kinds.json" "{\"kinds\": ${kinds}}")
  execute_process(COMMAND "${CMAKE_COMMAND}" "-DHEADER=${header}" "-DDESCRIPTION=${WORK}/vectors.kinds.json" -P "${CHECK}"
                  RESULT_VARIABLE code OUTPUT_VARIABLE stdout ERROR_VARIABLE stderr)
  set(${out} "${stdout}${stderr}" PARENT_SCOPE)
  if(code EQUAL 0)
    set(${failed} FALSE PARENT_SCOPE)
  else()
    set(${failed} TRUE PARENT_SCOPE)
  endif()
endfunction()

# A vector's kind as a description holds it.
function(_gv_kind vector out)
  string(JSON k SET "{}" name "null")
  string(JSON name GET "${vector}" name)
  string(JSON k SET "${k}" name "\"${name}\"")
  string(JSON object GET "${vector}" object)
  if(object)
    string(JSON k SET "${k}" object true)
  else()
    string(JSON k SET "${k}" object false)
  endif()
  string(JSON hash ERROR_VARIABLE none GET "${vector}" floor_hash)
  if(none)
    set(hash 0)
  endif()
  string(JSON k SET "${k}" floor_hash "${hash}")
  string(JSON generations ERROR_VARIABLE none GET "${vector}" generations)
  if(NOT none)
    string(JSON k SET "${k}" generations "${generations}")
  endif()
  string(JSON slots GET "${vector}" slots)
  string(JSON k SET "${k}" slots "${slots}")
  set(${out} "${k}" PARENT_SCOPE)
endfunction()

set(problems "")
string(JSON n LENGTH "${vectors}" generations)
set(kinds "")
math(EXPR last "${n} - 1")
foreach(i RANGE ${last})
  string(JSON v GET "${vectors}" generations ${i})
  _gv_kind("${v}" k)
  list(APPEND kinds "${k}")
endforeach()
list(JOIN kinds "," joined)
_gv_check("[${joined}]" "${HEADER}" said failed)
if(failed)
  list(APPEND problems "the vectors' kinds that grew are refused: ${said}")
endif()

# Generations of another length than the slots reach.
string(JSON v GET "${vectors}" generations 0)
string(JSON v REMOVE "${v}" generations 1)
_gv_kind("${v}" k)
_gv_check("[${k}]" "${HEADER}" said failed)
set(expected "the slots reach generation 2, and the kind holds 1 generation hashes: one for each generation after the first")
string(FIND "${said}" "${expected}" at)
if(NOT failed OR at EQUAL -1)
  list(APPEND problems "pages with one hash: not refused saying `${expected}`: ${said}")
endif()

string(JSON n LENGTH "${vectors}" generations_refused)
math(EXPR last "${n} - 1")
foreach(i RANGE ${last})
  string(JSON v GET "${vectors}" generations_refused ${i})
  string(JSON name GET "${v}" name)
  string(JSON why GET "${v}" why)
  _gv_kind("${v}" k)
  file(WRITE "${WORK}/refused.hpp" "GUATIAO_KIND(${name}, ${name}_vtable, (required, a, std::int64_t()));\n")
  _gv_check("[${k}]" "${WORK}/refused.hpp" said failed)
  string(FIND "${said}" "${why}" at)
  if(NOT failed OR at EQUAL -1)
    list(APPEND problems "${name}: not refused saying `${why}`: ${said}")
  endif()
endforeach()

if(problems)
  list(JOIN problems "\n  " listed)
  message(FATAL_ERROR "the vectors of kinds that grew:\n  ${listed}")
endif()
message(STATUS "the vectors of kinds that grew: agreed and refused as the library says")
