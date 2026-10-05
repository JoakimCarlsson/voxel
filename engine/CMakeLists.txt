cmake_minimum_required(VERSION 3.25)

project(voxel_engine VERSION 0.1.0 LANGUAGES C CXX)

set(CMAKE_EXPORT_COMPILE_COMMANDS ON)

option(VOXEL_ENABLE_SANITIZERS
    "Enable AddressSanitizer in Debug builds" ON)
option(VOXEL_ENABLE_CLANG_TIDY
    "Run clang-tidy while compiling first-party C++" ON)
option(VOXEL_ENABLE_IMGUI
    "Build the Dear ImGui debug and menu user interface" ON)
option(VOXEL_ENABLE_PROFILER
    "Instrument the engine for the Tracy profiler" OFF)
option(VOXEL_PROFILER_ON_DEMAND
    "Record profiling data only while a Tracy client is connected" ON)
option(VOXEL_BUILD_TESTS
    "Build the headless engine tests" ON)
option(VOXEL_ENABLE_AUDIO
    "Build the miniaudio device and decoder backend" ON)
option(VOXEL_ENABLE_IPO
    "Optimize across engine translation units in release builds" ON)

if(VOXEL_ENABLE_IPO)
    include(CheckIPOSupported)
    check_ipo_supported(RESULT VOXEL_IPO_SUPPORTED OUTPUT VOXEL_IPO_ERROR LANGUAGES CXX)
    if(NOT VOXEL_IPO_SUPPORTED)
        message(STATUS "Engine IPO unavailable: ${VOXEL_IPO_ERROR}")
    endif()
endif()

if(VOXEL_ENABLE_CLANG_TIDY)
    find_program(VOXEL_CLANG_TIDY NAMES clang-tidy
        HINTS /opt/homebrew/opt/llvm/bin /usr/local/opt/llvm/bin)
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

find_program(VOXEL_CARGO NAMES cargo
    HINTS "$ENV{CARGO_HOME}/bin" "$ENV{HOME}/.cargo/bin"
          "$ENV{USERPROFILE}/.cargo/bin"
    REQUIRED)

set(VOXEL_RUST_DIR "${CMAKE_CURRENT_SOURCE_DIR}/rust")
set(VOXEL_RUST_TARGET_DIR "${CMAKE_CURRENT_BINARY_DIR}/rust")
set(VOXEL_RUST_PROFILE_DIR "$<IF:$<CONFIG:Debug>,debug,release>")
if(MSVC)
    set(VOXEL_RUST_LIBRARY_NAME voxel_native.lib)
else()
    set(VOXEL_RUST_LIBRARY_NAME libvoxel_native.a)
endif()
set(VOXEL_RUST_LIBRARY
    "${VOXEL_RUST_TARGET_DIR}/${VOXEL_RUST_PROFILE_DIR}/${VOXEL_RUST_LIBRARY_NAME}")
file(GLOB_RECURSE VOXEL_RUST_SOURCES CONFIGURE_DEPENDS
    "${VOXEL_RUST_DIR}/*/src/*.rs")

add_custom_target(voxel_rust
    COMMAND ${CMAKE_COMMAND} -E env "CARGO_TARGET_DIR=${VOXEL_RUST_TARGET_DIR}"
            ${VOXEL_CARGO} build --locked $<IF:$<CONFIG:Debug>,--profile=dev,--profile=release>
            --package voxel_native --manifest-path "${VOXEL_RUST_DIR}/Cargo.toml"
    BYPRODUCTS "${VOXEL_RUST_LIBRARY}"
    SOURCES "${VOXEL_RUST_DIR}/Cargo.toml" ${VOXEL_RUST_SOURCES}
    COMMENT "cargo build voxel_native"
    VERBATIM
)

add_library(voxel_native STATIC IMPORTED GLOBAL)
set_target_properties(voxel_native PROPERTIES
    IMPORTED_LOCATION
        "${VOXEL_RUST_TARGET_DIR}/release/${VOXEL_RUST_LIBRARY_NAME}"
    IMPORTED_LOCATION_DEBUG
        "${VOXEL_RUST_TARGET_DIR}/debug/${VOXEL_RUST_LIBRARY_NAME}")
add_dependencies(voxel_native voxel_rust)
if(WIN32)
    set_property(TARGET voxel_native PROPERTY INTERFACE_LINK_LIBRARIES
        advapi32 bcrypt kernel32 ntdll userenv ws2_32 user32 gdi32 ole32
        oleaut32 shell32 comdlg32 dwmapi imm32 uxtheme propsys opengl32
        d3d12 dxgi d3dcompiler)
