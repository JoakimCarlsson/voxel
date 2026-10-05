#include "assets/document_bridge.hpp"

#include <algorithm>
#include <cctype>
#include <chrono>
#include <fstream>
#include <map>
#include <set>
#include <sstream>
#include <string>
#include <string_view>
#include <system_error>
#include <thread>
#include <utility>
#include <vector>
#include <voxel/document_file.hpp>
#include <voxel/process.hpp>
#include <voxel/project.hpp>

#ifndef VOXEL_ENGINE_SOURCE_DIR
#define VOXEL_ENGINE_SOURCE_DIR ""
#endif

namespace voxel {
namespace {

constexpr const char* state_directory_name = ".voxel-editor";

constexpr std::string_view player_source = R"SOURCE(#include <algorithm>
#include <cstdlib>
#include <filesystem>
#include <memory>
#include <span>
#include <string>
#include <string_view>
#include <voxel/behavior.hpp>
#include <voxel/component_type.hpp>
#include <voxel/engine.hpp>
#include <voxel/game_schema.hpp>

namespace {

class Door final : public voxel::Behavior {
  public:
    void apply_property(std::string_view key,
                        const voxel::PropertyValue& value) override {
        if (key == "open_speed") {
            speed_ = value.number;
        }
    }

    void apply_entity(std::string_view key,
                      voxel::EntityHandle target) override {
        if (key == "panel") {
            panel_ = target;
        }
    }

    [[nodiscard]] bool validate(std::string& error) const override {
        if (!panel_.valid()) {
            error = "the door has no panel";
            return false;
        }
        return true;
    }

    void initialize() override {
        closed_ = scene().entity(panel_).transform();
    }

    void update(const voxel::FrameInfo& frame) override {
        if (!scene().has_entity(panel_)) {
            return;
        }
        open_ = std::clamp(open_ + frame.delta_seconds * speed_, 0.0F, 1.0F);
        voxel::Transform moved = closed_;
        moved.origin = closed_.origin + voxel::Vec3{0.0F, open_, 0.0F};
        scene().set_entity_transform(panel_, moved);
    }

