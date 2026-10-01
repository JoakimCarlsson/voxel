#pragma once

#include "app/theme.hpp"

#include <cstdint>
#include <filesystem>
#include <map>
#include <string>
#include <string_view>
#include <vector>
#include <voxel/project.hpp>

namespace voxel::editor {

/** @brief A flat text file of `key = value` lines, kept sorted by key. */
class KeyValueFile final {
  public:
    /**
     * @brief Stores a string value, replacing any existing one.
     * @param key Entry key.
     * @param value Value to store.
     */
    void set(std::string_view key, std::string_view value);
    /**
     * @brief Stores a floating-point value.
     * @param key Entry key.
     * @param value Value to store.
     */
    void set_float(std::string_view key, float value);
    /**
     * @brief Stores an integer value.
     * @param key Entry key.
     * @param value Value to store.
     */
    void set_int(std::string_view key, int value);
    /**
     * @brief Stores a boolean as true or false.
     * @param key Entry key.
     * @param value Value to store.
     */
    void set_bool(std::string_view key, bool value);
    /**
     * @brief Stores a list of strings joined by `|`.
     * @param key Entry key.
     * @param values Values to store; they must not contain `|`.
     */
    void set_list(std::string_view key, const std::vector<std::string>& values);

    /**
     * @brief Reads a string value.
     * @param key Entry key.
     * @param fallback Value returned when the key is absent.
     */
    [[nodiscard]] std::string get(std::string_view key,
                                  std::string fallback = {}) const;
    /**
     * @brief Reads a floating-point value.
     * @param key Entry key.
     * @param fallback Value returned when the key is absent or unparsable.
     */
    [[nodiscard]] float get_float(std::string_view key, float fallback) const;
    /**
     * @brief Reads an integer value.
     * @param key Entry key.
     * @param fallback Value returned when the key is absent or unparsable.
     */
    [[nodiscard]] int get_int(std::string_view key, int fallback) const;
    /**
     * @brief Reads a boolean value.
     * @param key Entry key.
     * @param fallback Value returned unless the stored text is true or false.
     */
    [[nodiscard]] bool get_bool(std::string_view key, bool fallback) const;
    /**
     * @brief Reads a list of strings, skipping empty pieces.
     * @param key Entry key.
     */
    [[nodiscard]] std::vector<std::string> get_list(std::string_view key) const;

    /** @brief Serializes every entry as `key = value` lines. */
    [[nodiscard]] std::string to_text() const;
    /**
     * @brief Replaces the entries with those parsed from text; blank lines, `#`
     * lines and lines without `=` are skipped.
     * @param text File contents.
     */
    void from_text(std::string_view text);

    /**
     * @brief Writes the entries to a file, creating its directory.
     * @param path Destination file.
     * @return True when the file was written.
     */
    bool save(const std::filesystem::path& path) const;
    /**
     * @brief Replaces the entries with the contents of a file.
     * @param path File to read.
     * @return False when the file could not be opened.
     */
    bool load(const std::filesystem::path& path);

  private:
    std::map<std::string, std::string, std::less<>> values_;
};

/** @brief Per-user editor preferences, stored in the user configuration
 * directory. */
struct UserSettings {
    float display_scale{};
    float font_size{15.0F};
    AccentColor accent{AccentColor::Amber};
    bool show_hierarchy{true};
    bool show_inspector{true};
    bool show_assets{true};
    bool show_console{true};
    bool show_profiler{true};
    bool profile_game{true};
    bool show_grid{true};
    bool show_gizmos{true};
    bool scene_lighting{true};
    bool allow_attach{true};
    bool ui_rulers{true};
    bool ui_grid{false};
    bool ui_snap{true};
    float ui_grid_step{8.0F};
    int game_resolution{};
    float game_zoom{1.0F};
    std::filesystem::path last_project;
    std::vector<std::string> recent_projects;

    /**
     * @brief Loads the settings from a file, keeping current values for absent
     * keys.
     * @param file Source file.
     */
    void read(const KeyValueFile& file);
    /**
     * @brief Stores the settings into a file.
     * @param file Destination file.
     */
    void write(KeyValueFile& file) const;
};

/** @brief A user-placed interface guide on one document. */
struct GuideLine {
    std::string document;
    bool vertical{false};
    float position{};

    /** @brief Compares two guides member by member. */
    [[nodiscard]] bool operator==(const GuideLine&) const noexcept = default;
};

/** @brief Per-project editor state: open documents, the current one and
 * interface guides. */
struct ProjectState {
    std::vector<std::string> open_documents;
    std::string current_document;
    std::vector<GuideLine> guides;

    /**
     * @brief Loads the state from a file, dropping guides that fail to decode.
     * @param file Source file.
     */
    void read(const KeyValueFile& file);
    /**
     * @brief Stores the state into a file.
     * @param file Destination file.
     */
    void write(KeyValueFile& file) const;
};

/**
 * @brief Encodes a guide as `document;axis;position`.
 * @param guide Guide to encode.
 */
[[nodiscard]] std::string encode_guide(const GuideLine& guide);
/**
 * @brief Decodes the text produced by encode_guide.
 * @param text Encoded guide.
 * @param guide Receives the decoded guide.
 * @return False when the text is malformed or names no document.
 */
[[nodiscard]] bool decode_guide(std::string_view text, GuideLine& guide);

/** @brief Returns the per-user editor configuration directory, falling back to
 * a folder in the working directory. */
[[nodiscard]] std::filesystem::path user_settings_directory();
/** @brief Returns the path of the user settings file. */
[[nodiscard]] std::filesystem::path user_settings_path();
/** @brief Returns the path of the saved dock layout. */
[[nodiscard]] std::filesystem::path user_layout_path();

} // namespace voxel::editor
