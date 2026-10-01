#pragma once

namespace voxel::editor {

class SubsystemRegistry;

/**
 * @brief Registers the audio inspectors, gizmos, the Audio Resource panel and
 * the audio frame contribution.
 * @param registry Registry receiving the contributions.
 */
void register_audio_subsystem(SubsystemRegistry& registry);

} // namespace voxel::editor
