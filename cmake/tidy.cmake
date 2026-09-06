find_program(VOXEL_CLANG_TIDY NAMES clang-tidy)
if(NOT VOXEL_CLANG_TIDY)
    message(FATAL_ERROR "clang-tidy was not found")
endif()

get_filename_component(VOXEL_ROOT "${CMAKE_CURRENT_LIST_DIR}/.." ABSOLUTE)
get_filename_component(VOXEL_BUILD_DIR
    "${VOXEL_ROOT}/${VOXEL_BUILD_DIR}" ABSOLUTE)

if(NOT EXISTS "${VOXEL_BUILD_DIR}/compile_commands.json")
    message(FATAL_ERROR
        "${VOXEL_BUILD_DIR}/compile_commands.json does not exist")
endif()

file(GLOB_RECURSE VOXEL_TIDY_FILES
    LIST_DIRECTORIES FALSE
    "${VOXEL_ROOT}/engine/*.cpp"
    "${VOXEL_ROOT}/game/*.cpp"
)
list(SORT VOXEL_TIDY_FILES)

if(NOT VOXEL_TIDY_FILES)
    message(FATAL_ERROR "No first-party C++ sources were found")
endif()

execute_process(
    COMMAND "${VOXEL_CLANG_TIDY}" --quiet -p "${VOXEL_BUILD_DIR}"
            ${VOXEL_TIDY_FILES}
    COMMAND_ERROR_IS_FATAL ANY
)
