#pragma once

#include <cstddef>
#include <cstdint>
#include <optional>
#include <type_traits>
#include <vector>
#include <voxel/math.hpp>
#include <voxel/voxel_grid.hpp>

namespace voxel {

/*
 * The boundary to the Rust voxel grid. A grid, the stress an impact leaves in
 * it and the fracture that stress causes are each named by a nonzero token,
 * never a pointer, and their storage stays in Rust. Every call takes scalars or
 * pointers to caller-owned structs that Rust reads or fills during the call and
 * never keeps. The structs mirror those in
 * `engine/rust/voxel_native/src/ffi/grid.rs`.
 *
 * A fallible call returns a status: zero for success, otherwise the exception
 * class in the high byte (1 `std::out_of_range`, 2 `std::invalid_argument`) and
 * the cause in the low byte; classes 0xFF and above are internal failures.
 */

/** The versions and pose of a grid after an edit. */
struct GridBridgeState {
    Transform transform;
    std::uint64_t version;
    std::uint64_t transform_version;
};

/** How an impact spreads over a grid. */
struct GridImpactParams {
    float radius;
    float falloff_radius;
    float fixed_step_seconds;
};

/** A cell that failed under stress. */
struct GridFailedCell {
    VoxelCoord coord;
    std::uint32_t material;
};

/** What a fracture found. */
struct GridFractureSummary {
    std::uint32_t failed_voxels;
    std::uint32_t solid_count;
    std::uint32_t failed_count;
    std::int32_t retained;
    float failed_mass;
};

/** One group of cells of a fracture. */
struct GridComponent {
    VoxelCoord min;
    VoxelCoord max;
    std::uint32_t anchored;
    std::uint32_t cell_count;
};

/** The two kinds of group a fracture finds. */
enum class FractureGroup : std::uint8_t {
    Solid = 0,
    Failed = 1,
};

extern "C" {

/** @brief Creates a grid; the status is zero on success. */
std::int32_t voxel_grid_create(const GridDims* dims, const Vec3* origin,
                               const Material* palette,
                               std::size_t palette_length, std::uint64_t* token,
                               GridBridgeState* state);
/** @brief Destroys a grid. */
void voxel_grid_destroy(std::uint64_t token);
/** @brief Sets the pose of a grid. */
std::int32_t voxel_grid_set_transform(std::uint64_t token,
                                      const Transform* transform,
                                      GridBridgeState* state);
/** @brief Reads the material at a coordinate. */
std::int32_t voxel_grid_get(std::uint64_t token, VoxelCoord coord,
                            std::uint32_t* material);
/** @brief Writes the material at a coordinate. */
std::int32_t voxel_grid_set(std::uint64_t token, VoxelCoord coord,
                            std::uint32_t material, GridBridgeState* state);
/** @brief Writes one material across an inclusive box. */
std::int32_t voxel_grid_fill(std::uint64_t token, const VoxelBox* box,
                             std::uint32_t material, GridBridgeState* state);
/** @brief Replaces every voxel. */
std::int32_t voxel_grid_set_cells(std::uint64_t token, const MaterialId* cells,
                                  std::size_t length, GridBridgeState* state);
/** @brief Replaces one palette entry. */
std::int32_t voxel_grid_set_material(std::uint64_t token, std::uint32_t id,
                                     const Material* material,
                                     GridBridgeState* state);
/** @brief Replaces the whole palette. */
std::int32_t voxel_grid_set_palette(std::uint64_t token,
                                    const Material* palette, std::size_t length,
                                    GridBridgeState* state);
/** @brief Copies the voxels into a buffer and returns the full count. */
std::size_t voxel_grid_read_cells(std::uint64_t token, MaterialId* cells,
                                  std::size_t capacity);
/** @brief Copies the palette into a buffer and returns the full count. */
std::size_t voxel_grid_read_palette(std::uint64_t token, Material* palette,
                                    std::size_t capacity);

/** @brief Creates an empty stress field for a grid; zero when it has none. */
std::uint64_t voxel_damage_create(std::uint64_t grid);
/** @brief Destroys a stress field. */
void voxel_damage_destroy(std::uint64_t token);
/** @brief Adds the stress of one impact to a field. */
std::int32_t voxel_damage_add_impact(std::uint64_t damage, std::uint64_t grid,
                                     const Transform* body, const Vec3* point,
                                     float impulse,
                                     const GridImpactParams* params);
/** @brief Finds the cells that fail and groups the rest; the token is zero when
 * nothing fails. */
std::int32_t voxel_grid_fracture(std::uint64_t grid, std::uint64_t damage,
                                 std::int32_t anchor_below,
                                 std::uint32_t dynamic_source,
                                 std::uint64_t* token,
                                 GridFractureSummary* summary);
/** @brief Destroys a fracture and the pieces nobody took. */
void voxel_fracture_destroy(std::uint64_t token);
/** @brief Copies the failed cells into a buffer and returns the full count. */
std::size_t voxel_fracture_failed_cells(std::uint64_t token,
                                        GridFailedCell* cells,
                                        std::size_t capacity);
/** @brief Describes one group of a fracture. */
std::int32_t voxel_fracture_component(std::uint64_t token, std::uint32_t group,
                                      std::uint32_t index,
                                      GridComponent* component);
/** @brief Hands out one group as a grid with a pose; once per group. */
std::int32_t voxel_fracture_take_piece(std::uint64_t fracture,
                                       std::uint32_t group, std::uint32_t index,
                                       const Transform* transform,
                                       std::uint64_t* token,
                                       GridBridgeState* state);
/** @brief Clears the cells of the grid outside the retained group. */
std::int32_t voxel_fracture_retain(std::uint64_t fracture, std::uint64_t grid,
                                   GridBridgeState* state);
}

static_assert(sizeof(GridBridgeState) == 64);
static_assert(sizeof(GridFailedCell) == 16);
static_assert(sizeof(GridComponent) == 32);
static_assert(sizeof(Material) == 48);
static_assert(std::is_standard_layout_v<GridBridgeState>);

/** Gives internal code access to the storage of a voxel grid. */
struct VoxelGridInternal {
    /**
     * @brief Turns a nonzero status into the exception the C++ engine threw
     * before the grid moved to Rust.
     * @param status Status a bridge call returned.
     * @throws std::out_of_range For a coordinate or box outside the grid.
     * @throws std::invalid_argument For a bad extent, box, cell count or
     * palette size.
     * @throws std::runtime_error For any other failure.
     */
    static void throw_if_failed(std::int32_t status);
    /** @brief Returns the token of a grid's Rust storage. */
    [[nodiscard]] static std::uint64_t token(const VoxelGrid& grid) noexcept {
        return grid.token_;
    }
    /**
     * @brief Records the versions and pose Rust reports after an edit.
     * @param grid Grid that was edited.
     * @param state Versions and pose after the edit.
     */
    static void apply(VoxelGrid& grid, const GridBridgeState& state) noexcept;
    /**
     * @brief Creates a grid over storage Rust already holds.
     * @param token Token of the storage, which the grid now owns.
     * @param dims Extent of the storage.
     * @param state Versions and pose of the storage.
     */
    [[nodiscard]] static VoxelGrid adopt(std::uint64_t token, GridDims dims,
                                         const GridBridgeState& state);
};

/** The stress an impact leaves in the cells of one grid. */
class GridDamage final {
  public:
    /** @brief Creates an empty field for a grid. */
    explicit GridDamage(const VoxelGrid& grid);
    ~GridDamage();
    GridDamage(const GridDamage&) = delete;
    GridDamage& operator=(const GridDamage&) = delete;
    GridDamage(GridDamage&& other) noexcept;
    GridDamage& operator=(GridDamage&& other) noexcept;

