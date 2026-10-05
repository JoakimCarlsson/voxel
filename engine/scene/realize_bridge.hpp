#pragma once

#include <cstddef>
#include <cstdint>
#include <voxel/guid.hpp>
#include <voxel/math.hpp>

/*
 * The boundary to the Rust realization walk. Rust walks an authored document
 * and decides the order in which the host creates entities and components; the
 * host holds the documents, the component adapters and the scene, and performs
 * each step that touches them. Every pointer argument is to memory C++ owns,
 * read or written during the call and never kept. The structs mirror those in
 * `engine/rust/voxel_native/src/ffi/realize.rs`.
 */

extern "C" {

/** A generational handle; mirrors Handle<Tag>. */
struct VoxelRealizeHandle {
    std::uint32_t index;
    std::uint32_t generation;
};

/** What Rust and the host pass each other for one op. */
struct VoxelRealizeIo {
    std::uint32_t document;
    std::uint32_t has_instance;
    std::uint32_t instance;
    std::uint32_t index;
    voxel::Guid id;
    voxel::Guid parent;
    VoxelRealizeHandle entity;
    VoxelRealizeHandle handle;
    voxel::Transform transform;
    std::uint32_t flag;
    std::uint32_t groups;
    std::uint32_t components;
    std::uint32_t component_class;
    std::uint32_t camera;
    std::uint32_t current;
    const char* text;
    std::size_t text_length;
    const void* items;
    std::size_t item_count;
};

/** The steps Rust asks the host to perform. */
enum class VoxelRealizeOp : std::uint8_t {
    entity_nodes = 0,
    entity = 1,
    group = 2,
    component = 3,
    has_instance = 4,
    instance_count = 5,
    instance = 6,
    prefab = 7,
    create_entity = 8,
    add_group = 9,
    create_component = 10,
    find_camera = 11,
    has_current_camera = 12,
    set_current_camera = 13,
    has_entity = 14,
    destroy_entity = 15,
    push_entity = 16,
    push_behavior = 17,
    push_camera = 18,
    push_diagnostic = 19,
    set_root = 20,
    apply_settings = 21,
    starting_camera = 22,
};

/** Performs one op; returns nonzero when it failed. */
using VoxelRealizePerform = int (*)(void* user, std::uint32_t op,
                                    VoxelRealizeIo* io);

/** The host of the realization walk. */
struct VoxelRealizeHost {
    void* user;
    VoxelRealizePerform perform;
};

/** What a realization is asked to build. */
struct VoxelRealizeConfig {
    const char* name;
    std::size_t name_length;
    voxel::Transform transform;
    VoxelRealizeHandle parent;
    std::uint32_t create_root;
    std::uint32_t activate_camera;
};

static_assert(sizeof(VoxelRealizeIo) == 168);
static_assert(offsetof(VoxelRealizeIo, transform) == 64);
static_assert(offsetof(VoxelRealizeIo, text) == 136);
static_assert(sizeof(VoxelRealizeConfig) == 80);

/** The status of a call that stopped on a failure the host keeps. */
inline constexpr int voxel_realize_host_failed = 1;
/** The status of a call that stopped on prefab instances nested too deeply. */
inline constexpr int voxel_realize_too_deep = 2;

/** @brief Realizes the document the host holds as document zero. */
int voxel_scene_realize_document(const VoxelRealizeHost* host,
                                 const VoxelRealizeConfig* config);
/** @brief Realizes the scene asset the host holds. */
int voxel_scene_realize_scene(const VoxelRealizeHost* host);

} // extern "C"
