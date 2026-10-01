#include "command/workspace.hpp"
#include "ops/describe.hpp"
#include "ops/ops.hpp"
#include "output/value.hpp"

#include <cstdlib>
#include <filesystem>
#include <optional>
#include <string>
#include <string_view>
#include <system_error>
#include <utility>
#include <vector>
#include <voxel/asset_library.hpp>
#include <voxel/asset_meta.hpp>
#include <voxel/particle_effect.hpp>
#include <voxel/project.hpp>
#include <voxel/project_tree.hpp>

namespace voxel::cli {
namespace {

/** @brief A particle effect file together with its loaded contents. */
struct OpenEffect {
    AssetFile file;
    ParticleEffectAsset effect;
};

/**
 * @brief Locates and loads a particle effect.
 * @param context The command context.
 * @param wanted A project-relative path or asset identity.
 * @param open Receives the file and the effect.
 * @return The failure when the file is missing, is not a particle effect or
 * cannot be read, or an empty optional.
 */
[[nodiscard]] std::optional<Failure>
open_effect(Context& context, std::string_view wanted, OpenEffect& open) {
    if (std::optional<Failure> failure = locate_asset_file(
            context, wanted,
            AssetKindCheck{EntryKind::Particles, "not_a_particle_effect",
                           "a particle effect"},
            open.file);
        failure.has_value()) {
        return failure;
    }
    try {
        open.effect = load_particle_effect(open.file.absolute);
    } catch (const std::exception& failure) {
        return Failure{ExitCode::Document,
                       "unreadable_effect",
                       std::string{failure.what()},
                       open.file.relative,
                       {}};
    }
    return std::nullopt;
}

/**
 * @brief Saves a particle effect with a backup and refreshes the asset index.
 * @param context The command context.
 * @param open The effect to save.
 * @return A write failure, or an empty optional on success.
 */
[[nodiscard]] std::optional<Failure> write_effect(Context& context,
                                                  const OpenEffect& open) {
    ensure_project_state_directory(context.root());
    try {
        static_cast<void>(save_particle_effect(open.effect, open.file.absolute,
                                               context.state_directory()));
    } catch (const std::exception& failure) {
        return Failure{ExitCode::Operation,
                       "write_failed",
                       std::string{failure.what()},
                       open.file.relative,
                       {}};
    }
    context.assets().forget(open.file.relative);
    context.assets().index().scan();
    return std::nullopt;
}

/** @brief Converts an effect to its JSON object form. */
[[nodiscard]] Value effect_value(const ParticleEffectAsset& effect) {
    std::optional<Value> parsed = read_json(write_particle_effect_text(effect));
    return parsed.has_value() ? std::move(*parsed) : Value::object();
}

/**
 * @brief Describes an open effect: path, identity, contents and validation
 * problems.
 */
[[nodiscard]] Value effect_fields(const OpenEffect& open) {
    Value out = Value::object();
    out.set("path", open.file.relative);
    out.set("asset", to_string(open.effect.id));
    out.set("effect", effect_value(open.effect));
    Value problems = Value::array();
    for (const std::string& problem : validate_particle_effect(open.effect)) {
        problems.push(Value::text(problem));
    }
    out.set("problems", std::move(problems));
    return out;
}

/**
 * @brief Splits a dotted key into its parts.
 * @param path The key, such as draw.sprite.
 */
[[nodiscard]] std::vector<std::string_view> split_path(std::string_view path) {
    std::vector<std::string_view> parts;
    std::size_t start = 0;
    while (start <= path.size()) {
        const std::size_t dot = path.find('.', start);
        const std::size_t stop =
            dot == std::string_view::npos ? path.size() : dot;
        parts.push_back(path.substr(start, stop - start));
        if (dot == std::string_view::npos) {
            break;
        }
        start = dot + 1;
    }
    return parts;
}

/**
 * @brief Parses a whole string as a number.
 * @return The number, or an empty optional when the text is not entirely a
 * number.
 */
[[nodiscard]] std::optional<double> read_number(std::string_view text) {
    const std::string copy{text};
    char* end = nullptr;
    const double parsed = std::strtod(copy.c_str(), &end);
    if (end == copy.c_str() || *end != '\0') {
        return std::nullopt;
    }
    return parsed;
}

/**
 * @brief Parses comma-separated numbers into an array.
 * @return The array, or an empty optional when any part is not a number.
 */
[[nodiscard]] std::optional<Value> read_number_list(std::string_view text) {
    Value list = Value::array();
    std::size_t start = 0;
    while (start <= text.size()) {
        const std::size_t comma = text.find(',', start);
        const std::size_t stop =
            comma == std::string_view::npos ? text.size() : comma;
        const std::optional<double> number =
            read_number(text.substr(start, stop - start));
        if (!number.has_value()) {
            return std::nullopt;
        }
        list.push(Value::number(*number));
        if (comma == std::string_view::npos) {
            break;
        }
        start = comma + 1;
    }
    return list;
}

/**
 * @brief Parses text as a value of the same kind as an existing one; text
 * starting with [ or { is read as JSON.
 * @param current The value being replaced.
 * @param text The new value as text.
 * @return The value, or an empty optional when the text does not fit the kind.
 */
[[nodiscard]] std::optional<Value> read_like(const Value& current,
                                             std::string_view text) {
    if (!text.empty() && (text.front() == '[' || text.front() == '{')) {
        return read_json(text);
    }
    switch (current.kind()) {
    case ValueKind::Bool:
        if (text == "true" || text == "1") {
            return Value::boolean(true);
        }
        if (text == "false" || text == "0") {
            return Value::boolean(false);
        }
        return std::nullopt;
    case ValueKind::Int:
    case ValueKind::Float: {
        const std::optional<double> number = read_number(text);
        return number.has_value() ? std::optional<Value>{Value::number(*number)}
                                  : std::nullopt;
    }
    case ValueKind::String:
        return Value::text(std::string{text});
    case ValueKind::Array:
        return read_number_list(text);
    case ValueKind::Null:
    case ValueKind::Object:
        break;
    }
    return std::nullopt;
}

/**
 * @brief Reports whether a value is an object holding exactly an asset identity
 * and a path.
 */
[[nodiscard]] bool is_asset_reference(const Value& value) {
    return value.kind() == ValueKind::Object &&
           value.find("asset") != nullptr && value.find("path") != nullptr &&
           value.size() == 2;
}

/**
 * @brief Builds an asset reference value from a project path, or an empty one
 * for none.
 * @param index The asset index.
 * @param text A project-relative path, none or empty.
 * @return The reference, or an empty optional when the path is not an asset.
 */
[[nodiscard]] std::optional<Value> read_reference(const AssetIndex& index,
                                                  std::string_view text) {
    if (text.empty() || text == "none") {
        Value empty = Value::object();
        empty.set("asset", Value::text(to_string(Guid{})));
        empty.set("path", Value::text(std::string{}));
        return empty;
    }
    const Guid asset = index.id_for(text);
    if (!asset.valid()) {
        return std::nullopt;
    }
    Value reference = Value::object();
    reference.set("asset", Value::text(to_string(asset)));
    reference.set("path", Value::text(std::string{text}));
    return reference;
}

/**
 * @brief Applies a key=value assignment to the effect's JSON object, addressing
 * nested keys with dots.
 * @param root The effect object.
 * @param assignment The assignment text.
 * @param relative The effect path used in failures.
 * @param index The asset index, used for asset reference values.
 * @return A usage or validation failure for a malformed assignment, an unknown
 * key or an unreadable value, or an empty optional.
 */
[[nodiscard]] std::optional<Failure> assign(Value& root,
                                            std::string_view assignment,
                                            const std::string& relative,
                                            const AssetIndex& index) {
    const std::size_t equals = assignment.find('=');
    if (equals == std::string_view::npos || equals == 0) {
        return Failure{ExitCode::Usage, "bad_assignment",
                       "Write assignments as <key>=<value>, for example "
                       "draw.sprite=smoke",
                       relative, std::string{assignment}};
    }
    const std::string_view key = assignment.substr(0, equals);
    const std::string_view text = assignment.substr(equals + 1);
    const std::vector<std::string_view> parts = split_path(key);
    Value* parent = &root;
    for (std::size_t index = 0; index + 1 < parts.size(); ++index) {
        Value* next = parent->find(parts[index]);
        if (next == nullptr || next->kind() != ValueKind::Object) {
            return Failure{ExitCode::Validation, "unknown_key",
                           "A particle effect has no " + std::string{key},
                           relative, std::string{key}};
        }
        parent = next;
    }
    const std::string leaf{parts.back()};
    const Value* current = parent->find(leaf);
    if (current == nullptr || leaf == "format" || leaf == "format_version") {
        return Failure{ExitCode::Validation, "unknown_key",
                       "A particle effect has no settable " + std::string{key},
                       relative, std::string{key}};
    }
    const bool literal =
        !text.empty() && (text.front() == '[' || text.front() == '{');
    std::optional<Value> value = is_asset_reference(*current) && !literal
                                     ? read_reference(index, text)
                                     : read_like(*current, text);
    if (!value.has_value()) {
        return Failure{ExitCode::Validation, "bad_value",
                       "Could not read " + std::string{text} + " for " +
                           std::string{key},
                       relative, std::string{key}};
    }
    parent->set(leaf, std::move(*value));
    return std::nullopt;
}

} // namespace

OpResult particles_new(Context& context, const Invocation& call) {
    const std::string relative{call.argument(0)};
    const std::filesystem::path path = context.absolute(relative);
    std::error_code problem;
    if (std::filesystem::exists(path, problem)) {
        return failed(ExitCode::Usage, "already_exists",
                      relative + " already exists", relative, {});
    }
    if (entry_kind_of(path) != EntryKind::Particles) {
        return failed(ExitCode::Usage, "bad_extension",
                      "A particle effect file ends in " +
                          std::string{particle_effect_extension},
                      relative, {});
    }
    OpenEffect open{AssetFile{relative, path}, ParticleEffectAsset{}};
    if (context.options().dry_run) {
        return dry_run(effect_fields(open), "New Particle Effect");
    }
    std::filesystem::create_directories(path.parent_path(), problem);
    const ProjectResult made =
        create_document_asset(path, DocumentAssetKind::Particles);
    if (!made.ok) {
        return failed(ExitCode::Operation, "create_failed", made.message,
                      relative, {});
    }
    context.assets().index().scan();
    open.effect.id = context.assets().index().id_for(relative);
    Value out = effect_fields(open);
    out.set("command", "New Particle Effect");
    return fields(std::move(out));
}

OpResult particles_show(Context& context, const Invocation& call) {
    OpenEffect open;
    if (const std::optional<Failure> failure =
            open_effect(context, call.argument(0), open);
        failure.has_value()) {
        return OpResult{Shape::Fields, {}, {}, failure};
    }
    return fields(effect_fields(open));
}

OpResult particles_set(Context& context, const Invocation& call) {
    OpenEffect open;
    if (const std::optional<Failure> failure =
            open_effect(context, call.argument(0), open);
        failure.has_value()) {
        return OpResult{Shape::Fields, {}, {}, failure};
    }
    Value root = effect_value(open.effect);
    for (std::size_t index = 1; index < call.count(); ++index) {
        if (const std::optional<Failure> failure =
                assign(root, call.argument(index), open.file.relative,
                       context.assets().index());
            failure.has_value()) {
            return OpResult{Shape::Fields, {}, {}, failure};
        }
    }
    const Guid id = open.effect.id;
    try {
        open.effect = read_particle_effect_text(write_json(root));
    } catch (const std::exception& failure) {
        return failed(ExitCode::Validation, "bad_value", failure.what(),
                      open.file.relative, {});
    }
    open.effect.id = id;
    const std::vector<std::string> problems =
        validate_particle_effect(open.effect);
    if (!problems.empty()) {
        return failed(ExitCode::Validation, "invalid_effect",
                      "The effect would be invalid: " + problems.front(),
                      open.file.relative, {});
    }
    Value out = effect_fields(open);
    if (context.options().dry_run) {
        return dry_run(std::move(out), "Set Particle Effect");
    }
    if (const std::optional<Failure> failure = write_effect(context, open);
        failure.has_value()) {
        return OpResult{Shape::Fields, {}, {}, failure};
    }
    out.set("command", "Set Particle Effect");
    return fields(std::move(out));
}

} // namespace voxel::cli