  private:
    float speed_{1.5F};
    float open_{};
    voxel::EntityHandle panel_{};
    voxel::Transform closed_{};
};

void register_types(voxel::ComponentRegistry& registry) {
    voxel::ComponentTypeDescriptor type;
    type.key = "game.door";
    type.label = "Door";

    voxel::PropertyDescriptor speed;
    speed.key = "open_speed";
    speed.label = "Open speed";
    speed.type = voxel::PropertyType::Float;
    speed.default_value = voxel::make_float(1.5F);
    speed.minimum = 0.0F;
    speed.maximum = 10.0F;
    speed.step = 0.05F;
    type.properties.push_back(std::move(speed));

    voxel::PropertyDescriptor panel;
    panel.key = "panel";
    panel.label = "Panel";
    panel.type = voxel::PropertyType::EntityRef;
    panel.default_value = voxel::make_entity_ref(voxel::EntityReference{});
    type.properties.push_back(std::move(panel));

    registry.add_behavior(std::move(type),
                          [] { return std::make_unique<Door>(); });
}

class Game final : public voxel::App {
  public:
    void start(const voxel::AppContext&) override {}
    void update(const voxel::AppContext&, const voxel::FrameInfo&) override {}
};

[[nodiscard]] std::string_view option(std::span<char*> arguments,
                                      std::string_view name) {
    for (std::size_t index = 1; index + 1 < arguments.size(); ++index) {
        if (std::string_view{arguments[index]} == name) {
            return arguments[index + 1];
        }
    }
    return {};
}

[[nodiscard]] bool schema_export_requested(std::span<char*> arguments) {
    return !option(arguments, "--voxel-export-schema").empty();
}

[[nodiscard]] std::filesystem::path schema_path(std::span<char*> arguments) {
    return std::filesystem::path{option(arguments, "--voxel-export-schema")};
}

} // namespace

int main(int argc, char** argv) {
    register_types(voxel::component_registry());
    const std::span<char*> arguments{argv, static_cast<std::size_t>(argc)};
    if (schema_export_requested(arguments)) {
        const std::string build =
            voxel::executable_identity(std::filesystem::path{argv[0]});
        voxel::save_game_schema(
            voxel::export_game_schema(voxel::component_registry(), build),
            schema_path(arguments));
        return 0;
    }
    voxel::RunOptions options = voxel::parse_run_options(argc, argv);
    options.window.title = "Game";
    Game game;
    return voxel::run(game, options);
}
)SOURCE";

/**
 * @brief Replaces every occurrence of a token in a text.
 * @param text Text edited in place.
 * @param token Token to find; must not be empty.
 * @param value Replacement; it is not rescanned for the token.
 */
void substitute(std::string& text, std::string_view token,
                std::string_view value) {
    std::size_t at = text.find(token);
    while (at != std::string::npos) {
        text.replace(at, token.size(), value);
        at = text.find(token, at + value.size());
    }
}

constexpr std::string_view source_glob =
    "file(GLOB VOXEL_GAME_SOURCES CONFIGURE_DEPENDS\n"
    "     \"${CMAKE_CURRENT_SOURCE_DIR}/src/*.cpp\")\n";

/**
 * @brief Splits a name into words at non-alphanumeric characters and
 * lower-to-upper case boundaries.
 * @param name Name such as "MyDoor" or "my_door".
 * @return The words in order, with original casing.
 */
[[nodiscard]] std::vector<std::string> split_words(std::string_view name) {
    std::vector<std::string> words;
    std::string current;
    char previous = 0;
    for (const char character : name) {
        const auto raw = static_cast<unsigned char>(character);
        if (std::isalnum(raw) == 0) {
            if (!current.empty()) {
                words.push_back(std::exchange(current, {}));
            }
            previous = 0;
            continue;
        }
        const bool boundary =
            std::isupper(raw) != 0 &&
            (std::islower(static_cast<unsigned char>(previous)) != 0 ||
             std::isdigit(static_cast<unsigned char>(previous)) != 0);
        if (boundary && !current.empty()) {
            words.push_back(std::exchange(current, {}));
        }
        current.push_back(character);
        previous = character;
    }
    if (!current.empty()) {
        words.push_back(std::move(current));
    }
    return words;
}

/**
 * @brief Lower-cases a string character by character.
 * @param value Text to convert.
 * @return Lower-case copy.
 */
[[nodiscard]] std::string lowered(std::string_view value) {
    std::string result;
    result.reserve(value.size());
    for (const char character : value) {
        result.push_back(static_cast<char>(
            std::tolower(static_cast<unsigned char>(character))));
    }
    return result;
}

/**
 * @brief Turns a name into a valid CMake target identifier.
 * @param name Arbitrary project name.
 * @return The name with non-alphanumerics replaced by underscores, prefixed
 * with 'p' when empty or starting with a digit.
 */
[[nodiscard]] std::string sanitized(std::string_view name) {
    std::string value;
    for (const char character : name) {
        const auto raw = static_cast<unsigned char>(character);
        value.push_back(std::isalnum(raw) != 0 ? character : '_');
    }
    if (value.empty() || std::isdigit(static_cast<unsigned char>(value[0]))) {
        value.insert(value.begin(), 'p');
    }
    return value;
}

/**
 * @brief Writes a binary file, creating its parent directories.
 * @param path Destination path.
 * @param text Contents to write.
 * @return True when the whole text was written.
 */
bool write_file(const std::filesystem::path& path, std::string_view text) {
    std::error_code failure;
    std::filesystem::create_directories(path.parent_path(), failure);
    std::ofstream stream{path, std::ios::binary | std::ios::trunc};
    if (!stream) {
        return false;
    }
    stream.write(text.data(), static_cast<std::streamsize>(text.size()));
    return stream.good();
}

/**
 * @brief Reads a whole file as bytes.
 * @param path File to read.
 * @return The contents, or an empty string when the file cannot be opened.
 */
[[nodiscard]] std::string read_file(const std::filesystem::path& path) {
    std::ifstream stream{path, std::ios::binary};
    if (!stream) {
        return {};
    }
    std::ostringstream buffer;
    buffer << stream.rdbuf();
    return buffer.str();
}

/**
 * @brief Strips spaces, tabs and carriage returns from both ends.
 * @param value View to trim.
 * @return Subview of value without the surrounding whitespace.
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

/**
 * @brief Locates the behaviour source template in the engine source tree.
 * @return Template path, or an empty path when no engine source directory is
 * compiled in.
 */
[[nodiscard]] std::filesystem::path behavior_template_path() {
    const std::filesystem::path engine{VOXEL_ENGINE_SOURCE_DIR};
    if (engine.empty()) {
        return {};
    }
    return engine / "templates" / "behavior.cpp.in";
}

/**
 * @brief Locates the directory of behaviour recipe files.
 * @return Recipe directory, or an empty path when no engine source directory is
 * compiled in.
 */
[[nodiscard]] std::filesystem::path recipe_directory() {
    const std::filesystem::path engine{VOXEL_ENGINE_SOURCE_DIR};
    if (engine.empty()) {
        return {};
    }
    return engine / "templates" / "recipes";
}

/** Named text sections of a recipe file, keyed by heading. */
using Sections = std::map<std::string, std::string>;

/**
 * @brief Splits a recipe file into sections introduced by lines starting with
 * '#'.
 * @param path Recipe file.
 * @return Section bodies by heading, each trimmed of trailing blank space and
 * ending in one newline; empty bodies stay empty.
 */
[[nodiscard]] Sections read_sections(const std::filesystem::path& path) {
    Sections sections;
    const std::string text = read_file(path);
    std::string name;
    std::string body;
    std::size_t start = 0;
    while (start <= text.size()) {
        std::size_t end = text.find('\n', start);
        const bool last = end == std::string::npos;
        if (last) {
            end = text.size();
        }
        const std::string_view line{
            std::string_view{text}.substr(start, end - start)};
        start = end + 1;
        if (line.starts_with("#")) {
            if (!name.empty()) {
                sections.emplace(name, body);
            }
            name = std::string{trim(line.substr(1))};
            body.clear();
            continue;
        }
        if (name.empty()) {
            continue;
        }
        body += line;
        body += '\n';
        if (last) {
            break;
        }
    }
    if (!name.empty()) {
        sections.emplace(name, body);
    }
    for (auto& [ignored, text] : sections) {
        const std::size_t keep = text.find_last_not_of(" \t\r\n");
        if (keep == std::string::npos) {
            text.clear();
            continue;
        }
        text.erase(keep + 1);
        text += '\n';
    }
    return sections;
}

/**
 * @brief Looks up a section body.
 * @param sections Parsed sections.
 * @param name Section heading.
 * @return The body, or an empty string when the section is absent.
 */
[[nodiscard]] std::string section_of(const Sections& sections,
                                     std::string_view name) {
    const auto found = sections.find(std::string{name});
    return found == sections.end() ? std::string{} : found->second;
}

/**
 * @brief Extracts the trimmed first line of a text.
 * @param text Source text.
 * @return The first line without surrounding whitespace.
 */
[[nodiscard]] std::string first_line(const std::string& text) {
    const std::size_t end = text.find('\n');
    return std::string{trim(end == std::string::npos
                                ? std::string_view{text}
                                : std::string_view{text}.substr(0, end))};
}

/**
 * @brief Appends a block to an accumulated text, separated by a blank line.
 * @param all Accumulated text edited in place.
 * @param body Block to append; an empty block is ignored.
 */
void spaced(std::string& all, const std::string& body) {
    if (body.empty()) {
        return;
    }
    if (!all.empty()) {
        all += '\n';
    }
    all += body;
}

/**
 * @brief Renders a member function definition around a body.
 * @param signature Function signature without braces.
 * @param body Function body text.
 * @return Indented definition, or an empty string when the body is empty.
 */
[[nodiscard]] std::string hook(std::string_view signature,
                               const std::string& body) {
    if (body.empty()) {
        return {};
    }
    std::string out{"    "};
    out += signature;
    out += " {\n";
    out += body;
    out += "    }\n\n";
    return out;
}

/**
 * @brief Makes sure a source file is part of the project's executable.
 * @param root Project directory holding CMakeLists.txt.
 * @param relative Source path relative to the project.
 * @return True when the file is already covered by a glob or listing, or was
 * added to add_executable; false when the list cannot be read, edited or
 * written.
 */
[[nodiscard]] bool ensure_source_listed(const std::filesystem::path& root,
                                        const std::string& relative) {
    const std::filesystem::path lists = root / "CMakeLists.txt";
    std::string text = read_file(lists);
    if (text.empty()) {
        return false;
    }
    if (text.find("VOXEL_GAME_SOURCES") != std::string::npos ||
        text.find(relative) != std::string::npos) {
        return true;
    }
    const std::size_t start = text.find("add_executable(");
    if (start == std::string::npos) {
        return false;
    }
    const std::size_t close = text.find(')', start);
    if (close == std::string::npos) {
        return false;
    }
    const bool own_line = close > 0 && text[close - 1] == '\n';
    text.insert(close, own_line ? "    " + relative + "\n"
                                : "\n    " + relative + "\n");
    return write_file(lists, text);
}

/**
 * @brief Runs one build process, forwarding its output until it exits.
 * @param config Process to launch.
 * @param output Receiver for output chunks; may be empty.
 * @param failure_message Message returned on failure.
 * @return Success, or failure with the message (and the launch error when it
 * did not start) when the exit code is nonzero.
 */
[[nodiscard]] ProjectResult run_step(const ProcessConfig& config,
                                     const ProjectOutput& output,
                                     std::string_view failure_message) {
    Process process{config};
    if (!process.started()) {
        return {false, std::string{failure_message} + ": " + process.error()};
    }
    while (process.running()) {
        const std::string chunk = process.take_output();
        if (!chunk.empty() && output) {
            output(chunk);
        } else {
            std::this_thread::sleep_for(std::chrono::milliseconds{10});
        }
    }
    process.drain();
    const std::string tail = process.take_output();
    if (!tail.empty() && output) {
        output(tail);
    }
    if (process.exit_code().value_or(1) != 0) {
        return {false, std::string{failure_message}};
    }
    return {true, {}};
}
} // namespace