elseif(APPLE)
    set_property(TARGET voxel_native PROPERTY INTERFACE_LINK_LIBRARIES
        System objc "-framework Foundation" "-framework AppKit"
        "-framework CoreFoundation" "-framework CoreGraphics"
        "-framework CoreVideo" "-framework QuartzCore" "-framework Metal"
        "-framework IOKit" "-framework UniformTypeIdentifiers")
else()
    set_property(TARGET voxel_native PROPERTY INTERFACE_LINK_LIBRARIES
        ${CMAKE_DL_LIBS} m pthread rt util)
endif()

include(FetchContent)

FetchContent_Declare(
    Stb
    GIT_REPOSITORY https://github.com/nothings/stb.git
    GIT_TAG f0569113c93ad095470c54bf34a17b36646bbbb5
    GIT_SHALLOW FALSE
)
FetchContent_MakeAvailable(Stb)

add_library(voxel_stb STATIC ui/font/stb_impl.cpp)
target_include_directories(voxel_stb SYSTEM PUBLIC ${stb_SOURCE_DIR})
target_include_directories(voxel_stb PUBLIC ${CMAKE_CURRENT_SOURCE_DIR})
target_compile_features(voxel_stb PUBLIC cxx_std_23)
set_target_properties(voxel_stb PROPERTIES CXX_EXTENSIONS OFF)
if(MSVC)
    target_compile_options(voxel_stb PRIVATE /w)
else()
    target_compile_options(voxel_stb PRIVATE -w)
endif()

if(VOXEL_ENABLE_IMGUI)
    FetchContent_Declare(
        ImGui
        GIT_REPOSITORY https://github.com/ocornut/imgui.git
        GIT_TAG v1.92.9b-docking
        GIT_SHALLOW TRUE
    )
    FetchContent_MakeAvailable(ImGui)

    add_library(voxel_imgui STATIC
        ${imgui_SOURCE_DIR}/imgui.cpp
        ${imgui_SOURCE_DIR}/imgui_draw.cpp
        ${imgui_SOURCE_DIR}/imgui_tables.cpp
        ${imgui_SOURCE_DIR}/imgui_widgets.cpp
    )
    target_include_directories(voxel_imgui SYSTEM PUBLIC ${imgui_SOURCE_DIR})
    target_compile_features(voxel_imgui PUBLIC cxx_std_23)
    set_target_properties(voxel_imgui PROPERTIES CXX_EXTENSIONS OFF)
    if(MSVC)
        target_compile_options(voxel_imgui PRIVATE /w)
    else()
        target_compile_options(voxel_imgui PRIVATE -w)
    endif()
endif()

if(VOXEL_ENABLE_AUDIO)
    FetchContent_Declare(
        MiniAudio
        GIT_REPOSITORY https://github.com/mackron/miniaudio.git
        GIT_TAG 0.11.25
        GIT_SHALLOW TRUE
    )
    FetchContent_MakeAvailable(MiniAudio)

    add_library(voxel_miniaudio STATIC
        drivers/audio/miniaudio/miniaudio_impl.c)
    target_include_directories(voxel_miniaudio SYSTEM PUBLIC
        ${miniaudio_SOURCE_DIR})
    if(MSVC)
        target_compile_options(voxel_miniaudio PRIVATE /w)
    else()
        target_compile_options(voxel_miniaudio PRIVATE -w)
    endif()
    if(UNIX AND NOT APPLE)
        find_package(Threads REQUIRED)
        target_link_libraries(voxel_miniaudio PUBLIC Threads::Threads ${CMAKE_DL_LIBS} m)
    endif()
endif()

if(VOXEL_ENABLE_PROFILER)
    set(TRACY_ENABLE ON CACHE BOOL "" FORCE)
    set(TRACY_STATIC ON CACHE BOOL "" FORCE)
    if(VOXEL_PROFILER_ON_DEMAND)
        set(TRACY_ON_DEMAND ON CACHE BOOL "" FORCE)
    endif()
    FetchContent_Declare(
        Tracy
        GIT_REPOSITORY https://github.com/wolfpld/tracy.git
        GIT_TAG v0.14.1
        GIT_SHALLOW TRUE
    )
    FetchContent_MakeAvailable(Tracy)
endif()

