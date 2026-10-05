#pragma once

#include "physics/physics_bridge.hpp"
#include "voxel/grid_bridge.hpp"

#include <cstddef>
#include <cstdint>
#include <optional>
#include <span>
#include <vector>
#include <voxel/handle.hpp>
#include <voxel/math.hpp>
#include <voxel/voxel_body.hpp>

/*
 * The boundary to the Rust voxel body table and the physics step that keeps the
 * bodies whole. A table is named by a nonzero token and lives in Rust; the
 * physics step runs in Rust and asks the host to perform every step that
 * touches an object C++ owns. Every pointer argument is to memory C++ owns,
 * read or written during the call and never kept. The structs mirror those in
 * `engine/rust/voxel_native/src/ffi/bodies.rs`.
 */

namespace voxel {

/** The state of a voxel body as the table keeps it. */
struct VoxelBodyState {
    VoxelGridHandle grid{};
    RigidBodyHandle rigid{};
    StaticBodyHandle fixed{};
    VoxelBodyKind kind{VoxelBodyKind::Static};
    std::int32_t anchor_below{-1};
    std::uint64_t collider_version{};
    std::uint64_t created_step{};
};

extern "C" {

/** The state of a voxel body in the table. */
struct VoxelBodyRecord {
    VoxelGridHandle grid;
    RigidBodyHandle rigid;
    StaticBodyHandle fixed;
    std::uint32_t kind;
    std::int32_t anchor_below;
    std::uint64_t collider_version;
    std::uint64_t created_step;
};

/** The counters of a destruction pass. */
struct VoxelBodyStats {
    std::uint32_t impacts;
    std::uint32_t failed_voxels;
    std::uint32_t bodies_created;
};

/** A grid as the colliders are built from it. */
struct VoxelBodyGrid {
    GridDims dims;
    std::uint64_t version;
    const MaterialId* cells;
    std::size_t cell_count;
    const Material* palette;
    std::size_t palette_count;
};

/** A box that covers cells of equal material. */
struct VoxelBodyCollider {
    Vec3 half_extents;
    Vec3 center;
    float density;
    float friction;
    float restitution;
    float rolling_resistance;
};

/** What Rust and the host pass each other for one op. */
struct VoxelBodyIo {
    std::uint32_t handle[2];
    std::uint32_t entity[2];
    VoxelBodyRecord body;
    std::uint32_t kind;
    std::uint32_t group;
    std::uint32_t index;
    std::uint32_t slot;
    std::int32_t anchor_below;
    std::uint32_t flag;
    float impulse;
    float seconds;
    Transform transform;
    Vec3 point;
    float params[3];
    std::uint32_t padding;
    Vec3 motion[2];
    std::uint64_t created_step;
    float settings[4];
    GridFractureSummary summary;
    GridComponent component;
    std::uint32_t parts[4][2];
    VoxelBodyGrid grid;
    const void* items;
    std::size_t item_count;
    std::uint32_t split[3][2];
    std::uint32_t retained;
    std::uint32_t reserved;
};

/** The steps Rust asks the host to perform. */
enum class VoxelBodyOp : std::uint8_t {
    resolve_transforms = 0,
    step_physics = 1,
    apply_body_transforms = 2,
    sync_owner = 3,
    grid_view = 4,
    set_colliders = 5,
    settings = 6,
    impacts = 7,
    fixed_step = 8,
    pose = 9,
    begin_pass = 10,
    end_pass = 11,
    add_damage = 12,
    analyze = 13,
    failed_cells = 14,
    component = 15,
    end_fracture = 16,
    owner = 17,
    retain = 18,
    change_kind = 19,
    destroy_body = 20,
    create_piece = 21,
    split = 22,
};

/** Performs one op; returns nonzero when it failed. */
using VoxelBodyPerform = int (*)(void* user, std::uint32_t op, VoxelBodyIo* io);

/** The host of the physics step. */
struct VoxelBodyHost {
    void* user;
    VoxelBodyPerform perform;
};

/** The status of a call that stopped on a failure the host keeps. */
inline constexpr int voxel_bodies_failed = 1;

/** @brief Creates a table; returns its token, zero on failure. */
std::uint64_t voxel_bodies_create();
/** @brief Destroys a table. */
void voxel_bodies_destroy(std::uint64_t table);
/** @brief Adds a body and writes its handle; returns nonzero on success. */
std::uint32_t voxel_bodies_insert(std::uint64_t table,
                                  const VoxelBodyRecord* body,
                                  VoxelBodyHandle* handle);
/** @brief Removes a body and writes its state; nonzero when it was there. */
std::uint32_t voxel_bodies_remove(std::uint64_t table, VoxelBodyHandle handle,
                                  VoxelBodyRecord* body);
/** @brief Writes the state of a body; nonzero when it is there. */
std::uint32_t voxel_bodies_get(std::uint64_t table, VoxelBodyHandle handle,
                               VoxelBodyRecord* body);
/** @brief Writes the handles in the table's order; returns how many there
 * are. */
std::size_t voxel_bodies_handles(std::uint64_t table, VoxelBodyHandle* handles,
                                 std::size_t capacity);
/** @brief The revision of the table, changed by adding or removing a body. */
std::uint64_t voxel_bodies_revision(std::uint64_t table);
/** @brief The number of physics steps taken. */
std::uint64_t voxel_bodies_physics_step(std::uint64_t table);
/** @brief Writes the counters of the latest destruction pass. */
void voxel_bodies_stats(std::uint64_t table, VoxelBodyStats* stats);
/** @brief Writes the voxels the latest pass broke off; returns how many there
 * were. */
std::size_t voxel_bodies_breaks(std::uint64_t table, VoxelBreak* breaks,
                                std::size_t capacity);
/** @brief Takes a physics step. */
int voxel_bodies_step(std::uint64_t table, const VoxelBodyHost* host);

} // extern "C"

/**
 * @brief Converts a record of the table to a body state.
 * @param record Record to convert.
 */
[[nodiscard]] inline VoxelBodyState
to_state(const VoxelBodyRecord& record) noexcept {
    return VoxelBodyState{
        record.grid,         record.rigid,
        record.fixed,        static_cast<VoxelBodyKind>(record.kind),
        record.anchor_below, record.collider_version,
        record.created_step};
}

/**
 * @brief Converts a body state to a record of the table.
 * @param state State to convert.
 */
[[nodiscard]] inline VoxelBodyRecord
to_record(const VoxelBodyState& state) noexcept {
    return VoxelBodyRecord{
        state.grid,         state.rigid,
        state.fixed,        static_cast<std::uint32_t>(state.kind),
        state.anchor_below, state.collider_version,
        state.created_step};
}

static_assert(sizeof(VoxelBodyRecord) == 48);
static_assert(sizeof(VoxelBodyGrid) == 56);
static_assert(sizeof(VoxelBodyCollider) == 40);
static_assert(sizeof(VoxelBodyIo) == 416);
static_assert(offsetof(VoxelBodyIo, summary) == 224);
static_assert(offsetof(VoxelBodyIo, parts) == 276);
static_assert(offsetof(VoxelBodyIo, items) == 368);
static_assert(sizeof(ImpactSample) == 72);
static_assert(sizeof(VoxelBreak) == 56);
static_assert(sizeof(GridFractureSummary) == 20);

/** The voxel bodies of a scene, kept in Rust. */
class VoxelBodyTable final {
  public:
    /** @brief Creates an empty table.
     * @throws std::runtime_error If the Rust table cannot be created. */
    VoxelBodyTable();
    ~VoxelBodyTable();
    VoxelBodyTable(const VoxelBodyTable&) = delete;
    VoxelBodyTable& operator=(const VoxelBodyTable&) = delete;
    VoxelBodyTable(VoxelBodyTable&&) = delete;
    VoxelBodyTable& operator=(VoxelBodyTable&&) = delete;