std::filesystem::path project_settings_path(const std::filesystem::path& root) {
    return root / "project.voxel";
}

std::filesystem::path
project_state_directory(const std::filesystem::path& root) {
    return root / state_directory_name;
}

std::filesystem::path project_state_path(const std::filesystem::path& root) {
    return project_state_directory(root) / "state.ini";
}

void ensure_project_state_directory(const std::filesystem::path& root) {
    const std::filesystem::path directory = project_state_directory(root);
    std::error_code failure;
    std::filesystem::create_directories(directory, failure);
    const std::filesystem::path ignore = directory / ".gitignore";
    if (std::filesystem::exists(ignore, failure)) {
        return;
    }
    static_cast<void>(write_file(ignore, "*\n"));
}

bool is_project(const std::filesystem::path& root) {
    std::error_code failure;
    return std::filesystem::exists(project_settings_path(root), failure);
}

ProjectSettings load_project(const std::filesystem::path& root) {
    ByteWriter request;
    request.string(root.filename().string());
    request.string(read_file(project_settings_path(root)));
    const std::vector<std::uint8_t> answer =
        document_call(DocumentOp::ProjectRead, request);
    ByteReader reader{answer};
    return get_project_settings(reader);
}

bool save_project(const std::filesystem::path& root,
                  const ProjectSettings& settings) {
    ByteWriter request;
    put_project_settings(request, settings);
    return write_file(
        project_settings_path(root),
        answer_text(document_call(DocumentOp::ProjectWrite, request)));
}

