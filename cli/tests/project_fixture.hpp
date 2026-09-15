#pragma once

#include "command/dispatch.hpp"

#include <chrono>
#include <filesystem>
#include <string>
#include <system_error>
#include <utility>
#include <vector>
#include <voxel/document_file.hpp>
#include <voxel/entity_document.hpp>
#include <voxel/project.hpp>

namespace voxel::cli::test {

class TempDirectory final {
  public:
    explicit TempDirectory(std::string_view label) {
        const auto stamp =
            std::chrono::steady_clock::now().time_since_epoch().count();
        std::error_code failure;
        path_ =
            std::filesystem::temp_directory_path(failure) /
            ("voxel-cli-" + std::string{label} + "-" + std::to_string(stamp));
        std::filesystem::remove_all(path_, failure);
        std::filesystem::create_directories(path_, failure);
    }

    ~TempDirectory() {
        std::error_code failure;
        std::filesystem::remove_all(path_, failure);
    }

    TempDirectory(TempDirectory&&) = delete;
    TempDirectory& operator=(TempDirectory&&) = delete;
    TempDirectory(const TempDirectory&) = delete;
    TempDirectory& operator=(const TempDirectory&) = delete;

    [[nodiscard]] const std::filesystem::path& path() const noexcept {
        return path_;
    }

  private:
    std::filesystem::path path_;
};

struct SampleScene {
    Guid parent{};
    Guid child{};
    Guid light{};
    Guid light_component{};
};

class TempProject final {
  public:
    explicit TempProject(std::string_view label = "project")
        : directory_{label} {
        ProjectSettings settings;
        settings.name = "Sample";
        settings.asset_root = ".";
        settings.startup_scene = "scenes/main.scene";
        static_cast<void>(save_project(directory_.path(), settings));
        ensure_project_state_directory(directory_.path());

        std::error_code failure;
        std::filesystem::create_directories(directory_.path() / "scenes",
                                            failure);
        std::filesystem::create_directories(directory_.path() / "vox", failure);
        write_scene();
    }

    [[nodiscard]] const std::filesystem::path& root() const noexcept {
        return directory_.path();
    }

    [[nodiscard]] const SampleScene& sample() const noexcept {
        return sample_;
    }

    [[nodiscard]] std::filesystem::path scene_path() const {
        return directory_.path() / "scenes" / "main.scene";
    }

    [[nodiscard]] Execution run(std::vector<std::string> arguments) const {
        return execute(arguments, directory_.path(), false);
    }

    [[nodiscard]] Execution
    run_human(std::vector<std::string> arguments) const {
        return execute(arguments, directory_.path(), true);
    }

  private:
    void write_scene() {
        SceneAsset asset;
        EntityRecord parent = make_entity("Root");
        EntityRecord child = make_entity("Child");
        child.parent = parent.id;
        child.order = 1;
        EntityRecord light = make_entity("Key light");
        light.parent = parent.id;
        light.order = 2;

        ComponentRegistry registry;
        register_builtin_component_types(registry);
        const ComponentTypeDescriptor* type =
            registry.find(component_keys::point_light);
        if (type != nullptr) {
            ComponentRecord record = make_component(*type);
            sample_.light_component = record.id;
            light.components.push_back(std::move(record));
        }

        sample_.parent = parent.id;
        sample_.child = child.id;
        sample_.light = light.id;
        asset.content.entities.push_back(std::move(parent));
        asset.content.entities.push_back(std::move(child));
        asset.content.entities.push_back(std::move(light));
        static_cast<void>(save_scene(asset, scene_path()));
    }

    TempDirectory directory_;
    SampleScene sample_{};
};

} // namespace voxel::cli::test
