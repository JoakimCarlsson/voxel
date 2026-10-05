cmake_minimum_required(VERSION 3.25)

project(voxel_authoring VERSION 0.1.0 LANGUAGES C CXX)

set(CMAKE_EXPORT_COMPILE_COMMANDS ON)

enable_testing()

if(NOT TARGET voxel::engine)
    if(NOT DEFINED FETCHCONTENT_BASE_DIR)
        get_filename_component(VOXEL_FETCHCONTENT_CACHE
            "${CMAKE_CURRENT_SOURCE_DIR}/../../.fetchcontent-cache" ABSOLUTE)
        set(FETCHCONTENT_BASE_DIR "${VOXEL_FETCHCONTENT_CACHE}"
            CACHE PATH "Shared FetchContent dependency cache")
    endif()
    add_subdirectory("${CMAKE_CURRENT_SOURCE_DIR}/../engine"
                     "${CMAKE_CURRENT_BINARY_DIR}/engine")
endif()

add_library(voxel_authoring STATIC
    src/document/command.cpp
    src/json/value.cpp
    src/session/session.cpp
    src/session/socket.cpp
    src/document/document.cpp
    src/document/document_edit.cpp
    src/document/document_list.cpp
    src/document/history.cpp
    src/document/selection.cpp
    src/preview/editor_camera.cpp
    src/preview/preview.cpp
)
add_library(voxel::authoring ALIAS voxel_authoring)
target_include_directories(voxel_authoring PUBLIC
    "${CMAKE_CURRENT_SOURCE_DIR}/src")
target_link_libraries(voxel_authoring PUBLIC voxel::engine)
if(WIN32)
    target_link_libraries(voxel_authoring PUBLIC ws2_32)
endif()
target_compile_features(voxel_authoring PUBLIC cxx_std_23)
set_target_properties(voxel_authoring PROPERTIES CXX_EXTENSIONS OFF)
if(COMMAND voxel_enable_clang_tidy)
    voxel_enable_clang_tidy(voxel_authoring)
endif()

if(MSVC)
    target_compile_options(voxel_authoring PRIVATE /W4 /permissive-)
elseif(CMAKE_CXX_COMPILER_ID MATCHES "Clang|GNU")
    target_compile_options(voxel_authoring PRIVATE -Wall -Wextra -Wpedantic)
endif()
