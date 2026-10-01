#pragma once

#include "app/actions.hpp"

namespace voxel::editor {

class ActionQueue;

/**
 * @brief Queues the editor actions whose key chords were pressed this frame;
 * nothing is queued while a text field has focus, and viewport-only keys are
 * skipped while the right mouse button navigates.
 * @param actions Queue receiving the requests.
 * @param game_running Whether the game process is running, which turns F5 and
 * Escape into Stop.
 */
void poll_shortcuts(ActionQueue& actions, bool game_running);

} // namespace voxel::editor
