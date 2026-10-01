#include "scenario.hpp"
#include "scenarios/district.hpp"
#include "scenarios/staging.hpp"

namespace voxel::bench {

namespace {

/** A growing district of buildings under a cloudy physical sky. */
class City final : public Scenario {
  public:
    /** Returns the scenario name, "city". */
    [[nodiscard]] std::string_view name() const override {
        return "city";
    }

    /** Returns the load unit, "buildings". */
    [[nodiscard]] std::string_view unit() const override {
        return "buildings";
    }

    /** Returns the load of the first stage: 16. */
    [[nodiscard]] std::uint32_t first_units() const override {
        return 16;
    }

    /**
     * Returns the largest load the scenario ramps to: every building the
     * district holds.
     */
    [[nodiscard]] std::uint32_t last_units() const override {
        return district_side * district_side;
    }

    /** Adds the camera and sun, the world volume, the sky and clouds. */
    void build(Scene& scene) override {
        add_camera_and_sun(scene);
        district_.configure_world(scene);
        Environment& environment = scene.environment();
        environment.set_background_mode(BackgroundMode::Sky);
        environment.set_sky_model(SkyModel::Physical);
        Clouds clouds = environment.clouds();
        clouds.enabled = true;
        environment.set_clouds(clouds);
    }

    /** Adds the buildings in the range. */
    void raise(Scene& scene, UnitRange range) override {
        for (std::uint32_t index = range.from; index < range.to; ++index) {
            district_.add(scene, index);
        }
    }

    /** Frames the district at its current size. */
    [[nodiscard]] CameraShot shot(std::uint32_t units) const override {
        const float extent = District::extent_for(units);
        return {
            {0.0F, 3.0F, 0.0F}, 0.9F * extent + 20.0F, 0.35F * extent + 10.0F};
    }

  private:
    District district_;
};

} // namespace

std::unique_ptr<Scenario> make_city() {
    return std::make_unique<City>();
}

} // namespace voxel::bench