    /**
     * @brief Adds the stress of one impact to the solid cells near it.
     * @param grid Grid the field was made for.
     * @param body Pose of the body that owns the grid.
     * @param point Impact in world space.
     * @param impulse Impulse of the impact.
     * @param params How the impact spreads.
     */
    void add_impact(const VoxelGrid& grid, const Transform& body,
                    const Vec3& point, float impulse,
                    const GridImpactParams& params) const;
    /** @brief Returns the token of the field. */
    [[nodiscard]] std::uint64_t token() const noexcept {
        return token_;
    }

  private:
    std::uint64_t token_{};
};

/** Which cells of a grid failed under stress and which groups held. */
class GridFracture final {
  public:
    /**
     * @brief Finds the cells that fail under a stress field and groups the
     * rest.
     * @param grid Grid the field was made for.
     * @param damage Stress field.
     * @param anchor_below Layer at or below which a group is anchored;
     * negative anchors none.
     * @param dynamic_source Whether the grid belongs to a dynamic body, which
     * then keeps its largest group instead of its largest anchored one.
     * @return The fracture, or nothing when no cell fails.
     */
    [[nodiscard]] static std::optional<GridFracture>
    analyze(const VoxelGrid& grid, const GridDamage& damage,
            std::int32_t anchor_below, bool dynamic_source);
    ~GridFracture();
    GridFracture(const GridFracture&) = delete;
    GridFracture& operator=(const GridFracture&) = delete;
    GridFracture(GridFracture&& other) noexcept;
    GridFracture& operator=(GridFracture&& other) noexcept;

    /** @brief Returns what the fracture found. */
    [[nodiscard]] const GridFractureSummary& summary() const noexcept {
        return summary_;
    }
    /** @brief Returns every failed cell, in grid order. */
    [[nodiscard]] std::vector<GridFailedCell> failed_cells() const;
    /** @brief Describes one group. */
    [[nodiscard]] GridComponent component(FractureGroup group,
                                          std::uint32_t index) const;
    /**
     * @brief Hands out one group as a grid; each group can be taken once.
     * @param group Kind of group.
     * @param index Index of the group.
     * @param transform Pose of the new grid.
     */
    [[nodiscard]] VoxelGrid take_piece(FractureGroup group, std::uint32_t index,
                                       const Transform& transform) const;
    /**
     * @brief Clears every cell of the source grid that is outside the retained
     * group.
     * @param source Grid the fracture was made from.
     */
    void retain_in(VoxelGrid& source) const;

  private:
    GridFracture(std::uint64_t token,
                 const GridFractureSummary& summary) noexcept;

    std::uint64_t token_{};
    GridFractureSummary summary_{};
};

} // namespace voxel
