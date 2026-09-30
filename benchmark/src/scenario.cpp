#include "scenario.hpp"

#include <limits>

namespace voxel::bench {

std::uint32_t Scenario::last_units() const {
    return std::numeric_limits<std::uint32_t>::max();
}

std::vector<std::unique_ptr<Scenario>> make_scenarios() {
    std::vector<std::unique_ptr<Scenario>> result;
    result.push_back(make_pile());
    result.push_back(make_rain());
    result.push_back(make_barrage());
    result.push_back(make_demolition());
    result.push_back(make_city());
    result.push_back(make_lights());
    result.push_back(make_smoke());
    result.push_back(make_terrain());
    return result;
}

std::unique_ptr<Scenario> make_scenario(std::string_view name) {
    for (auto& scenario : make_scenarios()) {
        if (scenario->name() == name) {
            return std::move(scenario);
        }
    }
    return nullptr;
}

std::vector<std::string_view> scenario_names() {
    return {"pile", "rain",   "barrage", "demolition",
            "city", "lights", "smoke",   "terrain"};
}

} // namespace voxel::bench
