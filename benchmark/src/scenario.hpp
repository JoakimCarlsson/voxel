#pragma once

#include <cstdint>
#include <memory>
#include <string>
#include <string_view>
#include <vector>
#include <voxel/scene.hpp>

namespace voxel::bench {

/** Where the camera looks and how far and high it orbits. */
struct CameraShot {
    Vec3 target{};
    float distance{20.0F};
    float height{8.0F};
    float yaw{};
};

/** A half-open range of load units to add. */
struct UnitRange {
    std::uint32_t from{};
    std::uint32_t to{};
};

/** A load that the benchmark ramps up while it measures frame time. */
class Scenario {
  public:
    /** Destroys the scenario. */
    virtual ~Scenario() = default;

    /** Returns the scenario name. */
    [[nodiscard]] virtual std::string_view name() const = 0;
    /** Returns the name of the load unit. */
    [[nodiscard]] virtual std::string_view unit() const = 0;
    /** Returns the load of the first stage. */
    [[nodiscard]] virtual std::uint32_t first_units() const = 0;
    /**
     * Returns the factor by which the load grows per level; the square root of
     * two by default.
     */
    [[nodiscard]] virtual double growth() const;
    /**
     * Returns the number of fixed stages, or zero for a ramped scenario.
     */
    [[nodiscard]] virtual std::uint32_t stage_count() const;
    /**
     * Returns the largest load the ramp may reach; unbounded by default.
     */
    [[nodiscard]] virtual std::uint32_t last_units() const;
    /**
     * Reports whether the scenario moves the camera itself; false by default.
     */
    [[nodiscard]] virtual bool controls_camera() const;
    /**
     * Returns the frames at the start of a stage that are not measured; two by
     * default.
     */
    [[nodiscard]] virtual std::uint64_t warmup_frames() const;
    /** Sets up the empty scene before the first stage. */
    virtual void build(Scene& scene) = 0;
    /**
     * Runs once per frame while the scenario is measured; does nothing by
     * default.
     */
    virtual void tick(Scene& scene, std::uint64_t frame);
    /** Returns a note about the stage that just ended; empty by default. */
    [[nodiscard]] virtual std::string verdict(const Scene& scene) const;
    /**
     * Reports whether the stage that just ended counts as valid; always true by
     * default.
     */
    [[nodiscard]] virtual bool acceptable(const Scene& scene) const;
    /**
     * Adds load so that the scene holds the units up to the end of the range.
     */
    virtual void raise(Scene& scene, UnitRange range) = 0;
    /** Returns where the camera looks for a given load. */
    [[nodiscard]] virtual CameraShot shot(std::uint32_t units) const = 0;
};

/** Creates every scenario. */
[[nodiscard]] std::vector<std::unique_ptr<Scenario>> make_scenarios();
/**
 * Creates the scenario with a name, or returns null when there is none.
 */
[[nodiscard]] std::unique_ptr<Scenario> make_scenario(std::string_view name);
/** Returns the names of every scenario. */
[[nodiscard]] std::vector<std::string_view> scenario_names();

/** Creates the barrage scenario: projectiles fired at masonry walls. */
std::unique_ptr<Scenario> make_barrage();
/**
 * Creates the rain scenario: small crates dropped from height onto brick.
 */
std::unique_ptr<Scenario> make_rain();
/**
 * Creates the pile scenario: crates stacked in columns on an unbreakable slab.
 */
std::unique_ptr<Scenario> make_pile();
/**
 * Creates the bullets scenario: fast projectiles with continuous collision
 * against a thin wall.
 */
std::unique_ptr<Scenario> make_bullets();
/**
 * Creates the demolition scenario: masonry towers hit by heavy projectiles.
 */
std::unique_ptr<Scenario> make_demolition();
/**
 * Creates the city scenario: a growing district of buildings under a cloudy
 * sky.
 */
std::unique_ptr<Scenario> make_city();
/**
 * Creates the lights scenario: a growing number of shadowed point and spot
 * lights over a district.
 */
std::unique_ptr<Scenario> make_lights();
/**
 * Creates the smoke scenario: a growing number of volumetric smoke emitters.
 */
std::unique_ptr<Scenario> make_smoke();
/**
 * Creates the terrain scenario: a camera flying faster over streamed procedural
 * terrain.
 */
std::unique_ptr<Scenario> make_terrain();
/**
 * Creates the clouds scenario: fixed stages from no clouds to heavy clouds.
 */
std::unique_ptr<Scenario> make_clouds();
/**
 * Creates the weather scenario: fixed stages from clear sky to blizzard.
 */
std::unique_ptr<Scenario> make_weather();
/**
 * Creates the sparse scenario: the pile with extra towers dropped on every
 * raise.
 */
std::unique_ptr<Scenario> make_sparse();
/**
 * Creates the churn scenario: crates that are randomly pushed, moved, slept,
 * destroyed and respawned.
 */
std::unique_ptr<Scenario> make_churn();

} // namespace voxel::bench