add_library(voxel_engine STATIC
    assets/animation_clip.cpp
    assets/asset_library.cpp
    assets/asset_meta.cpp
    assets/audio_resource.cpp
    assets/component_type.cpp
    assets/document_bridge.cpp
    assets/document_file.cpp
    assets/entity_document.cpp
    assets/file_io.cpp
    assets/game_schema.cpp
    assets/particle_effect.cpp
    assets/guid.cpp
    assets/image_png.cpp
    assets/json.cpp
    assets/change_coalescer.cpp
    assets/project.cpp
    assets/project_tree.cpp
    assets/property.cpp
    assets/vox_reader.cpp
    audio/audio.cpp
    audio/audio_clip.cpp
    audio/audio_world.cpp
    audio/audio_zone.cpp
    core/app.cpp
    core/engine.cpp
    core/allocation_counter.cpp
    core/profile_capture.cpp
    core/profile_workers.cpp
    core/profiler.cpp
    core/math.cpp
    core/input.cpp
    core/projection.cpp
    physics/physics_world.cpp
    physics/rigid_body.cpp
    physics/static_body.cpp
    platform/window/desktop_window.cpp
    platform/window/imgui_events_window.cpp
    platform/window/input_window.cpp
    platform/window/process_native.cpp
    platform/window/ui_events_window.cpp
    platform/window/window.cpp
    renderer/atmosphere.cpp
    renderer/depth_correction.cpp
    renderer/render_frame_bridge.cpp
    renderer/renderer.cpp
    renderer/ui_bridge.cpp
    scene/camera.cpp
    scene/entity.cpp
    scene/entity_world.cpp
    scene/animation.cpp
    scene/behavior.cpp
    scene/component_adapters.cpp
    scene/light.cpp
    scene/particle_collider.cpp
    scene/render_frame.cpp
    scene/scene_asset.cpp
    scene/scene_realization.cpp
    scene/scene_runtime.cpp
    scene/world_volume.cpp
    scene/scene.cpp
    scene/scene_animation.cpp
    scene/scene_audio.cpp
    scene/scene_particles.cpp
    scene/ui_component_adapters.cpp
    ui/button.cpp
    ui/canvas.cpp
    ui/draw_list.cpp
    ui/font/font_atlas.cpp
    ui/container.cpp
    ui/control.cpp
    ui/line_edit.cpp
    ui/popup.cpp
    ui/range.cpp
    ui/scroll_container.cpp
    ui/tab_container.cpp
    ui/theme.cpp
    ui/ui.cpp
    ui/widgets.cpp
    ui/imgui/imgui_bridge.cpp
    ui/imgui/ui_imgui.cpp
    vfx/particle_field.cpp
    vfx/particles.cpp
    voxel/grid_bridge.cpp
    voxel/voxel_grid.cpp
)
if(WIN32)
    target_sources(voxel_engine PRIVATE platform/win32/dir_watch_win32.cpp
        platform/win32/process_memory_win32.cpp)
else()
    target_sources(voxel_engine PRIVATE platform/null/dir_watch_null.cpp)
endif()
if(CMAKE_SYSTEM_NAME STREQUAL "Linux")
    target_sources(voxel_engine PRIVATE platform/linux/process_memory_linux.cpp)
elseif(NOT WIN32)
    target_sources(voxel_engine PRIVATE platform/null/process_memory_null.cpp)
endif()
if(VOXEL_ENABLE_AUDIO)
    target_sources(voxel_engine PRIVATE
        drivers/audio/miniaudio/audio_decode_miniaudio.cpp
        drivers/audio/miniaudio/audio_device_miniaudio.cpp)
else()
    target_sources(voxel_engine PRIVATE
        drivers/audio/null/audio_decode_null.cpp
        drivers/audio/null/audio_device_null.cpp)
endif()
add_library(voxel::engine ALIAS voxel_engine)
if(VOXEL_ENABLE_IPO AND VOXEL_IPO_SUPPORTED)
    set_target_properties(voxel_engine PROPERTIES
        INTERPROCEDURAL_OPTIMIZATION_RELEASE ON
        INTERPROCEDURAL_OPTIMIZATION_RELWITHDEBINFO ON)
endif()
voxel_enable_clang_tidy(voxel_engine)

target_include_directories(voxel_engine
    PUBLIC
        $<BUILD_INTERFACE:${CMAKE_CURRENT_SOURCE_DIR}/include>
    PRIVATE
        ${CMAKE_CURRENT_SOURCE_DIR}
)

target_compile_features(voxel_engine PUBLIC cxx_std_23)
set_target_properties(voxel_engine PROPERTIES CXX_EXTENSIONS OFF)
target_link_libraries(voxel_engine PRIVATE voxel_stb voxel_native)

find_package(Threads REQUIRED)
target_link_libraries(voxel_engine PRIVATE Threads::Threads)

target_compile_definitions(voxel_engine PRIVATE
    VOXEL_BUILD_TYPE_NAME="$<CONFIG>"
    VOXEL_ENGINE_SOURCE_DIR="${CMAKE_CURRENT_SOURCE_DIR}")

