#pragma once

#include "settings.hpp"

#include <functional>
#include <voxel/ui.hpp>

namespace voxel::bench {

/** The callbacks the launcher invokes for its Run and Exit buttons. */
struct LauncherActions {
    std::function<void()> run;
    std::function<void()> exit;
};

/**
 * Builds the launcher screen, which edits the settings in place.
 * @param settings The settings the controls read and write.
 * @param actions The Run and Exit callbacks.
 */
void build_launcher(ui::Ui& ui, BenchmarkSettings& settings,
                    LauncherActions actions);

} // namespace voxel::bench
