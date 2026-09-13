#pragma once

#include "app/actions.hpp"
#include "document/document_list.hpp"

#include <filesystem>

namespace voxel {
class AssetLibrary;
class Scene;
} // namespace voxel

namespace voxel::editor {

class AssetWatch;
class EditTracker;
class ConsoleLog;
class GameLauncher;
class Preview;
class SubsystemRegistry;
class Viewport;
struct ProjectSettings;
struct ProjectState;
struct UserSettings;

struct EditorContext {
    DocumentList& documents;
    AssetLibrary& assets;
    AssetWatch& asset_watch;
    Preview& preview;
    ConsoleLog& console;
    UserSettings& settings;
    ProjectSettings& project;
    ProjectState& project_state;
    SubsystemRegistry& subsystems;
    Viewport& viewport;
    GameLauncher& launcher;
    ActionQueue& actions;
    EditTracker& edits;
    const std::filesystem::path& project_root;
    Scene* scene{};

    [[nodiscard]] Document* document() const noexcept {
        return documents.current();
    }
};

} // namespace voxel::editor
