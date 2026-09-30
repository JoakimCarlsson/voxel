#pragma once

#include "settings.hpp"

#include <functional>
#include <voxel/ui.hpp>

namespace voxel::bench {

struct LauncherActions {
    std::function<void()> run;
    std::function<void()> exit;
};

void build_launcher(ui::Ui& ui, BenchmarkSettings& settings,
                    LauncherActions actions);

} // namespace voxel::bench
