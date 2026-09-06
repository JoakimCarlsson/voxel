cmake_minimum_required(VERSION 3.25)

project(voxel_engine VERSION 0.1.0 LANGUAGES C CXX)

set(CMAKE_EXPORT_COMPILE_COMMANDS ON)

option(VOXEL_ENABLE_SANITIZERS
    "Enable AddressSanitizer in Debug builds" ON)
option(VOXEL_ENABLE_CLANG_TIDY
    "Run clang-tidy while compiling first-party C++" ON)

if(VOXEL_ENABLE_CLANG_TIDY)
    find_program(VOXEL_CLANG_TIDY NAMES clang-tidy)
    if(VOXEL_CLANG_TIDY)
        message(STATUS "clang-tidy: ${VOXEL_CLANG_TIDY}")
    else()
        message(WARNING "clang-tidy was requested but was not found")
    endif()
endif()

function(voxel_enable_clang_tidy target)
    if(VOXEL_ENABLE_CLANG_TIDY AND VOXEL_CLANG_TIDY)
        set_property(TARGET ${target} PROPERTY
            CXX_CLANG_TIDY "${VOXEL_CLANG_TIDY}")
    endif()
endfunction()

include(FetchContent)

find_package(Vulkan REQUIRED)

set(SDL_SHARED OFF CACHE BOOL "" FORCE)
set(SDL_STATIC ON CACHE BOOL "" FORCE)
set(SDL_TEST_LIBRARY OFF CACHE BOOL "" FORCE)
set(SDL_TESTS OFF CACHE BOOL "" FORCE)
set(SDL_EXAMPLES OFF CACHE BOOL "" FORCE)

FetchContent_Declare(
    SDL3
    GIT_REPOSITORY https://github.com/libsdl-org/SDL.git
    GIT_TAG release-3.4.16
    GIT_SHALLOW TRUE
)
FetchContent_MakeAvailable(SDL3)

FetchContent_Declare(
    VulkanHpp
    GIT_REPOSITORY https://github.com/KhronosGroup/Vulkan-Hpp.git
    GIT_TAG v1.4.361
    GIT_SHALLOW TRUE
)
FetchContent_MakeAvailable(VulkanHpp)

set(VMA_BUILD_DOCUMENTATION OFF CACHE BOOL "" FORCE)
set(VMA_BUILD_SAMPLES OFF CACHE BOOL "" FORCE)
set(VMA_BUILD_TESTS OFF CACHE BOOL "" FORCE)
FetchContent_Declare(
    VMA
    GIT_REPOSITORY https://github.com/GPUOpen-LibrariesAndSDKs/VulkanMemoryAllocator.git
    GIT_TAG v3.4.0
    GIT_SHALLOW TRUE
)
FetchContent_MakeAvailable(VMA)

add_library(voxel_engine STATIC
    core/engine.cpp
    drivers/vulkan/renderer_vulkan.cpp
    platform/sdl/window_sdl.cpp
)
add_library(voxel::engine ALIAS voxel_engine)
voxel_enable_clang_tidy(voxel_engine)

target_include_directories(voxel_engine
    PUBLIC
        $<BUILD_INTERFACE:${CMAKE_CURRENT_SOURCE_DIR}/include>
    PRIVATE
        ${CMAKE_CURRENT_SOURCE_DIR}
)

target_compile_features(voxel_engine PUBLIC cxx_std_23)
set_target_properties(voxel_engine PROPERTIES CXX_EXTENSIONS OFF)
target_link_libraries(voxel_engine
    PRIVATE
        SDL3::SDL3-static
        Vulkan::Vulkan
        Vulkan::Hpp
        GPUOpen::VulkanMemoryAllocator
)

if(MSVC)
    target_compile_options(voxel_engine PRIVATE /W4 /permissive-)
elseif(CMAKE_CXX_COMPILER_ID MATCHES "Clang|GNU")
    target_compile_options(voxel_engine PRIVATE -Wall -Wextra -Wpedantic)
endif()

if(VOXEL_ENABLE_SANITIZERS AND CMAKE_BUILD_TYPE STREQUAL "Debug")
    if(CMAKE_CXX_COMPILER_ID MATCHES "Clang|GNU")
        target_compile_options(voxel_engine PRIVATE -fsanitize=address -fno-omit-frame-pointer)
        target_link_options(voxel_engine PUBLIC -fsanitize=address)
    elseif(MSVC)
        target_compile_options(voxel_engine PRIVATE /fsanitize=address)
    endif()
endif()
