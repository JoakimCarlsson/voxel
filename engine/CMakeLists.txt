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

include(FetchContent)

find_package(Vulkan REQUIRED COMPONENTS dxc)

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

FetchContent_Declare(
    VMA
    GIT_REPOSITORY https://github.com/GPUOpen-LibrariesAndSDKs/VulkanMemoryAllocator.git
    GIT_TAG v3.4.0
    GIT_SHALLOW TRUE
)
FetchContent_MakeAvailable(VMA)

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
        ${imgui_SOURCE_DIR}/backends/imgui_impl_sdl3.cpp
        ${imgui_SOURCE_DIR}/backends/imgui_impl_vulkan.cpp
    )
    target_include_directories(voxel_imgui SYSTEM PUBLIC
        ${imgui_SOURCE_DIR}
        ${imgui_SOURCE_DIR}/backends
    )
    target_compile_features(voxel_imgui PUBLIC cxx_std_23)
    set_target_properties(voxel_imgui PROPERTIES CXX_EXTENSIONS OFF)
    target_link_libraries(voxel_imgui PUBLIC SDL3::SDL3-static Vulkan::Vulkan)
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
    assets/property_json.cpp
    assets/vox_reader.cpp
    audio/audio.cpp
    audio/audio_clip.cpp
    audio/audio_stream.cpp
    audio/audio_world.cpp
    audio/audio_zone.cpp
    audio/mixer.cpp
    audio/spatial.cpp
    core/app.cpp
    core/task_pool.cpp
    core/engine.cpp
    core/allocation_counter.cpp
    core/profile_capture.cpp
    core/profile_workers.cpp
    core/profiler.cpp
    core/math.cpp
    core/input.cpp
    core/projection.cpp
    drivers/vulkan/gpu_profiler_vulkan.cpp
    drivers/vulkan/renderer_vulkan.cpp
    physics/aabb_tree.cpp
    physics/box_collision.cpp
    physics/broad_phase.cpp
    physics/contact_recycle.cpp
    physics/constraint_graph.cpp
    physics/contact_solver.cpp
    physics/physics_contacts.cpp
    physics/physics_islands.cpp
    platform/sdl/desktop_sdl.cpp
    platform/sdl/input_sdl.cpp
    physics/mass_properties.cpp
    physics/physics_world.cpp
    physics/ray_cast.cpp
    physics/shape_cast.cpp
    physics/rigid_body.cpp
    physics/static_body.cpp
    platform/sdl/process_sdl.cpp
    platform/sdl/ui_events_sdl.cpp
    platform/sdl/window_sdl.cpp
    renderer/atmosphere.cpp
    renderer/clouds_vulkan.cpp
    renderer/cover_map_vulkan.cpp
    renderer/depth_correction.cpp
    renderer/frame_resources_vulkan.cpp
    renderer/grid_table.cpp
    renderer/particle_batch.cpp
    renderer/particle_pass_vulkan.cpp
    renderer/fog_volume_vulkan.cpp
    renderer/render_targets_vulkan.cpp
    renderer/ui_renderer_vulkan.cpp
    renderer/voxel_constants.cpp
    renderer/voxel_renderer_vulkan.cpp
    renderer/vulkan_buffers.cpp
        renderer/vulkan_pipelines.cpp
    renderer/world_volume_regions.cpp
    renderer/world_volume_vulkan.cpp
      scene/camera.cpp
      scene/entity.cpp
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
    scene/scene_debug.cpp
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
    ui/imgui/ui_imgui.cpp
    vfx/particle_field.cpp
    vfx/particles.cpp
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

set(VOXEL_SHADER_SOURCE_DIR "${CMAKE_CURRENT_SOURCE_DIR}/shaders")
set(VOXEL_SHADER_OUTPUT_DIR "${CMAKE_CURRENT_BINARY_DIR}/generated/voxel_shaders")
file(GLOB VOXEL_SHADER_INCLUDES "${VOXEL_SHADER_SOURCE_DIR}/*.hlsli")
function(voxel_add_shader target source)
    if(NOT source MATCHES "\\.(vert|frag|comp)\\.hlsl$")
        message(FATAL_ERROR "${source} does not name a shader stage")
    endif()
    set(stage "${CMAKE_MATCH_1}")
    if(stage STREQUAL "vert")
        set(profile vs_6_0)
    elseif(stage STREQUAL "frag")
        set(profile ps_6_0)
    else()
        set(profile cs_6_0)
    endif()
    string(REGEX REPLACE "\\.hlsl$" "" stem "${source}")
    set(input "${VOXEL_SHADER_SOURCE_DIR}/${source}")
    set(spirv "${VOXEL_SHADER_OUTPUT_DIR}/${stem}.spv")
    set(output "${VOXEL_SHADER_OUTPUT_DIR}/${stem}.inc")
    add_custom_command(
        OUTPUT "${output}"
        COMMAND ${CMAKE_COMMAND} -E make_directory "${VOXEL_SHADER_OUTPUT_DIR}"
        COMMAND Vulkan::dxc_exe -spirv -fspv-target-env=vulkan1.3
                -fvk-use-gl-layout -T ${profile} -E main -WX
                -I "${VOXEL_SHADER_SOURCE_DIR}"
                -Fo "${spirv}" "${input}"
        COMMAND ${CMAKE_COMMAND}
                -DSPIRV_INPUT=${spirv} -DSPIRV_OUTPUT=${output}
                -P "${CMAKE_CURRENT_SOURCE_DIR}/cmake/spirv_to_inc.cmake"
        DEPENDS "${input}" ${VOXEL_SHADER_INCLUDES}
                "${CMAKE_CURRENT_SOURCE_DIR}/cmake/spirv_to_inc.cmake"
        COMMENT "dxc ${source}"
        VERBATIM
    )
    target_sources(${target} PRIVATE "${output}")