std::filesystem::path project_binary(const std::filesystem::path& root,
                                     const ProjectSettings& settings) {
    if (root.empty() || settings.game_executable.empty()) {
        return {};
    }
    return std::filesystem::absolute(root / settings.game_executable);
}

std::filesystem::path project_schema_path(const std::filesystem::path& root,
                                          const ProjectSettings& settings) {
    const std::filesystem::path binary = project_binary(root, settings);
    if (binary.empty()) {
        return {};
    }
    return binary.parent_path() / "voxel_schema.json";
}

ProjectResult create_project(const std::filesystem::path& root) {
    std::error_code failure;
    std::filesystem::create_directories(root, failure);
    if (failure) {
        return {false, "Could not create " + root.string()};
    }
    std::filesystem::create_directories(root / "vox", failure);
    std::filesystem::create_directories(root / "scenes", failure);

    const std::filesystem::path engine{VOXEL_ENGINE_SOURCE_DIR};
    if (engine.empty()) {
        return {false, "This build has no engine source path compiled in"};
    }

    const std::string name = root.filename().string();
    const std::string target = sanitized(name);
    const std::string engine_dir = engine.generic_string();

    std::string lists;
    lists += "cmake_minimum_required(VERSION 3.25)\n\n";
    lists += "project(" + target + " LANGUAGES C CXX)\n\n";
    lists += "set(VOXEL_ENGINE_DIR \"" + engine_dir +
             "\"\n    CACHE PATH \"Voxel engine source directory\")\n\n";
    lists += "add_subdirectory(\"${VOXEL_ENGINE_DIR}\"\n";
    lists += "                 \"${CMAKE_BINARY_DIR}/voxel-engine\")\n\n";
    lists += std::string{source_glob} + "\n";
    lists += "add_executable(" + target + " ${VOXEL_GAME_SOURCES})\n";
    lists += "target_link_libraries(" + target + " PRIVATE voxel::engine)\n";
    lists += "target_compile_features(" + target + " PRIVATE cxx_std_23)\n";
    lists +=
        "set_target_properties(" + target + " PROPERTIES CXX_EXTENSIONS OFF)\n";

    if (!write_file(root / "CMakeLists.txt", lists)) {
        return {false, "Could not write CMakeLists.txt"};
    }
    if (!write_file(root / "src" / "main.cpp", player_source)) {
        return {false, "Could not write src/main.cpp"};
    }

    ProjectSettings settings;
    settings.name = name;
    settings.asset_root = ".";
    settings.game_executable =
        std::filesystem::path{"build"} / (target + ".exe");
    settings.startup_scene = "scenes/main.scene";
    if (!save_project(root, settings)) {
        return {false, "Could not write project.voxel"};
    }
    const std::filesystem::path scene = root / "scenes" / "main.scene";
    if (!std::filesystem::exists(scene, failure)) {
        try {
            static_cast<void>(save_scene(SceneAsset{}, scene));
        } catch (const std::exception& problem) {
            return {false, problem.what()};
        }
    }
    ensure_project_state_directory(root);
    return {true, name};
}