    /** @return The token of the Rust table. */
    [[nodiscard]] std::uint64_t token() const noexcept {
        return token_;
    }
    /**
     * @brief Adds a body.
     * @param state State of the body.
     * @return Its handle.
     */
    [[nodiscard]] VoxelBodyHandle insert(const VoxelBodyState& state) const;
    /**
     * @brief Looks up a body.
     * @param handle Handle of the body.
     * @return Its state, or nothing when the handle is not live.
     */
    [[nodiscard]] std::optional<VoxelBodyState>
    find(VoxelBodyHandle handle) const;
    /**
     * @brief Looks up a body that must exist.
     * @param handle Handle of the body.
     * @return Its state.
     * @throws std::out_of_range When the handle is not live.
     */
    [[nodiscard]] VoxelBodyState at(VoxelBodyHandle handle) const;
    /** @return True when the handle names a body. */
    [[nodiscard]] bool contains(VoxelBodyHandle handle) const;
    /**
     * @brief Removes a body.
     * @param handle Handle of the body.
     */
    void erase(VoxelBodyHandle handle) const;
    /** @return The handles of the bodies, valid until the table changes. */
    [[nodiscard]] std::span<const VoxelBodyHandle> handles() const;
    /** @return The number of physics steps taken. */
    [[nodiscard]] std::uint64_t physics_step() const;

  private:
    std::uint64_t token_{};
    mutable std::vector<VoxelBodyHandle> handles_;
    mutable std::uint64_t handles_revision_{~std::uint64_t{}};
};

} // namespace voxel
