find_program(VOXEL_CLANG_FORMAT NAMES clang-format
    HINTS /opt/homebrew/opt/llvm/bin /usr/local/opt/llvm/bin)
if(NOT VOXEL_CLANG_FORMAT)
    message(FATAL_ERROR "clang-format was not found")
endif()

get_filename_component(VOXEL_ROOT "${CMAKE_CURRENT_LIST_DIR}/.." ABSOLUTE)
file(GLOB_RECURSE VOXEL_FORMAT_FILES
    LIST_DIRECTORIES FALSE
    "${VOXEL_ROOT}/cpp/engine/*.cpp"
    "${VOXEL_ROOT}/cpp/engine/*.hpp"
    "${VOXEL_ROOT}/cpp/authoring/*.cpp"
    "${VOXEL_ROOT}/cpp/authoring/*.hpp"
    "${VOXEL_ROOT}/cpp/editor/*.cpp"
    "${VOXEL_ROOT}/cpp/editor/*.hpp"
    "${VOXEL_ROOT}/cpp/cli/*.cpp"
    "${VOXEL_ROOT}/cpp/cli/*.hpp"
)
list(SORT VOXEL_FORMAT_FILES)

if(NOT VOXEL_FORMAT_FILES)
    message(FATAL_ERROR "No first-party C++ files were found")
endif()

if(VOXEL_FORMAT_CHECK)
    execute_process(
        COMMAND "${VOXEL_CLANG_FORMAT}" --dry-run --Werror
                ${VOXEL_FORMAT_FILES}
        COMMAND_ERROR_IS_FATAL ANY
    )
else()
    execute_process(
        COMMAND "${VOXEL_CLANG_FORMAT}" -i ${VOXEL_FORMAT_FILES}
        COMMAND_ERROR_IS_FATAL ANY
    )
endif()
