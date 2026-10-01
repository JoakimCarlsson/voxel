#include "app/settings.hpp"

#include <charconv>
#include <fstream>
#include <sstream>
#include <system_error>
#include <voxel/desktop.hpp>

namespace voxel::editor {
namespace {

constexpr std::string_view list_separator = "|";

/**
 * @brief Strips spaces, tabs and carriage returns from both ends.
 * @param value Text to trim.
 */
[[nodiscard]] std::string_view trim(std::string_view value) noexcept {
    while (!value.empty() && (value.front() == ' ' || value.front() == '\t' ||
                              value.front() == '\r')) {
        value.remove_prefix(1);
    }
    while (!value.empty() && (value.back() == ' ' || value.back() == '\t' ||
                              value.back() == '\r')) {
        value.remove_suffix(1);
    }
    return value;
}

} // namespace

void KeyValueFile::set(std::string_view key, std::string_view value) {
    values_[std::string{key}] = std::string{value};
}

void KeyValueFile::set_float(std::string_view key, float value) {
    set(key, std::to_string(value));
}

void KeyValueFile::set_int(std::string_view key, int value) {
    set(key, std::to_string(value));
}

void KeyValueFile::set_bool(std::string_view key, bool value) {
    set(key, value ? "true" : "false");
}

void KeyValueFile::set_list(std::string_view key,
                            const std::vector<std::string>& values) {
    std::string joined;
    for (const std::string& value : values) {
        if (!joined.empty()) {
            joined += list_separator;
        }
        joined += value;
    }
    set(key, joined);
}

std::string KeyValueFile::get(std::string_view key,
                              std::string fallback) const {
    const auto found = values_.find(key);
    if (found == values_.end()) {
        return fallback;
    }
    return found->second;
}

float KeyValueFile::get_float(std::string_view key, float fallback) const {
    const std::string value = get(key);
    if (value.empty()) {
        return fallback;
    }
    try {
        return std::stof(value);
    } catch (const std::exception&) {
        return fallback;
    }
}

int KeyValueFile::get_int(std::string_view key, int fallback) const {
    const std::string value = get(key);
    int parsed = fallback;
    const std::from_chars_result result =
        std::from_chars(value.data(), value.data() + value.size(), parsed);
    if (result.ec != std::errc{}) {
        return fallback;
    }
    return parsed;
}

bool KeyValueFile::get_bool(std::string_view key, bool fallback) const {
    const std::string value = get(key);
    if (value == "true") {
        return true;
    }
    if (value == "false") {
        return false;
    }
    return fallback;
}

std::vector<std::string> KeyValueFile::get_list(std::string_view key) const {
    const std::string joined = get(key);
    std::vector<std::string> values;
    std::size_t start = 0;
    while (start <= joined.size() && !joined.empty()) {
        const std::size_t end = joined.find(list_separator, start);
        const std::string_view piece = std::string_view{joined}.substr(
            start, end == std::string::npos ? std::string::npos : end - start);
        if (!piece.empty()) {
            values.emplace_back(piece);
        }
        if (end == std::string::npos) {
            break;
        }
        start = end + list_separator.size();
    }
    return values;
}

std::string KeyValueFile::to_text() const {
    std::string text;
    for (const auto& [key, value] : values_) {
        text += key;
        text += " = ";
        text += value;
        text += "\n";
    }
    return text;
}

void KeyValueFile::from_text(std::string_view text) {
    values_.clear();
    std::size_t start = 0;
    while (start < text.size()) {
        std::size_t end = text.find('\n', start);
        if (end == std::string_view::npos) {
            end = text.size();
        }
        const std::string_view line = trim(text.substr(start, end - start));
        start = end + 1;
        if (line.empty() || line.front() == '#') {
            continue;
        }
        const std::size_t equals = line.find('=');
        if (equals == std::string_view::npos) {
            continue;
        }
        set(trim(line.substr(0, equals)), trim(line.substr(equals + 1)));
    }
}

bool KeyValueFile::save(const std::filesystem::path& path) const {
    std::error_code failure;
    std::filesystem::create_directories(path.parent_path(), failure);
    std::ofstream stream{path, std::ios::binary | std::ios::trunc};
    if (!stream) {
        return false;
    }
    const std::string text = to_text();
    stream.write(text.data(), static_cast<std::streamsize>(text.size()));
    return stream.good();
}

bool KeyValueFile::load(const std::filesystem::path& path) {
    std::ifstream stream{path, std::ios::binary};
    if (!stream) {
        return false;
    }
    std::ostringstream buffer;
    buffer << stream.rdbuf();
    from_text(buffer.str());
    return true;
}

void UserSettings::read(const KeyValueFile& file) {
    display_scale = file.get_float("display_scale", display_scale);
    font_size = file.get_float("font_size", font_size);
    accent = file.get("accent", "amber") == "blue" ? AccentColor::Blue
                                                   : AccentColor::Amber;
    show_hierarchy = file.get_bool("show_hierarchy", show_hierarchy);
    show_inspector = file.get_bool("show_inspector", show_inspector);
    show_assets = file.get_bool("show_assets", show_assets);
    show_console = file.get_bool("show_console", show_console);
    show_profiler = file.get_bool("show_profiler", show_profiler);
    profile_game = file.get_bool("profile_game", profile_game);
    show_grid = file.get_bool("show_grid", show_grid);
    show_gizmos = file.get_bool("show_gizmos", show_gizmos);
    scene_lighting = file.get_bool("scene_lighting", scene_lighting);
    allow_attach = file.get_bool("allow_attach", allow_attach);
    ui_rulers = file.get_bool("ui_rulers", ui_rulers);
    ui_grid = file.get_bool("ui_grid", ui_grid);
    ui_snap = file.get_bool("ui_snap", ui_snap);
    ui_grid_step = file.get_float("ui_grid_step", ui_grid_step);
    game_resolution = file.get_int("game_resolution", game_resolution);
    game_zoom = file.get_float("game_zoom", game_zoom);
    last_project = file.get("last_project");
    recent_projects = file.get_list("recent_projects");
}

void UserSettings::write(KeyValueFile& file) const {
    file.set_float("display_scale", display_scale);
    file.set_float("font_size", font_size);
    file.set("accent", accent == AccentColor::Blue ? "blue" : "amber");
    file.set_bool("show_hierarchy", show_hierarchy);
    file.set_bool("show_inspector", show_inspector);
    file.set_bool("show_assets", show_assets);
    file.set_bool("show_console", show_console);
    file.set_bool("show_profiler", show_profiler);
    file.set_bool("profile_game", profile_game);
    file.set_bool("show_grid", show_grid);
    file.set_bool("show_gizmos", show_gizmos);
    file.set_bool("allow_attach", allow_attach);
    file.set_bool("ui_rulers", ui_rulers);
    file.set_bool("ui_grid", ui_grid);
    file.set_bool("ui_snap", ui_snap);
    file.set_float("ui_grid_step", ui_grid_step);
    file.set_bool("scene_lighting", scene_lighting);
    file.set_int("game_resolution", game_resolution);
    file.set_float("game_zoom", game_zoom);
    file.set("last_project", last_project.generic_string());
    file.set_list("recent_projects", recent_projects);
}

std::string encode_guide(const GuideLine& guide) {
    return guide.document + ";" + (guide.vertical ? "v" : "h") + ";" +
           std::to_string(guide.position);
}

bool decode_guide(std::string_view text, GuideLine& guide) {
    const std::size_t axis = text.rfind(';');
    if (axis == std::string_view::npos || axis == 0) {
        return false;
    }
    const std::size_t document = text.rfind(';', axis - 1);
    if (document == std::string_view::npos || axis - document != 2) {
        return false;
    }
    guide.document = std::string{text.substr(0, document)};
    guide.vertical = text[document + 1] == 'v';
    try {
        guide.position = std::stof(std::string{text.substr(axis + 1)});
    } catch (const std::exception&) {
        return false;
    }
    return !guide.document.empty();
}

void ProjectState::read(const KeyValueFile& file) {
    open_documents = file.get_list("open_documents");
    current_document = file.get("current_document");
    guides.clear();
    for (const std::string& entry : file.get_list("ui_guides")) {
        GuideLine guide;
        if (decode_guide(entry, guide)) {
            guides.push_back(std::move(guide));
        }
    }
}

void ProjectState::write(KeyValueFile& file) const {
    file.set_list("open_documents", open_documents);
    file.set("current_document", current_document);
    std::vector<std::string> encoded;
    encoded.reserve(guides.size());
    for (const GuideLine& guide : guides) {
        encoded.push_back(encode_guide(guide));
    }
    file.set_list("ui_guides", encoded);
}

std::filesystem::path user_settings_directory() {
    std::filesystem::path directory = preference_directory("voxel", "editor");
    if (directory.empty()) {
        directory = std::filesystem::current_path() / ".voxel-editor-user";
    }
    return directory;
}

std::filesystem::path user_settings_path() {
    return user_settings_directory() / "editor.ini";
}

std::filesystem::path user_layout_path() {
    return user_settings_directory() / "layout.ini";
}

} // namespace voxel::editor