std::string behavior_class_name(std::string_view name) {
    std::string result;
    for (const std::string& word : split_words(name)) {
        const std::string lower = lowered(word);
        result.push_back(static_cast<char>(
            std::toupper(static_cast<unsigned char>(lower.front()))));
        result.append(lower, 1);
    }
    if (result.empty() ||
        std::isdigit(static_cast<unsigned char>(result.front())) != 0) {
        result.insert(result.begin(), 'B');
    }
    return result;
}

std::string behavior_file_stem(std::string_view name) {
    std::string result;
    for (const std::string& word : split_words(name)) {
        if (!result.empty()) {
            result.push_back('_');
        }
        result += lowered(word);
    }
    if (result.empty() ||
        std::isdigit(static_cast<unsigned char>(result.front())) != 0) {
        result.insert(result.begin(), 'b');
    }
    return result;
}

std::string behavior_type_key(std::string_view name) {
    return "game." + behavior_file_stem(name);
}

std::vector<BehaviorRecipe> behavior_recipes() {
    std::vector<BehaviorRecipe> found;
    const std::filesystem::path directory = recipe_directory();
    std::error_code failure;
    if (directory.empty() ||
        !std::filesystem::is_directory(directory, failure)) {
        return found;
    }
    for (const std::filesystem::directory_entry& entry :
         std::filesystem::directory_iterator{directory, failure}) {
        if (entry.path().extension() != ".in") {
            continue;
        }
        const Sections sections = read_sections(entry.path());
        found.push_back(
            BehaviorRecipe{entry.path().stem().string(),
                           first_line(section_of(sections, "summary"))});
    }
    std::ranges::sort(found, {}, &BehaviorRecipe::key);
    return found;
}

