get_filename_component(VOXEL_ROOT "${CMAKE_CURRENT_LIST_DIR}/.." ABSOLUTE)
set(VOXEL_CLI_DIR "${VOXEL_ROOT}/target/release")

if(NOT EXISTS "${VOXEL_CLI_DIR}/voxel" AND NOT EXISTS "${VOXEL_CLI_DIR}/voxel.exe")
    message(FATAL_ERROR
        "no voxel executable in ${VOXEL_CLI_DIR}: run make env to build it")
endif()

find_program(VOXEL_EXISTING voxel)
if(VOXEL_EXISTING)
    get_filename_component(VOXEL_EXISTING_DIR "${VOXEL_EXISTING}" DIRECTORY)
else()
    set(VOXEL_EXISTING_DIR "")
endif()

if(CMAKE_HOST_WIN32)
    file(TO_NATIVE_PATH "${VOXEL_CLI_DIR}" VOXEL_CLI_NATIVE)
    set(VOXEL_PS "\
$dir = '${VOXEL_CLI_NATIVE}'
$path = [Environment]::GetEnvironmentVariable('Path', 'User')
if ($null -eq $path) { $path = '' }
$parts = $path.Split(';') | Where-Object { $_ -ne '' }
if ($parts -contains $dir) {
    Write-Output \"already on the user Path: $dir\"
} else {
    $updated = (@($dir) + $parts) -join ';'
    [Environment]::SetEnvironmentVariable('Path', $updated, 'User')
    Write-Output \"added to the user Path: $dir\"
}")
    execute_process(
        COMMAND powershell -NoProfile -NonInteractive -Command "${VOXEL_PS}"
        OUTPUT_VARIABLE VOXEL_ENV_OUTPUT
        OUTPUT_STRIP_TRAILING_WHITESPACE
        COMMAND_ERROR_IS_FATAL ANY
    )
    message(STATUS "${VOXEL_ENV_OUTPUT}")
else()
    set(VOXEL_MARKER "# voxel-env:${VOXEL_CLI_DIR}")
    foreach(file ".profile" ".bashrc" ".zshrc")
        set(VOXEL_RC "$ENV{HOME}/${file}")
        if(NOT EXISTS "${VOXEL_RC}")
            continue()
        endif()
        file(READ "${VOXEL_RC}" VOXEL_RC_TEXT)
        string(FIND "${VOXEL_RC_TEXT}" "${VOXEL_MARKER}" VOXEL_RC_AT)
        if(NOT VOXEL_RC_AT EQUAL -1)
            message(STATUS "already in ${file}: ${VOXEL_CLI_DIR}")
            continue()
        endif()
        file(APPEND "${VOXEL_RC}"
            "\n${VOXEL_MARKER}\nexport PATH=\"${VOXEL_CLI_DIR}:$PATH\"\n")
        message(STATUS "added to ${file}: ${VOXEL_CLI_DIR}")
    endforeach()
endif()

if(VOXEL_EXISTING_DIR AND NOT VOXEL_EXISTING_DIR STREQUAL VOXEL_CLI_DIR)
    message(WARNING
        "${VOXEL_EXISTING} is earlier on the PATH and will shadow this build")
endif()

message(STATUS "Open a new terminal for the change to take effect")
