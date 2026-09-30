#include "scenario.hpp"

namespace voxel::bench {

std::vector<std::unique_ptr<Scenario>> make_scenarios() {
    std::vector<std::unique_ptr<Scenario>> result;
    result.push_back(make_pile());
    result.push_back(make_rain());
    result.push_back(make_barrage());
    result.push_back(make_demolition());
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
    return {"pile", "rain", "barrage", "demolition"};
}

} // namespace voxel::bench
