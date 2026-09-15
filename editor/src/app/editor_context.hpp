#pragma once

#include "app/actions.hpp"
#include "document/document_list.hpp"

#include <filesystem>
#include <voxel/component_type.hpp>
#include <voxel/entity_document.hpp>
#include <voxel/project_tree.hpp>

namespace voxel {
class AssetLibrary;
class Scene;
struct ProjectSettings;
} // namespace voxel

namespace voxel::editor {

class EditTracker;
class ConsoleLog;
class GameLauncher;
class ProjectBuilder;
class Preview;
class SubsystemRegistry;
class Viewport;
struct ProjectState;
struct UserSettings;

struct EditorContext {
    DocumentList& documents;
    AssetLibrary& assets;
    ComponentRegistry& components;
    ProjectTree& project_tree;
    Preview& preview;
    ConsoleLog& console;
    UserSettings& settings;
    ProjectSettings& project;
    ProjectState& project_state;
    SubsystemRegistry& subsystems;
    Viewport& viewport;
    GameLauncher& launcher;
    ProjectBuilder& builder;
    ActionQueue& actions;
    EditTracker& edits;
    EntityDocument& clipboard;
    const std::filesystem::path& project_root;
    Scene* scene{};

    [[nodiscard]] Document* document() const noexcept {
        return documents.current();
    }
};

} // namespace voxel::editor
