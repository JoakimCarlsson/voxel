#include "scenario.hpp"
#include "scenarios/district.hpp"
#include "scenarios/staging.hpp"

#include <array>

namespace voxel::bench {

namespace {

constexpr std::uint32_t lit_buildings = 144;
constexpr std::uint32_t light_lattice = 24;
constexpr std::array<Color, 4> palette{
    Color{1.0F, 0.75F, 0.45F}, Color{0.5F, 0.7F, 1.0F}, Color{1.0F, 0.4F, 0.4F},
    Color{0.6F, 1.0F, 0.6F}};

/** Adds shadowed point and spot lights over a lit district. */
class Lights final : public Scenario {
  public:
    /** Prepares the order in which lattice cells are lit. */
    Lights() : order_{centre_out_order(light_lattice)} {}

    /** Returns the scenario name, "lights". */
    [[nodiscard]] std::string_view name() const override {
        return "lights";
    }

    /** Returns the load unit, "lights". */
    [[nodiscard]] std::string_view unit() const override {
        return "lights";
    }

    /** Returns the load of the first stage: 8. */
    [[nodiscard]] std::uint32_t first_units() const override {
        return 8;
    }

    /** Adds the district and a light fog. */
    void build(Scene& scene) override {
        add_camera_and_sun(scene);
        district_.configure_world(scene);
        for (std::uint32_t index = 0; index < lit_buildings; ++index) {
            district_.add(scene, index);
        }
        Environment& environment = scene.environment();
        Fog fog = environment.fog();
        fog.enabled = true;
        fog.density = 0.04F;
        environment.set_fog(fog);
    }

    /**
     * Adds a light per unit at a jittered lattice position; every fourth is a
     * spot light.
     */
    void raise(Scene& scene, UnitRange range) override {
        const std::uint32_t lattice_cells = light_lattice * light_lattice;
        for (std::uint32_t index = range.from; index < range.to; ++index) {
            const std::uint32_t cell = order_[index % lattice_cells];
            const std::uint32_t row = cell / light_lattice;
            const float middle = 0.5F * static_cast<float>(light_lattice - 1);
            const Vec3 position{
                (static_cast<float>(cell % light_lattice) - middle) *
                        building_pitch +
                    0.5F * building_pitch + 4.0F * fraction(index, 0.754F) -
                    2.0F,
                1.5F + 8.0F * fraction(index, 0.618F),
                (static_cast<float>(row) - middle) * building_pitch +
                    0.5F * building_pitch + 4.0F * fraction(index, 0.569F) -
                    2.0F};
            const Color color = palette[index % palette.size()];
            if (index % 4 == 3) {
                const SpotLightHandle handle = scene.create_spot_light();
                SpotLight& light = scene.spot_light(handle);
                light.set_color(color);
                light.set_energy(40.0F);
                light.set_range(9.0F);
                light.set_angle(55.0F);
                light.set_shadow_enabled(true);
                light.look_at_from(position, position - Vec3{0.0F, 2.0F, 0.0F});
            } else {
                const PointLightHandle handle = scene.create_point_light();
                PointLight& light = scene.point_light(handle);
                light.set_color(color);
                light.set_energy(30.0F);
                light.set_range(8.0F);
                light.set_shadow_enabled(true);
                light.set_position(position);
            }
        }
    }

    /** Frames the lit district. */
    [[nodiscard]] CameraShot shot(std::uint32_t) const override {
        const float extent = District::extent_for(lit_buildings);
        return {
            {0.0F, 3.0F, 0.0F}, 0.9F * extent + 16.0F, 0.3F * extent + 8.0F};
    }

  private:
    District district_;
    std::vector<std::uint32_t> order_;
};

} // namespace

std::unique_ptr<Scenario> make_lights() {
    return std::make_unique<Lights>();
}

} // namespace voxel::bench
