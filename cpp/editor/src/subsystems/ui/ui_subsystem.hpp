#pragma once

namespace voxel::editor {

class SubsystemRegistry;

/**
 * @brief Registers the UI preview frame contribution and the UI canvas overlay.
 * @param registry Registry receiving the contributions.
 */
void register_ui_subsystem(SubsystemRegistry& registry);

} // namespace voxel::editor
