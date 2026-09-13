#pragma once

#include "app/actions.hpp"

namespace voxel::editor {

class ActionQueue;

void poll_shortcuts(ActionQueue& actions, bool game_running);

} // namespace voxel::editor
