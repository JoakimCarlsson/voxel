#pragma once

#include "scoring.hpp"
#include "sweep.hpp"

#include <functional>
#include <string>
#include <vector>
#include <voxel/ui.hpp>

namespace voxel::bench {

struct ResultsHeading {
    std::string settings;
};

void build_results_screen(ui::Ui& ui, const std::vector<ScoreEntry>& entries,
                          const ResultsHeading& heading,
                          std::function<void()> on_again,
                          std::function<void()> on_exit);

void build_sweep_screen(ui::Ui& ui, const SweepTable& table,
                        const ResultsHeading& heading,
                        std::function<void()> on_again,
                        std::function<void()> on_exit);

} // namespace voxel::bench
