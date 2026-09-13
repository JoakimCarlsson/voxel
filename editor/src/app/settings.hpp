#pragma once

#include "app/theme.hpp"

#include <cstdint>
#include <filesystem>
#include <map>
#include <string>
#include <string_view>
#include <vector>

namespace voxel::editor {

class KeyValueFile final {
  public:
    void set(std::string_view key, std::string_view value);
    void set_float(std::string_view key, float value);
    void set_int(std::string_view key, int value);
    void set_bool(std::string_view key, bool value);
    void set_list(std::string_view key, const std::vector<std::string>& values);

    [[nodiscard]] std::string get(std::string_view key,
                                  std::string fallback = {}) const;
    [[nodiscard]] float get_float(std::string_view key, float fallback) const;
    [[nodiscard]] int get_int(std::string_view key, int fallback) const;
    [[nodiscard]] bool get_bool(std::string_view key, bool fallback) const;
    [[nodiscard]] std::vector<std::string> get_list(std::string_view key) const;

    [[nodiscard]] std::string to_text() const;
    void from_text(std::string_view text);

    bool save(const std::filesystem::path& path) const;
    bool load(const std::filesystem::path& path);

  private:
    std::map<std::string, std::string, std::less<>> values_;
};

struct UserSettings {
    float display_scale{};
    float font_size{15.0F};
    AccentColor accent{AccentColor::Amber};
    bool show_hierarchy{true};
    bool show_inspector{true};
    bool show_assets{true};
    bool show_console{true};
    bool show_grid{true};
    bool show_gizmos{true};
    std::filesystem::path last_project;
    std::vector<std::string> recent_projects;

    void read(const KeyValueFile& file);
    void write(KeyValueFile& file) const;
};

struct ProjectSettings {
    std::string name{"Untitled Project"};
    std::filesystem::path game_executable;
    std::string game_arguments;
    std::filesystem::path asset_root{"."};

    void read(const KeyValueFile& file);
    void write(KeyValueFile& file) const;
};

struct ProjectState {
    std::vector<std::string> open_documents;
    std::string current_document;

    void read(const KeyValueFile& file);
    void write(KeyValueFile& file) const;
};

[[nodiscard]] std::filesystem::path user_settings_directory();
[[nodiscard]] std::filesystem::path user_settings_path();
[[nodiscard]] std::filesystem::path user_layout_path();
[[nodiscard]] std::filesystem::path
project_settings_path(const std::filesystem::path& project_root);
[[nodiscard]] std::filesystem::path
project_state_directory(const std::filesystem::path& project_root);
[[nodiscard]] std::filesystem::path
project_state_path(const std::filesystem::path& project_root);
void ensure_project_state_directory(const std::filesystem::path& project_root);

} // namespace voxel::editor