std::string behavior_source(const BehaviorRequest& request) {
    const std::string type = behavior_class_name(request.name);
    const std::string key = request.type_key.empty()
                                ? behavior_type_key(request.name)
                                : request.type_key;
    const std::string label = request.name.empty() ? type : request.name;

    std::string text = read_file(behavior_template_path());
    if (text.empty()) {
        return {};
    }

    std::set<std::string> includes{
        "<memory>", "<voxel/app.hpp>", "<voxel/behavior.hpp>",
        "<voxel/component_type.hpp>", "<voxel/scene.hpp>"};
    std::string helpers;
    std::string members;
    std::string fields;
    std::string properties;
    std::string apply_property;
    std::string initialize;
    std::string update;
    std::string fixed_update;

    for (const std::string& wanted : request.recipes) {
        const std::filesystem::path path =
            recipe_directory() / (wanted + ".in");
        std::error_code failure;
        if (!std::filesystem::exists(path, failure)) {
            continue;
        }
        const Sections sections = read_sections(path);
        std::string listed = section_of(sections, "includes");
        std::size_t start = 0;
        while (start < listed.size()) {
            std::size_t end = listed.find('\n', start);
            if (end == std::string::npos) {
                end = listed.size();
            }
            const std::string_view line =
                trim(std::string_view{listed}.substr(start, end - start));
            if (!line.empty()) {
                includes.emplace(line);
            }
            start = end + 1;
        }
        spaced(helpers, section_of(sections, "helpers"));
        spaced(members, section_of(sections, "members"));
        fields += section_of(sections, "fields");
        spaced(properties, section_of(sections, "properties"));
        apply_property += section_of(sections, "apply_property");
        initialize += section_of(sections, "initialize");
        update += section_of(sections, "update");
        fixed_update += section_of(sections, "fixed_update");
    }

    if (!apply_property.empty()) {
        includes.emplace("<string>");
        includes.emplace("<string_view>");
        includes.emplace("<utility>");
    }

    std::string include_text;
    for (const std::string& entry : includes) {
        include_text += "#include " + entry + "\n";
    }

    std::string body;
    body += hook("void apply_property(std::string_view key,\n"
                 "                        const voxel::PropertyValue& value) "
                 "override",
                 apply_property);
    body += hook("void initialize() override", initialize);
    body += hook(update.find("frame") == std::string::npos
                     ? "void update(const voxel::FrameInfo&) override"
                     : "void update(const voxel::FrameInfo& frame) override",
                 update);
    body +=
        hook(fixed_update.find("frame") == std::string::npos
                 ? "void fixed_update(const voxel::FixedFrameInfo&) override"
                 : "void fixed_update(const voxel::FixedFrameInfo& frame) "
                   "override",
             fixed_update);
    if (!members.empty()) {
        body += members;
        body += '\n';
    }
    if (body.empty()) {
        body = "    void initialize() override {}\n\n"
               "    void update(const voxel::FrameInfo&) override {}\n";
    }

    substitute(text, "@INCLUDES@", include_text);
    substitute(text, "@HELPERS@", helpers.empty() ? "" : "\n" + helpers + "\n");
    substitute(text, "@MEMBERS@", body);
    substitute(text, "@FIELDS@", fields.empty() ? "" : "  private:\n" + fields);
    if (!properties.empty()) {
        properties += '\n';
    }
    substitute(text, "@PROPERTIES@", properties);
    substitute(text, "@TYPE@", type);
    substitute(text, "@KEY@", key);
    substitute(text, "@LABEL@", label);
    return text;
}

