#include "scenario.hpp"
#include "scenarios/staging.hpp"

#include <cstdio>
#include <vector>

namespace voxel::bench {

namespace {

constexpr std::uint32_t columns = 38;
constexpr std::uint32_t rows = 10;
constexpr std::uint32_t wave_cells = columns * rows;
constexpr std::uint32_t max_layers = 22;
constexpr float lattice_pitch = 0.6F;
constexpr float bullet_speed = 200.0F;
constexpr float wall_z = 20.0F;
constexpr float wall_thickness = 0.2F;
constexpr float wall_height = 6.0F;
constexpr float start_z = 8.0F;
constexpr float layer_pitch = 0.3F;

/**
 * Fires a lattice of fast projectiles at a thin wall and counts those that get
 * through.
 */
class Bullets final : public Scenario {
  public:
    /** Returns the scenario name, "bullets". */
    [[nodiscard]] std::string_view name() const override {
        return "bullets";
    }

    /** Returns the load unit, "projectiles". */
    [[nodiscard]] std::string_view unit() const override {
        return "projectiles";
    }

    /** Returns the load of the first stage: 1. */
    [[nodiscard]] std::uint32_t first_units() const override {
        return 1;
    }

    /** Returns the load growth per level: 2.0. */
    [[nodiscard]] double growth() const override {
        return 2.0;
    }

    /**
     * Returns the largest load the scenario ramps to: one wave per layer, up to
     * the maximum number of layers.
     */
    [[nodiscard]] std::uint32_t last_units() const override {
        return wave_cells * max_layers;
    }

    /**
     * Adds the arena and a frictionless unbreakable wall with destruction
     * disabled.
     */
    void build(Scene& scene) override {
        scene.destruction_settings().enabled = false;
        add_camera_and_sun(scene);
        add_arena(scene, {{0.0F, 0.0F, 0.0F},
                          max_grid_voxels,
                          max_grid_voxels,
                          2,
                          MaterialType::Unbreakable});
        const VoxelBodyHandle wall =
            add_slab(scene, {0.5F, 0.0F, wall_z}, {240, 60, 2},
                     MaterialType::Unbreakable, VoxelBodyKind::Static);
        const MaterialId id = material_band_first(MaterialType::Unbreakable);
        Material material = default_material(id);
        material.restitution = 0.0F;
        scene.voxel_grid(scene.voxel_body_grid(wall))
            .set_material(id, material);
    }

    /**
     * Replaces all projectiles with a wave of the new size, layered behind one
     * another.
     */
    void raise(Scene& scene, UnitRange range) override {
        for (const EntityHandle entity : entities_) {
            scene.destroy_entity(entity);
        }
        entities_.clear();
        bodies_.clear();
        previous_z_.clear();
        through_.clear();
        through_count_ = 0;
        for (std::uint32_t index = 0; index < range.to; ++index) {
            const std::uint32_t cell = index % wave_cells;
            const std::uint32_t layer = index / wave_cells;
            const std::uint32_t row = cell / columns;
            const Vec3 position{
                1.5F + lattice_pitch * static_cast<float>(cell % columns),
                0.3F + lattice_pitch * static_cast<float>(row),
                start_z - layer_pitch * static_cast<float>(layer)};
            const RigidBodyHandle body =
                add_projectile(scene, position, 3, MaterialType::HeavyMetal,
                               {0.0F, 0.0F, bullet_speed});
            bodies_.push_back(body);
            previous_z_.push_back(position.z);
            through_.push_back(false);
            entities_.push_back(scene.rigid_body_entity(body));
        }
    }

    /** Counts projectiles that crossed the wall below its top. */
    void tick(Scene& scene, std::uint64_t) override {
        for (std::size_t i = 0; i < bodies_.size(); ++i) {
            const Vec3 at = scene.rigid_body(bodies_[i]).position();
            const bool crossed =
                previous_z_[i] < wall_z && at.z >= wall_z + wall_thickness;
            if (crossed && at.y < wall_height - 0.1F && !through_[i]) {
                through_[i] = true;
                ++through_count_;
            }
            previous_z_[i] = at.z;
        }
    }

    /** Returns the number of projectiles that went through the wall. */
    [[nodiscard]] std::uint32_t through_wall(const Scene&) const {
        return through_count_;
    }

    /** Accepts a stage only when no projectile went through the wall. */
    [[nodiscard]] bool acceptable(const Scene& scene) const override {
        return through_wall(scene) == 0;
    }

    /** Reports how many projectiles went through the wall. */
    [[nodiscard]] std::string verdict(const Scene& scene) const override {
        char text[64];
        std::snprintf(text, sizeof text, "%u of %zu went through the wall",
                      through_wall(scene), bodies_.size());
        return text;
    }

    /** Looks at the wall from the firing side. */
    [[nodiscard]] CameraShot shot(std::uint32_t) const override {
        return {{12.5F, 3.0F, 14.0F}, 24.0F, 10.0F, 3.14159265F};
    }

  private:
    std::vector<EntityHandle> entities_;
    std::vector<RigidBodyHandle> bodies_;
    std::vector<float> previous_z_;
    std::vector<bool> through_;
    std::uint32_t through_count_{};
};

} // namespace

std::unique_ptr<Scenario> make_bullets() {
    return std::make_unique<Bullets>();
}

} // namespace voxel::bench
