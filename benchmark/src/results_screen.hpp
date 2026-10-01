#pragma once

#include "scoring.hpp"
#include "sweep.hpp"

#include <functional>
#include <string>
#include <vector>
#include <voxel/ui.hpp>

namespace voxel::bench {

/** The settings line shown under the results. */
struct ResultsHeading {
    std::string settings;
};

/**
 * Builds the score screen with the overall, physics and rendering scores and
 * one row per scenario.
 * @param on_again Called by the Run again button; the button is omitted when
 * empty.
 * @param on_exit Called by the Exit button.
 */
void build_results_screen(ui::Ui& ui, const std::vector<ScoreEntry>& entries,
                          const ResultsHeading& heading,
                          std::function<void()> on_again,
                          std::function<void()> on_exit);

/**
 * Builds the screen for a thread or display comparison table.
 * @param on_again Called by the Run again button; the button is omitted when
 * empty.
 * @param on_exit Called by the Exit button.
 */
void build_sweep_screen(ui::Ui& ui, const SweepTable& table,
                        const ResultsHeading& heading,
                        std::function<void()> on_again,
                        std::function<void()> on_exit);

} // namespace voxel::bench