if(VOXEL_ENABLE_IMGUI)
    target_link_libraries(voxel_engine PUBLIC voxel_imgui)
    target_compile_definitions(voxel_engine PUBLIC VOXEL_IMGUI)
endif()

if(VOXEL_ENABLE_AUDIO)
    target_link_libraries(voxel_engine PRIVATE voxel_miniaudio)
    target_compile_definitions(voxel_engine PUBLIC VOXEL_AUDIO)
endif()

if(VOXEL_ENABLE_PROFILER)
    target_link_libraries(voxel_engine PUBLIC Tracy::TracyClient)
    target_compile_definitions(voxel_engine PUBLIC VOXEL_PROFILER_TRACY)
endif()

if(MSVC)
    target_compile_options(voxel_engine PRIVATE /W4 /permissive-)
elseif(CMAKE_CXX_COMPILER_ID MATCHES "Clang|GNU")
    target_compile_options(voxel_engine PRIVATE -Wall -Wextra -Wpedantic -ffp-contract=off)
endif()

if(VOXEL_ENABLE_SANITIZERS AND CMAKE_BUILD_TYPE STREQUAL "Debug")
    if(CMAKE_CXX_COMPILER_ID MATCHES "Clang|GNU")
        target_compile_options(voxel_engine PRIVATE -fsanitize=address -fno-omit-frame-pointer)
        target_link_options(voxel_engine PUBLIC -fsanitize=address)
    elseif(MSVC)
        target_compile_options(voxel_engine PRIVATE /fsanitize=address)
    endif()
    target_compile_definitions(voxel_engine PRIVATE VOXEL_SANITIZERS)
endif()

if(VOXEL_BUILD_TESTS)
    enable_testing()
    add_executable(voxel_engine_tests
        tests/test_main.cpp
        tests/test_camera.cpp
        tests/test_image.cpp
        tests/test_input.cpp
        tests/test_light.cpp
        tests/test_material.cpp
        tests/test_math.cpp
        tests/test_projection.cpp
        tests/test_scene.cpp
        tests/test_scene_changes.cpp
        tests/test_entity_components.cpp
        tests/test_entity_active_groups.cpp
        tests/test_entity_transforms.cpp
        tests/test_atmosphere.cpp
        tests/test_voxel_grid.cpp
        tests/test_vox_model.cpp
        tests/test_project.cpp
        tests/test_project_tree.cpp
        tests/test_entity_document.cpp
        tests/test_document_file.cpp
        tests/test_asset_meta.cpp
        tests/test_audio_authoring.cpp
        tests/test_audio_clip.cpp
        tests/test_animation.cpp
        tests/test_particles.cpp
        tests/test_particle_field.cpp
        tests/test_audio_resource.cpp
        tests/test_audio_stream.cpp
        tests/test_audio_world.cpp
        tests/test_audio_zone.cpp
        tests/test_scene_audio.cpp
        tests/test_scene_realization.cpp
        tests/test_scene_runtime.cpp
        tests/test_scene_events.cpp
        tests/test_game_schema.cpp
        tests/test_voxel_destruction.cpp
        tests/test_physics_math.cpp
        tests/test_physics_world.cpp
        tests/test_ui_layout.cpp
        tests/test_ui_theme.cpp
        tests/test_ui_input.cpp
        tests/test_ui_document.cpp
    )
    voxel_enable_clang_tidy(voxel_engine_tests)
    target_include_directories(voxel_engine_tests PRIVATE ${CMAKE_CURRENT_SOURCE_DIR})
    target_link_libraries(voxel_engine_tests PRIVATE voxel::engine)
    target_compile_features(voxel_engine_tests PRIVATE cxx_std_23)
    set_target_properties(voxel_engine_tests PROPERTIES CXX_EXTENSIONS OFF)
    if(MSVC)
        target_compile_options(voxel_engine_tests PRIVATE /W4 /permissive-)
    elseif(CMAKE_CXX_COMPILER_ID MATCHES "Clang|GNU")
        target_compile_options(voxel_engine_tests PRIVATE -Wall -Wextra -Wpedantic)
    endif()
    add_test(NAME voxel_engine_tests COMMAND voxel_engine_tests)
    add_test(NAME voxel_rust_tests
        COMMAND ${CMAKE_COMMAND} -E env "CARGO_TARGET_DIR=${VOXEL_RUST_TARGET_DIR}"
                ${VOXEL_CARGO} test --workspace --locked
                --profile=$<IF:$<CONFIG:Debug>,dev,release>
                --manifest-path "${VOXEL_RUST_DIR}/Cargo.toml")
endif()
