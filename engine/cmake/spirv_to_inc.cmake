if(NOT DEFINED SPIRV_INPUT OR NOT DEFINED SPIRV_OUTPUT)
    message(FATAL_ERROR "SPIRV_INPUT and SPIRV_OUTPUT are required")
endif()

file(READ "${SPIRV_INPUT}" hex HEX)
string(LENGTH "${hex}" length)
math(EXPR remainder "${length} % 8")
if(NOT remainder EQUAL 0)
    message(FATAL_ERROR "${SPIRV_INPUT} is not a whole number of SPIR-V words")
endif()

string(REGEX REPLACE "(..)(..)(..)(..)" "0x\\4\\3\\2\\1,\n" words "${hex}")
file(WRITE "${SPIRV_OUTPUT}" "{\n${words}}\n")