BehaviorScaffold add_project_behavior(const std::filesystem::path& root,
                                      const BehaviorRequest& request) {
    if (split_words(request.name).empty()) {
        return {false, "The behaviour needs a name", {}};
    }
    std::error_code failure;
    if (!std::filesystem::exists(root / "CMakeLists.txt", failure)) {
        return {false, "This project has no CMakeLists.txt", {}};
    }
    const std::filesystem::path directory = request.directory.empty()
                                                ? std::filesystem::path{"src"}
                                                : request.directory;
    const std::string stem = behavior_file_stem(request.name);
    const std::string relative = (directory / (stem + ".cpp")).generic_string();
    const std::filesystem::path source = root / relative;
    if (std::filesystem::exists(source, failure)) {
        return {false, relative + " already exists", {}};
    }
    const std::string generated = behavior_source(request);
    if (generated.empty()) {
        return {false,
                "Could not read the behaviour template at " +
                    behavior_template_path().string(),
                {}};
    }
    if (!write_file(source, generated)) {
        return {false, "Could not write " + relative, {}};
    }
    if (!ensure_source_listed(root, relative)) {
        return {false,
                "Wrote " + relative + " but could not add it to " +
                    "CMakeLists.txt",
                source};
    }
    return {true, relative, source};
}

std::vector<ProjectBuildStep>
project_build_steps(const std::filesystem::path& root,
                    const ProjectSettings& settings) {
    const std::filesystem::path build = root / "build";

    ProjectBuildStep configure;
    configure.process.executable = "cmake";
    configure.process.arguments = {"-S",
                                   root.generic_string(),
                                   "-B",
                                   build.generic_string(),
                                   "-G",
                                   "Ninja",
                                   "-DCMAKE_BUILD_TYPE=Release"};
    configure.process.working_directory = root;
    configure.description = "Configuring";
    configure.failure_message = "Configuring the project failed";

    ProjectBuildStep compile;
    compile.process.executable = "cmake";
    compile.process.arguments = {"--build", build.generic_string()};
    compile.process.working_directory = root;
    compile.description = "Compiling";
    compile.failure_message = "Building the project failed";

    std::vector<ProjectBuildStep> steps;
    steps.push_back(std::move(configure));
    steps.push_back(std::move(compile));

    const std::filesystem::path binary = project_binary(root, settings);
    const std::filesystem::path schema = project_schema_path(root, settings);
    if (binary.empty() || schema.empty()) {
        return steps;
    }
    ProjectBuildStep export_schema;
    export_schema.process.executable = binary.generic_string();
    export_schema.process.arguments = {"--voxel-export-schema",
                                       schema.generic_string()};
    export_schema.process.working_directory = root;
    export_schema.description = "Exporting schema";
    export_schema.failure_message = "Exporting the game schema failed";
    steps.push_back(std::move(export_schema));
    return steps;
}

ProjectResult build_project(const std::filesystem::path& root,
                            const ProjectOutput& output) {
    std::error_code failure;
    if (!std::filesystem::exists(root / "CMakeLists.txt", failure)) {
        return {false, "This project has no CMakeLists.txt to build"};
    }
    for (const ProjectBuildStep& step :
         project_build_steps(root, load_project(root))) {
        const ProjectResult result =
            run_step(step.process, output, step.failure_message);
        if (!result.ok) {
            return result;
        }
    }
    return {true, "Project built"};
}
} // namespace voxel