endfunction()
voxel_add_shader(voxel_engine fullscreen.vert.hlsl)
voxel_add_shader(voxel_engine grid_box.vert.hlsl)
voxel_add_shader(voxel_engine primary.frag.hlsl)
voxel_add_shader(voxel_engine primary_front.frag.hlsl)
voxel_add_shader(voxel_engine lighting.comp.hlsl)
voxel_add_shader(voxel_engine visibility.comp.hlsl)
voxel_add_shader(voxel_engine temporal.comp.hlsl)
voxel_add_shader(voxel_engine atrous.comp.hlsl)
voxel_add_shader(voxel_engine composite.frag.hlsl)
voxel_add_shader(voxel_engine composite.comp.hlsl)
voxel_add_shader(voxel_engine bloom_down.comp.hlsl)
voxel_add_shader(voxel_engine bloom_up.comp.hlsl)
voxel_add_shader(voxel_engine taa.comp.hlsl)
voxel_add_shader(voxel_engine exposure_meter.comp.hlsl)
voxel_add_shader(voxel_engine cloud_noise.comp.hlsl)
voxel_add_shader(voxel_engine cloud_shadow.comp.hlsl)
voxel_add_shader(voxel_engine cloud_march.comp.hlsl)
voxel_add_shader(voxel_engine cloud_resolve.comp.hlsl)
voxel_add_shader(voxel_engine cover_map.comp.hlsl)
voxel_add_shader(voxel_engine reflection.comp.hlsl)
voxel_add_shader(voxel_engine particle_field.vert.hlsl)
voxel_add_shader(voxel_engine particle_impact.vert.hlsl)
voxel_add_shader(voxel_engine particle_field.frag.hlsl)
voxel_add_shader(voxel_engine particle_light.comp.hlsl)
voxel_add_shader(voxel_engine fog_shadow.comp.hlsl)
voxel_add_shader(voxel_engine fog_march.comp.hlsl)
voxel_add_shader(voxel_engine fog_resolve.comp.hlsl)
voxel_add_shader(voxel_engine particle.vert.hlsl)
voxel_add_shader(voxel_engine particle.frag.hlsl)
voxel_add_shader(voxel_engine light_cluster.comp.hlsl)
voxel_add_shader(voxel_engine world_build.comp.hlsl)
voxel_add_shader(voxel_engine world_downsample.comp.hlsl)
voxel_add_shader(voxel_engine world_gather.comp.hlsl)
voxel_add_shader(voxel_engine ui.vert.hlsl)
voxel_add_shader(voxel_engine ui.frag.hlsl)

target_include_directories(voxel_engine
    PUBLIC
        $<BUILD_INTERFACE:${CMAKE_CURRENT_SOURCE_DIR}/include>
    PRIVATE
        ${CMAKE_CURRENT_SOURCE_DIR}
        ${CMAKE_CURRENT_BINARY_DIR}/generated
)

target_compile_features(voxel_engine PUBLIC cxx_std_23)
set_target_properties(voxel_engine PROPERTIES CXX_EXTENSIONS OFF)
target_link_libraries(voxel_engine PRIVATE voxel_stb)
target_link_libraries(voxel_engine
    PRIVATE
        SDL3::SDL3-static
        Vulkan::Vulkan
        Vulkan::Hpp
        GPUOpen::VulkanMemoryAllocator
)

find_package(Threads REQUIRED)
target_link_libraries(voxel_engine PRIVATE Threads::Threads)

if(UNIX AND NOT APPLE)
    find_package(X11)
    if(X11_FOUND AND X11_Xext_FOUND)
        target_link_libraries(voxel_engine PRIVATE X11::X11 X11::Xext)
        target_compile_definitions(voxel_engine PRIVATE VOXEL_X11)
    endif()
endif()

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

