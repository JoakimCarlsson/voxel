#pragma once

#include "output/result.hpp"
#include "output/value.hpp"
#include "output/writer.hpp"
#include "session/attach.hpp"

#include <filesystem>
#include <functional>
#include <memory>
#include <optional>
#include <string>
#include <string_view>
#include <vector>
#include <voxel/asset_library.hpp>
#include <voxel/component_type.hpp>
#include <voxel/game_schema.hpp>
#include <voxel/project.hpp>

namespace voxel::cli {

struct Options {
    Format format{Format::Human};
    bool format_chosen{false};
    bool dry_run{false};
    bool attach{false};
    bool color{true};
    std::string session;
};

struct Environment {
    std::string project;
    std::string format;
    std::string session;
    std::string no_color;
};

[[nodiscard]] Environment read_environment();

[[nodiscard]] std::filesystem::path
find_project_root(const std::filesystem::path& from);

enum class SchemaPolicy : std::uint8_t { Require, Report };

struct OpenDocument;

class Context final {
  public:
    Context(std::filesystem::path working_directory, Options options);
    ~Context();

    Context(Context&&) = delete;
    Context& operator=(Context&&) = delete;
    Context(const Context&) = delete;
    Context& operator=(const Context&) = delete;

    [[nodiscard]] const Options& options() const noexcept;
    [[nodiscard]] Options& options() noexcept;
    [[nodiscard]] const std::filesystem::path&
    working_directory() const noexcept;

    [[nodiscard]] std::optional<Failure> open(SchemaPolicy policy);
    [[nodiscard]] bool opened() const noexcept;

    [[nodiscard]] const std::filesystem::path& root() const noexcept;
    [[nodiscard]] const ProjectSettings& settings() const noexcept;
    [[nodiscard]] std::filesystem::path asset_root() const;
    [[nodiscard]] std::filesystem::path state_directory() const;
    [[nodiscard]] ComponentRegistry& registry() noexcept;
    [[nodiscard]] AssetLibrary& assets();
    [[nodiscard]] const std::optional<GameSchema>& schema() const noexcept;
    [[nodiscard]] bool schema_stale() const noexcept;
    [[nodiscard]] const std::string& schema_message() const noexcept;

    [[nodiscard]] std::filesystem::path
    absolute(const std::filesystem::path& relative) const;
    [[nodiscard]] std::string
    relative_of(const std::filesystem::path& path) const;

    using Listener = std::function<void(const Value&)>;
    void set_listener(Listener listener);
    void emit(const Value& event) const;

    [[nodiscard]] OpenDocument* document(std::string_view spec,
                                         Failure& failure);
    void set_deferred_saves(bool deferred) noexcept;
    [[nodiscard]] bool deferred_saves() const noexcept;
    [[nodiscard]] std::optional<Failure> save_open_documents();
    [[nodiscard]] std::vector<std::string> dirty_documents() const;
    [[nodiscard]] std::optional<Failure>
    collapse_open_history(const std::string& name);

    [[nodiscard]] std::optional<Failure> attach();
    [[nodiscard]] const SessionEntry* session() const noexcept;

  private:
    struct Impl;
    std::unique_ptr<Impl> impl_;
};

} // namespace voxel::cli
