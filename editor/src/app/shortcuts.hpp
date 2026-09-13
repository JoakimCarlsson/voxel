#pragma once

#include "app/actions.hpp"

namespace voxel::editor {

class ActionQueue;

void poll_shortcuts(ActionQueue& actions);

} // namespace voxel::editor