option(VOXEL_BUILD_BENCHMARKS "Build headless physics benchmarks" OFF)
if(VOXEL_BUILD_BENCHMARKS)
    add_executable(voxel_physics_benchmark benchmarks/physics_benchmark.cpp)
    add_executable(voxel_transform_benchmark benchmarks/transform_benchmark.cpp)
    add_executable(voxel_audio_benchmark benchmarks/audio_benchmark.cpp)
    target_include_directories(voxel_audio_benchmark PRIVATE ${CMAKE_CURRENT_SOURCE_DIR})
    target_link_libraries(voxel_audio_benchmark PRIVATE voxel::engine)
    target_compile_features(voxel_audio_benchmark PRIVATE cxx_std_23)
    set_target_properties(voxel_audio_benchmark PROPERTIES CXX_EXTENSIONS OFF)
    voxel_enable_clang_tidy(voxel_audio_benchmark)
    target_include_directories(voxel_transform_benchmark PRIVATE ${CMAKE_CURRENT_SOURCE_DIR})
    target_link_libraries(voxel_transform_benchmark PRIVATE voxel::engine)
    target_compile_features(voxel_transform_benchmark PRIVATE cxx_std_23)
    set_target_properties(voxel_transform_benchmark PROPERTIES CXX_EXTENSIONS OFF)
    voxel_enable_clang_tidy(voxel_transform_benchmark)
    target_include_directories(voxel_physics_benchmark PRIVATE ${CMAKE_CURRENT_SOURCE_DIR})
    target_link_libraries(voxel_physics_benchmark PRIVATE voxel::engine)
    target_compile_features(voxel_physics_benchmark PRIVATE cxx_std_23)
    set_target_properties(voxel_physics_benchmark PROPERTIES CXX_EXTENSIONS OFF)
    voxel_enable_clang_tidy(voxel_physics_benchmark)
    add_custom_target(benchmark
        COMMAND $<TARGET_FILE:voxel_physics_benchmark>
        COMMAND $<TARGET_FILE:voxel_transform_benchmark>
        COMMAND $<TARGET_FILE:voxel_audio_benchmark>
        DEPENDS voxel_physics_benchmark voxel_transform_benchmark voxel_audio_benchmark
        USES_TERMINAL)
    if(MSVC)
        target_compile_options(voxel_physics_benchmark PRIVATE /W4 /permissive-)
        target_compile_options(voxel_transform_benchmark PRIVATE /W4 /permissive-)
        target_compile_options(voxel_audio_benchmark PRIVATE /W4 /permissive-)
    else()
        target_compile_options(voxel_physics_benchmark PRIVATE -Wall -Wextra -Wpedantic)
        target_compile_options(voxel_transform_benchmark PRIVATE -Wall -Wextra -Wpedantic)
        target_compile_options(voxel_audio_benchmark PRIVATE -Wall -Wextra -Wpedantic)
    endif()
endif()

if(VOXEL_BUILD_TESTS)
    enable_testing()
    add_executable(voxel_engine_tests
        tests/test_main.cpp
        tests/test_camera.cpp
        tests/test_grid_table.cpp
        tests/test_image.cpp
        tests/test_input.cpp
        tests/test_light.cpp
        tests/test_material.cpp
        tests/test_math.cpp
        tests/test_projection.cpp
        tests/test_ray_cast.cpp
        tests/test_shape_cast.cpp
        tests/test_scene.cpp
        tests/test_scene_changes.cpp
        tests/test_entity_components.cpp
        tests/test_entity_active_groups.cpp
        tests/test_entity_transforms.cpp
        tests/test_voxel_constants.cpp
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
        tests/test_audio_mixer.cpp
        tests/test_animation.cpp
        tests/test_particles.cpp
        tests/test_particle_field.cpp
        tests/test_audio_resource.cpp
        tests/test_audio_stream.cpp
        tests/test_audio_spatial.cpp
        tests/test_audio_world.cpp
        tests/test_audio_zone.cpp
        tests/test_scene_audio.cpp
        tests/test_scene_realization.cpp
        tests/test_scene_runtime.cpp
        tests/test_scene_events.cpp
        tests/test_game_schema.cpp
        tests/test_voxel_destruction.cpp
        tests/test_physics_math.cpp
        tests/test_mass_properties.cpp
        tests/test_broad_phase.cpp
        tests/test_scene_debug.cpp
        tests/test_box_collision.cpp
        tests/test_physics_world.cpp
        tests/test_ui_layout.cpp
        tests/test_ui_theme.cpp
        tests/test_ui_input.cpp
        tests/test_ui_document.cpp
    )
    voxel_enable_clang_tidy(voxel_engine_tests)
    target_include_directories(voxel_engine_tests PRIVATE ${CMAKE_CURRENT_SOURCE_DIR})
    target_link_libraries(voxel_engine_tests PRIVATE voxel::engine SDL3::SDL3-static)
    target_compile_features(voxel_engine_tests PRIVATE cxx_std_23)
    set_target_properties(voxel_engine_tests PROPERTIES CXX_EXTENSIONS OFF)
    if(MSVC)
        target_compile_options(voxel_engine_tests PRIVATE /W4 /permissive-)
    elseif(CMAKE_CXX_COMPILER_ID MATCHES "Clang|GNU")
        target_compile_options(voxel_engine_tests PRIVATE -Wall -Wextra -Wpedantic)
    endif()
    add_test(NAME voxel_engine_tests COMMAND voxel_engine_tests)
endif()
